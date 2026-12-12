//! Migração 0011 (spec 0012, CA9): sobre um banco na 0010, os produtos gravados passam a ter
//! `cAtivSN` 01 e os emitentes ficam sem alíquotas do Simples; o resto não muda.

use std::borrow::Cow;
use std::str::FromStr;

use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};

static COMPLETO: Migrator = sqlx::migrate!("./migrations");

async fn banco_na_0010() -> SqlitePool {
    let opcoes = SqliteConnectOptions::from_str("sqlite::memory:")
        .unwrap()
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opcoes)
        .await
        .unwrap();
    let ate_0010 = Migrator {
        migrations: Cow::Owned(COMPLETO.iter().filter(|m| m.version <= 10).cloned().collect()),
        ignore_missing: false,
        locking: COMPLETO.locking,
        no_tx: COMPLETO.no_tx,
    };
    ate_0010.run(&pool).await.unwrap();
    pool
}

const DADOS_0010: &[&str] = &[
    "INSERT INTO pessoa (id, tipo, documento, nome, atualizado_em) VALUES (1, 'cnpj', '11222333000181', 'Um', 'a')",
    "INSERT INTO empresa (id, pessoa_id, ie, crt, criado_em, ambiente) VALUES (1, 1, '1', 1, 'a', 'producao')",
    "INSERT INTO produto (id, empresa_id, codigo, descricao, ncm, unidade, preco_e4, criado_em, atualizado_em)
         VALUES (1, 1, 'P1', 'Produto 1', '61091000', 'UN', 10000, 'a', 'a')",
    "INSERT INTO produto (id, empresa_id, codigo, descricao, ncm, unidade, preco_e4, ativo, criado_em, atualizado_em)
         VALUES (2, 1, 'P2', 'Produto 2', '61091000', 'KG', 25000, 0, 'b', 'b')",
];

#[tokio::test]
async fn produtos_antigos_ficam_com_01() {
    let pool = banco_na_0010().await;
    for sql in DADOS_0010 {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    COMPLETO.run(&pool).await.unwrap();

    let produtos: Vec<(i64, String, String, i64, bool)> =
        sqlx::query("SELECT id, codigo, c_ativ_sn, preco_e4, ativo FROM produto ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap()
            .iter()
            .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4)))
            .collect();
    assert_eq!(
        produtos,
        [
            (1, "P1".into(), "01".into(), 10_000, true),
            (2, "P2".into(), "01".into(), 25_000, false),
        ]
    );
    let empresa =
        sqlx::query("SELECT ambiente, p_ibs_sn_e4, p_cbs_sn_e4, aliquotas_sn_alteradas_em FROM empresa WHERE id = 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(empresa.get::<String, _>(0), "producao");
    assert_eq!(empresa.get::<Option<i64>, _>(1), None);
    assert_eq!(empresa.get::<Option<i64>, _>(2), None);
    assert_eq!(empresa.get::<Option<String>, _>(3), None);

    // O banco recusa código fora da lista e alíquota acima de 100%.
    let fora = sqlx::query("UPDATE produto SET c_ativ_sn = '05' WHERE id = 1")
        .execute(&pool)
        .await;
    assert!(fora.is_err());
    let alta = sqlx::query("UPDATE empresa SET p_cbs_sn_e4 = 1000001 WHERE id = 1")
        .execute(&pool)
        .await;
    assert!(alta.is_err());
}
