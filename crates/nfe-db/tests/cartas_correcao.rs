//! Cartas de correção no banco: sequência, limite de 20, um pedido pendente por nota, convivência
//! com o cancelamento, pedido interrompido e auditoria (spec 0006, R3 a R8, R10 e R11).

mod comum;

use std::borrow::Cow;
use std::str::FromStr;

use comum::banco_com_empresas;
use nfe_db::Banco;
use nfe_db::cancelamentos::DesfechoCancelamento;
use nfe_db::cartas_correcao::{DesfechoCartaCorrecao, SituacaoCartaCorrecao, TipoXmlCartaCorrecao};
use nfe_db::empresas::Ambiente;
use nfe_db::notas::{DadosTentativa, Desfecho, Situacao};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

const CHAVE_1: &str = "35261211222333000181550010000000011000000011";
const CHAVE_2: &str = "35261211222333000181550010000000021000000022";
const CORRECAO: &str = "Endereco de entrega: Rua Segredo & <Cia>, 10";
const EVENTO: &str = "<evento>assinado</evento>";

fn dados(chave: &'static str) -> DadosTentativa<'static> {
    DadosTentativa {
        chave,
        nfe_assinada: "<NFe>assinada</NFe>",
        destinatario_nome: "Cliente",
        valor_total_centavos: 10_000,
        emitida_em: "2026-12-08T10:00:00-03:00",
        formulario: "{}",
    }
}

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

fn registrado(seq: u8) -> DesfechoCartaCorrecao {
    DesfechoCartaCorrecao::Registrado {
        c_stat: 135,
        x_motivo: "Evento registrado e vinculado a NF-e".into(),
        n_prot: format!("1352600000001{seq:02}"),
        dh_reg_evento: Some("2026-12-08T11:00:00-03:00".into()),
        proc_evento: format!("<procEventoNFe seq=\"{seq}\"/>"),
    }
}

fn rejeitado() -> DesfechoCartaCorrecao {
    DesfechoCartaCorrecao::Rejeitado {
        c_stat: Some(594),
        x_motivo: Some("Rejeicao: O numero de sequencia do evento informado e maior que o permitido".into()),
        falha: None,
    }
}

fn incerto() -> DesfechoCartaCorrecao {
    DesfechoCartaCorrecao::Incerto {
        c_stat: None,
        x_motivo: None,
        falha: Some("tempo esgotado".into()),
    }
}

/// Pede e registra a carta `seq` da nota.
async fn registrar(banco: &Banco, nota: i64, seq: u8) -> i64 {
    let id = banco
        .registrar_pedido_carta_correcao(nota, CORRECAO, seq, EVENTO)
        .await
        .unwrap();
    banco
        .registrar_desfecho_carta_correcao(id, &[], &registrado(seq), "nfe_carta_correcao_enviada")
        .await
        .unwrap();
    id
}

#[tokio::test]
async fn pedido_so_em_nota_autorizada_e_grava_o_evento() {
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
        .registrar_pedido_carta_correcao(rejeitada, CORRECAO, 1, EVENTO)
        .await
        .unwrap_err();
    assert!(erro.to_string().contains("autorizada"), "{erro}");
    assert!(banco.cartas_correcao(rejeitada).await.unwrap().is_empty());

    let nota = nota_com(&banco, empresa, 2, CHAVE_2, autorizada(CHAVE_2)).await;
    let id = banco
        .registrar_pedido_carta_correcao(nota, CORRECAO, 1, EVENTO)
        .await
        .unwrap();
    let c = banco.carta_correcao_pendente(nota).await.unwrap().unwrap();
    assert_eq!(c.id, id);
    assert_eq!(c.situacao, SituacaoCartaCorrecao::Enviando);
    assert_eq!(c.n_seq_evento, 1);
    assert_eq!(c.correcao, CORRECAO);
    // R4: o evento assinado já está gravado.
    assert_eq!(
        banco
            .xml_da_carta_correcao(id, TipoXmlCartaCorrecao::Evento)
            .await
            .unwrap()
            .as_deref(),
        Some(EVENTO)
    );
}

#[tokio::test]
async fn sequencia_e_registradas_mais_um_e_o_rejeitado_nao_conta() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let nota = nota_autorizada(&banco, empresa).await;
    // A primeira tem de ser a 1.
    let erro = banco
        .registrar_pedido_carta_correcao(nota, CORRECAO, 2, EVENTO)
        .await
        .unwrap_err();
    assert!(erro.to_string().contains("a próxima carta de correção é a 1"), "{erro}");

    registrar(&banco, nota, 1).await;
    let rejeitada = banco
        .registrar_pedido_carta_correcao(nota, CORRECAO, 2, EVENTO)
        .await
        .unwrap();
    banco
        .registrar_desfecho_carta_correcao(rejeitada, &[], &rejeitado(), "nfe_carta_correcao_enviada")
        .await
        .unwrap();
    // O rejeitado não conta: a próxima segue sendo a 2.
    let segunda = registrar(&banco, nota, 2).await;

    let historico = banco.cartas_correcao(nota).await.unwrap();
    assert_eq!(
        historico
            .iter()
            .map(|c| (c.n_seq_evento, c.situacao))
            .collect::<Vec<_>>(),
        [
            (1, SituacaoCartaCorrecao::Registrado),
            (2, SituacaoCartaCorrecao::Rejeitado),
            (2, SituacaoCartaCorrecao::Registrado),
        ]
    );
    assert_eq!(historico[1].c_stat, Some(594));
    let registradas = banco.cartas_correcao_registradas(nota).await.unwrap();
    assert_eq!(registradas.len(), 2);
    assert_eq!(registradas[1].id, segunda);
    assert_eq!(registradas[1].protocolo.as_deref(), Some("135260000000102"));
    assert_eq!(
        banco
            .xml_da_carta_correcao(segunda, TipoXmlCartaCorrecao::ProcEvento)
            .await
            .unwrap()
            .as_deref(),
        Some("<procEventoNFe seq=\"2\"/>")
    );
    // R8: a nota segue autorizada, com o selo.
    let n = banco.nota(nota).await.unwrap();
    assert_eq!(n.situacao, Situacao::Autorizada);
    assert!(n.tem_carta_correcao);
}

#[tokio::test]
async fn limite_de_vinte_registradas() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let nota = nota_autorizada(&banco, empresa).await;
    for seq in 1..=20 {
        registrar(&banco, nota, seq).await;
    }
    for seq in [20, 21] {
        let erro = banco
            .registrar_pedido_carta_correcao(nota, CORRECAO, seq, EVENTO)
            .await
            .unwrap_err();
        assert!(erro.to_string().contains("20 cartas"), "{erro}");
    }
    assert_eq!(banco.cartas_correcao(nota).await.unwrap().len(), 20);
}

#[tokio::test]
async fn um_pedido_pendente_por_nota() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let nota = nota_autorizada(&banco, empresa).await;
    let id = banco
        .registrar_pedido_carta_correcao(nota, CORRECAO, 1, EVENTO)
        .await
        .unwrap();
    let erro = banco
        .registrar_pedido_carta_correcao(nota, CORRECAO, 1, EVENTO)
        .await
        .unwrap_err();
    assert!(erro.to_string().contains("sem resposta"), "{erro}");
    banco
        .registrar_desfecho_carta_correcao(id, &[], &incerto(), "nfe_carta_correcao_enviada")
        .await
        .unwrap();
    assert!(
        banco
            .registrar_pedido_carta_correcao(nota, CORRECAO, 1, EVENTO)
            .await
            .is_err()
    );
    // O incerto ainda recebe o desfecho da consulta, e o desfecho não se grava duas vezes.
    let c = banco
        .registrar_desfecho_carta_correcao(
            id,
            &[(TipoXmlCartaCorrecao::ConsultaRet, "<retConsSitNFe/>")],
            &registrado(1),
            "nfe_carta_correcao_consultada",
        )
        .await
        .unwrap();
    assert_eq!(c.situacao, SituacaoCartaCorrecao::Registrado);
    assert!(
        banco
            .registrar_desfecho_carta_correcao(id, &[], &registrado(1), "nfe_carta_correcao_consultada")
            .await
            .is_err()
    );
}

/// R7: carta pendente impede cancelar; cancelamento pendente ou registrado impede a carta; e a
/// emissão de nota nova segue.
#[tokio::test]
async fn carta_e_cancelamento_pendentes_se_excluem() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let nota = nota_autorizada(&banco, empresa).await;
    let carta = banco
        .registrar_pedido_carta_correcao(nota, CORRECAO, 1, EVENTO)
        .await
        .unwrap();
    banco
        .registrar_desfecho_carta_correcao(carta, &[], &incerto(), "nfe_carta_correcao_enviada")
        .await
        .unwrap();
    let erro = banco
        .registrar_pedido_cancelamento(nota, "Justificativa de teste valida", EVENTO)
        .await
        .unwrap_err();
    assert!(erro.to_string().contains("carta de correção sem resposta"), "{erro}");
    assert!(banco.cancelamentos(nota).await.unwrap().is_empty());
    banco
        .reservar_numero(empresa, Ambiente::Homologacao, 1, 2, &dados(CHAVE_2))
        .await
        .unwrap();

    // Resolvida a carta, o cancelamento passa; e com ele pendente, a carta é recusada.
    banco
        .registrar_desfecho_carta_correcao(carta, &[], &registrado(1), "nfe_carta_correcao_consultada")
        .await
        .unwrap();
    let cancelamento = banco
        .registrar_pedido_cancelamento(nota, "Justificativa de teste valida", EVENTO)
        .await
        .unwrap();
    let erro = banco
        .registrar_pedido_carta_correcao(nota, CORRECAO, 2, EVENTO)
        .await
        .unwrap_err();
    assert!(erro.to_string().contains("cancelamento sem resposta"), "{erro}");

    banco
        .registrar_desfecho_cancelamento(
            cancelamento,
            &[],
            &DesfechoCancelamento::Registrado {
                c_stat: 135,
                x_motivo: "Evento registrado".into(),
                n_prot: "135260000000009".into(),
                dh_reg_evento: None,
                proc_evento: "<procEventoNFe/>".into(),
            },
            "nfe_cancelamento_enviado",
        )
        .await
        .unwrap();
    let erro = banco
        .registrar_pedido_carta_correcao(nota, CORRECAO, 2, EVENTO)
        .await
        .unwrap_err();
    assert!(erro.to_string().contains("cancelada"), "{erro}");
    // A cancelada segue com o selo da carta registrada antes.
    let n = banco.nota(nota).await.unwrap();
    assert_eq!(n.situacao, Situacao::Cancelada);
    assert!(n.tem_carta_correcao);
}

#[tokio::test]
async fn interrompida_vira_incerta() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let nota = nota_autorizada(&banco, empresa).await;
    banco
        .registrar_pedido_carta_correcao(nota, CORRECAO, 1, EVENTO)
        .await
        .unwrap();
    assert_eq!(banco.marcar_cartas_correcao_interrompidas().await.unwrap(), 1);
    let c = banco.carta_correcao_pendente(nota).await.unwrap().unwrap();
    assert_eq!(c.situacao, SituacaoCartaCorrecao::Incerto);
    assert!(c.x_motivo.unwrap().contains("interrompido"));
    assert_eq!(banco.marcar_cartas_correcao_interrompidas().await.unwrap(), 0);
    let auditoria = banco.auditoria(5).await.unwrap();
    assert_eq!(auditoria[0].1, "nfe_carta_correcao_interrompida");
    assert!(auditoria[0].3.as_deref().unwrap().contains("nSeqEvento 1"));
}

/// R11: a auditoria leva série, número, chave, sequência e resultado, nunca a correção nem XML.
#[tokio::test]
async fn auditoria_sem_correcao_nem_xml() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let nota = nota_autorizada(&banco, empresa).await;
    let id = banco
        .registrar_pedido_carta_correcao(nota, CORRECAO, 1, EVENTO)
        .await
        .unwrap();
    banco
        .registrar_desfecho_carta_correcao(id, &[], &rejeitado(), "nfe_carta_correcao_enviada")
        .await
        .unwrap();
    let id = banco
        .registrar_pedido_carta_correcao(nota, CORRECAO, 1, EVENTO)
        .await
        .unwrap();
    banco
        .registrar_desfecho_carta_correcao(id, &[], &incerto(), "nfe_carta_correcao_enviada")
        .await
        .unwrap();
    banco
        .registrar_desfecho_carta_correcao(id, &[], &registrado(1), "nfe_carta_correcao_consultada")
        .await
        .unwrap();
    let auditoria = banco.auditoria(20).await.unwrap();
    let da_carta: Vec<_> = auditoria
        .iter()
        .filter(|(_, acao, _, _)| acao.starts_with("nfe_carta_correcao"))
        .collect();
    assert_eq!(da_carta.len(), 3);
    assert_eq!(da_carta[0].1, "nfe_carta_correcao_consultada");
    for (_, _, empresa_id, detalhe) in &da_carta {
        assert_eq!(*empresa_id, Some(empresa));
        let detalhe = detalhe.as_deref().unwrap();
        assert!(detalhe.contains(CHAVE_1), "{detalhe}");
        assert!(detalhe.contains("número 1"), "{detalhe}");
        assert!(detalhe.contains("nSeqEvento 1"), "{detalhe}");
        assert!(!detalhe.contains("Segredo"), "{detalhe}");
        assert!(!detalhe.contains('<'), "{detalhe}");
    }
    assert!(da_carta[0].3.as_deref().unwrap().contains("cStat 135"));
    assert!(da_carta[1].3.as_deref().unwrap().contains("falha: tempo esgotado"));
    assert!(da_carta[2].3.as_deref().unwrap().contains("cStat 594"));
}

static COMPLETO: Migrator = sqlx::migrate!("./migrations");

/// A 0009 sobre um banco na 0008 com nota e cancelamento, com as chaves estrangeiras ligadas.
#[tokio::test]
async fn migracao_sobre_a_0008_com_chaves_estrangeiras() {
    let opcoes = SqliteConnectOptions::from_str("sqlite::memory:")
        .unwrap()
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opcoes)
        .await
        .unwrap();
    let ate_0008 = Migrator {
        migrations: Cow::Owned(COMPLETO.iter().filter(|m| m.version <= 8).cloned().collect()),
        ignore_missing: false,
        locking: COMPLETO.locking,
        no_tx: COMPLETO.no_tx,
    };
    ate_0008.run(&pool).await.unwrap();
    for sql in [
        "INSERT INTO pessoa (id, tipo, documento, nome, atualizado_em) VALUES (1, 'cnpj', '11222333000181', 'X', 'a')",
        "INSERT INTO empresa (id, pessoa_id, ie, crt, criado_em) VALUES (1, 1, '1', 1, 'a')",
        "INSERT INTO nota (id, empresa_id, serie, numero, situacao, destinatario_nome, valor_total_centavos,
             emitida_em, chave, formulario, atualizada_em)
         VALUES (1, 1, 1, 1, 'autorizada', 'C', 100, 'a', 'k', '{\"itens\":[]}', 'a')",
        "INSERT INTO cancelamento (nota_id, criado_em, justificativa, situacao, atualizado_em)
         VALUES (1, 'a', 'j', 'rejeitado', 'a')",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    COMPLETO.run(&pool).await.unwrap();
    let insere = |nota: i64, seq: i64| {
        sqlx::query(
            "INSERT INTO carta_correcao (nota_id, criado_em, n_seq_evento, correcao, situacao, atualizado_em)
             VALUES (?, 'a', ?, 'c', 'enviando', 'a')",
        )
        .bind(nota)
        .bind(seq)
    };
    assert!(insere(999, 1).execute(&pool).await.is_err(), "chave estrangeira");
    assert!(insere(1, 21).execute(&pool).await.is_err(), "nSeqEvento até 20");
    insere(1, 1).execute(&pool).await.unwrap();
    assert!(insere(1, 2).execute(&pool).await.is_err(), "um pendente por nota");
}
