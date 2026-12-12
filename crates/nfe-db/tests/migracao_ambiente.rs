//! Migração 0010 (spec 0008, CA1; ADR 0011): sobre um banco na 0009 com notas, tentativas, XMLs,
//! cancelamentos e cartas de correção, com as chaves estrangeiras ligadas, tudo fica intacto, as
//! notas e os emitentes ficam em homologação e a numeração passa para a tabela `numeracao`.

use std::borrow::Cow;
use std::str::FromStr;

use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};

static COMPLETO: Migrator = sqlx::migrate!("./migrations");

async fn banco_na_0009() -> SqlitePool {
    let opcoes = SqliteConnectOptions::from_str("sqlite::memory:")
        .unwrap()
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opcoes)
        .await
        .unwrap();
    let ate_0009 = Migrator {
        migrations: Cow::Owned(COMPLETO.iter().filter(|m| m.version <= 9).cloned().collect()),
        ignore_missing: false,
        locking: COMPLETO.locking,
        no_tx: COMPLETO.no_tx,
    };
    ate_0009.run(&pool).await.unwrap();
    pool
}

async fn executar(pool: &SqlitePool, sqls: &[&str]) {
    for sql in sqls {
        sqlx::query(sql)
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
}

/// Dois emitentes (um com numeração alterada), cadastros, e notas em várias situações com
/// tentativas, XMLs, cancelamentos e cartas de correção.
const DADOS_0009: &[&str] = &[
    "INSERT INTO pessoa (id, tipo, documento, nome, atualizado_em) VALUES (1, 'cnpj', '11222333000181', 'Um', 'a')",
    "INSERT INTO pessoa (id, tipo, documento, nome, atualizado_em) VALUES (2, 'cnpj', '12ABC34501DE35', 'Dois', 'a')",
    "INSERT INTO empresa (id, pessoa_id, ie, crt, criado_em) VALUES (1, 1, '1', 1, 'a')",
    "INSERT INTO empresa (id, pessoa_id, ie, crt, criado_em, serie, proximo_numero) VALUES (2, 2, '2', 1, 'b', 3, 42)",
    "INSERT INTO certificado (id, empresa_id, pfx_cifrado, senha_cifrada, thumbprint, titular, emissor, valido_de,
         valido_ate, ativo, importado_em) VALUES (1, 2, x'00', x'01', 't', 'T', 'E', 'a', 'b', 1, 'c')",
    "INSERT INTO destinatario (id, empresa_id, tipo, documento, nome, ind_ie_dest, logradouro, numero, bairro,
         codigo_municipio, municipio, uf, cep, criado_em, atualizado_em)
         VALUES (1, 2, 'cpf', '12345678909', 'D', 9, 'R', '1', 'B', '3550308', 'SP', 'SP', '01001000', 'a', 'a')",
    "INSERT INTO produto (id, empresa_id, codigo, descricao, ncm, unidade, preco_e4, criado_em, atualizado_em)
         VALUES (1, 2, 'P1', 'Produto', '61091000', 'UN', 10000, 'a', 'a')",
    "INSERT INTO nota (id, empresa_id, serie, numero, situacao, reenviavel, destinatario_nome, valor_total_centavos,
         emitida_em, chave, protocolo, c_stat, x_motivo, formulario, atualizada_em)
         VALUES (1, 1, 1, 1, 'autorizada', 0, 'C1', 100, 'e1', 'k1', '135', 100, 'ok', '{\"itens\":[]}', 'a1')",
    "INSERT INTO nota (id, empresa_id, serie, numero, situacao, reenviavel, destinatario_nome, valor_total_centavos,
         emitida_em, chave, formulario, atualizada_em)
         VALUES (2, 1, 1, 2, 'rejeitada', 1, 'C2', 200, 'e2', 'k2', '{\"itens\":[]}', 'a2')",
    "INSERT INTO nota (id, empresa_id, serie, numero, situacao, destinatario_nome, valor_total_centavos,
         emitida_em, chave, formulario, atualizada_em)
         VALUES (3, 2, 3, 41, 'incerta', 'C3', 300, 'e3', 'k3', '{\"itens\":[]}', 'a3')",
    "INSERT INTO nota (id, empresa_id, serie, numero, situacao, destinatario_nome, valor_total_centavos,
         emitida_em, chave, protocolo, formulario, atualizada_em)
         VALUES (4, 2, 3, 40, 'autorizada', 'C4', 400, 'e4', 'k4', '136', '{\"itens\":[]}', 'a4')",
    "INSERT INTO tentativa (id, nota_id, chave, criada_em, c_stat, x_motivo) VALUES (1, 1, 'k1', 't1', 100, 'ok')",
    "INSERT INTO tentativa (id, nota_id, chave, criada_em, c_stat) VALUES (2, 2, 'k2a', 't2', 225)",
    "INSERT INTO tentativa (id, nota_id, chave, criada_em, falha) VALUES (3, 2, 'k2', 't3', 'tempo')",
    "INSERT INTO tentativa (id, nota_id, chave, criada_em) VALUES (4, 3, 'k3', 't4')",
    "INSERT INTO tentativa (id, nota_id, chave, criada_em, c_stat) VALUES (5, 4, 'k4', 't5', 100)",
    "INSERT INTO nota_xml (id, tentativa_id, tipo, xml, gravado_em) VALUES (1, 1, 'nfe', '<NFe/>', 'g1')",
    "INSERT INTO nota_xml (id, tentativa_id, tipo, xml, gravado_em) VALUES (2, 1, 'procNFe', '<nfeProc/>', 'g2')",
    "INSERT INTO nota_xml (id, tentativa_id, tipo, xml, gravado_em) VALUES (3, 4, 'nfe', '<NFe/>', 'g3')",
    "INSERT INTO nota_xml (id, tentativa_id, tipo, xml, gravado_em) VALUES (4, 5, 'procNFe', '<nfeProc/>', 'g4')",
    "INSERT INTO cancelamento (id, nota_id, criado_em, justificativa, situacao, atualizado_em)
         VALUES (1, 1, 'c1', 'j1', 'rejeitado', 'a')",
    "INSERT INTO cancelamento (id, nota_id, criado_em, justificativa, situacao, protocolo, atualizado_em)
         VALUES (2, 1, 'c2', 'j2', 'registrado', '135', 'a')",
    "INSERT INTO cancelamento_xml (id, cancelamento_id, tipo, xml, gravado_em) VALUES (1, 2, 'evento', '<evento/>', 'g')",
    "INSERT INTO carta_correcao (id, nota_id, criado_em, n_seq_evento, correcao, situacao, atualizado_em)
         VALUES (1, 4, 'cc1', 1, 'correcao 1', 'registrado', 'a')",
    "INSERT INTO carta_correcao (id, nota_id, criado_em, n_seq_evento, correcao, situacao, atualizado_em)
         VALUES (2, 4, 'cc2', 2, 'correcao 2', 'incerto', 'a')",
    "INSERT INTO carta_correcao_xml (id, carta_correcao_id, tipo, xml, gravado_em)
         VALUES (1, 1, 'procEventoNFe', '<procEventoNFe/>', 'g')",
];

/// Linhas da tabela, nas colunas dadas, em texto (`quote`), por `id`.
async fn linhas(pool: &SqlitePool, tabela: &str, colunas: &[String]) -> Vec<String> {
    let expr = colunas
        .iter()
        .map(|c| format!("quote({c})"))
        .collect::<Vec<_>>()
        .join(" || '|' || ");
    sqlx::query_scalar(&format!("SELECT {expr} FROM {tabela} ORDER BY rowid"))
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn colunas(pool: &SqlitePool, tabela: &str) -> Vec<String> {
    sqlx::query_scalar("SELECT name FROM pragma_table_info(?)")
        .bind(tabela)
        .fetch_all(pool)
        .await
        .unwrap()
}

const FILHAS: [&str; 9] = [
    "pessoa",
    "certificado",
    "destinatario",
    "produto",
    "tentativa",
    "nota_xml",
    "cancelamento",
    "cancelamento_xml",
    "carta_correcao",
];

/// CA1: a migração preserva tudo, marca homologação e confere as chaves estrangeiras.
#[tokio::test]
async fn ca1_migracao_sobre_a_0009_com_chaves_estrangeiras() {
    let pool = banco_na_0009().await;
    executar(&pool, DADOS_0009).await;

    let mut antes = Vec::new();
    for t in FILHAS.iter().chain(&["carta_correcao_xml", "nota"]) {
        let cols = colunas(&pool, t).await;
        antes.push((t.to_string(), cols.clone(), linhas(&pool, t, &cols).await));
    }
    let mut cols_empresa = colunas(&pool, "empresa").await;
    cols_empresa.retain(|c| !["ambiente", "serie", "proximo_numero"].contains(&c.as_str()));
    let empresas_antes = linhas(&pool, "empresa", &cols_empresa).await;

    COMPLETO.run(&pool).await.unwrap();

    let versao: i64 = sqlx::query_scalar("SELECT max(version) FROM _sqlx_migrations WHERE success")
        .fetch_one(&pool)
        .await
        .unwrap();
    // As migrações seguintes (0011 em diante) só acrescentam colunas: o que vale aqui continua.
    assert_eq!(Some(versao), COMPLETO.iter().map(|m| m.version).max());

    // As linhas de antes estão todas lá, iguais, nas colunas de antes.
    for (tabela, cols, esperado) in &antes {
        assert_eq!(&linhas(&pool, tabela, cols).await, esperado, "{tabela}");
    }
    assert_eq!(linhas(&pool, "empresa", &cols_empresa).await, empresas_antes);

    // Emitentes e notas em homologação; a numeração foi para `numeracao`.
    let ambientes: Vec<String> = sqlx::query_scalar("SELECT ambiente FROM empresa ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(ambientes, ["homologacao", "homologacao"]);
    let notas: Vec<String> = sqlx::query_scalar("SELECT DISTINCT ambiente FROM nota")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(notas, ["homologacao"]);
    let numeracao: Vec<(i64, String, i64, i64)> = sqlx::query_as(
        "SELECT empresa_id, ambiente, serie, proximo_numero FROM numeracao ORDER BY empresa_id, ambiente",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        numeracao,
        [(1, "homologacao".into(), 1, 1), (2, "homologacao".into(), 3, 42)]
    );
    let cols = colunas(&pool, "empresa").await;
    assert!(!cols.contains(&"serie".to_owned()) && !cols.contains(&"proximo_numero".to_owned()));
    assert!(colunas(&pool, "nota_copia").await.is_empty(), "a cópia foi apagada");

    // Integridade e chaves estrangeiras.
    let violacoes = sqlx::query("PRAGMA foreign_key_check").fetch_all(&pool).await.unwrap();
    assert!(violacoes.is_empty());
    let integridade: String = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(integridade, "ok");
    let indice: Vec<String> =
        sqlx::query_scalar("SELECT name FROM pragma_index_list('nota') WHERE origin = 'c' ORDER BY name")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(indice, ["nota_por_situacao"]);

    // As filhas continuam presas à nota nova.
    let tentativa_orfa = sqlx::query("INSERT INTO tentativa (nota_id, chave, criada_em) VALUES (999, 'x', 'a')")
        .execute(&pool)
        .await;
    assert!(tentativa_orfa.is_err(), "chave estrangeira de tentativa → nota");
    let apagar = sqlx::query("DELETE FROM nota WHERE id = 1").execute(&pool).await;
    assert!(apagar.is_err(), "nota com filhas não pode sumir");
}

/// CA2 (banco) e R2: o mesmo (emitente, série, número) pode existir uma vez em cada ambiente.
#[tokio::test]
async fn mesmo_numero_nos_dois_ambientes() {
    let pool = banco_na_0009().await;
    executar(&pool, &DADOS_0009[..3]).await;
    COMPLETO.run(&pool).await.unwrap();
    let insere = |ambiente: &'static str, chave: &'static str| {
        sqlx::query(
            "INSERT INTO nota (empresa_id, ambiente, serie, numero, situacao, destinatario_nome,
                 valor_total_centavos, emitida_em, chave, formulario, atualizada_em)
             VALUES (1, ?, 1, 1, 'autorizada', 'C', 1, 'e', ?, '{}', 'a')",
        )
        .bind(ambiente)
        .bind(chave)
    };
    insere("homologacao", "a").execute(&pool).await.unwrap();
    insere("producao", "b").execute(&pool).await.unwrap();
    assert!(
        insere("producao", "c").execute(&pool).await.is_err(),
        "único por ambiente"
    );
    assert!(
        insere("outro", "d").execute(&pool).await.is_err(),
        "CHECK do ambiente da nota"
    );

    sqlx::query("UPDATE empresa SET ambiente = 'producao' WHERE id = 1")
        .execute(&pool)
        .await
        .unwrap();
    let invalido = sqlx::query("UPDATE empresa SET ambiente = 'outro' WHERE id = 1")
        .execute(&pool)
        .await;
    assert!(invalido.is_err(), "CHECK do ambiente do emitente");
    let row = sqlx::query("SELECT ambiente FROM empresa WHERE id = 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(row.get::<String, _>(0), "producao");
}

/// ADR 0011: se a reinserção deixasse uma filha sem a nota, o commit falharia e o banco ficaria
/// como estava. Roda a própria migração com uma nota a menos na reinserção.
#[tokio::test]
async fn violacao_adiada_desfaz_a_migracao() {
    let pool = banco_na_0009().await;
    executar(&pool, DADOS_0009).await;
    let cols = colunas(&pool, "nota").await;
    let notas_antes = linhas(&pool, "nota", &cols).await;

    let sql = include_str!("../migrations/0010_ambiente_producao.sql");
    assert_eq!(sql.matches("FROM nota_copia;").count(), 1);
    let sem_a_nota_1 = sql.replace("FROM nota_copia;", "FROM nota_copia WHERE id <> 1;");
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(&sem_a_nota_1).execute(&mut *tx).await.unwrap();
    let commit = tx.commit().await;
    assert!(commit.is_err(), "o commit precisa falhar com a tentativa órfã");

    assert_eq!(colunas(&pool, "nota").await, cols, "nota não foi recriada");
    assert_eq!(linhas(&pool, "nota", &cols).await, notas_antes);
    assert!(colunas(&pool, "numeracao").await.is_empty());
    assert!(colunas(&pool, "empresa").await.contains(&"serie".to_owned()));
}
