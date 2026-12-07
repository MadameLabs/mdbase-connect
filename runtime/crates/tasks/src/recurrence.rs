//! Recurring instances: the next occurrence of a rule, and completing or
//! uncompleting one day of a recurring task (issue #18; tasknotes-spec §4.4, §4.7,
//! §4.8, §5.7, §5.8).
//!
//! Completing day `D` adds it to the completed instances, takes it out of the
//! skipped ones and leaves the base status alone (§4.12). With anchor `completion`
//! the rule's `DTSTART` moves to `D` (§4.4.3); with anchor `scheduled` it stays, and
//! is inserted from the seed when missing (§4.4.5). `scheduled` then moves to the next
//! occurrence, keeping its time of day, as the TaskNotes plugin does.
//!
//! The rule evaluator is deliberately small: `FREQ` daily, weekly, monthly or yearly,
//! `INTERVAL`, plain `BYDAY` (`MO`..`SU`), `BYMONTHDAY` (positive), `UNTIL`, `COUNT`
//! and `WKST=MO`. Anything else is `unsupported_recurrence`: the day is still
//! completed, and `scheduled` is left where it is instead of guessed.

use serde_json::{Map, Value, json};

use crate::plan::{list_of, update};
use crate::temporal::{calendar_date, civil_from_days, days_from_civil, operation_target, ymd};
use crate::timer::{StopPlan, stop_plan};
use crate::{Binding, TaskError, TaskView};

/// How far ahead the next occurrence is searched, in days.
const HORIZON_DAYS: i64 = 3700;

/// A planned instance completion.
#[derive(Debug, Clone, PartialEq)]
pub struct InstancePlan {
    /// The planned write.
    pub op: Value,
    /// The day completed.
    pub date: String,
    /// The next occurrence `scheduled` moved to, when it moved.
    pub next: Option<String>,
    /// `scheduled_not_advanced` when the rule is beyond the evaluator.
    pub warning: Option<&'static str>,
}

#[derive(Debug)]
enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Debug)]
struct Rule {
    start: i64,
    freq: Freq,
    interval: i64,
    by_day: Vec<i64>,
    by_month_day: Vec<i64>,
    until: Option<i64>,
    count: Option<i64>,
}

/// The first occurrence of `rule` strictly after day `after` that is not in
/// `exclude`; `None` when the rule ends first (or nothing comes within ten years).
pub fn next_occurrence(
    rule: &str,
    after: &str,
    exclude: &[String],
) -> Result<Option<String>, TaskError> {
    let r = parse_rule(rule)?;
    let after = day_number(after)?;
    let mut ordinal = 0i64;
    if r.count.is_some() {
        // Occurrences up to `after` count toward COUNT.
        for d in r.start..=after {
            if matches(&r, d) {
                ordinal += 1;
            }
        }
    }
    for d in (after + 1).max(r.start)..=(after + HORIZON_DAYS) {
        if r.until.is_some_and(|u| d > u) {
            return Ok(None);
        }
        if !matches(&r, d) {
            continue;
        }
        ordinal += 1;
        if r.count.is_some_and(|c| ordinal > c) {
            return Ok(None);
        }
        let day = day_string(d);
        if !exclude.contains(&day) {
            return Ok(Some(day));
        }
    }
    Ok(None)
}

/// Plans completing one day of a recurring task: the explicit day, or `scheduled`,
/// `due`, today (§5.2.1). Repeating it changes nothing in the instance lists.
pub fn complete_instance(
    b: &Binding,
    t: &TaskView,
    day: Option<&str>,
    today: &str,
) -> Result<InstancePlan, TaskError> {
    let rule = recurrence_of(b, t)?;
    let date = target(b, t, day, today)?;
    let completion = anchor_is_completion(b, t);

    let mut completed = list_of(t, b.field("completeInstances"));
    if !completed.iter().any(|v| v.as_str() == Some(date.as_str())) {
        completed.push(json!(date));
    }
    let skipped: Vec<Value> = list_of(t, b.field("skippedInstances"))
        .into_iter()
        .filter(|v| v.as_str() != Some(date.as_str()))
        .collect();

    let mut fields = Map::new();
    let new_rule = if completion {
        Some(with_dtstart(&rule, &date))
    } else if dtstart_of(&rule).is_none() {
        Some(with_dtstart(&rule, &seed(b, t)?))
    } else {
        None
    };
    let effective_rule = new_rule.clone().unwrap_or_else(|| rule.clone());

    // Completion anchor: DTSTART is the consumed history, so only skips exclude
    // (§4.4.4); scheduled anchor: completed days are past too.
    let as_days = |list: &[Value]| -> Vec<String> {
        list.iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect()
    };
    let mut exclude = as_days(&skipped);
    if !completion {
        exclude.extend(as_days(&completed));
    }
    let (next, warning) = match next_occurrence(&effective_rule, &date, &exclude) {
        Ok(next) => (next, None),
        Err(e) if e.code == "unsupported_recurrence" => (None, Some("scheduled_not_advanced")),
        Err(e) => return Err(e),
    };

    fields.insert(
        b.field("completeInstances").to_string(),
        Value::Array(completed),
    );
    fields.insert(
        b.field("skippedInstances").to_string(),
        Value::Array(skipped),
    );
    if let Some(rule) = new_rule {
        fields.insert(b.field("recurrence").to_string(), json!(rule));
    }
    if let Some(next) = &next {
        fields.insert(b.field("scheduled").to_string(), json!(moved(b, t, next)));
    }
    Ok(InstancePlan {
        op: update(t, fields),
        date,
        next,
        warning,
    })
}

/// Plans uncompleting one day: it leaves the completed instances and is not
/// skipped (§4.8). With anchor `scheduled`, `scheduled` comes back to that day when
/// it had moved past it; `DTSTART` is never rolled back.
pub fn uncomplete_instance(
    b: &Binding,
    t: &TaskView,
    day: Option<&str>,
    today: &str,
) -> Result<Value, TaskError> {
    recurrence_of(b, t)?;
    let date = target(b, t, day, today)?;
    let completed: Vec<Value> = list_of(t, b.field("completeInstances"))
        .into_iter()
        .filter(|v| v.as_str() != Some(date.as_str()))
        .collect();
    let mut fields = Map::new();
    fields.insert(
        b.field("completeInstances").to_string(),
        Value::Array(completed),
    );
    let scheduled_day = scheduled_of(b, t)
        .and_then(|s| s.get(0..10))
        .map(str::to_string);
    if !anchor_is_completion(b, t) && scheduled_day.is_some_and(|s| date < s) {
        fields.insert(b.field("scheduled").to_string(), json!(moved(b, t, &date)));
    }
    Ok(update(t, fields))
}

fn recurrence_of(b: &Binding, t: &TaskView) -> Result<String, TaskError> {
    match t
        .frontmatter
        .get(b.field("recurrence"))
        .and_then(Value::as_str)
    {
        Some(rule) if !rule.trim().is_empty() => Ok(rule.trim().to_string()),
        _ => Err(TaskError::new(
            "not_recurring",
            "the task has no recurrence rule",
        )),
    }
}

fn scheduled_of<'a>(b: &Binding, t: &'a TaskView) -> Option<&'a str> {
    t.frontmatter
        .get(b.field("scheduled"))
        .and_then(Value::as_str)
}

fn target(b: &Binding, t: &TaskView, day: Option<&str>, today: &str) -> Result<String, TaskError> {
    let due = t.frontmatter.get(b.field("due")).and_then(Value::as_str);
    operation_target(day, scheduled_of(b, t), due, today)
}

fn anchor_is_completion(b: &Binding, t: &TaskView) -> bool {
    t.frontmatter
        .get(b.field("recurrenceAnchor"))
        .and_then(Value::as_str)
        == Some("completion")
}

/// The seed for a missing `DTSTART` (§4.4.1): `scheduled`, then the creation date.
fn seed(b: &Binding, t: &TaskView) -> Result<String, TaskError> {
    [b.field("scheduled"), b.field("dateCreated")]
        .into_iter()
        .filter_map(|key| t.frontmatter.get(key).and_then(Value::as_str))
        .find_map(|v| v.get(0..10).and_then(calendar_date).map(str::to_string))
        .ok_or_else(|| {
            TaskError::new(
                "missing_recurrence_seed",
                "the rule has no DTSTART and the task no scheduled or creation date",
            )
        })
}

/// `scheduled` on `day`, keeping the time of day the current value carries.
fn moved(b: &Binding, t: &TaskView, day: &str) -> String {
    match scheduled_of(b, t)
        .and_then(|s| s.get(10..))
        .filter(|rest| rest.starts_with('T'))
    {
        Some(time) => format!("{day}{time}"),
        None => day.to_string(),
    }
}

/// The rule with its `DTSTART` set to `day` (`DTSTART:YYYYMMDD`), in place when
/// present, else first.
fn with_dtstart(rule: &str, day: &str) -> String {
    let value = format!("DTSTART:{}", day.replace('-', ""));
    match rule.find("DTSTART") {
        Some(pos) => {
            let end = rule[pos..]
                .find([';', '\n'])
                .map_or(rule.len(), |e| pos + e);
            format!("{}{value}{}", &rule[..pos], &rule[end..])
        }
        None => format!("{value};{rule}"),
    }
}

fn dtstart_of(rule: &str) -> Option<String> {
    rule.split([';', '\n'])
        .find(|p| p.trim().starts_with("DTSTART"))
        .and_then(|p| p.rsplit(':').next())
        .map(|v| v.trim().to_string())
}

fn unsupported(what: &str) -> TaskError {
    TaskError::new(
        "unsupported_recurrence",
        format!("the recurrence evaluator does not handle {what}"),
    )
}

fn parse_rule(rule: &str) -> Result<Rule, TaskError> {
    let start = dtstart_of(rule).ok_or_else(|| unsupported("a rule without DTSTART"))?;
    let start = compact_day(&start).ok_or_else(|| unsupported(&format!("DTSTART {start}")))?;
    let mut freq = None;
    let mut r = Rule {
        start,
        freq: Freq::Daily,
        interval: 1,
        by_day: Vec::new(),
        by_month_day: Vec::new(),
        until: None,
        count: None,
    };
    for part in rule.split([';', '\n']).map(str::trim) {
        let part = part.strip_prefix("RRULE:").unwrap_or(part);
        if part.is_empty() || part.starts_with("DTSTART") {
            continue;
        }
        let (key, value) = part.split_once('=').ok_or_else(|| unsupported(part))?;
        match key {
            "FREQ" => {
                freq = Some(match value {
                    "DAILY" => Freq::Daily,
                    "WEEKLY" => Freq::Weekly,
                    "MONTHLY" => Freq::Monthly,
                    "YEARLY" => Freq::Yearly,
                    other => return Err(unsupported(&format!("FREQ={other}"))),
                })
            }
            "INTERVAL" => {
                r.interval = value
                    .parse()
                    .ok()
                    .filter(|n: &i64| *n >= 1)
                    .ok_or_else(|| unsupported(part))?;
            }
            "BYDAY" => {
                for code in value.split(',') {
                    let wd = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"]
                        .iter()
                        .position(|c| *c == code)
                        .ok_or_else(|| unsupported(&format!("BYDAY={code}")))?;
                    r.by_day.push(wd as i64);
                }
            }
            "BYMONTHDAY" => {
                for n in value.split(',') {
                    let n: i64 = n
                        .parse()
                        .ok()
                        .filter(|n| (1..=31).contains(n))
                        .ok_or_else(|| unsupported(part))?;
                    r.by_month_day.push(n);
                }
            }
            "UNTIL" => r.until = Some(compact_day(value).ok_or_else(|| unsupported(part))?),
            "COUNT" => {
                r.count = Some(
                    value
                        .parse()
                        .ok()
                        .filter(|n: &i64| *n >= 1)
                        .ok_or_else(|| unsupported(part))?,
                )
            }
            "WKST" if value == "MO" => {}
            _ => return Err(unsupported(part)),
        }
    }
    r.freq = freq.ok_or_else(|| unsupported("a rule without FREQ"))?;
    if !r.by_month_day.is_empty() && !matches!(r.freq, Freq::Monthly) {
        return Err(unsupported("BYMONTHDAY outside FREQ=MONTHLY"));
    }
    if !r.by_day.is_empty() && matches!(r.freq, Freq::Yearly) {
        return Err(unsupported("BYDAY with FREQ=YEARLY"));
    }
    Ok(r)
}

/// Whether day number `d` is an occurrence of the rule.
fn matches(r: &Rule, d: i64) -> bool {
    if d < r.start {
        return false;
    }
    let (sy, sm, sd) = civil_from_days(r.start);
    let (y, m, day) = civil_from_days(d);
    let weekday = (d + 3).rem_euclid(7);
    let in_by_day = |default: bool| {
        if r.by_day.is_empty() {
            default
        } else {
            r.by_day.contains(&weekday)
        }
    };
    match r.freq {
        Freq::Daily => (d - r.start) % r.interval == 0 && in_by_day(true),
        Freq::Weekly => {
            let monday = |x: i64| x - (x + 3).rem_euclid(7);
            ((monday(d) - monday(r.start)) / 7) % r.interval == 0
                && in_by_day(weekday == (r.start + 3).rem_euclid(7))
        }
        Freq::Monthly => {
            let months = (y - sy) * 12 + (m - sm);
            months % r.interval == 0
                && if !r.by_month_day.is_empty() {
                    r.by_month_day.contains(&day)
                } else {
                    in_by_day(day == sd)
                }
        }
        Freq::Yearly => (y - sy) % r.interval == 0 && m == sm && day == sd,
    }
}

/// `YYYYMMDD` (optionally followed by a time) as a day number.
fn compact_day(value: &str) -> Option<i64> {
    let digits = value.get(0..8)?;
    if !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let iso = format!("{}-{}-{}", &digits[0..4], &digits[4..6], &digits[6..8]);
    day_number(&iso).ok()
}

fn day_number(day: &str) -> Result<i64, TaskError> {
    let (y, m, d) =
        ymd(day).ok_or_else(|| TaskError::new("invalid_date", format!("{day:?} is not a date")))?;
    Ok(days_from_civil(y, m, d))
}

fn day_string(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// A planned stop on a recurring task that closes the day instead of the series.
#[derive(Debug, Clone, PartialEq)]
pub struct RecurringStop {
    /// The write (one update: entries, status, instances, `scheduled`) and the
    /// entries it closed.
    pub stop: StopPlan,
    /// The day completed and the next occurrence; its `op` is already merged into
    /// `stop.ops`.
    pub instance: InstancePlan,
}

/// Plans `stop` with a closed status on a recurring task (spec §5.7): the person's
/// timer stops, the day is completed as [`complete_instance`] does, and the task goes
/// back to `reopen`, an open status (the caller's initial status), in one update.
pub fn stop_recurring_plan(
    b: &Binding,
    t: &TaskView,
    person: &str,
    reopen: &str,
    now: &str,
    today: &str,
) -> Result<RecurringStop, TaskError> {
    if b.is_closed(reopen) {
        return Err(TaskError::new(
            "missing_or_invalid_status",
            format!("a recurring task goes back to an open status, not {reopen:?}"),
        ));
    }
    let mut stop = stop_plan(b, t, person, reopen, now, today)?;
    let instance = complete_instance(b, t, None, today)?;
    if let (Some(into), Some(from)) = (
        stop.ops[0].get_mut("fields").and_then(Value::as_object_mut),
        instance.op.get("fields").and_then(Value::as_object),
    ) {
        for (key, value) in from {
            into.insert(key.clone(), value.clone());
        }
    }
    Ok(RecurringStop { stop, instance })
}
