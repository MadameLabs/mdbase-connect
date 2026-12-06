//! Start (`scheduled`) and due (`due`) dates of a task.
//!
//! A date is written as given: a calendar date (`YYYY-MM-DD`) or a datetime with
//! an offset, the forms TaskNotes writes and the task type accepts. [`localize`]
//! turns a local datetime (`YYYY-MM-DDTHH:MM[:SS]`) into the second form. The due
//! date may not fall on a day before the start date; the comparison uses the day as
//! written.

use serde_json::{Map, Value, json};

use crate::plan::{TaskView, update};
use crate::temporal::{calendar_date, datetime};
use crate::{Binding, TaskError};

/// What to do with one date field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DateChange {
    /// Write this value.
    Set(String),
    /// Remove the field.
    Clear,
}

/// The date changes of one write. `None` leaves the field as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DateEdit {
    /// The start date (`scheduled`).
    pub scheduled: Option<DateChange>,
    /// The due date (`due`).
    pub due: Option<DateChange>,
}

impl DateEdit {
    /// Whether the edit changes nothing.
    pub fn is_empty(&self) -> bool {
        self.scheduled.is_none() && self.due.is_none()
    }
}

/// The fields a date edit writes over a note's `existing` frontmatter. A cleared
/// field is written as `null`. Fails with `invalid_date` for a malformed value and
/// with `due_before_scheduled` when the resulting due day comes before the
/// resulting start day.
pub fn date_fields(
    b: &Binding,
    existing: &Map<String, Value>,
    edit: &DateEdit,
) -> Result<Map<String, Value>, TaskError> {
    let mut fields = Map::new();
    let scheduled_key = b.field("scheduled");
    let due_key = b.field("due");
    let scheduled = resolve(
        &mut fields,
        existing,
        scheduled_key,
        edit.scheduled.as_ref(),
    )?;
    let due = resolve(&mut fields, existing, due_key, edit.due.as_ref())?;
    if let (Some(start), Some(end)) = (
        scheduled.as_deref().and_then(day_of),
        due.as_deref().and_then(day_of),
    ) && end < start
    {
        return Err(TaskError::new(
            "due_before_scheduled",
            format!("due date {end} comes before the start date {start}"),
        ));
    }
    Ok(fields)
}

/// Plans an `update` that changes the start and due dates of a task. Fails with
/// `no_dates` when the edit changes nothing.
pub fn set_dates(b: &Binding, t: &TaskView, edit: &DateEdit) -> Result<Value, TaskError> {
    if edit.is_empty() {
        return Err(TaskError::new(
            "no_dates",
            "give a start or due date, or clear one",
        ));
    }
    Ok(update(t, date_fields(b, &t.frontmatter, edit)?))
}

/// Whether `value` is a calendar date or a datetime with an offset.
fn is_valid(value: &str) -> bool {
    calendar_date(value).is_some() || datetime(value).is_some()
}

/// Gives a local datetime (`YYYY-MM-DDTHH:MM[:SS]`, no offset) the offset of `now`
/// (the caller's clock as a datetime), with seconds, so the stored value is the
/// datetime the task type accepts. Any other value, valid or not, is returned
/// unchanged for [`date_fields`] to judge.
pub fn localize(value: &str, now: &str) -> String {
    let value = value.trim();
    if datetime(value).is_some() || datetime(&format!("{value}Z")).is_none() {
        return value.to_string();
    }
    let seconds = if value.len() == 16 { ":00" } else { "" };
    let zone = match now.rfind(['+', '-']).filter(|i| *i > 10) {
        Some(i) => &now[i..],
        None => "Z",
    };
    format!("{value}{seconds}{zone}")
}

/// The day of a valid value as written: its first ten characters.
fn day_of(value: &str) -> Option<&str> {
    calendar_date(value.get(..10)?)
}

/// Applies one change to `fields` and returns the value the field will hold.
fn resolve(
    fields: &mut Map<String, Value>,
    existing: &Map<String, Value>,
    key: &str,
    change: Option<&DateChange>,
) -> Result<Option<String>, TaskError> {
    match change {
        Some(DateChange::Set(value)) => {
            let value = value.trim();
            if !is_valid(value) {
                return Err(TaskError::new(
                    "invalid_date",
                    format!("{value:?} is not a date (YYYY-MM-DD) or a datetime with offset"),
                ));
            }
            fields.insert(key.to_string(), json!(value));
            Ok(Some(value.to_string()))
        }
        Some(DateChange::Clear) => {
            fields.insert(key.to_string(), Value::Null);
            Ok(None)
        }
        None => Ok(existing
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_string)),
    }
}
