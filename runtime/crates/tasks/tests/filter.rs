//! Tests for the list filters: priority, tags, due day, overdue (issue #15).

use mdbn_tasks::{Binding, ListFilter, list_day, matches_filter};
use serde_json::{Map, Value, json};

const TASK_TYPE: &str = include_str!("fixtures/task-type.json");
const HOJE: &str = "2026-12-07";

fn binding() -> Binding {
    let def: Value = serde_json::from_str(TASK_TYPE).expect("fixture is valid JSON");
    Binding::from_type(&def).expect("task type binds")
}

fn fm(value: Value) -> Map<String, Value> {
    value.as_object().expect("object").clone()
}

#[test]
fn sem_filtro_tudo_passa() {
    let b = binding();
    assert!(matches_filter(
        &b,
        &fm(json!({})),
        &ListFilter::default(),
        HOJE
    ));
}

#[test]
fn prioridade_compara_o_valor_gravado() {
    let b = binding();
    let f = ListFilter {
        priority: Some("alta".into()),
        ..Default::default()
    };
    assert!(matches_filter(
        &b,
        &fm(json!({"priority": "alta"})),
        &f,
        HOJE
    ));
    assert!(!matches_filter(
        &b,
        &fm(json!({"priority": "normal"})),
        &f,
        HOJE
    ));
    assert!(!matches_filter(&b, &fm(json!({})), &f, HOJE));
}

#[test]
fn tags_exigem_todas_e_aceitam_cerquilha_e_texto() {
    let b = binding();
    let f = ListFilter {
        tags: vec!["#ops".into(), "task".into()],
        ..Default::default()
    };
    assert!(matches_filter(
        &b,
        &fm(json!({"tags": ["task", "ops", "x"]})),
        &f,
        HOJE
    ));
    assert!(!matches_filter(
        &b,
        &fm(json!({"tags": ["task"]})),
        &f,
        HOJE
    ));
    let so_ops = ListFilter {
        tags: vec!["ops".into()],
        ..Default::default()
    };
    assert!(matches_filter(
        &b,
        &fm(json!({"tags": "ops"})),
        &so_ops,
        HOJE
    ));
}

#[test]
fn vence_usa_o_dia_escrito_em_qualquer_formato() {
    let b = binding();
    let f = ListFilter {
        due_on: Some("2026-12-08".into()),
        ..Default::default()
    };
    for due in [
        "2026-12-08",
        "2026-12-08T09:00",
        "2026-12-08T23:30:00.000-03:00",
        "2026-12-08T01:00:00Z",
    ] {
        assert!(
            matches_filter(&b, &fm(json!({"due": due})), &f, HOJE),
            "{due}"
        );
    }
    assert!(!matches_filter(
        &b,
        &fm(json!({"due": "2026-12-09"})),
        &f,
        HOJE
    ));
    assert!(!matches_filter(&b, &fm(json!({})), &f, HOJE));
    assert!(!matches_filter(&b, &fm(json!({"due": "amanhã"})), &f, HOJE));
}

#[test]
fn atrasadas_tem_prazo_antes_de_hoje() {
    let b = binding();
    let f = ListFilter {
        overdue: true,
        ..Default::default()
    };
    assert!(matches_filter(
        &b,
        &fm(json!({"due": "2026-12-06"})),
        &f,
        HOJE
    ));
    assert!(matches_filter(
        &b,
        &fm(json!({"due": "2026-12-06T18:00"})),
        &f,
        HOJE
    ));
    assert!(!matches_filter(&b, &fm(json!({"due": HOJE})), &f, HOJE));
    assert!(!matches_filter(
        &b,
        &fm(json!({"due": "2026-12-08"})),
        &f,
        HOJE
    ));
    assert!(!matches_filter(&b, &fm(json!({})), &f, HOJE));
}

#[test]
fn filtros_se_combinam() {
    let b = binding();
    let f = ListFilter {
        priority: Some("alta".into()),
        overdue: true,
        ..Default::default()
    };
    assert!(matches_filter(
        &b,
        &fm(json!({"priority": "alta", "due": "2026-12-01"})),
        &f,
        HOJE
    ));
    assert!(!matches_filter(
        &b,
        &fm(json!({"priority": "alta", "due": "2026-12-09"})),
        &f,
        HOJE
    ));
}

#[test]
fn dia_aceita_data_hoje_e_amanha() {
    assert_eq!(list_day("hoje", HOJE).unwrap(), "2026-12-07");
    assert_eq!(list_day("amanha", HOJE).unwrap(), "2026-12-08");
    assert_eq!(list_day("amanhã", "2026-12-31").unwrap(), "2027-01-01");
    assert_eq!(list_day("2026-02-28", HOJE).unwrap(), "2026-02-28");
    assert_eq!(list_day("sexta", HOJE).unwrap_err().code, "invalid_date");
    assert_eq!(
        list_day("2026-02-30", HOJE).unwrap_err().code,
        "invalid_date"
    );
}
