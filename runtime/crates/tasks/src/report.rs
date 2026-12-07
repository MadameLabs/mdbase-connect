//! The time report: the period it covers and the tracked time of a task in it
//! (issue #16, tasknotes-spec §5.19.6).
//!
//! Periods are calendar days in the local zone of `now`, the offset its string
//! carries: `hoje` from midnight, `semana` from Monday, `mes` from the first, all
//! until `now`; `--de`/`--ate` cover whole days. An entry counts only the part inside
//! the window, an open entry runs until `now`, and an entry whose start or end does
//! not parse is left out. Portable: the caller passes `now` and `today`.

use crate::temporal::{calendar_date, civil_from_days, days_from_civil, ymd};
use crate::timer::{entries_of, is_open, owner, parse_instant, person_matches, text};
use crate::{Binding, TaskError, TaskView};

const DAY_MS: i64 = 86_400_000;

/// The window a report covers: its first and last day, and the instants it spans
/// (start included, end excluded).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportWindow {
    /// The first day (`YYYY-MM-DD`).
    pub from: String,
    /// The last day (`YYYY-MM-DD`).
    pub to: String,
    /// Start, in milliseconds since the Unix epoch.
    pub start_ms: i64,
    /// End, in milliseconds since the Unix epoch.
    pub end_ms: i64,
}

/// The time of a task inside a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TaskTime {
    /// Whole minutes, rounded down from the summed milliseconds.
    pub minutes: i64,
    /// Whether an entry counted is still running.
    pub running: bool,
}

/// The window of a period (`hoje`, `semana`, `mes`) or of `de`/`ate` days. With
/// neither, `hoje`. A period and days together are refused.
pub fn report_window(
    period: Option<&str>,
    from: Option<&str>,
    to: Option<&str>,
    now: &str,
    today: &str,
) -> Result<ReportWindow, TaskError> {
    let now_ms = parse_instant(now)
        .ok_or_else(|| TaskError::new("invalid_now", format!("{now} is not an instant")))?;
    let offset = offset_minutes(now);
    let (y, m, d) = ymd(today)
        .ok_or_else(|| TaskError::new("invalid_date", format!("today {today} is not a date")))?;
    let today_days = days_from_civil(y, m, d);
    let invalid_period = |msg: String| TaskError::new("invalid_period", msg);

    let (first, last, end_ms) = match (period, from, to) {
        (Some(_), Some(_), _) | (Some(_), _, Some(_)) => {
            return Err(invalid_period(
                "use a period or --de/--ate, not both".into(),
            ));
        }
        (Some("hoje") | None, None, None) => (today_days, today_days, now_ms),
        (Some("semana"), None, None) => (
            today_days - (today_days + 3).rem_euclid(7),
            today_days,
            now_ms,
        ),
        (Some("mes"), None, None) => (days_from_civil(y, m, 1), today_days, now_ms),
        (Some(other), None, None) => {
            return Err(invalid_period(format!(
                "{other:?} is not hoje, semana or mes"
            )));
        }
        (None, from, to) => {
            let first = match from {
                Some(day) => day_number(day)?,
                None => today_days,
            };
            let last = match to {
                Some(day) => day_number(day)?,
                None => today_days,
            };
            if last < first {
                return Err(invalid_period("--ate is before --de".into()));
            }
            (first, last, midnight(last + 1, offset))
        }
    };
    Ok(ReportWindow {
        from: day_string(first),
        to: day_string(last),
        start_ms: midnight(first, offset),
        end_ms,
    })
}

/// The time of a task's entries inside the window: every entry, or only those of
/// `person` (an ownerless entry belongs to no person).
pub fn task_time(
    b: &Binding,
    t: &TaskView,
    person: Option<&str>,
    w: &ReportWindow,
    now: &str,
) -> TaskTime {
    let Some(now_ms) = parse_instant(now) else {
        return TaskTime::default();
    };
    let mut total = 0i64;
    let mut running = false;
    for entry in entries_of(b, t) {
        if let Some(wanted) = person
            && !owner(&entry).is_some_and(|o| person_matches(o, wanted))
        {
            continue;
        }
        let Some(start) = text(&entry, "startTime").and_then(parse_instant) else {
            continue;
        };
        let open = is_open(&entry);
        let end = if open {
            now_ms
        } else {
            match text(&entry, "endTime").and_then(parse_instant) {
                Some(end) => end,
                None => continue,
            }
        };
        let (lo, hi) = (start.max(w.start_ms), end.min(w.end_ms));
        if hi > lo {
            total += hi - lo;
            running |= open;
        }
    }
    TaskTime {
        minutes: total / 60_000,
        running,
    }
}

fn day_number(day: &str) -> Result<i64, TaskError> {
    let (y, m, d) = calendar_date(day).and_then(ymd).ok_or_else(|| {
        TaskError::new(
            "invalid_date",
            format!("{day:?} is not a date (YYYY-MM-DD)"),
        )
    })?;
    Ok(days_from_civil(y, m, d))
}

fn day_string(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Local midnight of a day, for a zone `offset` minutes east of UTC.
fn midnight(days: i64, offset: i64) -> i64 {
    days * DAY_MS - offset * 60_000
}

/// The offset an instant string carries, in minutes east of UTC; 0 for `Z` or none.
fn offset_minutes(instant: &str) -> i64 {
    let Some((_, clock)) = instant.split_once('T') else {
        return 0;
    };
    let Some(pos) = clock.rfind(['+', '-']) else {
        return 0;
    };
    let zone = &clock[pos..];
    let sign = if zone.starts_with('-') { -1 } else { 1 };
    match zone[1..].split_once(':') {
        Some((h, m)) => sign * (h.parse::<i64>().unwrap_or(0) * 60 + m.parse::<i64>().unwrap_or(0)),
        None => 0,
    }
}
