//! Reading a TLS certificate's expiry date from its DER bytes. Only the few fields needed
//! are walked; anything unexpected gives `None` rather than a guess.

/// One DER element: its tag, and where its contents are.
fn element(bytes: &[u8], at: usize) -> Option<(u8, usize, usize)> {
    let tag = *bytes.get(at)?;
    let first = *bytes.get(at + 1)? as usize;
    let (length, header) = if first < 0x80 {
        (first, 2)
    } else {
        let count = first & 0x7f;
        if count == 0 || count > 4 {
            return None;
        }
        let mut length = 0usize;
        for index in 0..count {
            length = (length << 8) | *bytes.get(at + 2 + index)? as usize;
        }
        (length, 2 + count)
    };
    let start = at + header;
    let end = start.checked_add(length)?;
    (end <= bytes.len()).then_some((tag, start, end))
}

/// The certificate's "not after" moment as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn not_after(der: &[u8]) -> Option<String> {
    const SEQUENCE: u8 = 0x30;
    let (tag, cert, _) = element(der, 0)?;
    if tag != SEQUENCE {
        return None;
    }
    let (tag, tbs, _) = element(der, cert)?;
    if tag != SEQUENCE {
        return None;
    }
    let mut at = tbs;
    // [0] version (optional), serial, signature algorithm, issuer, then validity.
    let (tag, _, end) = element(der, at)?;
    if tag == 0xa0 {
        at = end;
    }
    for _ in 0..3 {
        at = element(der, at)?.2;
    }
    let (tag, validity, _) = element(der, at)?;
    if tag != SEQUENCE {
        return None;
    }
    let not_before_end = element(der, validity)?.2;
    let (tag, start, end) = element(der, not_before_end)?;
    let text = std::str::from_utf8(&der[start..end]).ok()?;
    let digits = text.strip_suffix('Z')?;
    let (year, rest) = match tag {
        // UTCTime: two-digit year, 50–99 meaning 19xx.
        0x17 if digits.len() == 12 => {
            let short: u32 = digits.get(..2)?.parse().ok()?;
            (
                if short >= 50 {
                    1900 + short
                } else {
                    2000 + short
                },
                &digits[2..],
            )
        }
        // GeneralizedTime: four-digit year.
        0x18 if digits.len() == 14 => (digits.get(..4)?.parse().ok()?, &digits[4..]),
        _ => return None,
    };
    if !rest.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(format!(
        "{year:04}-{}-{}T{}:{}:{}Z",
        &rest[0..2],
        &rest[2..4],
        &rest[4..6],
        &rest[6..8],
        &rest[8..10]
    ))
}

#[cfg(test)]
mod tests {
    use base64::Engine as _;

    use super::*;

    /// A throwaway self-signed certificate made with openssl; it expires 2027-01-15 09:02:04 UTC.
    const TEST_CERT: &str = "MIIBqzCCARQCCQDqRgrmuOgdijANBgkqhkiG9w0BAQsFADAaMRgwFgYDVQQDDA9mbGVldHByZXNzLnRlc3QwHhcNMjYxMjAxMDkwMjA0WhcNMjcwMTE1MDkwMjA0WjAaMRgwFgYDVQQDDA9mbGVldHByZXNzLnRlc3QwgZ8wDQYJKoZIhvcNAQEBBQADgY0AMIGJAoGBALQhIj0w4CXJZVk2W/FZ71VOeoJfbLrXQDoCKp4FMFbKMWvlYVY+DYQZScYpkMJR6YJswAj9PLuYGF8Ckjc3Hc3ZozhKNeNLYg0VdXgsVbzhPEDJ7MfhCeOiMY4dZqNGl/73/LnzkJmoW3IuXsZZxxmh6OV695MY3KhtLYz7cDEvAgMBAAEwDQYJKoZIhvcNAQELBQADgYEAiOJ7Prps9vKK+eTUtYlM6AYE1cE/xO2mwAX5IfjGcENSZh86DfG9jdaMaLGMv2MOhaJhy8aiW4BXhu/LyP9ZneIXJpY4Cp8VzZTjfIBfnQ1GgI4tOZCEmfI9iOtKvxz5fv+MN2ajaYtssALg/kgd+OYb5P49DKhfUN8w4U6V00M=";

    #[test]
    fn reads_the_expiry_of_a_real_certificate() {
        let der = base64::engine::general_purpose::STANDARD
            .decode(TEST_CERT)
            .expect("base64");
        assert_eq!(not_after(&der).as_deref(), Some("2027-01-15T09:02:04Z"));
    }

    #[test]
    fn rubbish_gives_nothing() {
        assert_eq!(not_after(&[]), None);
        assert_eq!(not_after(&[0x30, 0x82, 0xff]), None);
        assert_eq!(not_after(b"not a certificate"), None);
    }
}
