//! Tests for the start (`scheduled`) and due (`due`) dates of a task.

use mdbn_tasks::{Binding, DateChange, DateEdit, TaskView, date_fields, localize, set_dates};
use serde_json::{Map, Value, json};

const TASK_TYPE: &str = include_str!("fixtures/task-type.json");

fn binding() -> Binding {
    let def: Value = serde_json::from_str(TASK_TYPE).expect("fixture is valid JSON");
    Binding::from_type(&def).expect("task type binds")
}

fn fm(value: Value) -> Map<String, Value> {
    value.as_object().expect("object").clone()
}

fn tarefa(frontmatter: Value) -> TaskView {
    TaskView {
        path: "06-tarefas/Tasks/A.md".to_string(),
        revision: "rev-1".to_string(),
        frontmatter: fm(frontmatter),
    }
}

fn set(v: &str) -> Option<DateChange> {
    Some(DateChange::Set(v.to_string()))
}

#[test]
fn grava_inicio_e_prazo_como_data() {
    let b = binding();
    let edit = DateEdit {
        scheduled: set("2026-12-07"),
        due: set("2026-12-11"),
    };
    let campos = date_fields(&b, &Map::new(), &edit).expect("valid dates");
    assert_eq!(campos.get("scheduled"), Some(&json!("2026-12-07")));
    assert_eq!(campos.get("due"), Some(&json!("2026-12-11")));
}

#[test]
fn aceita_data_com_hora_e_fuso() {
    let b = binding();
    let edit = DateEdit {
        scheduled: set("2026-12-07T09:30:00.000-03:00"),
        due: None,
    };
    let campos = date_fields(&b, &Map::new(), &edit).expect("datetime accepted");
    assert_eq!(
        campos.get("scheduled"),
        Some(&json!("2026-12-07T09:30:00.000-03:00"))
    );
    assert!(!campos.contains_key("due"));
}

#[test]
fn recusa_data_invalida() {
    let b = binding();
    for ruim in ["2026-02-30", "07/12/2026", "amanha", "2026-12-07T25:00Z"] {
        let edit = DateEdit {
            scheduled: None,
            due: set(ruim),
        };
        let erro = date_fields(&b, &Map::new(), &edit).expect_err(ruim);
        assert_eq!(erro.code, "invalid_date", "{ruim}");
    }
}

#[test]
fn recusa_prazo_antes_do_inicio() {
    let b = binding();
    let edit = DateEdit {
        scheduled: set("2026-12-11"),
        due: set("2026-12-07"),
    };
    let erro = date_fields(&b, &Map::new(), &edit).expect_err("due before start");
    assert_eq!(erro.code, "due_before_scheduled");
}

#[test]
fn prazo_no_mesmo_dia_do_inicio_passa() {
    let b = binding();
    let edit = DateEdit {
        scheduled: set("2026-12-07T09:00:00-03:00"),
        due: set("2026-12-07"),
    };
    date_fields(&b, &Map::new(), &edit).expect("same day is fine");
}

#[test]
fn compara_com_a_data_que_a_tarefa_ja_tem() {
    let b = binding();
    let existente = fm(json!({"scheduled": "2026-12-10"}));
    let edit = DateEdit {
        scheduled: None,
        due: set("2026-12-08"),
    };
    let erro = date_fields(&b, &existente, &edit).expect_err("existing start is later");
    assert_eq!(erro.code, "due_before_scheduled");
}

#[test]
fn limpar_inicio_libera_o_prazo() {
    let b = binding();
    let existente = fm(json!({"scheduled": "2026-12-10"}));
    let edit = DateEdit {
        scheduled: Some(DateChange::Clear),
        due: set("2026-12-08"),
    };
    let campos = date_fields(&b, &existente, &edit).expect("start cleared");
    assert_eq!(campos.get("scheduled"), Some(&Value::Null));
    assert_eq!(campos.get("due"), Some(&json!("2026-12-08")));
}

#[test]
fn set_dates_planeja_update_com_a_revisao() {
    let b = binding();
    let t = tarefa(json!({"status": "to-do", "due": "2026-12-20"}));
    let edit = DateEdit {
        scheduled: None,
        due: Some(DateChange::Clear),
    };
    let op = set_dates(&b, &t, &edit).expect("plans");
    assert_eq!(op["op"], json!("update"));
    assert_eq!(op["if_revision"], json!("rev-1"));
    assert_eq!(op["fields"], json!({"due": null}));
}

#[test]
fn set_dates_sem_nada_recusa() {
    let b = binding();
    let t = tarefa(json!({"status": "to-do"}));
    let erro = set_dates(&b, &t, &DateEdit::default()).expect_err("nothing to do");
    assert_eq!(erro.code, "no_dates");
}

#[test]
fn hora_sem_fuso_vira_data_com_o_fuso_do_relogio() {
    let agora = "2026-12-06T22:38:45-03:00";
    assert_eq!(
        localize("2026-12-07T09:30", agora),
        "2026-12-07T09:30:00-03:00"
    );
    assert_eq!(
        localize("2026-12-07T09:30:15", agora),
        "2026-12-07T09:30:15-03:00"
    );
    assert_eq!(
        localize("2026-12-07T09:30", "2026-12-06T22:38:45Z"),
        "2026-12-07T09:30:00Z"
    );
}

#[test]
fn localize_deixa_o_resto_como_esta() {
    let agora = "2026-12-06T22:38:45-03:00";
    for v in [
        "2026-12-07",
        "2026-12-07T09:30:00.000-03:00",
        "2026-12-07T09:30Z",
        "amanha",
        "2026-12-07T25:00",
        "2026-12-07T09",
    ] {
        assert_eq!(localize(v, agora), v);
    }
}

#[test]
fn hora_sem_fuso_cru_e_recusada() {
    let b = binding();
    let edit = DateEdit {
        scheduled: set("2026-12-07T09:30"),
        due: None,
    };
    let erro = date_fields(&b, &Map::new(), &edit).expect_err("needs an offset");
    assert_eq!(erro.code, "invalid_date");
}
