//! # mdbn-tasks: task semantics for `mdbase tasks`
//!
//! **Responsibility.** Pure rules for the task commands: how a collection's `task`
//! type maps onto task fields, statuses and paths ([`Binding`]), and how the
//! collection's tasks configuration is read ([`TasksConfig`]). Nothing here is
//! hardcoded to TaskNotes names: every field, status, archive tag and path comes
//! from the type definition the collection carries.
//!
//! Portable: no internal dependencies, no I/O, no clock, no entropy.

mod binding;
mod config;
pub mod conformance;
mod create;
mod dates;
mod filter;
mod plan;
mod projects;
mod recurrence;
mod report;
pub mod temporal;
mod timer;

pub use binding::{Binding, ROLES};
pub use config::TasksConfig;
pub use create::{
    NewTask, create, initial_status, path_for, promote, resolve_brand, resolve_person,
};
pub use dates::{DateChange, DateEdit, date_fields, localize, set_dates};
pub use filter::{ListFilter, list_day, matches_filter};
pub use plan::{
    TaskView, archive, block, delete_check, is_open, link_projects, plan_fields, set_status, skip,
    unarchive, unblock, unskip, wikilink,
};
pub use projects::{
    Orphan, ProjectItem, ProjectsSummary, ReviewItem, filter_queue_by_owner, is_project_path,
    is_valid_date, list_projects, path_matches, project_assign, project_milestone, project_name,
    project_priority, project_rename_status, project_review, project_status, projects_summary,
};
pub use recurrence::{
    InstancePlan, RecurringStop, complete_instance, next_occurrence, stop_recurring_plan,
    uncomplete_instance,
};
pub use report::{ReportWindow, TaskTime, report_window, task_time};
pub use timer::{
    IN_PROGRESS, OpenEntry, PERSON_PREFIX, StopPlan, open_entries, parse_instant, person_matches,
    retime, set_status_plan, set_status_with_timer, start, stop, stop_plan,
};

/// An error with a stable machine code and a human message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskError {
    /// Stable code, e.g. `type_without_tasknotes_contract`.
    pub code: &'static str,
    /// Human-readable detail.
    pub message: String,
}

impl TaskError {
    /// Builds an error from a code and a message.
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}
