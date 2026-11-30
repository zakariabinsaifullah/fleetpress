//! Timestamps as stored in SQLite and sent to the frontend.

use time::OffsetDateTime;
use time::macros::format_description;

/// The current UTC time as `YYYY-MM-DDTHH:MM:SS.mmmZ`.
///
/// The width is fixed, so these strings sort in time order.
pub fn now() -> String {
    format(OffsetDateTime::now_utc())
}

fn format(at: OffsetDateTime) -> String {
    let description =
        format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z");
    // Formatting a valid UTC time with a fixed description cannot fail; fall back to the
    // Unix time rather than panic if it ever does.
    at.format(description)
        .unwrap_or_else(|_| at.unix_timestamp().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    #[test]
    fn has_fixed_width_and_sorts_in_time_order() {
        let earlier = format(datetime!(2026-01-02 03:04:05 UTC));
        let later = format(datetime!(2026-01-02 03:04:05.1 UTC));
        assert_eq!(earlier, "2026-01-02T03:04:05.000Z");
        assert_eq!(later, "2026-01-02T03:04:05.100Z");
        assert!(earlier < later);
    }
}
