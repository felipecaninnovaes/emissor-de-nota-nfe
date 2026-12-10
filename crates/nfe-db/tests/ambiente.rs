//! Troca de ambiente no banco (spec 0008, R2, R4, R5, R12; CA2, CA5, CA8): pendências em qualquer
//! ambiente, numeração preservada nas trocas, o mesmo número nos dois ambientes e a auditoria na
//! mesma transação.

mod comum;

use comum::banco_com_empresas;
use nfe_db::Banco;
use nfe_db::cancelamentos::DesfechoCancelamento;
use nfe_db::empresas::Ambiente;
use nfe_db::notas::{DadosTentativa, Desfecho};
use nfe_db::numeracao::Numeracao;

fn dados(chave: &'static str) -> DadosTentativa<'static> {
    DadosTentativa {
        chave,
        nfe_assinada: "<NFe>assinada</NFe>",
        destinatario_nome: "Cliente",
        valor_total_centavos: 10_000,
        emitida_em: "2026-12-10T10:00:00-03:00",
        formulario: "{}",
    }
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

async fn emitir(banco: &Banco, empresa: i64, ambiente: Ambiente, chave: &'static str, desfecho: Desfecho) -> i64 {
    let n = banco.numeracao(empresa, ambiente).await.unwrap();
    let (nota, tentativa) = banco
        .reservar_numero(empresa, ambiente, n.serie, n.proximo_numero, &dados(chave))
        .await
        .unwrap();
    banco
        .registrar_desfecho(nota, tentativa, &[], &desfecho, "nfe_enviada")
        .await
        .unwrap();
    nota
}

const PRODUCAO_1: Numeracao = Numeracao {
    serie: 1,
    proximo_numero: 1,
};

async fn ambiente(banco: &Banco, empresa: i64) -> Ambiente {
    banco.empresa(empresa).await.unwrap().ambiente
}

/// CA2: nota 1 da série 1 em homologação e, em Produção, a nota 1 da série 1 também; o próximo
/// número de homologação não muda.
#[tokio::test]
async fn ca2_mesmo_numero_nos_dois_ambientes() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let h = emitir(&banco, empresa, Ambiente::Homologacao, "KH1", autorizada("KH1")).await;
    banco.ativar_producao(empresa, PRODUCAO_1, 107).await.unwrap();
    let p = emitir(&banco, empresa, Ambiente::Producao, "KP1", autorizada("KP1")).await;
    let (nh, np) = (banco.nota(h).await.unwrap(), banco.nota(p).await.unwrap());
    assert_eq!((nh.serie, nh.numero, nh.ambiente), (1, 1, Ambiente::Homologacao));
    assert_eq!((np.serie, np.numero, np.ambiente), (1, 1, Ambiente::Producao));
    assert_eq!(
        banco
            .numeracao(empresa, Ambiente::Homologacao)
            .await
            .unwrap()
            .proximo_numero,
        2
    );
    assert_eq!(
        banco
            .numeracao(empresa, Ambiente::Producao)
            .await
            .unwrap()
            .proximo_numero,
        2
    );
    let auditoria = banco.auditoria(1).await.unwrap();
    assert_eq!(auditoria[0].1, "nfe_enviada");
    assert!(
        auditoria[0]
            .3
            .as_deref()
            .unwrap()
            .starts_with("ambiente producao, série 1, número 1")
    );
}

/// CA4 (banco): a ativação grava a numeração pedida e audita série, número e cStat.
#[tokio::test]
async fn ativacao_grava_numeracao_e_auditoria() {
    let (banco, empresa, outra) = banco_com_empresas().await;
    let pedida = Numeracao {
        serie: 2,
        proximo_numero: 1_501,
    };
    banco.ativar_producao(empresa, pedida, 107).await.unwrap();
    assert_eq!(ambiente(&banco, empresa).await, Ambiente::Producao);
    assert_eq!(
        ambiente(&banco, outra).await,
        Ambiente::Homologacao,
        "só o emitente pedido"
    );
    assert_eq!(banco.numeracao(empresa, Ambiente::Producao).await.unwrap(), pedida);
    let auditoria = banco.auditoria(1).await.unwrap();
    assert_eq!(auditoria[0].1, "producao_ativada");
    assert_eq!(auditoria[0].2, Some(empresa));
    assert_eq!(
        auditoria[0].3.as_deref(),
        Some("série 2, próximo número 1501, status cStat 107")
    );
    // Já em Produção: nova ativação é recusada.
    assert!(banco.ativar_producao(empresa, pedida, 107).await.is_err());
}

/// CA5 (banco): nota, cancelamento ou carta de correção sem resposta, em qualquer ambiente,
/// recusa a ativação e a volta, sem mudar nada.
#[tokio::test]
async fn ca5_envio_sem_resposta_recusa_a_troca() {
    // Nota incerta em homologação.
    let (banco, empresa, _) = banco_com_empresas().await;
    emitir(
        &banco,
        empresa,
        Ambiente::Homologacao,
        "K1",
        Desfecho::Incerta {
            c_stat: None,
            x_motivo: "sem resposta".into(),
            falha: Some("tempo esgotado".into()),
        },
    )
    .await;
    let motivo = banco.envio_sem_resposta(empresa).await.unwrap().unwrap();
    assert!(motivo.contains("série 1, número 1 (Homologação)"), "{motivo}");
    let erro = banco.ativar_producao(empresa, PRODUCAO_1, 107).await.unwrap_err();
    assert!(erro.to_string().contains("sem resposta"), "{erro}");
    assert_eq!(ambiente(&banco, empresa).await, Ambiente::Homologacao);
    assert_eq!(
        banco.numeracao(empresa, Ambiente::Producao).await.unwrap(),
        Numeracao::INICIAL
    );

    // Cancelamento incerto de nota de Produção: recusa voltar.
    let (banco, empresa, _) = banco_com_empresas().await;
    banco.ativar_producao(empresa, PRODUCAO_1, 107).await.unwrap();
    let nota = emitir(&banco, empresa, Ambiente::Producao, "KP", autorizada("KP")).await;
    let pedido = banco
        .registrar_pedido_cancelamento(nota, "Justificativa de teste longa", "<evento/>")
        .await
        .unwrap();
    banco
        .registrar_desfecho_cancelamento(
            pedido,
            &[],
            &DesfechoCancelamento::Incerto {
                c_stat: None,
                x_motivo: None,
                falha: Some("tempo esgotado".into()),
            },
            "nfe_cancelamento_enviado",
        )
        .await
        .unwrap();
    let erro = banco.voltar_homologacao(empresa).await.unwrap_err();
    assert!(
        erro.to_string()
            .contains("o cancelamento da nota série 1, número 1 (Produção)"),
        "{erro}"
    );
    assert_eq!(ambiente(&banco, empresa).await, Ambiente::Producao);
    let auditoria = banco.auditoria(1).await.unwrap();
    assert_eq!(auditoria[0].1, "nfe_cancelamento_enviado");
    assert!(auditoria[0].3.as_deref().unwrap().starts_with("ambiente producao, "));

    // Carta de correção em envio.
    let (banco, empresa, _) = banco_com_empresas().await;
    let nota = emitir(&banco, empresa, Ambiente::Homologacao, "K2", autorizada("K2")).await;
    banco
        .registrar_pedido_carta_correcao(nota, "Correcao de teste", 1, "<evento/>")
        .await
        .unwrap();
    let motivo = banco.envio_sem_resposta(empresa).await.unwrap().unwrap();
    assert!(motivo.contains("a carta de correção"), "{motivo}");
    assert!(banco.ativar_producao(empresa, PRODUCAO_1, 107).await.is_err());
}

/// CA8 (banco) e R5: as trocas preservam a numeração de cada ambiente; a de Produção só sobe e
/// não troca de série depois da primeira nota de Produção.
#[tokio::test]
async fn ca8_trocas_preservam_a_numeracao() {
    let (banco, empresa, _) = banco_com_empresas().await;
    emitir(&banco, empresa, Ambiente::Homologacao, "KH1", autorizada("KH1")).await;
    banco
        .ativar_producao(
            empresa,
            Numeracao {
                serie: 2,
                proximo_numero: 10,
            },
            107,
        )
        .await
        .unwrap();
    emitir(&banco, empresa, Ambiente::Producao, "KP1", autorizada("KP1")).await;
    banco.voltar_homologacao(empresa).await.unwrap();
    assert_eq!(ambiente(&banco, empresa).await, Ambiente::Homologacao);
    let auditoria = banco.auditoria(1).await.unwrap();
    assert_eq!(auditoria[0].1, "homologacao_retomada");
    assert!(banco.voltar_homologacao(empresa).await.is_err(), "já em homologação");

    let producao = banco.numeracao(empresa, Ambiente::Producao).await.unwrap();
    assert_eq!(
        producao,
        Numeracao {
            serie: 2,
            proximo_numero: 11
        }
    );
    assert_eq!(
        banco.numeracao(empresa, Ambiente::Homologacao).await.unwrap(),
        Numeracao {
            serie: 1,
            proximo_numero: 2
        }
    );
    // Reativar abaixo do número guardado ou em outra série é recusado, e nada muda.
    for errada in [
        Numeracao {
            serie: 2,
            proximo_numero: 5,
        },
        Numeracao {
            serie: 3,
            proximo_numero: 11,
        },
    ] {
        assert!(banco.ativar_producao(empresa, errada, 107).await.is_err(), "{errada:?}");
        assert_eq!(ambiente(&banco, empresa).await, Ambiente::Homologacao);
    }
    banco.ativar_producao(empresa, producao, 107).await.unwrap();
    assert_eq!(banco.numeracao(empresa, Ambiente::Producao).await.unwrap(), producao);
}

/// R12: a recusa é auditada com o motivo dado.
#[tokio::test]
async fn recusa_auditada() {
    let (banco, empresa, _) = banco_com_empresas().await;
    banco
        .auditar_recusa_producao(empresa, "status da SEFAZ de Produção: cStat 108")
        .await
        .unwrap();
    let auditoria = banco.auditoria(1).await.unwrap();
    assert_eq!(auditoria[0].1, "producao_recusada");
    assert_eq!(
        auditoria[0].3.as_deref(),
        Some("status da SEFAZ de Produção: cStat 108")
    );
}
