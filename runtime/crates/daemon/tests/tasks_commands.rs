//! `mdbase tasks` against a real collection, in process (`-C`): the task type is the
//! fixture of `mdbn-tasks`, copied into the collection's `_types`.
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

/// The `task` type of the tasks crate's tests, as the collection's type file.
const TASK_TYPE: &str = include_str!("../../tasks/tests/fixtures/task-type.json");
/// The `tasknotes.task` contract the type implements; a type whose contract is
/// missing does not load.
const TASK_CONTRACT: &str = include_str!("../../tasks/tests/fixtures/tasknotes-task-contract.md");
/// The `projeto` type of the project notes, as the BIBLIOTECA declares it.
const PROJECT_TYPE: &str = include_str!("../../tasks/tests/fixtures/projeto-type.md");

struct Fixture {
    root: PathBuf,
    state: PathBuf,
}

/// A collection with the task type, one person note (`Arthur`) and the tasks
/// configuration `config` (JSON), or none when `config` is `None`.
fn fixture(tag: &str, config: Option<&str>) -> Fixture {
    let base =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{tag}{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("col");
    std::fs::create_dir_all(root.join("_types")).unwrap();
    std::fs::create_dir_all(root.join("06-tarefas/Tasks")).unwrap();
    std::fs::create_dir_all(root.join("pessoas")).unwrap();
    std::fs::write(
        root.join("mdbase.yaml"),
        "spec_version: \"0.3.0\"\nname: Test\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("_contracts")).unwrap();
    std::fs::write(root.join("_contracts/tasknotes.task.md"), TASK_CONTRACT).unwrap();
    std::fs::write(
        root.join("_types/task.md"),
        format!("---\n{TASK_TYPE}\n---\n"),
    )
    .unwrap();
    // The person and brand types: a person is a record of the type that marks
    // people (here `pessoa`, the fallback), a brand is a record of another type.
    std::fs::write(
        root.join("_types/pessoa.md"),
        "---\nkind: mdbase.type\nname: pessoa\nmatch:\n  path_glob: \"pessoas/**/*.md\"\nschema:\n  dialect: json-schema-2020-12\n  value:\n    type: object\n---\n",
    )
    .unwrap();
    std::fs::write(root.join("_types/projeto.md"), PROJECT_TYPE).unwrap();
    std::fs::write(
        root.join("_types/marca.md"),
        "---\nkind: mdbase.type\nname: marca\nmatch:\n  path_glob: \"02-marcas/**/*.md\"\nschema:\n  dialect: json-schema-2020-12\n  value:\n    type: object\n---\n",
    )
    .unwrap();
    for person in ["Arthur", "Mayara"] {
        std::fs::write(
            root.join(format!("pessoas/{person}.md")),
            format!("---\ntype: pessoa\ntitle: {person}\n---\n"),
        )
        .unwrap();
    }
    std::fs::create_dir_all(root.join("02-marcas")).unwrap();
    std::fs::write(
        root.join("02-marcas/Madame_Labs.md"),
        "---\ntype: marca\ntitle: Madame Labs\n---\n",
    )
    .unwrap();
    if let Some(text) = config {
        std::fs::create_dir_all(root.join("_config")).unwrap();
        std::fs::write(root.join("_config/mdbase-tasks.json"), text).unwrap();
    }
    Fixture {
        root,
        // Short: the daemon's Unix socket lives under it.
        state: base.join("s"),
    }
}

/// Writes a task note directly, as the adapter would have it.
fn task_file(root: &Path, rel: &str, title: &str, status: &str) {
    let text = format!(
        "---\ntags: [task]\ntitle: \"{title}\"\nstatus: {status}\ndateCreated: \"2026-11-01T09:00:00.000-03:00\"\n---\nCorpo.\n"
    );
    std::fs::write(root.join(rel), text).unwrap();
}

/// Writes a project note with the given frontmatter lines (YAML, without the fences).
fn project_file(root: &Path, rel: &str, frontmatter: &str) {
    std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
    std::fs::write(root.join(rel), format!("---\n{frontmatter}\n---\nCorpo.\n")).unwrap();
}

/// Writes a task note that links to projects and carries extra frontmatter lines.
fn task_linked(root: &Path, rel: &str, projects: &str, extra: &str) {
    let text = format!(
        "---\ntags: [task]\ntitle: \"Tarefa\"\nstatus: to-do\nprojects: [\"{projects}\"]\n{extra}dateCreated: \"2026-11-01T09:00:00.000-03:00\"\n---\nCorpo.\n"
    );
    std::fs::write(root.join(rel), text).unwrap();
}

const Q: &str = "02-marcas/Madame_Labs/Projetos/q.md";
const R: &str = "02-marcas/Madame_Labs/Projetos/r.md";

/// The project `q`, active and owned by Arthur, and `r`, active and without an owner.
fn two_projects(f: &Fixture) {
    project_file(
        &f.root,
        Q,
        "type: projeto\nbrand: \"[[Madame_Labs]]\"\nstatus: em-andamento\nowner: \"[[Arthur]]\"",
    );
    project_file(
        &f.root,
        R,
        "type: projeto\nbrand: \"[[Madame_Labs]]\"\nstatus: em-andamento",
    );
}

impl Fixture {
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_mdbase"))
            .arg("--state-dir")
            .arg(&self.state)
            .args(args)
            .arg("-C")
            .arg(&self.root)
            .output()
            .unwrap()
    }

    /// Runs with `--json` and returns the exit code and the parsed envelope.
    fn json(&self, args: &[&str]) -> (i32, Value) {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let out = self.run(&all);
        let v = serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)));
        (out.status.code().unwrap(), v)
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.join(rel)).unwrap()
    }

    /// The task's revision, from `show`.
    fn revision(&self, path: &str) -> String {
        let (code, v) = self.json(&["tasks", "show", path]);
        assert_eq!(code, 0, "{v}");
        v["result"]["revision"].as_str().unwrap().to_string()
    }
}

#[test]
fn list_pagina_ate_o_fim() {
    let f = fixture("tls", None);
    for i in 0..120 {
        task_file(
            &f.root,
            &format!("06-tarefas/Tasks/t{i:03}.md"),
            &format!("Tarefa {i:03}"),
            "to-do",
        );
    }
    let (code, v) = f.json(&["tasks", "list"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["ok"], true);
    assert_eq!(v["result"].as_array().unwrap().len(), 120, "{v}");
}

#[test]
fn start_e_stop_numa_gravacao_cada() {
    let f = fixture("tss", Some("{}"));
    let (code, v) = f.json(&["tasks", "create", "Escrever doc", "--responsavel", "Arthur"]);
    assert_eq!(code, 0, "{v}");
    let path = v["result"]["path"].as_str().unwrap().to_string();

    let (code, v) = f.json(&["tasks", "start", &path, "--responsavel", "Arthur"]);
    assert_eq!(code, 0, "{v}");
    let (_, v) = f.json(&["tasks", "show", &path]);
    let fm = &v["result"]["frontmatter"];
    assert_eq!(fm["status"], "em-andamento", "{v}");
    let entries = fm["timeEntries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{v}");
    assert!(entries[0].get("endTime").is_none(), "{v}");
    assert_eq!(entries[0]["description"], "pessoa: Arthur");

    let (code, v) = f.json(&[
        "tasks",
        "stop",
        &path,
        "--responsavel",
        "Arthur",
        "--status",
        "aprovacao",
    ]);
    assert_eq!(code, 0, "{v}");
    let (_, v) = f.json(&["tasks", "show", &path]);
    let fm = &v["result"]["frontmatter"];
    assert_eq!(fm["status"], "aprovacao", "{v}");
    let entries = fm["timeEntries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{v}");
    assert!(entries[0]["endTime"].is_string(), "{v}");
}

#[test]
fn stop_sem_cronometro_avisa() {
    let f = fixture("tsc", Some("{}"));
    let (code, v) = f.json(&[
        "tasks",
        "create",
        "Sem cronômetro",
        "--responsavel",
        "Arthur",
    ]);
    assert_eq!(code, 0, "{v}");
    let path = v["result"]["path"].as_str().unwrap().to_string();

    // Nothing was started: the status is still written, and the result says so.
    let (code, v) = f.json(&[
        "tasks",
        "stop",
        &path,
        "--responsavel",
        "Arthur",
        "--status",
        "pausa",
    ]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["result"]["closed"], serde_json::json!([]), "{v}");
    assert_eq!(v["result"]["warning"], "no_open_entry", "{v}");
    let (_, v) = f.json(&["tasks", "show", &path]);
    assert_eq!(v["result"]["frontmatter"]["status"], "pausa", "{v}");

    // With a timer open, the result lists the start of the entry it closed.
    let (code, v) = f.json(&["tasks", "start", &path, "--responsavel", "Arthur"]);
    assert_eq!(code, 0, "{v}");
    let (_, v) = f.json(&["tasks", "show", &path]);
    let start = v["result"]["frontmatter"]["timeEntries"][0]["startTime"]
        .as_str()
        .unwrap()
        .to_string();
    let (code, v) = f.json(&[
        "tasks",
        "stop",
        &path,
        "--responsavel",
        "Arthur",
        "--status",
        "pausa",
    ]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["result"]["closed"], serde_json::json!([start]), "{v}");
    assert!(v["result"].get("warning").is_none(), "{v}");
}

#[test]
fn set_status_fechando_para_o_cronometro() {
    let f = fixture("tsf", Some("{}"));
    let (code, v) = f.json(&[
        "tasks",
        "create",
        "Fechar rodando",
        "--responsavel",
        "Arthur",
    ]);
    assert_eq!(code, 0, "{v}");
    let path = v["result"]["path"].as_str().unwrap().to_string();
    let (code, v) = f.json(&["tasks", "start", &path, "--responsavel", "Arthur"]);
    assert_eq!(code, 0, "{v}");
    let (_, v) = f.json(&["tasks", "show", &path]);
    let start = v["result"]["frontmatter"]["timeEntries"][0]["startTime"]
        .as_str()
        .unwrap()
        .to_string();

    // Closing the task by set-status stops the timer in the same write (spec §5.19.5).
    let (code, v) = f.json(&["tasks", "set-status", &path, "--status", "concluido"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["result"]["closed"], serde_json::json!([start]), "{v}");
    let (_, v) = f.json(&["tasks", "show", &path]);
    let fm = &v["result"]["frontmatter"];
    assert_eq!(fm["status"], "concluido", "{v}");
    assert!(fm["timeEntries"][0]["endTime"].is_string(), "{v}");
}

#[test]
fn unarchive_desfaz_o_archive() {
    let f = fixture("tua", Some("{}"));
    let (code, v) = f.json(&[
        "tasks",
        "create",
        "Arquivar e voltar",
        "--responsavel",
        "Arthur",
    ]);
    assert_eq!(code, 0, "{v}");
    let path = v["result"]["path"].as_str().unwrap().to_string();
    let (_, v) = f.json(&["tasks", "show", &path]);
    let before = v["result"]["frontmatter"]["tags"].clone();

    let (code, v) = f.json(&["tasks", "archive", &path]);
    assert_eq!(code, 0, "{v}");
    let (code, v) = f.json(&["tasks", "unarchive", &path]);
    assert_eq!(code, 0, "{v}");
    let (_, v) = f.json(&["tasks", "show", &path]);
    assert_eq!(v["result"]["frontmatter"]["tags"], before, "{v}");
}

#[test]
fn list_filtra_por_prioridade_tag_prazo_e_limite() {
    let f = fixture("tlf", Some("{}"));
    let mut paths = Vec::new();
    for (title, fields) in [
        (
            "Atrasada alta",
            r#"{"priority":"alta","due":"2000-01-03","tags":["task","ops"]}"#,
        ),
        (
            "Futura alta",
            r#"{"priority":"alta","due":"2999-01-01T09:00:00Z"}"#,
        ),
        ("Sem prazo", r#"{"priority":"baixa"}"#),
    ] {
        let (code, v) = f.json(&["tasks", "create", title, "--responsavel", "Arthur"]);
        assert_eq!(code, 0, "{v}");
        let path = v["result"]["path"].as_str().unwrap().to_string();
        let out = f.run(&["update", &path, "--fields", fields]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        paths.push(path);
    }
    let listed = |args: &[&str]| -> Vec<String> {
        let mut all = vec!["tasks", "list"];
        all.extend_from_slice(args);
        let (code, v) = f.json(&all);
        assert_eq!(code, 0, "{v}");
        let mut out: Vec<String> = v["result"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["path"].as_str().unwrap().to_string())
            .collect();
        out.sort();
        out
    };
    let sorted = |mut v: Vec<String>| {
        v.sort();
        v
    };

    assert_eq!(
        listed(&["--prioridade", "alta"]),
        sorted(vec![paths[0].clone(), paths[1].clone()])
    );
    assert_eq!(listed(&["--tag", "#ops"]), vec![paths[0].clone()]);
    assert_eq!(listed(&["--atrasadas"]), vec![paths[0].clone()]);
    assert_eq!(listed(&["--vence", "2999-01-01"]), vec![paths[1].clone()]);
    assert_eq!(
        listed(&["--prioridade", "alta", "--atrasadas"]),
        vec![paths[0].clone()]
    );
    assert_eq!(listed(&["--limite", "2"]).len(), 2);

    let (code, v) = f.json(&["tasks", "list", "--vence", "sexta"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "invalid_date", "{v}");
}

#[test]
fn create_titulo_repetido_da_task_exists() {
    let f = fixture("tcr", Some("{}"));
    let (code, v) = f.json(&["tasks", "create", "Repetida"]);
    assert_eq!(code, 0, "{v}");
    let path = v["result"]["path"].as_str().unwrap().to_string();
    let before = f.read(&path);

    let (code, v) = f.json(&["tasks", "create", "Repetida"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "task_exists", "{v}");
    assert!(v["message"].as_str().unwrap().contains(&path), "{v}");
    assert_eq!(
        f.read(&path),
        before,
        "the existing note must stay as it was"
    );
}

#[test]
fn daemon_parado_diz_o_servico_legado() {
    // No daemon listens on this state directory.
    let state =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("dpar{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    std::fs::create_dir_all(&state).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_mdbase"))
        .args(["--json", "--state-dir"])
        .arg(&state)
        .args(["tasks", "list", "-c", "qualquer"])
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)));
    assert_eq!(v["error"], "daemon_not_running", "{v}");
    let message = v["message"].as_str().unwrap();
    assert!(
        message.contains(
            "the mdbase daemon is not running; on machines with the legacy Connect service run: systemctl --user start mdbase-connect.service"
        ),
        "{message}"
    );
}

#[test]
fn revisao_mudou_no_meio_da_erro() {
    let f = fixture("trv", Some("{}"));
    task_file(&f.root, "06-tarefas/Tasks/rev.md", "Revisar", "backlog");
    let path = "06-tarefas/Tasks/rev.md";
    let stale = f.revision(path);

    // The note changes after the read the write was planned from.
    let out = f.run(&["update", path, "--fields", "{\"status\":\"to-do\"}"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let before = f.read(path);

    let (code, v) = f.json(&[
        "tasks",
        "set-status",
        path,
        "--status",
        "concluido",
        "--if-revision",
        &stale,
    ]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["ok"], false, "{v}");
    assert_eq!(v["error"], "revision_conflict", "{v}");
    assert!(v["message"].is_string(), "{v}");
    assert_eq!(f.read(path), before, "the note must stay as it was");
}

#[test]
fn create_usa_config_da_colecao() {
    let f = fixture("tcf", Some("{\"required_on_create\":[\"projects\"]}"));
    let (code, v) = f.json(&["tasks", "create", "Sem projeto"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "missing_required_field", "{v}");

    let (code, v) = f.json(&["tasks", "create", "Com projeto", "--projeto", "Projeto X"]);
    assert_eq!(code, 0, "{v}");
}

#[test]
fn responsavel_sem_nota_recusa() {
    let f = fixture("tsn", Some("{}"));
    let (code, v) = f.json(&["tasks", "create", "Sem dona", "--responsavel", "Fulano"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "responsavel_desconhecido", "{v}");
    assert!(v["message"].as_str().unwrap().contains("Fulano.md"), "{v}");
}

#[test]
fn marca_nao_passa_como_pessoa() {
    // `Madame_Labs.md` exists, but it is a brand (another type), not a person.
    let f = fixture("tmp", Some("{}"));
    let (code, v) = f.json(&[
        "tasks",
        "create",
        "Sem dona",
        "--responsavel",
        "Madame_Labs",
    ]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "responsavel_desconhecido", "{v}");
}

#[test]
fn timer_status_lista_so_os_da_pessoa() {
    let f = fixture("tts", Some("{}"));
    for (title, who) in [("Tarefa A", "Arthur"), ("Tarefa B", "Mayara")] {
        let (code, v) = f.json(&["tasks", "create", title, "--responsavel", who]);
        assert_eq!(code, 0, "{v}");
        let path = v["result"]["path"].as_str().unwrap().to_string();
        let (code, v) = f.json(&["tasks", "start", &path, "--responsavel", who]);
        assert_eq!(code, 0, "{v}");
    }

    let (code, v) = f.json(&["tasks", "timer", "status"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["result"].as_array().unwrap().len(), 2, "{v}");

    let (code, v) = f.json(&["tasks", "timer", "status", "--responsavel", "Mayara"]);
    assert_eq!(code, 0, "{v}");
    let entries = v["result"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{v}");
    assert_eq!(entries[0]["person"], "Mayara", "{v}");
}

#[test]
fn timer_relatorio_soma_por_tarefa_pessoa_e_projeto() {
    let f = fixture("ttr", Some("{}"));
    let mut paths = Vec::new();
    for (title, who, fields) in [
        (
            "Relatorio A",
            "Arthur",
            r#"{"projects":["[[P1]]"],"timeEntries":[{"startTime":"2026-11-02T09:00:00.000-03:00","endTime":"2026-11-02T10:30:00.000-03:00","description":"pessoa: Arthur"}]}"#,
        ),
        (
            "Relatorio B",
            "Mayara",
            r#"{"projects":["[[P1]]","[[P2]]"],"timeEntries":[{"startTime":"2026-11-02T14:00:00.000-03:00","endTime":"2026-11-02T14:30:00.000-03:00","description":"pessoa: Mayara"},{"startTime":"2026-11-03T14:00:00.000-03:00","endTime":"2026-11-03T15:00:00.000-03:00","description":"pessoa: Mayara"}]}"#,
        ),
    ] {
        let (code, v) = f.json(&["tasks", "create", title, "--responsavel", who]);
        assert_eq!(code, 0, "{v}");
        let path = v["result"]["path"].as_str().unwrap().to_string();
        let out = f.run(&["update", &path, "--fields", fields]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        paths.push(path);
    }
    let dia = ["--de", "2026-11-02", "--ate", "2026-11-02"];

    let mut args = vec!["tasks", "timer", "relatorio"];
    args.extend_from_slice(&dia);
    let (code, v) = f.json(&args);
    assert_eq!(code, 0, "{v}");
    let r = &v["result"];
    assert_eq!(r["from"], "2026-11-02", "{v}");
    assert_eq!(r["total_minutes"], 120, "{v}");
    assert_eq!(r["groups"][0]["key"], paths[0].as_str(), "{v}");
    assert_eq!(r["groups"][0]["minutes"], 90, "{v}");
    assert_eq!(r["groups"][1]["minutes"], 30, "{v}");

    let mut args = vec!["tasks", "timer", "relatorio", "--responsavel", "Mayara"];
    args.extend_from_slice(&dia);
    let (_, v) = f.json(&args);
    assert_eq!(v["result"]["total_minutes"], 30, "{v}");

    // A task in two projects counts in each; the total counts it once.
    let mut args = vec!["tasks", "timer", "relatorio", "--por", "projeto"];
    args.extend_from_slice(&dia);
    let (_, v) = f.json(&args);
    let r = &v["result"];
    assert_eq!(r["total_minutes"], 120, "{v}");
    assert_eq!(r["groups"][0]["key"], "[[P1]]", "{v}");
    assert_eq!(r["groups"][0]["minutes"], 120, "{v}");
    assert_eq!(r["groups"][1]["key"], "[[P2]]", "{v}");
    assert_eq!(r["groups"][1]["minutes"], 30, "{v}");

    let (code, v) = f.json(&["tasks", "timer", "relatorio", "--periodo", "ano"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "invalid_period", "{v}");
}

#[test]
fn recorrente_conclui_o_dia_e_set_status_nao_fecha() {
    let f = fixture("trc", Some("{}"));
    let (code, v) = f.json(&["tasks", "create", "Toda terca", "--responsavel", "Arthur"]);
    assert_eq!(code, 0, "{v}");
    let path = v["result"]["path"].as_str().unwrap().to_string();
    let out = f.run(&[
        "update",
        &path,
        "--fields",
        r#"{"scheduled":"2026-12-08","recurrence":"DTSTART:20261201;FREQ=WEEKLY;BYDAY=TU"}"#,
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let (code, v) = f.json(&["tasks", "complete-instance", &path]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["result"]["date"], "2026-12-08", "{v}");
    assert_eq!(v["result"]["next"], "2026-12-15", "{v}");
    let (_, v) = f.json(&["tasks", "show", &path]);
    let fm = &v["result"]["frontmatter"];
    assert_eq!(
        fm["complete_instances"],
        serde_json::json!(["2026-12-08"]),
        "{v}"
    );
    assert_eq!(fm["scheduled"], "2026-12-15", "{v}");
    assert_ne!(fm["status"], "concluido", "{v}");

    let (code, v) = f.json(&[
        "tasks",
        "uncomplete-instance",
        &path,
        "--date",
        "2026-12-08",
    ]);
    assert_eq!(code, 0, "{v}");
    let (_, v) = f.json(&["tasks", "show", &path]);
    assert_eq!(v["result"]["frontmatter"]["scheduled"], "2026-12-08", "{v}");

    // Closing a recurring task by status ends the recurrence: only on purpose.
    let (code, v) = f.json(&["tasks", "set-status", &path, "--status", "concluido"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "recurring_task", "{v}");
    let (code, v) = f.json(&[
        "tasks",
        "set-status",
        &path,
        "--status",
        "concluido",
        "--encerrar-recorrencia",
    ]);
    assert_eq!(code, 0, "{v}");
    // An open status is fine without the flag.
    let (code, v) = f.json(&["tasks", "set-status", &path, "--status", "pausa"]);
    assert_eq!(code, 0, "{v}");
}

#[test]
fn stop_concluido_em_recorrente_conclui_so_o_dia() {
    let f = fixture("tsr", Some("{}"));
    let (code, v) = f.json(&[
        "tasks",
        "create",
        "Revisao semanal",
        "--responsavel",
        "Arthur",
    ]);
    assert_eq!(code, 0, "{v}");
    let path = v["result"]["path"].as_str().unwrap().to_string();
    let (_, v) = f.json(&["tasks", "show", &path]);
    let inicial = v["result"]["frontmatter"]["status"].clone();
    let out = f.run(&[
        "update",
        &path,
        "--fields",
        r#"{"scheduled":"2026-12-08","recurrence":"DTSTART:20261201;FREQ=WEEKLY;BYDAY=TU"}"#,
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let (code, v) = f.json(&["tasks", "start", &path, "--responsavel", "Arthur"]);
    assert_eq!(code, 0, "{v}");

    let (code, v) = f.json(&[
        "tasks",
        "stop",
        &path,
        "--responsavel",
        "Arthur",
        "--status",
        "concluido",
    ]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["result"]["date"], "2026-12-08", "{v}");
    assert_eq!(v["result"]["next"], "2026-12-15", "{v}");
    assert_eq!(v["result"]["closed"].as_array().unwrap().len(), 1, "{v}");
    let (_, v) = f.json(&["tasks", "show", &path]);
    let fm = &v["result"]["frontmatter"];
    assert_eq!(fm["status"], inicial, "back to the initial status: {v}");
    assert_eq!(
        fm["complete_instances"],
        serde_json::json!(["2026-12-08"]),
        "{v}"
    );
    assert_eq!(fm["scheduled"], "2026-12-15", "{v}");
    assert!(fm["timeEntries"][0]["endTime"].is_string(), "{v}");

    // On purpose, the series ends.
    let (code, v) = f.json(&["tasks", "start", &path, "--responsavel", "Arthur"]);
    assert_eq!(code, 0, "{v}");
    let (code, v) = f.json(&[
        "tasks",
        "stop",
        &path,
        "--responsavel",
        "Arthur",
        "--status",
        "concluido",
        "--encerrar-recorrencia",
    ]);
    assert_eq!(code, 0, "{v}");
    let (_, v) = f.json(&["tasks", "show", &path]);
    assert_eq!(v["result"]["frontmatter"]["status"], "concluido", "{v}");
}

#[test]
fn responsavel_grupo_recusa_o_cronometro() {
    let f = fixture(
        "tgr",
        Some("{\"people\":{\"labs\":[\"[[Arthur]]\",\"[[Fulano]]\"]}}"),
    );
    let (code, v) = f.json(&[
        "tasks",
        "create",
        "Tarefa de grupo",
        "--responsavel",
        "labs",
    ]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "responsavel_desconhecido", "{v}");

    task_file(&f.root, "06-tarefas/Tasks/grupo.md", "Grupo", "to-do");
    let (code, v) = f.json(&[
        "tasks",
        "start",
        "06-tarefas/Tasks/grupo.md",
        "--responsavel",
        "labs",
    ]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "responsavel_grupo", "{v}");
}

#[test]
fn saida_json_estavel() {
    let f = fixture("tjs", Some("{}"));
    task_file(&f.root, "06-tarefas/Tasks/ok.md", "Ok", "to-do");
    let (code, v) = f.json(&["tasks", "show", "06-tarefas/Tasks/ok.md"]);
    assert_eq!(code, 0);
    assert_eq!(v["ok"], true);
    assert!(v.get("result").is_some());
    assert!(v.get("error").is_none());

    let (code, v) = f.json(&["tasks", "show", "06-tarefas/Tasks/nao-existe.md"]);
    assert_eq!(code, 1);
    assert_eq!(v["ok"], false);
    assert!(v["error"].is_string(), "{v}");
    assert!(v["message"].is_string(), "{v}");
    assert_eq!(v.as_object().unwrap().len(), 3, "{v}");
}

// --- projects (cli.test.mjs, projectCli) ---

#[test]
fn projeto_status_grava_desfecho_e_recusa_fechar_sem_ele() {
    let f = fixture("pst", Some("{}"));
    two_projects(&f);
    let before = f.read(Q);

    let (code, v) = f.json(&["tasks", "projects", "status", "q", "--status", "concluido"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "desfecho_obrigatorio", "{v}");
    assert_eq!(
        f.read(Q),
        before,
        "a refused status must not touch the note"
    );

    let (code, v) = f.json(&[
        "tasks",
        "projects",
        "status",
        "q",
        "--status",
        "concluido",
        "--desfecho",
        "entregue",
    ]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["result"]["path"], Q, "{v}");
    assert_eq!(v["result"]["changed"], true, "{v}");
    let (_, shown) = f.json(&["tasks", "show", Q]);
    let fm = &shown["result"]["frontmatter"];
    assert_eq!(fm["status"], "concluido", "{shown}");
    assert_eq!(fm["outcome"], "entregue", "{shown}");
    assert!(fm["outcomeDate"].is_string(), "{shown}");

    let (code, v) = f.json(&[
        "tasks",
        "projects",
        "status",
        "q",
        "--status",
        "em-andamento",
    ]);
    assert_eq!(code, 0, "{v}");
    let (_, shown) = f.json(&["tasks", "show", Q]);
    let fm = &shown["result"]["frontmatter"];
    assert!(
        fm.get("outcome").is_none() || fm["outcome"].is_null(),
        "{shown}"
    );
}

#[test]
fn projeto_pausa_checa_a_retomada_contra_o_relogio() {
    let f = fixture("tpr", Some("{}"));
    two_projects(&f);

    let (code, v) = f.json(&[
        "tasks",
        "projects",
        "status",
        "q",
        "--status",
        "pausa",
        "--desfecho",
        "cliente sumiu",
        "--retomar-em",
        "2000-01-01",
    ]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "retomada_no_passado", "{v}");

    let (code, v) = f.json(&[
        "tasks",
        "projects",
        "status",
        "q",
        "--status",
        "pausa",
        "--desfecho",
        "cliente sumiu",
        "--retomar-em",
        "2999-01-01",
    ]);
    assert_eq!(code, 0, "{v}");
    let (_, shown) = f.json(&["tasks", "show", Q]);
    assert_eq!(
        shown["result"]["frontmatter"]["resumeOn"], "2999-01-01",
        "{shown}"
    );
}

#[test]
fn desfecho_sem_texto_nao_engole_a_opcao_seguinte() {
    let f = fixture("tdn", Some("{}"));
    two_projects(&f);
    let before = f.read(Q);
    let (code, v) = f.json(&[
        "tasks",
        "projects",
        "status",
        "q",
        "--status",
        "pausa",
        "--desfecho",
        "--retomar-em",
        "2999-12-30",
    ]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "desfecho_obrigatorio", "{v}");
    assert_eq!(f.read(Q), before);
}

#[test]
fn projeto_assign_grava_owner_e_recusa_grupo() {
    let f = fixture(
        "tpa",
        Some("{\"people\":{\"labs\":[\"[[Arthur]]\",\"[[Mayara]]\"]}}"),
    );
    two_projects(&f);

    let (code, v) = f.json(&["tasks", "projects", "assign", "r", "--responsavel", "labs"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "responsavel_grupo", "{v}");

    let (code, v) = f.json(&[
        "tasks",
        "projects",
        "assign",
        "r",
        "--responsavel",
        "Mayara",
    ]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["result"]["path"], R, "{v}");
    let (_, shown) = f.json(&["tasks", "show", R]);
    assert_eq!(
        shown["result"]["frontmatter"]["owner"], "[[Mayara]]",
        "{shown}"
    );

    let (code, v) = f.json(&[
        "tasks",
        "projects",
        "assign",
        "r",
        "--responsavel",
        "Fulano",
    ]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "responsavel_desconhecido", "{v}");

    let (code, v) = f.json(&["tasks", "projects", "list", "--responsavel", "Mayara"]);
    assert_eq!(code, 0, "{v}");
    let names: Vec<&str> = v["result"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["r"], "{v}");
}

#[test]
fn projects_list_resume_tarefas_e_review_traz_quem_nao_tem_responsavel() {
    let f = fixture("tpl", Some("{}"));
    two_projects(&f);
    task_linked(
        &f.root,
        "06-tarefas/Tasks/t1.md",
        "[[q]]",
        "timeEntries:\n  - startTime: \"2026-11-09T12:00:00Z\"\n    endTime: \"2026-11-09T13:00:00Z\"\n    description: \"pessoa: Arthur\"\n",
    );

    let (code, v) = f.json(&["tasks", "projects", "list"]);
    assert_eq!(code, 0, "{v}");
    let items = v["result"]["items"].as_array().unwrap();
    let q_item = items.iter().find(|i| i["name"] == "q").expect("q listed");
    assert_eq!(q_item["openTasks"], 1, "{v}");
    assert_eq!(q_item["totalTasks"], 1, "{v}");
    assert_eq!(q_item["owner"], "[[Arthur]]", "{v}");
    assert_eq!(q_item["lastActivity"], "2026-11-09", "{v}");

    let (code, v) = f.json(&["tasks", "projects", "review", "--responsavel", "Arthur"]);
    assert_eq!(code, 0, "{v}");
    let queue = v["result"]["queue"].as_array().unwrap();
    let r_item = queue.iter().find(|i| i["name"] == "r").expect("r queued");
    assert_eq!(r_item["reason"], "sem_responsavel", "{v}");
    assert!(v["result"]["orphanLinks"].is_array(), "{v}");
}

#[test]
fn projects_status_de_projeto_invalido_e_recusado() {
    let f = fixture("tpi", Some("{}"));
    two_projects(&f);
    let (code, v) = f.json(&["tasks", "projects", "list", "--status", "ativo"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "invalid_project_status", "{v}");
}

#[test]
fn projeto_milestone_grava_e_projects_mostra() {
    let f = fixture("tms", Some("{}"));
    two_projects(&f);

    let (code, v) = f.json(&[
        "tasks",
        "projects",
        "milestone",
        "q",
        "--marco",
        "lançar",
        "--data",
        "2026-12-01",
    ]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["result"]["nextMilestone"], "lançar", "{v}");

    let (_, listed) = f.json(&["tasks", "projects", "list"]);
    let q_item = listed["result"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == "q")
        .expect("q listed")
        .clone();
    assert_eq!(q_item["nextMilestoneDate"], "2026-12-01", "{listed}");

    let (code, v) = f.json(&[
        "tasks",
        "projects",
        "milestone",
        "q",
        "--marco",
        "x",
        "--data",
        "ontem",
    ]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "data_invalida", "{v}");

    let (code, v) = f.json(&["tasks", "projects", "milestone", "q", "--limpar"]);
    assert_eq!(code, 0, "{v}");
    let (_, shown) = f.json(&["tasks", "show", Q]);
    assert!(
        shown["result"]["frontmatter"]["nextMilestone"].is_null(),
        "{shown}"
    );
}

#[test]
fn projeto_priority_grava_e_projects_mostra() {
    let f = fixture("tprio", Some("{}"));
    two_projects(&f);

    let (code, v) = f.json(&["tasks", "projects", "priority", "q", "--prioridade", "alta"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["result"]["priority"], "alta", "{v}");

    let (_, listed) = f.json(&["tasks", "projects", "list"]);
    let q_item = listed["result"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == "q")
        .expect("q listed")
        .clone();
    assert_eq!(q_item["priority"], "alta", "{listed}");

    let (code, v) = f.json(&[
        "tasks",
        "projects",
        "priority",
        "q",
        "--prioridade",
        "urgente",
    ]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "prioridade_invalida", "{v}");

    let (code, v) = f.json(&["tasks", "projects", "priority", "q", "--limpar"]);
    assert_eq!(code, 0, "{v}");
    let (_, shown) = f.json(&["tasks", "show", Q]);
    assert!(
        shown["result"]["frontmatter"]["priority"].is_null(),
        "{shown}"
    );
}

#[test]
fn projeto_rename_status_ensaia_antes_de_trocar() {
    let f = fixture("trs", Some("{}"));
    two_projects(&f);
    let velho = "02-marcas/Madame_Labs/Projetos/velho.md";
    project_file(
        &f.root,
        velho,
        "type: projeto\nbrand: \"[[Madame_Labs]]\"\nstatus: ativo\nowner: \"[[Arthur]]\"",
    );
    let before = f.read(velho);

    let (code, v) = f.json(&[
        "tasks",
        "projects",
        "rename-status",
        "--de",
        "ativo",
        "--para",
        "em-andamento",
        "--dry-run",
    ]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["result"]["dryRun"], true, "{v}");
    assert_eq!(v["result"]["paths"], serde_json::json!([velho]), "{v}");
    assert_eq!(f.read(velho), before, "a dry run must not write");

    let (code, v) = f.json(&[
        "tasks",
        "projects",
        "rename-status",
        "--de",
        "ativo",
        "--para",
        "em-andamento",
    ]);
    assert_eq!(code, 0, "{v}");
    let (_, shown) = f.json(&["tasks", "show", velho]);
    assert_eq!(
        shown["result"]["frontmatter"]["status"], "em-andamento",
        "{shown}"
    );

    let (code, v) = f.json(&[
        "tasks",
        "projects",
        "rename-status",
        "--de",
        "ativo",
        "--para",
        "feito",
    ]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "invalid_project_status", "{v}");
}

#[test]
fn projeto_com_mesmo_nome_em_duas_marcas_pede_o_caminho() {
    let f = fixture("tpd", Some("{}"));
    for brand in ["A", "B"] {
        project_file(
            &f.root,
            &format!("02-marcas/{brand}/Projetos/dup.md"),
            "type: projeto\nbrand: \"[[Madame_Labs]]\"\nstatus: em-andamento\nowner: \"[[Arthur]]\"",
        );
    }
    let (code, v) = f.json(&["tasks", "projects", "status", "dup", "--status", "backlog"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "project_ambiguous", "{v}");

    let (code, v) = f.json(&[
        "tasks",
        "projects",
        "status",
        "02-marcas/A/Projetos/dup.md",
        "--status",
        "backlog",
    ]);
    assert_eq!(code, 0, "{v}");

    let (code, v) = f.json(&[
        "tasks",
        "projects",
        "status",
        "nao-existe",
        "--status",
        "backlog",
    ]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "project_not_found", "{v}");
}

#[test]
fn molde_fora_dos_caminhos_nao_e_projeto() {
    let f = fixture(
        "tmo",
        Some("{\"project_paths\":[\"02-marcas/*/Projetos/*.md\"]}"),
    );
    two_projects(&f);
    // The template has the project type, but lives outside the project paths.
    project_file(
        &f.root,
        "08-templates/projeto.md",
        "type: projeto\nbrand: \"[[NOME_DA_MARCA]]\"\nstatus: backlog\nowner: \"[[NOME_DA_PESSOA]]\"",
    );

    let (code, v) = f.json(&["tasks", "projects", "review"]);
    assert_eq!(code, 0, "{v}");
    let names: Vec<&str> = v["result"]["queue"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap())
        .collect();
    assert!(!names.contains(&"projeto"), "{v}");

    let (code, v) = f.json(&["tasks", "projects", "list"]);
    assert_eq!(code, 0, "{v}");
    let names: Vec<&str> = v["result"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap())
        .collect();
    assert!(!names.contains(&"projeto"), "{v}");

    let (code, v) = f.json(&[
        "tasks", "projects", "status", "projeto", "--status", "backlog",
    ]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "project_not_found", "{v}");
}

// --- gate (hooks.test.mjs, cli.test.mjs hook-start) ---

/// A SessionStart payload as the host sends it.
const HOOK: &[u8] =
    b"{\"session_id\":\"abc\",\"cwd\":\"/tmp\",\"hook_event_name\":\"SessionStart\"}";

impl Fixture {
    /// Runs with `stdin` piped in and `env` set; the collection is `-C`.
    fn run_stdin(&self, args: &[&str], stdin: &[u8], env: &[(&str, &str)]) -> Output {
        use std::io::Write;
        use std::process::Stdio;
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_mdbase"));
        cmd.arg("--state-dir")
            .arg(&self.state)
            .args(args)
            .arg("-C")
            .arg(&self.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in env {
            cmd.env(key, value);
        }
        let mut child = cmd.spawn().unwrap();
        // The child may exit before reading (an invalid command): not an error here.
        let _ = child.stdin.take().unwrap().write_all(stdin);
        child.wait_with_output().unwrap()
    }
}

/// The gate's stdout: exit 0, one JSON line, parsed.
fn gate_envelope(out: &Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout.clone()).unwrap();
    assert_eq!(
        text.lines().count(),
        1,
        "stdout must be one envelope: {text}"
    );
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

#[test]
fn gate_claude_tem_envelope() {
    let f = fixture("tgc", Some("{}"));
    let out = f.run_stdin(
        &["tasks", "gate", "--agent", "claude"],
        HOOK,
        &[("USER", "ninguem")],
    );
    let v = gate_envelope(&out);
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(
        v["hookSpecificOutput"]["hookEventName"], "SessionStart",
        "{v}"
    );
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(ctx.contains("Gate TaskNotes obrigatório"), "{ctx}");
    assert!(
        ctx.contains("mdbase tasks list --responsavel <p> -C "),
        "{ctx}"
    );
    assert!(ctx.contains(&format!("-C {}", f.root.display())), "{ctx}");
    assert!(
        ctx.contains("mdbase tasks start \"CAMINHO_EXATO\""),
        "{ctx}"
    );
    assert!(ctx.contains("--status <status>"), "{ctx}");
    assert!(ctx.contains("aprovacao") && ctx.contains("pausa"), "{ctx}");
    assert_eq!(
        stop_list(&ctx),
        "aprovacao (só entre pessoas, para pedir conferência; o agente não usa), pausa (só stand-by real), \
         concluido (verificável sozinho, ou já confirmado), cancelado (abandonado)",
        "{ctx}"
    );
    assert!(
        ctx.contains("marque a provável como recomendada e pergunte; nunca escolha nem crie tarefa sozinho"),
        "{ctx}"
    );
    assert!(ctx.contains("Manutenção rápida não abre tarefa"), "{ctx}");
    assert!(!ctx.contains("o agente escolhe a tarefa provável"), "{ctx}");
    for old in [
        "--session",
        "--agent",
        "--backend",
        "--config",
        "tasknotes-agent",
    ] {
        assert!(
            !ctx.contains(old),
            "{old} must not survive in the context: {ctx}"
        );
    }
}

/// The statuses the gate offers to `stop`: the text between its `--status:` and `Encerrar:`.
fn stop_list(ctx: &str) -> &str {
    let from = ctx
        .find("mdbase tasks stop exige --status: ")
        .expect("the stop rule")
        + "mdbase tasks stop exige --status: ".len();
    let to = from + ctx[from..].find(". Encerrar:").expect("the stop command");
    &ctx[from..to]
}

#[test]
fn gate_codex_sem_ok() {
    let f = fixture("tgx", Some("{}"));
    let out = f.run_stdin(
        &["tasks", "gate", "--agent", "codex"],
        HOOK,
        &[("USER", "ninguem")],
    );
    let v = gate_envelope(&out);
    assert!(v.get("ok").is_none(), "codex envelope has no ok: {v}");
    assert_eq!(
        v["hookSpecificOutput"]["hookEventName"], "SessionStart",
        "{v}"
    );
    assert!(
        v["hookSpecificOutput"]["additionalContext"].is_string(),
        "{v}"
    );
}

#[test]
fn gate_lista_cronometros_abertos_da_pessoa() {
    let f = fixture("tgl", Some("{\"people\":{\"arthur\":[\"[[Arthur]]\"]}}"));
    let mut paths = Vec::new();
    for (title, who) in [("Tarefa A", "Arthur"), ("Tarefa B", "Mayara")] {
        let (code, v) = f.json(&["tasks", "create", title, "--responsavel", who]);
        assert_eq!(code, 0, "{v}");
        let path = v["result"]["path"].as_str().unwrap().to_string();
        let (code, v) = f.json(&["tasks", "start", &path, "--responsavel", who]);
        assert_eq!(code, 0, "{v}");
        paths.push(path);
    }
    let out = f.run_stdin(
        &[
            "tasks",
            "gate",
            "--agent",
            "claude",
            "--responsavel",
            "arthur",
        ],
        HOOK,
        &[("USER", "ninguem")],
    );
    let v = gate_envelope(&out);
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(ctx.contains("Cronômetros abertos de arthur:"), "{ctx}");
    assert!(
        ctx.contains(&paths[0]),
        "Arthur's open timer is listed: {ctx}"
    );
    assert!(
        !ctx.contains(&paths[1]),
        "Mayara's timer is not Arthur's: {ctx}"
    );
    assert!(ctx.contains(", há "), "the elapsed time is printed: {ctx}");
    // The timers come last, as the adapter's context ends with them.
    let last = ctx.trim_end().lines().last().unwrap();
    assert!(last.starts_with("- ") && last.contains(&paths[0]), "{ctx}");
}

#[test]
fn gate_lista_cronometros_sem_dono() {
    let f = fixture("tgo", Some("{\"people\":{\"arthur\":[\"[[Arthur]]\"]}}"));
    // An entry the Obsidian plugin opened: no `pessoa:` description, so no owner.
    let rel = "06-tarefas/Tasks/sem-dono.md";
    std::fs::write(
        f.root.join(rel),
        "---\ntags: [task]\ntitle: \"Sem dono\"\nstatus: em-andamento\ntimeEntries:\n  - startTime: \"2026-11-17T08:00:00.000-03:00\"\ndateCreated: \"2026-11-01T09:00:00.000-03:00\"\n---\nCorpo.\n",
    )
    .unwrap();

    let out = f.run_stdin(
        &[
            "tasks",
            "gate",
            "--agent",
            "claude",
            "--responsavel",
            "arthur",
        ],
        HOOK,
        &[("USER", "ninguem")],
    );
    let v = gate_envelope(&out);
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(ctx.contains("Cronômetros abertos sem dono:"), "{ctx}");
    assert!(ctx.contains(&format!("- {rel} (aberto desde")), "{ctx}");
    assert!(
        ctx.contains("Cronômetros abertos de arthur: nenhum."),
        "{ctx}"
    );

    // The same entry, as `timer status` reports it: no person.
    let (code, v) = f.json(&["tasks", "timer", "status"]);
    assert_eq!(code, 0, "{v}");
    let entries = v["result"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{v}");
    assert_eq!(entries[0]["path"], rel, "{v}");
    assert!(entries[0]["person"].is_null(), "{v}");

    // A person's own filter leaves it out.
    let (code, v) = f.json(&["tasks", "timer", "status", "--responsavel", "arthur"]);
    assert_eq!(code, 0, "{v}");
    assert!(v["result"].as_array().unwrap().is_empty(), "{v}");
}

#[test]
fn gate_usa_o_usuario_do_ambiente_sem_responsavel() {
    let f = fixture("tgu", Some("{\"people\":{\"arthur\":[\"[[Arthur]]\"]}}"));
    let (code, v) = f.json(&["tasks", "create", "Minha", "--responsavel", "Arthur"]);
    assert_eq!(code, 0, "{v}");
    let path = v["result"]["path"].as_str().unwrap().to_string();
    let (code, v) = f.json(&["tasks", "start", &path, "--responsavel", "Arthur"]);
    assert_eq!(code, 0, "{v}");

    // USER is lowercased before the `people` lookup.
    let out = f.run_stdin(
        &["tasks", "gate", "--agent", "omp"],
        HOOK,
        &[("USER", "Arthur")],
    );
    let v = gate_envelope(&out);
    assert_eq!(v["ok"], true, "{v}");
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(ctx.contains("Cronômetros abertos de arthur:"), "{ctx}");
    assert!(ctx.contains(&path), "{ctx}");
}

#[test]
fn gate_sem_pessoa_omite_cronometros() {
    let f = fixture("tgs", Some("{}"));
    let out = f.run_stdin(
        &["tasks", "gate", "--agent", "claude"],
        HOOK,
        &[("USER", "ninguem")],
    );
    let v = gate_envelope(&out);
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(!ctx.contains("Cronômetros abertos"), "{ctx}");
}

#[test]
fn gate_nunca_falha_com_stdin_invalido() {
    let f = fixture("tgf", Some("{}"));
    let cases: [&[u8]; 5] = [
        b"",
        b"isto nao e json",
        b"\xEF\xBB\xBF{\"session_id\":\"abc\"}",
        b"\xEF\xBB\xBF{invalido",
        b"[1,2,3]",
    ];
    for stdin in cases {
        let out = f.run_stdin(
            &["tasks", "gate", "--agent", "claude"],
            stdin,
            &[("USER", "ninguem")],
        );
        let v = gate_envelope(&out);
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(
            v["hookSpecificOutput"]["hookEventName"], "SessionStart",
            "{v}"
        );
        assert!(
            v["hookSpecificOutput"]["additionalContext"].is_string(),
            "{v}"
        );
    }
}

#[test]
fn gate_agente_desconhecido_tem_envelope() {
    let f = fixture("tga", Some("{}"));
    let out = f.run_stdin(
        &["tasks", "gate", "--agent", "inventado"],
        HOOK,
        &[("USER", "ninguem")],
    );
    let v = gate_envelope(&out);
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(
        v["hookSpecificOutput"]["hookEventName"], "SessionStart",
        "{v}"
    );
    assert!(
        v["hookSpecificOutput"]["additionalContext"].is_string(),
        "{v}"
    );
}

#[test]
fn gate_sem_colecao_da_envelope_minimo() {
    let f = fixture("tgm", Some("{}"));
    // An empty folder: no collection, so no `task` type to read the statuses from.
    let empty =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("tgm-vazia{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&empty);
    std::fs::create_dir_all(&empty).unwrap();
    let elsewhere = Fixture {
        root: empty,
        state: f.state.clone(),
    };
    let out = elsewhere.run_stdin(
        &["tasks", "gate", "--agent", "claude"],
        HOOK,
        &[("USER", "ninguem")],
    );
    let v = gate_envelope(&out);
    assert_eq!(v["ok"], true, "{v}");
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        ctx.contains("O contexto completo não pôde ser montado"),
        "{ctx}"
    );
    assert!(
        !ctx.contains("Listar:"),
        "the minimal context has no commands: {ctx}"
    );
}

#[test]
fn gate_sem_perfil_da_envelope_minimo() {
    // No `--state-dir` and no HOME: the profile cannot be resolved.
    let f = fixture("tgp", Some("{}"));
    let out = Command::new(env!("CARGO_BIN_EXE_mdbase"))
        .args(["tasks", "gate", "--agent", "claude", "-C"])
        .arg(&f.root)
        .env_remove("HOME")
        .env_remove("MDBASE_HOME")
        .env("USER", "ninguem")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let v = gate_envelope(&out);
    assert_eq!(v["ok"], true, "{v}");
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(ctx.contains("profile_unavailable"), "{ctx}");
}

#[test]
fn gate_usa_status_do_tipo() {
    let f = fixture("tgt2", Some("{}"));
    // The collection's type names its statuses otherwise than the rules do.
    let mut def: Value = serde_json::from_str(TASK_TYPE).unwrap();
    let status = &mut def["implements"][0]["binding"]["status"];
    status["values"] = serde_json::json!(["rascunho", "feito", "descartado"]);
    status["default"] = serde_json::json!("rascunho");
    status["completed_values"] = serde_json::json!(["feito"]);
    status["definitions"] = serde_json::json!([]);
    let schema_status = &mut def["schema"]["value"]["properties"]["status"];
    schema_status["enum"] = serde_json::json!(["rascunho", "feito", "descartado"]);
    schema_status["default"] = serde_json::json!("rascunho");
    std::fs::write(
        f.root.join("_types/task.md"),
        format!(
            "---\n{}\n---\n",
            serde_json::to_string_pretty(&def).unwrap()
        ),
    )
    .unwrap();

    let out = f.run_stdin(
        &["tasks", "gate", "--agent", "claude"],
        HOOK,
        &[("USER", "ninguem")],
    );
    let v = gate_envelope(&out);
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(ctx.contains("--status feito antes de a seguinte"), "{ctx}");
    // Only the closing statuses are offered to `stop`: `feito` is the type's only
    // completed value, and the type has neither `aprovacao` nor `pausa`.
    let stop = stop_list(&ctx);
    assert_eq!(stop, "feito (status do tipo task)", "{ctx}");
    for fixed in ["concluido", "aprovacao", "cancelado", "--status concluido"] {
        assert!(
            !ctx.contains(fixed),
            "{fixed} is the rules' name, not the type's: {ctx}"
        );
    }
}

/// `tasks exec` (hidden): one envelope on stdout, exit 0, for any stdin.
fn exec_envelope(operation: &str, stdin: &[u8]) -> Value {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = Command::new(env!("CARGO_BIN_EXE_mdbase"))
        .args(["tasks", "exec", operation])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stdin).unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)))
}

#[test]
fn exec_operacao_fora_do_contrato_da_envelope() {
    let v = exec_envelope("no.such.op", b"{}");
    assert_eq!(v["ok"], false, "{v}");
    assert!(v["error"].is_string(), "{v}");
    assert_eq!(v["error_details"]["operation"], "no.such.op", "{v}");
    assert_eq!(v["error_details"]["code"], "unsupported_operation", "{v}");
    assert!(v["error_details"]["message"].is_string(), "{v}");
}

#[test]
fn exec_entrada_invalida_da_envelope() {
    for stdin in [&b""[..], b"isto nao e json", b"[1,2,3]"] {
        let v = exec_envelope("meta.claim", stdin);
        assert_eq!(v["ok"], false, "{v}");
        assert_eq!(v["error_details"]["code"], "invalid_input", "{v}");
    }
}

#[test]
fn exec_meta_claim_declara_o_perfil_e_nenhuma_capacidade() {
    let v = exec_envelope("meta.claim", b"{}");
    assert_eq!(v["ok"], true, "{v}");
    let r = &v["result"];
    assert_eq!(r["implementation"], "mdbase-tasks", "{v}");
    assert_eq!(r["profiles"], serde_json::json!(["core-lite"]), "{v}");
    assert_eq!(r["capabilities"], serde_json::json!([]), "{v}");
    assert_eq!(r["validation_modes"], serde_json::json!(["strict"]), "{v}");
    assert_eq!(r["spec_version"], "0.3.0", "{v}");
    assert!(r["version"].is_string(), "{v}");
}

#[test]
fn exec_fica_fora_da_ajuda() {
    let out = Command::new(env!("CARGO_BIN_EXE_mdbase"))
        .args(["tasks", "--help"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(!text.contains("exec"), "{text}");
}

/// A collection whose records keep their type under `type` and `types`, as the
/// BIBLIOTECA does, with the `plano` type declared.
fn fixture_tipado(tag: &str) -> Fixture {
    let f = fixture(tag, None);
    std::fs::write(
        f.root.join("mdbase.yaml"),
        "spec_version: \"0.3.0\"\nname: Test\nsettings:\n  explicit_type_keys: [type, types]\n",
    )
    .unwrap();
    std::fs::write(
        f.root.join("_types/plano.md"),
        "---\nkind: mdbase.type\nname: plano\nmatch:\n  path_glob: \"01-planejamento/**/*.md\"\nschema:\n  dialect: json-schema-2020-12\n  value:\n    type: object\n---\n",
    )
    .unwrap();
    f
}

#[test]
fn promote_documento_tipado_aparece_no_list() {
    let f = fixture_tipado("tpt");
    std::fs::create_dir_all(f.root.join("01-planejamento")).unwrap();
    std::fs::write(
        f.root.join("01-planejamento/Ideia.md"),
        "---\ntype: plano\ntags: [ideia]\ntitle: \"Ideia\"\ndateCreated: \"2026-11-01T09:00:00.000-03:00\"\n---\nCorpo.\n",
    )
    .unwrap();
    // A note without dateCreated: its `data` date becomes the creation date.
    std::fs::write(
        f.root.join("01-planejamento/Sem data.md"),
        "---\ntype: plano\ntags: [ideia]\ntitle: \"Sem data\"\ndata: '2026-11-14'\n---\nCorpo.\n",
    )
    .unwrap();
    let (code, v) = f.json(&["tasks", "promote", "01-planejamento/Ideia.md"]);
    assert_eq!(code, 0, "{v}");
    let (code, v) = f.json(&["tasks", "promote", "01-planejamento/Sem data.md"]);
    assert_eq!(code, 0, "{v}");
    // A note with no dates at all: its creation date is the clock's `now`.
    std::fs::write(
        f.root.join("01-planejamento/Agora.md"),
        "---\ntype: plano\ntags: [ideia]\ntitle: \"Agora\"\n---\nCorpo.\n",
    )
    .unwrap();
    let (code, v) = f.json(&["tasks", "promote", "01-planejamento/Agora.md"]);
    assert_eq!(code, 0, "{v}");
    let (code, v) = f.json(&["tasks", "list"]);
    assert_eq!(code, 0, "{v}");
    let paths: Vec<&str> = v["result"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["path"].as_str())
        .collect();
    assert!(paths.contains(&"01-planejamento/Ideia.md"), "{v}");
    assert!(paths.contains(&"01-planejamento/Sem data.md"), "{v}");
    assert!(paths.contains(&"01-planejamento/Agora.md"), "{v}");
    assert!(f.read("01-planejamento/Ideia.md").contains("type: plano"));

    // The date-only value keeps its local day: midnight with the clock's offset,
    // whatever the machine's timezone is.
    let data = creation_of(&f, "01-planejamento/Sem data.md");
    let agora = creation_of(&f, "01-planejamento/Agora.md");
    assert!(data.starts_with("2026-11-14T00:00:00"), "{data}");
    assert_eq!(offset_of(&data), offset_of(&agora), "{data} vs {agora}");
}

/// The `dateCreated` value written in a note's frontmatter.
fn creation_of(f: &Fixture, rel: &str) -> String {
    f.read(rel)
        .lines()
        .find_map(|l| l.strip_prefix("dateCreated: "))
        .expect("dateCreated written")
        .trim_matches('"')
        .to_string()
}

/// The zone part of a date-time: `Z` or the trailing `+HH:MM` / `-HH:MM`.
fn offset_of(date_time: &str) -> &str {
    match date_time.rfind(['+', '-']).filter(|i| *i > 10) {
        Some(i) => &date_time[i..],
        None => &date_time[date_time.len() - 1..],
    }
}

/// Writes a task note in a folder that may not exist yet.
fn task_file_in(root: &Path, rel: &str, title: &str) {
    std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
    task_file(root, rel, title, "to-do");
}

#[test]
fn list_fora_de_exclui_a_pasta() {
    let f = fixture("tfo1", Some("{}"));
    task_file_in(&f.root, "06-tarefas/Tasks/a.md", "A");
    task_file_in(&f.root, "13-engenharia/ops/items/x/issue-1.md", "Issue 1");
    let (code, v) = f.json(&["tasks", "list", "--fora-de", "13-engenharia/ops"]);
    assert_eq!(code, 0, "{v}");
    let list = v["result"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{v}");
    assert_eq!(list[0]["path"], "06-tarefas/Tasks/a.md", "{v}");
}

#[test]
fn list_fora_de_nao_corta_prefixo_parecido() {
    let f = fixture("tfo2", Some("{}"));
    task_file_in(&f.root, "06-tarefas/Tasks/a.md", "A");
    task_file_in(&f.root, "13-engenharia/ops-antigo/b.md", "B");
    task_file_in(&f.root, "13-engenharia/ops/c.md", "C");
    let (code, v) = f.json(&["tasks", "list", "--fora-de", "13-engenharia/ops/"]);
    assert_eq!(code, 0, "{v}");
    let mut paths: Vec<&str> = v["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["path"].as_str().unwrap())
        .collect();
    paths.sort();
    assert_eq!(
        paths,
        ["06-tarefas/Tasks/a.md", "13-engenharia/ops-antigo/b.md"],
        "{v}"
    );
}

#[test]
fn gate_lista_com_fora_de_da_config() {
    let f = fixture("tgfo", Some(r#"{"gate_fora_de":["13-engenharia/ops"]}"#));
    let out = f.run_stdin(
        &["tasks", "gate", "--agent", "claude"],
        HOOK,
        &[("USER", "ninguem")],
    );
    let v = gate_envelope(&out);
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        ctx.contains("mdbase tasks list --responsavel <p> --fora-de 13-engenharia/ops -C "),
        "{ctx}"
    );
}

/// Whether the note's frontmatter has `key` set to `value`, quoted or not.
fn has_field(text: &str, key: &str, value: &str) -> bool {
    text.lines()
        .any(|l| l == format!("{key}: {value}") || l == format!("{key}: \"{value}\""))
}

/// The frontmatter lines of a note, to compare what a write left alone.
fn frontmatter_lines(f: &Fixture, rel: &str) -> Vec<String> {
    f.read(rel)
        .lines()
        .skip(1)
        .take_while(|l| *l != "---")
        .map(str::to_string)
        .collect()
}

#[test]
fn create_grava_inicio_e_prazo() {
    let f = fixture("tdc", Some("{}"));
    let (code, v) = f.json(&[
        "tasks",
        "create",
        "Com datas",
        "--inicio",
        "2026-12-07",
        "--prazo",
        "2026-12-11",
    ]);
    assert_eq!(code, 0, "{v}");
    let text = f.read(v["result"]["path"].as_str().unwrap());
    assert!(has_field(&text, "scheduled", "2026-12-07"), "{text}");
    assert!(has_field(&text, "due", "2026-12-11"), "{text}");
}

#[test]
fn create_aceita_hora_sem_fuso() {
    let f = fixture("tdh", Some("{}"));
    let (code, v) = f.json(&[
        "tasks",
        "create",
        "Com hora",
        "--inicio",
        "2026-12-07T09:30",
    ]);
    assert_eq!(code, 0, "{v}");
    let text = f.read(v["result"]["path"].as_str().unwrap());
    let line = text
        .lines()
        .find(|l| l.starts_with("scheduled:"))
        .expect("scheduled");
    assert!(line.contains("2026-12-07T09:30:00"), "{line}");
    // The local time gets the clock's offset: `Z` or `+HH:MM` / `-HH:MM`.
    let value = line.trim_start_matches("scheduled: ").trim_matches('"');
    let offset = &value["2026-12-07T09:30:00".len()..];
    assert!(
        offset == "Z" || (offset.len() == 6 && offset.as_bytes()[3] == b':'),
        "{line}"
    );
}

#[test]
fn create_recusa_data_ruim_sem_criar_a_nota() {
    let f = fixture("tdr", Some("{}"));
    let (code, v) = f.json(&["tasks", "create", "Ruim", "--inicio", "07/12/2026"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "invalid_date", "{v}");
    let (code, v) = f.json(&[
        "tasks",
        "create",
        "Ruim",
        "--inicio",
        "2026-12-11",
        "--prazo",
        "2026-12-07",
    ]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "due_before_scheduled", "{v}");
    let (_, v) = f.json(&["tasks", "list"]);
    assert_eq!(v["result"].as_array().unwrap().len(), 0, "{v}");
}

#[test]
fn promote_grava_inicio_e_prazo() {
    let f = fixture("tdp", Some("{}"));
    std::fs::write(
        f.root.join("06-tarefas/Tasks/Ideia.md"),
        "---\ntitle: \"Ideia\"\ndateCreated: \"2026-11-01T09:00:00.000-03:00\"\n---\nCorpo.\n",
    )
    .unwrap();
    let (code, v) = f.json(&[
        "tasks",
        "promote",
        "06-tarefas/Tasks/Ideia.md",
        "--inicio",
        "2026-12-07",
        "--prazo",
        "2026-12-11",
    ]);
    assert_eq!(code, 0, "{v}");
    let text = f.read("06-tarefas/Tasks/Ideia.md");
    assert!(has_field(&text, "scheduled", "2026-12-07"), "{text}");
    assert!(has_field(&text, "due", "2026-12-11"), "{text}");
    assert!(text.contains("Corpo."), "{text}");
}

#[test]
fn set_dates_muda_e_limpa_sem_tocar_nos_outros_campos() {
    let f = fixture("tds", Some("{}"));
    let path = "06-tarefas/Tasks/d.md";
    task_file(&f.root, path, "Datas", "to-do");

    let (code, v) = f.json(&[
        "tasks",
        "set-dates",
        path,
        "--inicio",
        "2026-12-07",
        "--prazo",
        "2026-12-11",
    ]);
    assert_eq!(code, 0, "{v}");
    let text = f.read(path);
    assert!(has_field(&text, "scheduled", "2026-12-07"), "{text}");
    assert!(has_field(&text, "due", "2026-12-11"), "{text}");
    assert!(
        text.contains("title: \"Datas\"") || text.contains("title: Datas"),
        "{text}"
    );
    assert!(text.contains("status: to-do"), "{text}");

    // Only the due date changes; the start stays.
    let (code, v) = f.json(&["tasks", "set-dates", path, "--prazo", "2026-12-15"]);
    assert_eq!(code, 0, "{v}");
    let text = f.read(path);
    assert!(has_field(&text, "scheduled", "2026-12-07"), "{text}");
    assert!(has_field(&text, "due", "2026-12-15"), "{text}");

    // Clearing the start removes only that field.
    let before = frontmatter_lines(&f, path);
    let (code, v) = f.json(&["tasks", "set-dates", path, "--limpar-inicio"]);
    assert_eq!(code, 0, "{v}");
    let after = frontmatter_lines(&f, path);
    assert!(
        !after.iter().any(|l| l.starts_with("scheduled")),
        "{after:?}"
    );
    let expected: Vec<&String> = before
        .iter()
        .filter(|l| !l.starts_with("scheduled") && !l.starts_with("dateModified"))
        .collect();
    let got: Vec<&String> = after
        .iter()
        .filter(|l| !l.starts_with("dateModified"))
        .collect();
    assert_eq!(got, expected);

    let (code, v) = f.json(&["tasks", "set-dates", path, "--limpar-prazo"]);
    assert_eq!(code, 0, "{v}");
    let text = f.read(path);
    assert!(!text.contains("due:"), "{text}");
}

#[test]
fn set_dates_recusa_sem_data_e_data_ruim() {
    let f = fixture("tde", Some("{}"));
    let path = "06-tarefas/Tasks/e.md";
    task_file(&f.root, path, "Erros", "to-do");
    let before = f.read(path);

    let (code, v) = f.json(&["tasks", "set-dates", path]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "no_dates", "{v}");

    let (code, v) = f.json(&["tasks", "set-dates", path, "--inicio", "2026-02-30"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "invalid_date", "{v}");

    let (code, v) = f.json(&[
        "tasks",
        "set-dates",
        path,
        "--inicio",
        "2026-12-11",
        "--prazo",
        "2026-12-07",
    ]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "due_before_scheduled", "{v}");

    // Giving a date and clearing the same field at once is refused by the parser.
    let out = f.run(&[
        "tasks",
        "set-dates",
        path,
        "--inicio",
        "2026-12-07",
        "--limpar-inicio",
    ]);
    assert!(!out.status.success());
    assert_eq!(f.read(path), before, "the note must stay as it was");
}

#[test]
fn set_dates_compara_com_a_data_que_a_tarefa_ja_tem() {
    let f = fixture("tdx", Some("{}"));
    let path = "06-tarefas/Tasks/x.md";
    task_file(&f.root, path, "Existente", "to-do");
    let (code, v) = f.json(&["tasks", "set-dates", path, "--inicio", "2026-12-10"]);
    assert_eq!(code, 0, "{v}");
    let (code, v) = f.json(&["tasks", "set-dates", path, "--prazo", "2026-12-08"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "due_before_scheduled", "{v}");
}

#[test]
fn set_dates_com_revisao_velha_da_revision_conflict() {
    let f = fixture("tdv", Some("{}"));
    let path = "06-tarefas/Tasks/v.md";
    task_file(&f.root, path, "Revisao", "backlog");
    let stale = f.revision(path);
    let out = f.run(&["update", path, "--fields", "{\"status\":\"to-do\"}"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let before = f.read(path);

    let (code, v) = f.json(&[
        "tasks",
        "set-dates",
        path,
        "--inicio",
        "2026-12-07",
        "--if-revision",
        &stale,
    ]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "revision_conflict", "{v}");
    assert_eq!(f.read(path), before, "the note must stay as it was");

    // With the current revision it writes.
    let fresh = f.revision(path);
    let (code, v) = f.json(&[
        "tasks",
        "set-dates",
        path,
        "--inicio",
        "2026-12-07",
        "--if-revision",
        &fresh,
    ]);
    assert_eq!(code, 0, "{v}");
    assert!(has_field(&f.read(path), "scheduled", "2026-12-07"));
}

#[test]
fn set_status_em_andamento_liga_cronometro_do_responsavel() {
    let f = fixture("ssr", Some("{}"));
    let (code, v) = f.json(&["tasks", "create", "Revisar", "--responsavel", "Arthur"]);
    assert_eq!(code, 0, "{v}");
    let path = v["result"]["path"].as_str().unwrap().to_string();

    let (code, v) = f.json(&["tasks", "set-status", &path, "--status", "em-andamento"]);
    assert_eq!(code, 0, "{v}");
    let (_, v) = f.json(&["tasks", "show", &path]);
    let fm = &v["result"]["frontmatter"];
    assert_eq!(fm["status"], "em-andamento", "{v}");
    let entries = fm["timeEntries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{v}");
    assert!(entries[0].get("endTime").is_none(), "{v}");
    assert_eq!(entries[0]["description"], "pessoa: Arthur", "{v}");

    // Again: the entry already runs, so only the status is written.
    let (code, v) = f.json(&["tasks", "set-status", &path, "--status", "em-andamento"]);
    assert_eq!(code, 0, "{v}");
    let (_, v) = f.json(&["tasks", "show", &path]);
    assert_eq!(
        v["result"]["frontmatter"]["timeEntries"]
            .as_array()
            .unwrap()
            .len(),
        1,
        "{v}"
    );
}

#[test]
fn set_status_em_andamento_sem_responsavel_recusa() {
    let f = fixture("ssn", Some("{}"));
    let (code, v) = f.json(&["tasks", "create", "Sem dono"]);
    assert_eq!(code, 0, "{v}");
    let path = v["result"]["path"].as_str().unwrap().to_string();
    let before = f.read(&path);

    let (code, v) = f.json(&["tasks", "set-status", &path, "--status", "em-andamento"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "missing_person", "{v}");
    assert_eq!(f.read(&path), before, "the note must stay as it was");

    // Naming the person starts that person's timer.
    let (code, v) = f.json(&[
        "tasks",
        "set-status",
        &path,
        "--status",
        "em-andamento",
        "--responsavel",
        "Arthur",
    ]);
    assert_eq!(code, 0, "{v}");
    let (_, v) = f.json(&["tasks", "show", &path]);
    assert_eq!(
        v["result"]["frontmatter"]["timeEntries"][0]["description"], "pessoa: Arthur",
        "{v}"
    );
}

#[test]
fn set_status_responsavel_com_outro_status_recusa() {
    let f = fixture("sso", Some("{}"));
    let (code, v) = f.json(&["tasks", "create", "Outra", "--responsavel", "Arthur"]);
    assert_eq!(code, 0, "{v}");
    let path = v["result"]["path"].as_str().unwrap().to_string();
    let (code, v) = f.json(&[
        "tasks",
        "set-status",
        &path,
        "--status",
        "pausa",
        "--responsavel",
        "Arthur",
    ]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "responsavel_requires_in_progress", "{v}");
}

#[test]
fn set_status_em_andamento_resolve_o_responsavel_como_o_start() {
    // The only assignee goes through the same resolution as `start --responsavel`: a
    // refused old name is refused, not stored as the owner of the timer.
    let f = fixture(
        "ssa",
        Some("{\"refused_assignees\":{\"Arthur_Cardoso\":\"arthur\"}}"),
    );
    let path = "06-tarefas/Tasks/legado.md";
    project_file(
        &f.root,
        path,
        "tags: [task]\ntitle: Legado\nstatus: to-do\ndateCreated: \"2026-11-01T09:00:00.000-03:00\"\nassignees:\n  - \"[[Arthur_Cardoso]]\"",
    );
    let before = f.read(path);

    let (code, v) = f.json(&["tasks", "set-status", path, "--status", "em-andamento"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "responsavel_antigo", "{v}");
    assert_eq!(f.read(path), before, "the note must stay as it was");
}

#[test]
fn set_status_em_andamento_com_assignees_como_texto_solto() {
    let f = fixture("sst", Some("{}"));
    let task_type = std::fs::read_to_string(f.root.join("_types/task.md")).unwrap();
    let relaxed = task_type.replacen(
        "\"assignees\": {\n          \"type\": \"array\",",
        "\"assignees\": {\n          \"type\": [\"array\", \"string\"],",
        1,
    );
    assert_ne!(relaxed, task_type);
    std::fs::write(f.root.join("_types/task.md"), relaxed).unwrap();
    let path = "06-tarefas/Tasks/solto.md";
    project_file(
        &f.root,
        path,
        "tags: [task]\ntitle: Solto\nstatus: to-do\ndateCreated: \"2026-11-01T09:00:00.000-03:00\"\nassignees: \"[[Arthur]]\"",
    );

    let (code, v) = f.json(&["tasks", "set-status", path, "--status", "em-andamento"]);
    assert_eq!(code, 0, "{v}");
    let (_, v) = f.json(&["tasks", "show", path]);
    let fm = &v["result"]["frontmatter"];
    assert_eq!(fm["status"], "em-andamento", "{v}");
    let entries = fm["timeEntries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{v}");
    assert!(entries[0].get("endTime").is_none(), "{v}");
    assert_eq!(entries[0]["description"], "pessoa: Arthur", "{v}");
}

#[test]
fn set_status_em_andamento_com_dois_responsaveis_recusa() {
    let f = fixture("ss2", Some("{}"));
    let (code, v) = f.json(&[
        "tasks",
        "create",
        "Dupla",
        "--responsavel",
        "Arthur",
        "--responsavel",
        "Mayara",
    ]);
    assert_eq!(code, 0, "{v}");
    let path = v["result"]["path"].as_str().unwrap().to_string();
    let before = f.read(&path);

    let (code, v) = f.json(&["tasks", "set-status", &path, "--status", "em-andamento"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "missing_person", "{v}");
    assert_eq!(f.read(&path), before, "the note must stay as it was");
}

#[test]
fn set_status_em_andamento_com_revisao_velha_da_revision_conflict() {
    let f = fixture("ssv", Some("{}"));
    let (code, v) = f.json(&["tasks", "create", "Revisao", "--responsavel", "Arthur"]);
    assert_eq!(code, 0, "{v}");
    let path = v["result"]["path"].as_str().unwrap().to_string();
    let stale = f.revision(&path);
    let out = f.run(&["update", &path, "--fields", "{\"status\":\"to-do\"}"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let before = f.read(&path);

    let (code, v) = f.json(&[
        "tasks",
        "set-status",
        &path,
        "--status",
        "em-andamento",
        "--if-revision",
        &stale,
    ]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["error"], "revision_conflict", "{v}");
    assert_eq!(f.read(&path), before, "the note must stay as it was");
}
