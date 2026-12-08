//! Madame Labs fork: several servers starting at once against an empty
//! Postgres database all migrate it, and none of them may fail on the race to
//! create the migrations table.
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use mdbn_log_server::pg::PgBackend;

fn with_dbname(url: &str, db: &str) -> String {
    if let Some(rest) = url
        .strip_prefix("postgres://")
        .or_else(|| url.strip_prefix("postgresql://"))
    {
        let (authority, tail) = rest.split_once('/').unwrap_or((rest, ""));
        let query = tail
            .split_once('?')
            .map(|(_, q)| format!("?{q}"))
            .unwrap_or_default();
        format!("postgres://{authority}/{db}{query}")
    } else {
        format!("{url} dbname={db}")
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn concurrent_first_migration_on_an_empty_database() {
    let Ok(url) =
        std::env::var("MDBN_TEST_PG_URL").or_else(|_| std::env::var("MDBN_LOGSVC_PG_URL"))
    else {
        assert!(
            std::env::var("MDBN_REQUIRE_REAL_BACKENDS").as_deref() != Ok("1"),
            "MDBN_TEST_PG_URL or MDBN_LOGSVC_PG_URL is required"
        );
        eprintln!("MDBN_TEST_PG_URL not set: skipping the Postgres run");
        return;
    };
    let (admin, conn) = tokio_postgres::connect(&url, tokio_postgres::NoTls)
        .await
        .expect("admin connection");
    tokio::spawn(conn);
    let db = format!("mdbn_migrate_race_{}", std::process::id());
    admin
        .batch_execute(&format!("DROP DATABASE IF EXISTS {db}"))
        .await
        .expect("drop old database");
    admin
        .batch_execute(&format!("CREATE DATABASE {db}"))
        .await
        .expect("create database");

    let target = with_dbname(&url, &db);
    let starts: Vec<_> = (0..8)
        .map(|_| {
            let target = target.clone();
            tokio::spawn(async move { PgBackend::connect(&target, 2).await.map(|_| ()) })
        })
        .collect();
    let mut failures = Vec::new();
    for start in starts {
        if let Err(e) = start.await.expect("task") {
            failures.push(format!("{e:?}"));
        }
    }

    admin
        .batch_execute(&format!("DROP DATABASE {db} WITH (FORCE)"))
        .await
        .expect("drop database");
    assert!(
        failures.is_empty(),
        "concurrent migrations failed: {failures:?}"
    );
}
