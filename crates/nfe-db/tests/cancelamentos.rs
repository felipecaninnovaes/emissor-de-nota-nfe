//! Cancelamentos no banco: pedido, desfecho, situação "cancelada" derivada e pedido interrompido
//! (spec 0005, R4 a R8, R10 e R11; ADR 0010).

mod comum;

use std::borrow::Cow;
use std::str::FromStr;

use comum::banco_com_empresas;
use nfe_db::Banco;
use nfe_db::cancelamentos::{DesfechoCancelamento, SituacaoCancelamento, TipoXmlCancelamento};
use nfe_db::empresas::Ambiente;
use nfe_db::notas::{DadosTentativa, Desfecho, Situacao};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

const CHAVE_1: &str = "35261211222333000181550010000000011000000011";
const CHAVE_2: &str = "35261211222333000181550010000000021000000022";
const JUSTIFICATIVA: &str = "Nota emitida com o destinatario errado & <teste>";
const EVENTO: &str = "<evento>assinado</evento>";

fn dados(chave: &'static str) -> DadosTentativa<'static> {
    DadosTentativa {
        chave,
        nfe_assinada: "<NFe>assinada</NFe>",
        destinatario_nome: "Cliente",
        valor_total_centavos: 10_000,
        emitida_em: "2026-12-04T10:00:00-03:00",
        formulario: "{}",
    }
}

/// Nota de número `numero` com o desfecho dado.
async fn nota_com(banco: &Banco, empresa: i64, numero: u32, chave: &'static str, desfecho: Desfecho) -> i64 {
    let (nota, tentativa) = banco
        .reservar_numero(empresa, Ambiente::Homologacao, 1, numero, &dados(chave))
        .await
        .unwrap();
    banco
        .registrar_desfecho(nota, tentativa, &[], &desfecho, "nfe_enviada")
        .await
        .unwrap();
    nota
}

fn autorizada(chave: &str) -> Desfecho {
    Desfecho::Autorizada {
        chave: chave.into(),
        protocolo: "135260000000001".into(),
        c_stat: 100,
        x_motivo: "Autorizado o uso da NF-e".into(),
        proc_nfe: "<nfeProc/>".into(),
    }
}

async fn nota_autorizada(banco: &Banco, empresa: i64) -> i64 {
    nota_com(banco, empresa, 1, CHAVE_1, autorizada(CHAVE_1)).await
}

fn registrado() -> DesfechoCancelamento {
    DesfechoCancelamento::Registrado {
        c_stat: 135,
        x_motivo: "Evento registrado e vinculado a NF-e".into(),
        n_prot: "135260000000002".into(),
        dh_reg_evento: Some("2026-12-04T11:00:00-03:00".into()),
        proc_evento: "<procEventoNFe/>".into(),
    }
}

fn rejeitado() -> DesfechoCancelamento {
    DesfechoCancelamento::Rejeitado {
        c_stat: Some(501),
        x_motivo: Some("Rejeicao: Prazo de cancelamento superior ao previsto".into()),
        falha: None,
    }
}

fn incerto() -> DesfechoCancelamento {
    DesfechoCancelamento::Incerto {
        c_stat: None,
        x_motivo: None,
        falha: Some("tempo esgotado".into()),
    }
}

#[tokio::test]
async fn pedido_so_em_nota_autorizada() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let rejeitada = nota_com(
        &banco,
        empresa,
        1,
        CHAVE_1,
        Desfecho::Rejeitada {
            c_stat: Some(225),
            x_motivo: "Rejeição".into(),
            reenviavel: true,
            falha: None,
        },
    )
    .await;
    let erro = banco
        .registrar_pedido_cancelamento(rejeitada, JUSTIFICATIVA, EVENTO)
        .await
        .unwrap_err();
    assert!(erro.to_string().contains("autorizada"), "{erro}");
    assert!(banco.cancelamentos(rejeitada).await.unwrap().is_empty());

    let id = nota_com(&banco, empresa, 2, CHAVE_2, autorizada(CHAVE_2)).await;
    let pedido = banco
        .registrar_pedido_cancelamento(id, JUSTIFICATIVA, EVENTO)
        .await
        .unwrap();
    let c = banco.cancelamento_pendente(id).await.unwrap().unwrap();
    assert_eq!(c.id, pedido);
    assert_eq!(c.situacao, SituacaoCancelamento::Enviando);
    assert_eq!(c.n_seq_evento, 1);
    assert_eq!(c.justificativa, JUSTIFICATIVA);
    // R4: o evento assinado já está gravado.
    assert_eq!(
        banco
            .xml_do_cancelamento(pedido, TipoXmlCancelamento::Evento)
            .await
            .unwrap()
            .as_deref(),
        Some(EVENTO)
    );
}

#[tokio::test]
async fn um_pedido_vivo_por_nota() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let nota = nota_autorizada(&banco, empresa).await;
    banco
        .registrar_pedido_cancelamento(nota, JUSTIFICATIVA, EVENTO)
        .await
        .unwrap();
    let erro = banco
        .registrar_pedido_cancelamento(nota, JUSTIFICATIVA, EVENTO)
        .await
        .unwrap_err();
    assert!(erro.to_string().contains("já tem um pedido"), "{erro}");
    assert_eq!(banco.cancelamentos(nota).await.unwrap().len(), 1);
}

#[tokio::test]
async fn registrado_deriva_cancelada() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let nota = nota_autorizada(&banco, empresa).await;
    let id = banco
        .registrar_pedido_cancelamento(nota, JUSTIFICATIVA, EVENTO)
        .await
        .unwrap();
    let c = banco
        .registrar_desfecho_cancelamento(
            id,
            &[(TipoXmlCancelamento::EnvioRet, "<retEnvEvento/>")],
            &registrado(),
            "nfe_cancelamento_enviado",
        )
        .await
        .unwrap();
    assert_eq!(c.situacao, SituacaoCancelamento::Registrado);
    assert_eq!(c.protocolo.as_deref(), Some("135260000000002"));
    assert_eq!(c.c_stat, Some(135));
    assert_eq!(banco.nota(nota).await.unwrap().situacao, Situacao::Cancelada);
    assert_eq!(
        banco.notas(empresa, Ambiente::Homologacao).await.unwrap()[0].situacao,
        Situacao::Cancelada
    );
    assert!(banco.cancelamento_pendente(nota).await.unwrap().is_none());
    assert_eq!(
        banco
            .xml_do_cancelamento(id, TipoXmlCancelamento::ProcEvento)
            .await
            .unwrap()
            .as_deref(),
        Some("<procEventoNFe/>")
    );
    assert_eq!(
        banco
            .xml_do_cancelamento(id, TipoXmlCancelamento::EnvioRet)
            .await
            .unwrap()
            .as_deref(),
        Some("<retEnvEvento/>")
    );
    // A nota cancelada não aceita outro pedido, e o desfecho não se grava duas vezes.
    assert!(
        banco
            .registrar_pedido_cancelamento(nota, JUSTIFICATIVA, EVENTO)
            .await
            .is_err()
    );
    assert!(
        banco
            .registrar_desfecho_cancelamento(id, &[], &registrado(), "nfe_cancelamento_enviado")
            .await
            .is_err()
    );
}

#[tokio::test]
async fn rejeitado_mantem_autorizada_e_aceita_novo_pedido() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let nota = nota_autorizada(&banco, empresa).await;
    let primeiro = banco
        .registrar_pedido_cancelamento(nota, JUSTIFICATIVA, EVENTO)
        .await
        .unwrap();
    banco
        .registrar_desfecho_cancelamento(primeiro, &[], &rejeitado(), "nfe_cancelamento_enviado")
        .await
        .unwrap();
    assert_eq!(banco.nota(nota).await.unwrap().situacao, Situacao::Autorizada);
    assert!(banco.cancelamento_pendente(nota).await.unwrap().is_none());

    let segundo = banco
        .registrar_pedido_cancelamento(nota, "Outra justificativa valida", EVENTO)
        .await
        .unwrap();
    let historico = banco.cancelamentos(nota).await.unwrap();
    assert_eq!(historico.len(), 2);
    assert_eq!(historico[0].id, primeiro);
    assert_eq!(historico[0].situacao, SituacaoCancelamento::Rejeitado);
    assert_eq!(historico[0].c_stat, Some(501));
    assert_eq!(historico[1].id, segundo);
    assert_eq!(historico[1].n_seq_evento, 1);
}

/// R7: o cancelamento incerto não impede emitir.
#[tokio::test]
async fn incerto_nao_bloqueia_reservar_numero() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let nota = nota_autorizada(&banco, empresa).await;
    let id = banco
        .registrar_pedido_cancelamento(nota, JUSTIFICATIVA, EVENTO)
        .await
        .unwrap();
    banco
        .registrar_desfecho_cancelamento(id, &[], &incerto(), "nfe_cancelamento_enviado")
        .await
        .unwrap();
    assert_eq!(
        banco.cancelamento_pendente(nota).await.unwrap().unwrap().situacao,
        SituacaoCancelamento::Incerto
    );
    assert!(banco.nota_pendente(empresa).await.unwrap().is_none());
    banco
        .reservar_numero(empresa, Ambiente::Homologacao, 1, 2, &dados(CHAVE_2))
        .await
        .unwrap();
    // O incerto ainda recebe o desfecho da consulta.
    let c = banco
        .registrar_desfecho_cancelamento(
            id,
            &[(TipoXmlCancelamento::ConsultaRet, "<retConsSitNFe/>")],
            &registrado(),
            "nfe_cancelamento_consultado",
        )
        .await
        .unwrap();
    assert_eq!(c.situacao, SituacaoCancelamento::Registrado);
}

#[tokio::test]
async fn interrompido_vira_incerto() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let nota = nota_autorizada(&banco, empresa).await;
    banco
        .registrar_pedido_cancelamento(nota, JUSTIFICATIVA, EVENTO)
        .await
        .unwrap();
    assert_eq!(banco.marcar_cancelamentos_interrompidos().await.unwrap(), 1);
    let c = banco.cancelamento_pendente(nota).await.unwrap().unwrap();
    assert_eq!(c.situacao, SituacaoCancelamento::Incerto);
    assert!(c.x_motivo.unwrap().contains("interrompido"));
    assert_eq!(banco.marcar_cancelamentos_interrompidos().await.unwrap(), 0);
    let auditoria = banco.auditoria(5).await.unwrap();
    assert_eq!(auditoria[0].1, "nfe_cancelamento_interrompido");
}

/// R11: a auditoria leva série, número, chave e o resultado, nunca a justificativa nem XML.
#[tokio::test]
async fn auditoria_sem_justificativa_nem_xml() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let nota = nota_autorizada(&banco, empresa).await;
    let id = banco
        .registrar_pedido_cancelamento(nota, JUSTIFICATIVA, EVENTO)
        .await
        .unwrap();
    banco
        .registrar_desfecho_cancelamento(id, &[], &rejeitado(), "nfe_cancelamento_enviado")
        .await
        .unwrap();
    let id = banco
        .registrar_pedido_cancelamento(nota, JUSTIFICATIVA, EVENTO)
        .await
        .unwrap();
    banco
        .registrar_desfecho_cancelamento(id, &[], &incerto(), "nfe_cancelamento_enviado")
        .await
        .unwrap();
    banco
        .registrar_desfecho_cancelamento(id, &[], &registrado(), "nfe_cancelamento_consultado")
        .await
        .unwrap();
    let auditoria = banco.auditoria(20).await.unwrap();
    let do_cancelamento: Vec<_> = auditoria
        .iter()
        .filter(|(_, acao, _, _)| acao.starts_with("nfe_cancelamento"))
        .collect();
    assert_eq!(do_cancelamento.len(), 3);
    assert_eq!(do_cancelamento[0].1, "nfe_cancelamento_consultado");
    for (_, _, empresa_id, detalhe) in &do_cancelamento {
        assert_eq!(*empresa_id, Some(empresa));
        let detalhe = detalhe.as_deref().unwrap();
        assert!(detalhe.contains(CHAVE_1), "{detalhe}");
        assert!(detalhe.contains("número 1"), "{detalhe}");
        assert!(!detalhe.contains("destinatario errado"), "{detalhe}");
        assert!(!detalhe.contains('<'), "{detalhe}");
    }
    assert!(do_cancelamento[0].3.as_deref().unwrap().contains("cStat 135"));
    assert!(do_cancelamento[2].3.as_deref().unwrap().contains("cStat 501"));
}

static COMPLETO: Migrator = sqlx::migrate!("./migrations");

/// A 0008 sobre um banco na 0007 com notas, com as chaves estrangeiras ligadas (como o app abre).
#[tokio::test]
async fn migracao_sobre_a_0007_com_chaves_estrangeiras() {
    let opcoes = SqliteConnectOptions::from_str("sqlite::memory:")
        .unwrap()
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opcoes)
        .await
        .unwrap();
    let ate_0007 = Migrator {
        migrations: Cow::Owned(COMPLETO.iter().filter(|m| m.version <= 7).cloned().collect()),
        ignore_missing: false,
        locking: COMPLETO.locking,
        no_tx: COMPLETO.no_tx,
    };
    ate_0007.run(&pool).await.unwrap();
    for sql in [
        "INSERT INTO pessoa (id, tipo, documento, nome, atualizado_em) VALUES (1, 'cnpj', '11222333000181', 'X', 'a')",
        "INSERT INTO empresa (id, pessoa_id, ie, crt, criado_em) VALUES (1, 1, '1', 1, 'a')",
        "INSERT INTO nota (id, empresa_id, serie, numero, situacao, destinatario_nome, valor_total_centavos,
             emitida_em, chave, formulario, atualizada_em)
         VALUES (1, 1, 1, 1, 'autorizada', 'C', 100, 'a', 'k', '{\"itens\":[]}', 'a')",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    COMPLETO.run(&pool).await.unwrap();
    let versao: i64 = sqlx::query_scalar("SELECT MAX(version) FROM _sqlx_migrations WHERE success")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(versao, COMPLETO.iter().map(|m| m.version).max().unwrap());
    // A chave estrangeira vale: pedido de nota que não existe é recusado.
    let sem_nota = sqlx::query(
        "INSERT INTO cancelamento (nota_id, criado_em, justificativa, situacao, atualizado_em)
         VALUES (999, 'a', 'j', 'enviando', 'a')",
    )
    .execute(&pool)
    .await;
    assert!(sem_nota.is_err());
    sqlx::query(
        "INSERT INTO cancelamento (nota_id, criado_em, justificativa, situacao, atualizado_em)
         VALUES (1, 'a', 'j', 'enviando', 'a')",
    )
    .execute(&pool)
    .await
    .unwrap();
}
