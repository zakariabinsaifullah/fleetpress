//! App logging: `tracing` to a daily log file, with secrets stripped on the way out.
//!
//! The rule is that secrets are never logged in the first place. The redactor here is the
//! safety net behind that rule, and it also cleans every error `detail` sent to the UI.

use std::io::{self, Write};
use std::path::Path;
use std::sync::Mutex;

use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::fmt::MakeWriter;

use crate::error::{AppError, AppResult};

const REDACTED: &str = "[REDACTED]";
const REDACTED_KEY: &str = "[REDACTED PRIVATE KEY]";
/// Days of log files to keep.
const LOG_FILES_KEPT: usize = 14;
/// Unlabelled tokens at least this long that mix letters and digits are treated as secrets.
const LONG_TOKEN: usize = 40;

/// Names that mark the value after them as secret, in any letter case.
const SECRET_LABELS: &[&str] = &[
    "password",
    "passwd",
    "passphrase",
    "secret",
    "token",
    "signature",
    "authorization",
    "api_key",
    "api-key",
    "apikey",
    "private_key",
    "pairing code",
    "pairing_code",
    "pairingcode",
];

/// Starts logging to `<log_dir>/fleetpress.<date>.log`. Call once at startup.
pub fn init(log_dir: &Path) -> AppResult<()> {
    std::fs::create_dir_all(log_dir)?;
    let appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("fleetpress")
        .filename_suffix("log")
        .max_log_files(LOG_FILES_KEPT)
        .build(log_dir)
        .map_err(|error| AppError::Internal(format!("could not open the log file: {error}")))?;

    tracing_subscriber::fmt()
        .with_writer(RedactingMakeWriter {
            file: Mutex::new(appender),
        })
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .try_init()
        .map_err(|error| AppError::Internal(format!("could not start logging: {error}")))
}

struct RedactingMakeWriter {
    file: Mutex<RollingFileAppender>,
}

struct RedactingWriter<'a> {
    file: &'a Mutex<RollingFileAppender>,
}

impl<'a> MakeWriter<'a> for RedactingMakeWriter {
    type Writer = RedactingWriter<'a>;

    fn make_writer(&'a self) -> Self::Writer {
        RedactingWriter { file: &self.file }
    }
}

impl Write for RedactingWriter<'_> {
    /// `tracing` hands over one whole log line per call, so each line is redacted as a unit.
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let clean = redact(&String::from_utf8_lossy(buffer));
        let mut file = self
            .file
            .lock()
            .map_err(|_| io::Error::other("log file lock is poisoned"))?;
        file.write_all(clean.as_bytes())?;
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file
            .lock()
            .map_err(|_| io::Error::other("log file lock is poisoned"))?
            .flush()
    }
}

/// Removes anything that looks like a secret from `input`:
///
/// 1. private key blocks (`-----BEGIN … PRIVATE KEY-----`),
/// 2. values that follow a secret-sounding name, such as `password=…` or `"token": "…"`,
/// 3. long unlabelled tokens that mix letters and digits (keys, signatures).
pub fn redact(input: &str) -> String {
    redact_long_tokens(&redact_labelled(&redact_private_keys(input)))
}

fn redact_private_keys(input: &str) -> String {
    const BEGIN: &str = "-----BEGIN ";
    const END: &str = "-----END ";
    const DASHES: &str = "-----";

    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find(BEGIN) {
        let after_begin = &rest[start + BEGIN.len()..];
        let is_private_key = after_begin
            .find(DASHES)
            .is_some_and(|header_end| after_begin[..header_end].contains("PRIVATE KEY"));
        if !is_private_key {
            output.push_str(&rest[..start + BEGIN.len()]);
            rest = after_begin;
            continue;
        }
        output.push_str(&rest[..start]);
        output.push_str(REDACTED_KEY);
        // Skip to the end of the footer line. A block with no footer is cut to the end.
        rest = after_begin
            .find(END)
            .and_then(|end| {
                let after_end = &after_begin[end + END.len()..];
                after_end
                    .find(DASHES)
                    .map(|close| &after_end[close + DASHES.len()..])
            })
            .unwrap_or("");
    }
    output.push_str(rest);
    output
}

fn redact_labelled(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let bytes = input.as_bytes();
    let mut output = String::with_capacity(input.len());
    let mut copied = 0;
    let mut index = 0;

    while index < input.len() {
        let label = if input.is_char_boundary(index) {
            SECRET_LABELS
                .iter()
                .find(|label| lower[index..].starts_with(**label))
        } else {
            None
        };
        match label.and_then(|label| value_span(bytes, index + label.len())) {
            Some((start, end)) => {
                output.push_str(&input[copied..start]);
                output.push_str(REDACTED);
                copied = end;
                index = end;
            }
            None => index += 1,
        }
    }
    output.push_str(&input[copied..]);
    output
}

/// Finds the value that follows a secret label: `<rest of name>["] [=:] [Bearer ]["]value["]`.
/// Returns its byte range. Every delimiter is ASCII, so the range falls on char boundaries.
fn value_span(bytes: &[u8], from: usize) -> Option<(usize, usize)> {
    let at = |index: usize| bytes.get(index).copied();
    let skip_spaces = |mut index: usize| {
        while at(index) == Some(b' ') {
            index += 1;
        }
        index
    };

    let mut index = from;
    while at(index).is_some_and(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        index += 1;
    }
    if matches!(at(index), Some(b'"' | b'\'')) {
        index += 1;
    }
    index = skip_spaces(index);
    if !matches!(at(index), Some(b'=' | b':')) {
        return None;
    }
    index = skip_spaces(index + 1);
    for scheme in [&b"bearer "[..], &b"basic "[..]] {
        if bytes
            .get(index..index + scheme.len())
            .is_some_and(|word| word.eq_ignore_ascii_case(scheme))
        {
            index = skip_spaces(index + scheme.len());
        }
    }

    let (start, end) = match at(index) {
        Some(quote @ (b'"' | b'\'')) => {
            let start = index + 1;
            let length = bytes[start..]
                .iter()
                .position(|byte| *byte == quote)
                .unwrap_or(bytes.len() - start);
            (start, start + length)
        }
        _ => {
            let is_end = |byte: &u8| byte.is_ascii_whitespace() || b",;&})\"'".contains(byte);
            let length = bytes[index..]
                .iter()
                .position(is_end)
                .unwrap_or(bytes.len() - index);
            (index, index + length)
        }
    };
    (end > start).then_some((start, end))
}

fn redact_long_tokens(input: &str) -> String {
    let is_token_byte = |byte: u8| byte.is_ascii_alphanumeric() || b"+/=_-".contains(&byte);
    let bytes = input.as_bytes();
    let mut output = String::with_capacity(input.len());
    let mut copied = 0;
    let mut index = 0;

    while index < bytes.len() {
        if !is_token_byte(bytes[index]) {
            index += 1;
            continue;
        }
        let start = index;
        while index < bytes.len() && is_token_byte(bytes[index]) {
            index += 1;
        }
        let token = &bytes[start..index];
        let looks_secret = token.len() >= LONG_TOKEN
            && token.iter().any(u8::is_ascii_alphabetic)
            && token.iter().any(u8::is_ascii_digit)
            // File paths and URL paths start with a slash; key fingerprints are public.
            && token[0] != b'/'
            && !input[..start].ends_with("SHA256:");
        if looks_secret {
            output.push_str(&input[copied..start]);
            output.push_str(REDACTED);
            copied = index;
        }
    }
    output.push_str(&input[copied..]);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIVATE_KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\n\
        b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW\n\
        QyNTUxOQAAACDfakefakefakefakefakefakefakefakefakefakefakefake\n\
        -----END OPENSSH PRIVATE KEY-----";

    #[test]
    fn removes_a_private_key_a_password_and_a_pairing_code() {
        let line = format!(
            "connecting host=example.com password=hunter2 pairing code: K7WQ2MXD\n{PRIVATE_KEY}\ndone"
        );
        let clean = redact(&line);

        assert!(!clean.contains("hunter2"), "{clean}");
        assert!(!clean.contains("K7WQ2MXD"), "{clean}");
        assert!(!clean.contains("b3BlbnNz"), "{clean}");
        assert!(!clean.contains("QyNTUxOQ"), "{clean}");
        assert!(!clean.contains("PRIVATE KEY-----"), "{clean}");
        assert_eq!(
            clean,
            "connecting host=example.com password=[REDACTED] pairing code: [REDACTED]\n[REDACTED PRIVATE KEY]\ndone"
        );
    }

    #[test]
    fn removes_labelled_values_in_common_shapes() {
        for (input, expected) in [
            (
                r#"{"password":"p@ss word","user":"fleet"}"#,
                r#"{"password":"[REDACTED]","user":"fleet"}"#,
            ),
            (
                "Authorization: Bearer abc.def.ghi",
                "Authorization: Bearer [REDACTED]",
            ),
            ("X-FP-Signature: c2lnbmF0dXJl", "X-FP-Signature: [REDACTED]"),
            ("api_key = 'k-123' next", "api_key = '[REDACTED]' next"),
            ("SSH_PASSPHRASE=opensesame", "SSH_PASSPHRASE=[REDACTED]"),
            (
                r#"passphrase="open sesame" port=22"#,
                r#"passphrase="[REDACTED]" port=22"#,
            ),
            ("url?token=abc123&page=2", "url?token=[REDACTED]&page=2"),
            ("pairing_code=ABCD2345", "pairing_code=[REDACTED]"),
        ] {
            assert_eq!(redact(input), expected);
        }
    }

    #[test]
    fn removes_long_unlabelled_tokens() {
        let signature = "MEUCIQDx7k2f9aB3cD4eF5gH6iJ7kL8mN9oP0qR1sT2uV3wX4yZ5";
        assert_eq!(
            redact(&format!("sent {signature} ok")),
            "sent [REDACTED] ok"
        );
        assert_eq!(
            redact("key sk-ant-api03-AbCdEfGhIjKlMnOpQrStUvWxYz0123456789 used"),
            "key [REDACTED] used"
        );
    }

    #[test]
    fn cuts_a_private_key_that_has_no_footer() {
        assert_eq!(
            redact("key: -----BEGIN RSA PRIVATE KEY-----\nMIIEow"),
            "key: [REDACTED PRIVATE KEY]"
        );
    }

    #[test]
    fn keeps_ordinary_log_lines_readable() {
        for line in [
            "Updated contact-form-7 from 5.9.8 to 6.2.6 on https://example.com/wp-admin/",
            "Opened database at /Users/someone/Library/Application Support/me.rasel.fleetpress/fleetpress.db",
            "Host key SHA256:nThbg6kXUpJWGl7E1IGOCspRomTxdCARLviKw6E5SY8 trusted",
            "-----BEGIN PUBLIC KEY----- is fine to show",
            "The password field was empty",
            "বাংলা লেখা ঠিক থাকে: সাইট আপডেট হয়েছে",
        ] {
            assert_eq!(redact(line), line);
        }
    }

    #[test]
    fn writer_redacts_what_reaches_the_file() {
        let dir =
            std::env::temp_dir().join(format!("fleetpress-log-test-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let appender = RollingFileAppender::builder()
            .rotation(Rotation::NEVER)
            .filename_prefix("test")
            .filename_suffix("log")
            .build(&dir)
            .expect("appender");
        let make_writer = RedactingMakeWriter {
            file: Mutex::new(appender),
        };

        let mut writer = make_writer.make_writer();
        writer
            .write_all(b"login password=hunter2 ok\n")
            .expect("write");
        writer.flush().expect("flush");

        let written = std::fs::read_to_string(dir.join("test.log")).expect("log file");
        std::fs::remove_dir_all(&dir).expect("cleanup");
        assert_eq!(written, "login password=[REDACTED] ok\n");
    }
}
