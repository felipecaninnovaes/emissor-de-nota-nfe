//! Migrações 0012 e 0013 (spec 0013, R9, R10 e CA1): sobre um banco na 0011, os produtos gravados
//! ficam com a tributação que a nota usava até aqui, os emitentes sem `pCredSN` e os destinatários
//! continuam de SP; o resto não muda.

use std::borrow::Cow;
use std::str::FromStr;

use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};

static COMPLETO: Migrator = sqlx::migrate!("./migrations");

async fn banco_na(versao: i64) -> SqlitePool {
    let opcoes = SqliteConnectOptions::from_str("sqlite::memory:")
        .unwrap()
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opcoes)
        .await
        .unwrap();
    let ate = Migrator {
        migrations: Cow::Owned(COMPLETO.iter().filter(|m| m.version <= versao).cloned().collect()),
        ignore_missing: false,
        locking: COMPLETO.locking,
        no_tx: COMPLETO.no_tx,
    };
    ate.run(&pool).await.unwrap();
    pool
}

const DADOS_0011: &[&str] = &[
    "INSERT INTO pessoa (id, tipo, documento, nome, atualizado_em) VALUES (1, 'cnpj', '11222333000181', 'Um', 'a')",
    "INSERT INTO empresa (id, pessoa_id, ie, crt, criado_em, ambiente, p_ibs_sn_e4) VALUES (1, 1, '1', 1, 'a', 'producao', 5000)",
    "INSERT INTO produto (id, empresa_id, codigo, descricao, ncm, unidade, preco_e4, c_ativ_sn, criado_em, atualizado_em)
         VALUES (1, 1, 'P1', 'Produto 1', '61091000', 'UN', 10000, '02', 'a', 'a')",
    "INSERT INTO produto (id, empresa_id, codigo, descricao, ncm, unidade, preco_e4, ativo, criado_em, atualizado_em)
         VALUES (2, 1, 'P2', 'Produto 2', '61091000', 'KG', 25000, 0, 'b', 'b')",
];

/// CA1: origem 0, CFOP 5102/6102, CSOSN 102, CST 000 e `cClassTrib` 000001, sem CST do ICMS nem
/// `cBenef`; o que já estava gravado continua.
#[tokio::test]
async fn produtos_antigos_ficam_com_os_padroes() {
    let pool = banco_na(11).await;
    for sql in DADOS_0011 {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    COMPLETO.run(&pool).await.unwrap();

    type Linha = (
        i64,
        String,
        i64,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
        String,
    );
    let produtos: Vec<Linha> = sqlx::query(
        "SELECT id, c_ativ_sn, orig, cfop_interno, cfop_interestadual, csosn, cst_icms, c_benef, cst_ibs_cbs,
             c_class_trib
         FROM produto ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap()
    .iter()
    .map(|r| {
        (
            r.get(0),
            r.get(1),
            r.get(2),
            r.get(3),
            r.get(4),
            r.get(5),
            r.get(6),
            r.get(7),
            r.get(8),
            r.get(9),
        )
    })
    .collect();
    let padrao = |id: i64, ativ: &str| -> Linha {
        (
            id,
            ativ.into(),
            0,
            "5102".into(),
            "6102".into(),
            Some("102".into()),
            None,
            None,
            "000".into(),
            "000001".into(),
        )
    };
    assert_eq!(produtos, [padrao(1, "02"), padrao(2, "01")]);
    let nulos: (Option<i64>, Option<i64>, Option<i64>, Option<i64>) =
        sqlx::query_as("SELECT p_icms_e4, p_red_bc_e4, p_dif_e4, p_red_aliq_e4 FROM produto WHERE id = 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(nulos, (None, None, None, None));

    let empresa = sqlx::query("SELECT p_ibs_sn_e4, p_cred_sn_e4, p_cred_sn_alterado_em FROM empresa WHERE id = 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(empresa.get::<Option<i64>, _>(0), Some(5000));
    assert_eq!(empresa.get::<Option<i64>, _>(1), None);
    assert_eq!(empresa.get::<Option<String>, _>(2), None);

    // O banco recusa valores fora do formato.
    for sql in [
        "UPDATE produto SET orig = 9 WHERE id = 1",
        "UPDATE produto SET cfop_interno = '6102' WHERE id = 1",
        "UPDATE produto SET cfop_interestadual = '5102' WHERE id = 1",
        "UPDATE produto SET csosn = '500' WHERE id = 1",
        "UPDATE produto SET cst_icms = '10' WHERE id = 1",
        "UPDATE produto SET p_icms_e4 = 1000001 WHERE id = 1",
        "UPDATE produto SET c_benef = 'SP1234' WHERE id = 1",
        "UPDATE produto SET cst_ibs_cbs = '011' WHERE id = 1",
        "UPDATE produto SET c_class_trib = '00001' WHERE id = 1",
        "UPDATE produto SET p_red_aliq_e4 = 0 WHERE id = 1",
        "UPDATE produto SET p_red_aliq_e4 = 1000000 WHERE id = 1",
        "UPDATE empresa SET p_cred_sn_e4 = 1000001 WHERE id = 1",
    ] {
        assert!(sqlx::query(sql).execute(&pool).await.is_err(), "{sql}");
    }
}

/// R10: os destinatários gravados continuam de SP, com os outros dados; a coluna passa a aceitar
/// as 27 UFs e nada fora delas.
#[tokio::test]
async fn destinatarios_de_sp_preservados() {
    let pool = banco_na(12).await;
    for sql in [
        DADOS_0011[0],
        DADOS_0011[1],
        "INSERT INTO destinatario (id, empresa_id, tipo, documento, nome, ind_ie_dest, ie, logradouro, numero,
             bairro, codigo_municipio, municipio, uf, cep, criado_em, atualizado_em)
         VALUES (7, 1, 'cnpj', '11444777000161', 'Cliente', 1, '110042490114', 'Rua', '1', 'Centro', '3550308',
             'São Paulo', 'SP', '01310100', 'a', 'a')",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    COMPLETO.run(&pool).await.unwrap();

    let (id, uf, ie, municipio): (i64, String, Option<String>, String) =
        sqlx::query_as("SELECT id, uf, ie, municipio FROM destinatario")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        (id, uf.as_str(), ie.as_deref(), municipio.as_str()),
        (7, "SP", Some("110042490114"), "São Paulo")
    );
    sqlx::query("UPDATE destinatario SET uf = 'MG' WHERE id = 7")
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        sqlx::query("UPDATE destinatario SET uf = 'XX' WHERE id = 7")
            .execute(&pool)
            .await
            .is_err()
    );
}
