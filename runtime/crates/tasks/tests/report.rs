//! Tests for the time report: the period window and the time of a task (issue #16).

use mdbn_tasks::{Binding, TaskView, report_window, task_time};
use serde_json::{Map, Value, json};

const TASK_TYPE: &str = include_str!("fixtures/task-type.json");
// Monday 2026-12-07, 15:00 in São Paulo.
const AGORA: &str = "2026-12-07T15:00:00.000-03:00";
const HOJE: &str = "2026-12-07";
const ARTHUR: &str = "[[Arthur Cardoso]]";

fn binding() -> Binding {
    let def: Value = serde_json::from_str(TASK_TYPE).expect("fixture is valid JSON");
    Binding::from_type(&def).expect("task type binds")
}

fn tarefa(frontmatter: Value) -> TaskView {
    let fm: Map<String, Value> = frontmatter.as_object().expect("object").clone();
    TaskView {
        path: "06-tarefas/A.md".to_string(),
        revision: "rev-1".to_string(),
        frontmatter: fm,
    }
}

fn ms(s: &str) -> i64 {
    mdbn_tasks::parse_instant(s).expect("instant")
}

#[test]
fn hoje_vai_da_meia_noite_local_ate_agora() {
    let w = report_window(Some("hoje"), None, None, AGORA, HOJE).expect("window");
    assert_eq!(
        (w.from.as_str(), w.to.as_str()),
        ("2026-12-07", "2026-12-07")
    );
    assert_eq!(w.start_ms, ms("2026-12-07T00:00:00-03:00"));
    assert_eq!(w.end_ms, ms(AGORA));
}

#[test]
fn semana_comeca_na_segunda_e_mes_no_dia_primeiro() {
    let quinta = "2026-12-10T09:00:00.000-03:00";
    let w = report_window(Some("semana"), None, None, quinta, "2026-12-10").expect("week");
    assert_eq!(w.from, "2026-12-07");
    assert_eq!(w.start_ms, ms("2026-12-07T00:00:00-03:00"));
    let w = report_window(Some("mes"), None, None, quinta, "2026-12-10").expect("month");
    assert_eq!(w.from, "2026-12-01");
}

#[test]
fn de_ate_inclui_o_dia_final_inteiro() {
    let w =
        report_window(None, Some("2026-12-01"), Some("2026-12-03"), AGORA, HOJE).expect("range");
    assert_eq!(w.start_ms, ms("2026-12-01T00:00:00-03:00"));
    assert_eq!(w.end_ms, ms("2026-12-04T00:00:00-03:00"));
    let so_de = report_window(None, Some("2026-12-05"), None, AGORA, HOJE).expect("from only");
    assert_eq!(so_de.to, HOJE);
}

#[test]
fn janela_ruim_recusa() {
    assert_eq!(
        report_window(Some("ano"), None, None, AGORA, HOJE)
            .unwrap_err()
            .code,
        "invalid_period"
    );
    assert_eq!(
        report_window(Some("hoje"), Some("2026-12-01"), None, AGORA, HOJE)
            .unwrap_err()
            .code,
        "invalid_period"
    );
    assert_eq!(
        report_window(None, Some("2026-12-05"), Some("2026-12-01"), AGORA, HOJE)
            .unwrap_err()
            .code,
        "invalid_period"
    );
    assert_eq!(
        report_window(None, Some("ontem"), None, AGORA, HOJE)
            .unwrap_err()
            .code,
        "invalid_date"
    );
}

#[test]
fn soma_corta_nas_bordas_e_conta_aberta_ate_agora() {
    let b = binding();
    let t = tarefa(json!({"timeEntries": [
        // Crosses midnight: only the 30 min after it count.
        {"startTime": "2026-12-06T23:30:00.000-03:00", "endTime": "2026-12-07T00:30:00.000-03:00", "description": "pessoa: [[Arthur Cardoso]]"},
        // Stored in UTC: 10:00–11:00 local, 60 min.
        {"startTime": "2026-12-07T13:00:00.000Z", "endTime": "2026-12-07T14:00:00.000Z", "description": "pessoa: [[Arthur Cardoso]]"},
        // Still open since 14:30: 30 min until now.
        {"startTime": "2026-12-07T14:30:00.000-03:00", "description": "pessoa: [[Mayara Almeida]]"},
        // Yesterday: out.
        {"startTime": "2026-12-06T10:00:00.000-03:00", "endTime": "2026-12-06T11:00:00.000-03:00"}
    ]}));
    let w = report_window(Some("hoje"), None, None, AGORA, HOJE).unwrap();
    let all = task_time(&b, &t, None, &w, AGORA);
    assert_eq!(all.minutes, 120);
    assert!(all.running);
    let mine = task_time(&b, &t, Some(ARTHUR), &w, AGORA);
    assert_eq!(mine.minutes, 90);
    assert!(!mine.running);
}

#[test]
fn entrada_com_hora_ilegivel_nao_conta() {
    let b = binding();
    let t = tarefa(json!({"timeEntries": [
        {"startTime": "ontem", "endTime": "2026-12-07T10:00:00.000-03:00"},
        {"startTime": "2026-12-07T09:00:00.000-03:00", "endTime": "2026-12-07T09:45:00.000-03:00"}
    ]}));
    let w = report_window(Some("hoje"), None, None, AGORA, HOJE).unwrap();
    assert_eq!(task_time(&b, &t, None, &w, AGORA).minutes, 45);
}
