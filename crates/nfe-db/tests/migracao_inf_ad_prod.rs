//! Migração 0015 (spec 0018, CA7): sobre um banco na 0014, os produtos gravados ficam sem o texto
//! padrão do `infAdProd`; o resto não muda.

use std::borrow::Cow;
use std::str::FromStr;

use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};

static COMPLETO: Migrator = sqlx::migrate!("./migrations");

async fn banco_na_0014() -> SqlitePool {
    let opcoes = SqliteConnectOptions::from_str("sqlite::memory:")
        .unwrap()
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opcoes)
        .await
        .unwrap();
    let ate_0014 = Migrator {
        migrations: Cow::Owned(COMPLETO.iter().filter(|m| m.version <= 14).cloned().collect()),
        ignore_missing: false,
        locking: COMPLETO.locking,
        no_tx: COMPLETO.no_tx,
    };
    ate_0014.run(&pool).await.unwrap();
    pool
}

const DADOS_0014: &[&str] = &[
    "INSERT INTO pessoa (id, tipo, documento, nome, atualizado_em) VALUES (1, 'cnpj', '11222333000181', 'Um', 'a')",
    "INSERT INTO empresa (id, pessoa_id, ie, crt, criado_em) VALUES (1, 1, '1', 1, 'a')",
    "INSERT INTO produto (id, empresa_id, codigo, descricao, ncm, unidade, preco_e4, criado_em, atualizado_em)
         VALUES (1, 1, 'P1', 'Rele', '85364900', 'UN', 100000, 'a', 'a')",
];

#[tokio::test]
async fn produtos_gravados_ficam_sem_texto() {
    let pool = banco_na_0014().await;
    for sql in DADOS_0014 {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    COMPLETO.run(&pool).await.unwrap();

    let produtos: Vec<(i64, String, String, Option<String>)> =
        sqlx::query("SELECT id, codigo, csosn, informacoes_adicionais FROM produto ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap()
            .iter()
            .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3)))
            .collect();
    assert_eq!(produtos, [(1, "P1".into(), "102".into(), None)]);
}
