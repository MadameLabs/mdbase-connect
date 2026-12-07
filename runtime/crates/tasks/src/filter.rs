//! The list filters: priority, tags, due day and overdue (issue #15).
//!
//! A due value's day is the literal date before `T`, without time-zone shifting
//! (tasknotes-spec §5.2.1, step 3), so a date, a floating datetime and an instant
//! all count on the day they were written. Portable: the caller passes `today`.

use serde_json::{Map, Value};

use crate::temporal::{calendar_date, civil_from_days, days_from_civil, ymd};
use crate::{Binding, TaskError};

/// What `list` keeps besides status, person and folder. Every filter set must hold.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListFilter {
    /// Only this priority, as stored.
    pub priority: Option<String>,
    /// Only tasks with every one of these tags (a leading `#` is ignored).
    pub tags: Vec<String>,
    /// Only tasks due on this day (`YYYY-MM-DD`).
    pub due_on: Option<String>,
    /// Only tasks due before `today`.
    pub overdue: bool,
}

/// Whether a task's effective frontmatter passes the filter.
pub fn matches_filter(b: &Binding, fm: &Map<String, Value>, f: &ListFilter, today: &str) -> bool {
    if let Some(wanted) = &f.priority
        && fm.get(b.field("priority")).and_then(Value::as_str) != Some(wanted.as_str())
    {
        return false;
    }
    if !f.tags.is_empty() {
        let have: Vec<&str> = match fm.get(b.field("tags")) {
            Some(Value::String(s)) => vec![s.as_str()],
            Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        let all = f
            .tags
            .iter()
            .map(|t| t.trim().trim_start_matches('#'))
            .all(|t| have.iter().any(|h| h.trim_start_matches('#') == t));
        if !all {
            return false;
        }
    }
    if f.due_on.is_none() && !f.overdue {
        return true;
    }
    let Some(due) = fm
        .get(b.field("due"))
        .and_then(Value::as_str)
        .and_then(written_day)
    else {
        return false;
    };
    if let Some(day) = &f.due_on
        && due != day
    {
        return false;
    }
    !f.overdue || due < today
}

/// The day a list filter names: `hoje`, `amanha` (or `amanhã`), or a date.
pub fn list_day(word: &str, today: &str) -> Result<String, TaskError> {
    let invalid = || {
        TaskError::new(
            "invalid_date",
            format!("{word:?} is not a date (YYYY-MM-DD), hoje or amanha"),
        )
    };
    match word.trim() {
        "hoje" => calendar_date(today).map(str::to_string).ok_or_else(invalid),
        "amanha" | "amanhã" => {
            let (y, m, d) = ymd(today).ok_or_else(invalid)?;
            let (y, m, d) = civil_from_days(days_from_civil(y, m, d) + 1);
            Ok(format!("{y:04}-{m:02}-{d:02}"))
        }
        other => calendar_date(other).map(str::to_string).ok_or_else(invalid),
    }
}

/// The literal date of a stored date or datetime: its first ten characters, when
/// they are a date and the value is a date or goes on with `T`.
fn written_day(value: &str) -> Option<&str> {
    let head = value.get(0..10)?;
    calendar_date(head)?;
    match value.as_bytes().get(10) {
        None | Some(b'T') => Some(head),
        _ => None,
    }
}
