//! Migração 0007: o formulário de um item vira uma lista de 1 linha (spec 0004, R6 e CA12).
//!
//! O banco é levado até a 0006 com as migrações do próprio crate, recebe notas no formato antigo e
//! só então roda o migrador completo, como na abertura do cofre de quem já tinha notas.

use std::borrow::Cow;
use std::str::FromStr;

use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions};

static COMPLETO: Migrator = sqlx::migrate!("./migrations");

/// Formulário de um item gravado antes da 0007 e o que a 0007 faz dele. O teste do app
/// (`montagem::tests::formulario_migrado_le_como_lista`) lê o mesmo arquivo migrado: se o SQL mudar
/// a saída, este teste quebra; se o `FormularioEmissao` deixar de ler a saída, quebra o do app.
const UM_ITEM: &str = include_str!("fixtures/formulario-1-item.json");
const MIGRADO: &str = include_str!("fixtures/formulario-migrado.json");

/// Banco em memória com as migrações 0001 a 0006. Sem chaves estrangeiras: as notas de teste não
/// precisam de emitente.
async fn banco_na_0006() -> SqlitePool {
    let opcoes = SqliteConnectOptions::from_str("sqlite::memory:")
        .unwrap()
        .foreign_keys(false);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opcoes)
        .await
        .unwrap();
    let ate_0006 = Migrator {
        migrations: Cow::Owned(COMPLETO.iter().filter(|m| m.version <= 6).cloned().collect()),
        ignore_missing: false,
        locking: COMPLETO.locking,
        no_tx: COMPLETO.no_tx,
    };
    assert_eq!(ate_0006.iter().count(), 6);
    ate_0006.run(&pool).await.unwrap();
    pool
}

async fn inserir_nota(pool: &SqlitePool, numero: i64, formulario: &str) {
    sqlx::query(
        "INSERT INTO nota (empresa_id, serie, numero, situacao, reenviavel, destinatario_nome,
             valor_total_centavos, emitida_em, chave, formulario, atualizada_em)
         VALUES (1, 1, ?, 'rejeitada', 1, 'Cliente', 10000, '2026-12-01T13:00:00Z', ?, ?,
             '2026-12-01T13:00:00Z')",
    )
    .bind(numero)
    .bind(format!("chave-{numero}"))
    .bind(formulario)
    .execute(pool)
    .await
    .unwrap();
}

async fn formulario(pool: &SqlitePool, numero: i64) -> String {
    sqlx::query_scalar("SELECT formulario FROM nota WHERE numero = ?")
        .bind(numero)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn versao_mais_alta(pool: &SqlitePool) -> i64 {
    sqlx::query_scalar("SELECT MAX(version) FROM _sqlx_migrations WHERE success")
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Versão da última migração do crate (a 0007 ou uma posterior, que também roda).
fn ultima_versao() -> i64 {
    COMPLETO.iter().map(|m| m.version).max().unwrap()
}

#[tokio::test]
async fn ca12_formulario_de_um_item_vira_lista() {
    let pool = banco_na_0006().await;
    inserir_nota(&pool, 1, UM_ITEM.trim_end()).await;
    inserir_nota(
        &pool,
        2,
        r#"{"destinatarioId":3,"produtoId":8,"quantidade":"1","precoUnitario":"0,1234","naturezaOperacao":"Venda & <troca>","formaPagamento":"90","consumidorFinal":false}"#,
    )
    .await;

    COMPLETO.run(&pool).await.unwrap();

    assert_eq!(versao_mais_alta(&pool).await, ultima_versao());
    assert_eq!(formulario(&pool, 1).await, MIGRADO.trim_end());
    assert_eq!(
        formulario(&pool, 2).await,
        r#"{"destinatarioId":3,"naturezaOperacao":"Venda & <troca>","formaPagamento":"90","consumidorFinal":false,"itens":[{"produtoId":8,"quantidade":"1","precoUnitario":"0,1234"}]}"#
    );
}

#[tokio::test]
async fn sem_notas_a_migracao_passa() {
    let pool = banco_na_0006().await;
    COMPLETO.run(&pool).await.unwrap();
    assert_eq!(versao_mais_alta(&pool).await, ultima_versao());
}

/// Formulário fora do formato: a migração falha inteira, nenhuma nota é reescrita e a versão 7 não
/// fica registrada (o cofre não abre com versão parcial).
#[tokio::test]
async fn formulario_fora_do_formato_falha_sem_reescrever() {
    for ruim in [
        "{}",
        "não é JSON",
        r#"{"destinatarioId":3,"produtoId":"7","quantidade":"1","precoUnitario":"1,00"}"#,
        r#"{"destinatarioId":3,"produtoId":7,"quantidade":1,"precoUnitario":"1,00"}"#,
        r#"{"destinatarioId":3,"itens":[]}"#,
    ] {
        let pool = banco_na_0006().await;
        let bom = r#"{"destinatarioId":3,"produtoId":7,"quantidade":"1","precoUnitario":"1,00"}"#;
        inserir_nota(&pool, 1, bom).await;
        inserir_nota(&pool, 2, ruim).await;

        assert!(COMPLETO.run(&pool).await.is_err(), "{ruim}");

        assert_eq!(versao_mais_alta(&pool).await, 6, "{ruim}");
        assert_eq!(formulario(&pool, 1).await, bom, "{ruim}");
        assert_eq!(formulario(&pool, 2).await, ruim);
    }
}
