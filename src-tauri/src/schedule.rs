//! The daily check (Phase 10.3): while FleetPress runs (window open or hidden to the tray),
//! all connected sites are checked once a day at the time chosen in Settings. A check
//! missed while the computer slept runs when it wakes, the same day. Notifications come
//! only when something is wrong.
//!
//! The time is local "HH:MM". The window reports the computer's UTC offset, so this needs
//! no time-zone database.

use std::sync::Arc;
use std::time::Duration;

use time::{OffsetDateTime, UtcOffset};

use crate::db;
use crate::runner::RunOptions;
use crate::settings;
use crate::state::AppState;

/// "HH:MM" as minutes after midnight.
pub fn parse_time(text: &str) -> Option<u16> {
    let (hours, minutes) = text.split_once(':')?;
    if hours.len() != 2 || minutes.len() != 2 {
        return None;
    }
    let (hours, minutes): (u16, u16) = (hours.parse().ok()?, minutes.parse().ok()?);
    (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

/// The local date ("YYYY-MM-DD") and minutes after midnight, for a UTC moment and offset.
pub fn local_now(now: OffsetDateTime, offset_minutes: i32) -> (String, u16) {
    let offset =
        UtcOffset::from_whole_seconds(offset_minutes.saturating_mul(60)).unwrap_or(UtcOffset::UTC);
    let local = now.to_offset(offset);
    let date = format!(
        "{:04}-{:02}-{:02}",
        local.year(),
        u8::from(local.month()),
        local.day()
    );
    (
        date,
        u16::from(local.hour()) * 60 + u16::from(local.minute()),
    )
}

/// Whether today's check should start: the time has come and it has not run today.
pub fn is_due(time: &str, today: &str, minutes_now: u16, last_run_date: Option<&str>) -> bool {
    parse_time(time).is_some_and(|at| minutes_now >= at) && last_run_date != Some(today)
}

const TICK: Duration = Duration::from_secs(60);

/// Checks every minute whether the daily check is due, and starts it.
pub fn spawn(state: AppState, start: Arc<dyn Fn(Vec<String>) + Send + Sync>) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(TICK).await;
            if let Err(error) = tick(&state, start.as_ref()).await {
                tracing::warn!(code = error.code(), "the daily check could not start");
            }
        }
    });
}

async fn tick(
    state: &AppState,
    start: &(dyn Fn(Vec<String>) + Send + Sync),
) -> crate::error::AppResult<()> {
    let current = settings::load(&state.db).await?;
    let Some(time) = current.daily_check_time.as_deref() else {
        return Ok(());
    };
    let (today, minutes) = local_now(OffsetDateTime::now_utc(), current.utc_offset_minutes);
    let last = settings::last_scheduled_date(&state.db).await?;
    if !is_due(time, &today, minutes, last.as_deref()) || state.runs.active_run_id().is_some() {
        return Ok(());
    }
    let sites: Vec<String> = db::sites::list(&state.db)
        .await?
        .into_iter()
        .filter(|site| site.connection_status != db::sites::ConnectionStatus::Pending)
        .map(|site| site.id)
        .collect();
    // Recorded first, so a failure to start never repeats every minute.
    settings::set_last_scheduled_date(&state.db, &today).await?;
    if !sites.is_empty() {
        tracing::info!(sites = sites.len(), "starting the daily check");
        start(sites);
    }
    Ok(())
}

/// The options of a scheduled check: look only, change nothing.
pub fn check_options() -> RunOptions {
    RunOptions {
        check_only: true,
        ..RunOptions::default()
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn times_are_parsed_strictly() {
        assert_eq!(parse_time("07:30"), Some(450));
        assert_eq!(parse_time("00:00"), Some(0));
        for bad in ["7:30", "24:00", "07:60", "0730", "", "ab:cd"] {
            assert_eq!(parse_time(bad), None, "{bad}");
        }
    }

    #[test]
    fn local_time_follows_the_offset_across_midnight() {
        let now = datetime!(2026-12-01 23:30 UTC);
        assert_eq!(
            local_now(now, 360),
            ("2026-12-02".into(), 5 * 60 + 30),
            "Dhaka, UTC+6"
        );
        assert_eq!(
            local_now(now, -300),
            ("2026-12-01".into(), 18 * 60 + 30),
            "UTC-5"
        );
    }

    #[test]
    fn runs_once_a_day_after_its_time_including_after_sleeping() {
        assert!(
            !is_due("08:00", "2026-12-02", 7 * 60 + 59, Some("2026-12-01")),
            "not yet"
        );
        assert!(
            is_due("08:00", "2026-12-02", 8 * 60, Some("2026-12-01")),
            "on time"
        );
        assert!(
            is_due("08:00", "2026-12-02", 14 * 60, Some("2026-12-01")),
            "the computer slept through 08:00: run when it wakes"
        );
        assert!(
            !is_due("08:00", "2026-12-02", 14 * 60, Some("2026-12-02")),
            "already ran today"
        );
        assert!(is_due("08:00", "2026-12-02", 9 * 60, None), "never ran");
        assert!(!is_due("bad", "2026-12-02", 9 * 60, None));
    }
}
