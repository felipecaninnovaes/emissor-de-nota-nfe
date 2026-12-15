//! Migração 0014 (spec 0015, CA1): sobre um banco na 0013, os emitentes gravados ficam com a
//! dispensa do Simples desligada; o resto não muda.

use std::borrow::Cow;
use std::str::FromStr;

use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};

static COMPLETO: Migrator = sqlx::migrate!("./migrations");

async fn banco_na_0013() -> SqlitePool {
    let opcoes = SqliteConnectOptions::from_str("sqlite::memory:")
        .unwrap()
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opcoes)
        .await
        .unwrap();
    let ate_0013 = Migrator {
        migrations: Cow::Owned(COMPLETO.iter().filter(|m| m.version <= 13).cloned().collect()),
        ignore_missing: false,
        locking: COMPLETO.locking,
        no_tx: COMPLETO.no_tx,
    };
    ate_0013.run(&pool).await.unwrap();
    pool
}

const DADOS_0013: &[&str] = &[
    "INSERT INTO pessoa (id, tipo, documento, nome, atualizado_em) VALUES (1, 'cnpj', '11222333000181', 'Um', 'a')",
    "INSERT INTO pessoa (id, tipo, documento, nome, atualizado_em) VALUES (2, 'cnpj', '12ABC34501DE35', 'Dois', 'a')",
    "INSERT INTO empresa (id, pessoa_id, ie, crt, criado_em, ambiente, p_ibs_sn_e4, p_cbs_sn_e4)
         VALUES (1, 1, '1', 1, 'a', 'producao', 5000, 32500)",
    "INSERT INTO empresa (id, pessoa_id, ie, crt, criado_em, ambiente, ativa) VALUES (2, 2, '2', 3, 'b', 'homologacao', 0)",
];

#[tokio::test]
async fn emitentes_gravados_ficam_desligados() {
    let pool = banco_na_0013().await;
    for sql in DADOS_0013 {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    COMPLETO.run(&pool).await.unwrap();

    let empresas: Vec<(i64, i64, String, bool, Option<i64>, bool)> =
        sqlx::query("SELECT id, crt, ambiente, ativa, p_ibs_sn_e4, dispensa_ibs_cbs_sn FROM empresa ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap()
            .iter()
            .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4), r.get(5)))
            .collect();
    assert_eq!(
        empresas,
        [
            (1, 1, "producao".into(), true, Some(5000), false),
            (2, 3, "homologacao".into(), false, None, false),
        ]
    );

    // O banco só aceita 0 e 1.
    let fora = sqlx::query("UPDATE empresa SET dispensa_ibs_cbs_sn = 2 WHERE id = 1")
        .execute(&pool)
        .await;
    assert!(fora.is_err());
}
