//! Tests for recurring instances: next occurrence, complete and uncomplete instance
//! (issue #18; tasknotes-spec §4.4, §4.7, §4.8, §5.7, §5.8).

use mdbn_tasks::{Binding, TaskView, complete_instance, next_occurrence, uncomplete_instance};
use serde_json::{Map, Value, json};

const TASK_TYPE: &str = include_str!("fixtures/task-type.json");
const HOJE: &str = "2026-12-08";

fn binding() -> Binding {
    let def: Value = serde_json::from_str(TASK_TYPE).expect("fixture is valid JSON");
    Binding::from_type(&def).expect("task type binds")
}

fn tarefa(frontmatter: Value) -> TaskView {
    TaskView {
        path: "06-tarefas/R.md".to_string(),
        revision: "rev-1".to_string(),
        frontmatter: frontmatter.as_object().expect("object").clone(),
    }
}

fn campos(op: &Value) -> &Map<String, Value> {
    assert_eq!(op["op"], json!("update"));
    op["fields"].as_object().expect("fields")
}

fn proxima(rule: &str, after: &str) -> Option<String> {
    next_occurrence(rule, after, &[]).expect("supported rule")
}

#[test]
fn proxima_ocorrencia_das_regras_simples() {
    // The four rules of the BIBLIOTECA.
    assert_eq!(
        proxima("DTSTART:20260809T090000;FREQ=DAILY", "2026-12-08").as_deref(),
        Some("2026-12-09")
    );
    assert_eq!(
        proxima("DTSTART:20261201;FREQ=WEEKLY;BYDAY=TU", "2026-12-08").as_deref(),
        Some("2026-12-15")
    );
    assert_eq!(
        proxima(
            "DTSTART:20260814T220000;FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR",
            "2026-12-11"
        )
        .as_deref(),
        Some("2026-12-14")
    );
    assert_eq!(
        proxima("DTSTART:20260810T100000;FREQ=WEEKLY;BYDAY=MO", "2026-12-07").as_deref(),
        Some("2026-12-14")
    );
    // Interval, month, year, and the rule before its start.
    assert_eq!(
        proxima(
            "DTSTART:20261201;FREQ=WEEKLY;INTERVAL=2;BYDAY=TU",
            "2026-12-01"
        )
        .as_deref(),
        Some("2026-12-15")
    );
    assert_eq!(
        proxima("DTSTART:20260131;FREQ=MONTHLY", "2026-01-31").as_deref(),
        Some("2026-03-31")
    );
    assert_eq!(
        proxima(
            "DTSTART:20260115;FREQ=MONTHLY;BYMONTHDAY=1,15",
            "2026-01-15"
        )
        .as_deref(),
        Some("2026-02-01")
    );
    assert_eq!(
        proxima("DTSTART:20240229;FREQ=YEARLY", "2024-02-29").as_deref(),
        Some("2028-02-29")
    );
    assert_eq!(
        proxima("DTSTART:20261220;FREQ=DAILY", "2026-12-08").as_deref(),
        Some("2026-12-20")
    );
}

#[test]
fn proxima_respeita_fim_e_exclusoes() {
    assert_eq!(
        proxima("DTSTART:20261201;FREQ=DAILY;UNTIL=20261210", "2026-12-10"),
        None
    );
    assert_eq!(
        proxima("DTSTART:20261201;FREQ=DAILY;COUNT=3", "2026-12-02").as_deref(),
        Some("2026-12-03")
    );
    assert_eq!(
        proxima("DTSTART:20261201;FREQ=DAILY;COUNT=3", "2026-12-03"),
        None
    );
    let pulos = vec!["2026-12-09".to_string()];
    assert_eq!(
        next_occurrence("DTSTART:20261201;FREQ=DAILY", "2026-12-08", &pulos)
            .unwrap()
            .as_deref(),
        Some("2026-12-10")
    );
}

#[test]
fn regra_que_nao_entende_recusa() {
    for rule in [
        "FREQ=DAILY",
        "DTSTART:20261201;FREQ=MONTHLY;BYDAY=1MO",
        "DTSTART:20261201;FREQ=HOURLY",
        "DTSTART:20261201;FREQ=WEEKLY;BYSETPOS=1",
    ] {
        assert_eq!(
            next_occurrence(rule, HOJE, &[]).unwrap_err().code,
            "unsupported_recurrence",
            "{rule}"
        );
    }
}

#[test]
fn concluir_o_dia_marca_avanca_e_nao_fecha() {
    let b = binding();
    let t = tarefa(json!({
        "status": "to-do",
        "scheduled": "2026-12-08",
        "recurrence": "DTSTART:20261201;FREQ=WEEKLY;BYDAY=TU",
        "recurrence_anchor": "scheduled",
        "complete_instances": ["2026-12-01"],
        "skipped_instances": ["2026-12-08"]
    }));
    let plan = complete_instance(&b, &t, None, HOJE).expect("completes");
    assert_eq!(plan.date, "2026-12-08");
    assert_eq!(plan.next.as_deref(), Some("2026-12-15"));
    let f = campos(&plan.op);
    assert_eq!(
        f.get("complete_instances"),
        Some(&json!(["2026-12-01", "2026-12-08"]))
    );
    assert_eq!(f.get("skipped_instances"), Some(&json!([])));
    assert_eq!(f.get("scheduled"), Some(&json!("2026-12-15")));
    assert!(!f.contains_key("status"), "status stays (spec §4.12)");
    assert!(
        !f.contains_key("recurrence"),
        "scheduled anchor keeps DTSTART"
    );
}

#[test]
fn concluir_mantem_a_hora_do_scheduled_e_e_idempotente() {
    let b = binding();
    let t = tarefa(json!({
        "scheduled": "2026-12-08T22:00:00.000-03:00",
        "recurrence": "DTSTART:20260814T220000;FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR",
        "complete_instances": ["2026-12-08"]
    }));
    let plan = complete_instance(&b, &t, Some("2026-12-08"), HOJE).expect("completes");
    let f = campos(&plan.op);
    assert_eq!(f.get("complete_instances"), Some(&json!(["2026-12-08"])));
    assert_eq!(
        f.get("scheduled"),
        Some(&json!("2026-12-09T22:00:00.000-03:00"))
    );
}

#[test]
fn ancora_conclusao_reescreve_o_dtstart() {
    let b = binding();
    let t = tarefa(json!({
        "scheduled": "2026-12-04",
        "recurrence": "DTSTART:20261127;FREQ=WEEKLY;BYDAY=FR",
        "recurrence_anchor": "completion"
    }));
    let plan = complete_instance(&b, &t, Some("2026-12-06"), HOJE).expect("completes");
    let f = campos(&plan.op);
    assert_eq!(
        f.get("recurrence"),
        Some(&json!("DTSTART:20261206;FREQ=WEEKLY;BYDAY=FR"))
    );
    assert_eq!(f.get("scheduled"), Some(&json!("2026-12-11")));
}

#[test]
fn sem_dtstart_insere_a_semente() {
    let b = binding();
    let t = tarefa(json!({"scheduled": "2026-12-01", "recurrence": "FREQ=DAILY"}));
    let plan = complete_instance(&b, &t, None, HOJE).expect("completes");
    let f = campos(&plan.op);
    assert_eq!(
        f.get("recurrence"),
        Some(&json!("DTSTART:20261201;FREQ=DAILY"))
    );
    assert_eq!(plan.date, "2026-12-01");
    assert_eq!(f.get("scheduled"), Some(&json!("2026-12-02")));

    let sem = tarefa(json!({"recurrence": "FREQ=DAILY"}));
    assert_eq!(
        complete_instance(&b, &sem, Some(HOJE), HOJE)
            .unwrap_err()
            .code,
        "missing_recurrence_seed"
    );
}

#[test]
fn regra_desconhecida_conclui_sem_avancar() {
    let b = binding();
    let t = tarefa(
        json!({"scheduled": "2026-12-08", "recurrence": "DTSTART:20261201;FREQ=MONTHLY;BYDAY=2TU"}),
    );
    let plan = complete_instance(&b, &t, None, HOJE).expect("completes");
    assert_eq!(plan.next, None);
    assert_eq!(plan.warning, Some("scheduled_not_advanced"));
    let f = campos(&plan.op);
    assert_eq!(f.get("complete_instances"), Some(&json!(["2026-12-08"])));
    assert!(!f.contains_key("scheduled"));
}

#[test]
fn tarefa_sem_recorrencia_recusa() {
    let b = binding();
    let t = tarefa(json!({"scheduled": "2026-12-08"}));
    assert_eq!(
        complete_instance(&b, &t, None, HOJE).unwrap_err().code,
        "not_recurring"
    );
    assert_eq!(
        uncomplete_instance(&b, &t, None, HOJE).unwrap_err().code,
        "not_recurring"
    );
}

#[test]
fn desfazer_tira_o_dia_e_volta_o_scheduled() {
    let b = binding();
    let t = tarefa(json!({
        "scheduled": "2026-12-15",
        "recurrence": "DTSTART:20261201;FREQ=WEEKLY;BYDAY=TU",
        "complete_instances": ["2026-12-01", "2026-12-08"]
    }));
    let op = uncomplete_instance(&b, &t, Some("2026-12-08"), HOJE).expect("uncompletes");
    let f = campos(&op);
    assert_eq!(f.get("complete_instances"), Some(&json!(["2026-12-01"])));
    assert_eq!(f.get("scheduled"), Some(&json!("2026-12-08")));
    assert!(
        !f.contains_key("skipped_instances"),
        "uncomplete does not skip (spec §4.8)"
    );
}

// The end of a session on a recurring task: closing it completes the day, not the
// series (spec §5.7), and the task goes back to an open status.

#[test]
fn stop_fechando_recorrente_conclui_o_dia_e_reabre() {
    let b = binding();
    let t = tarefa(json!({
        "status": "em-andamento",
        "scheduled": "2026-12-08",
        "recurrence": "DTSTART:20261201;FREQ=WEEKLY;BYDAY=TU",
        "timeEntries": [{"startTime": "2026-12-08T10:00:00.000-03:00", "description": "pessoa: [[Arthur Cardoso]]"}]
    }));
    let r = mdbn_tasks::stop_recurring_plan(
        &b,
        &t,
        "[[Arthur Cardoso]]",
        "backlog",
        "2026-12-08T11:00:00.000-03:00",
        HOJE,
    )
    .expect("stops");
    assert_eq!(
        r.stop.closed,
        vec!["2026-12-08T10:00:00.000-03:00".to_string()]
    );
    assert_eq!(r.instance.date, "2026-12-08");
    assert_eq!(r.instance.next.as_deref(), Some("2026-12-15"));
    assert_eq!(r.stop.ops.len(), 1, "one write");
    let f = campos(&r.stop.ops[0]);
    assert_eq!(f.get("status"), Some(&json!("backlog")));
    assert!(
        !f.contains_key("completedDate"),
        "an open status records no completion date"
    );
    assert_eq!(f.get("complete_instances"), Some(&json!(["2026-12-08"])));
    assert_eq!(f.get("scheduled"), Some(&json!("2026-12-15")));
    assert_eq!(
        f.get("timeEntries"),
        Some(
            &json!([{"startTime": "2026-12-08T10:00:00.000-03:00", "description": "pessoa: [[Arthur Cardoso]]", "endTime": "2026-12-08T11:00:00.000-03:00"}])
        )
    );
}

#[test]
fn stop_recorrente_recusa_status_de_volta_fechado() {
    let b = binding();
    let t = tarefa(json!({"scheduled": "2026-12-08", "recurrence": "DTSTART:20261201;FREQ=DAILY"}));
    let err = mdbn_tasks::stop_recurring_plan(
        &b,
        &t,
        "[[Arthur Cardoso]]",
        "concluido",
        "2026-12-08T11:00:00.000-03:00",
        HOJE,
    )
    .unwrap_err();
    assert_eq!(err.code, "missing_or_invalid_status");
}
