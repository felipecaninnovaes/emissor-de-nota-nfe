//! Ativar a Produção e voltar para Homologação (spec 0008, R3, R4, R5, R12; CA3 a CA8), com a
//! SEFAZ simulada. Nenhum teste fala com a SEFAZ de verdade.

mod comum;

use chrono::{DateTime, Duration, Utc};
use comum::*;
use emissor_nfe::emissao::montagem::{Esperado, FormularioEmissao};
use emissor_nfe::servicos::{ambiente, empresas, notas};
use nfe_db::Banco;
use nfe_db::empresas::Ambiente;
use nfe_db::notas::{Nota, Situacao};
use nfe_db::numeracao::Numeracao;
use nfe_sefaz::{ErroSefaz, Servico};
use nfe_xml::retornos::exemplos::*;

/// O CNPJ do emitente do cenário, como o usuário digitaria.
const CNPJ: &str = "11.222.333/0001-81";

fn formulario(c: &Cenario) -> FormularioEmissao {
    FormularioEmissao {
        destinatario_id: c.destinatario,
        itens: vec![linha(c.produto, "2", "50,00")],
        natureza_operacao: "Venda de mercadoria".into(),
        forma_pagamento: "17".into(),
        consumidor_final: true,
        informacoes_complementares: String::new(),
    }
}

fn banco(c: &Cenario) -> Banco {
    c.estado.sessao().unwrap().banco.clone()
}

fn status_107() -> Result<String, ErroSefaz> {
    Ok(ret_status("107", "Servico em Operacao"))
}

fn autorizacao() -> Result<String, ErroSefaz> {
    Ok(ret_envi_protocolo(&prot_nfe(
        "{CHAVE}",
        "100",
        "Autorizado o uso da NF-e",
        Some("135260000000001"),
    )))
}

async fn ambiente_de(c: &Cenario) -> Ambiente {
    banco(c).empresa(c.empresa).await.unwrap().ambiente
}

/// Última linha da auditoria: ação e detalhe.
async fn ultima_auditoria(c: &Cenario) -> (String, Option<String>) {
    let linha = banco(c).auditoria(1).await.unwrap().remove(0);
    (linha.1, linha.3)
}

async fn ativar(c: &Cenario, cnpj: &str, numeracao: Numeracao, sefaz: &SefazSimulada) -> Result<Ambiente, String> {
    ambiente::ativar_producao(&c.estado, c.empresa, cnpj, numeracao, sefaz.cliente())
        .await
        .map(|e| e.ambiente)
}

/// Revisa e confirma no ambiente atual do emitente.
async fn emitir(c: &Cenario, resposta: Result<String, ErroSefaz>) -> Nota {
    let r = notas::preparar(&c.estado, c.empresa, formulario(c)).await.unwrap();
    let sefaz = SefazSimulada::com(vec![resposta]);
    notas::confirmar(
        &c.estado,
        c.empresa,
        formulario(c),
        Esperado {
            ambiente: r.ambiente,
            serie: r.serie,
            numero: r.numero,
        },
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap()
    .valor
}

/// Recusada antes da SEFAZ: nada foi pedido, o emitente segue em homologação e a recusa está na
/// auditoria com o motivo.
async fn recusada_sem_consultar(c: &Cenario, sefaz: &SefazSimulada, motivo: &str) {
    assert!(sefaz.pedidos.borrow().is_empty());
    assert!(sefaz.ambientes.borrow().is_empty());
    assert_eq!(ambiente_de(c).await, Ambiente::Homologacao);
    let (acao, detalhe) = ultima_auditoria(c).await;
    assert_eq!(acao, "producao_recusada");
    let detalhe = detalhe.unwrap();
    assert!(detalhe.contains(motivo), "{detalhe}");
}

/// CA3: CNPJ diferente ou vazio não ativa e a auditoria não guarda o que foi digitado; com
/// pontuação ou sem, segue para as pré-condições e ativa.
#[tokio::test]
async fn ca3_confirmacao_pelo_cnpj() {
    let c = cenario("ambiente-ca3").await;
    for digitado in ["11.222.333/0001-82", "", "   "] {
        let sefaz = SefazSimulada::com(vec![status_107()]);
        let erro = ativar(&c, digitado, Numeracao::INICIAL, &sefaz).await.unwrap_err();
        assert!(erro.contains("não confere"), "{erro}");
        recusada_sem_consultar(&c, &sefaz, "CNPJ de confirmação não confere").await;
    }
    let auditoria = banco(&c).auditoria(10).await.unwrap();
    assert!(
        auditoria
            .iter()
            .all(|l| !l.3.as_deref().unwrap_or("").contains("0001-82")),
        "o CNPJ digitado não vai para a auditoria"
    );

    let sefaz = SefazSimulada::com(vec![status_107()]);
    assert_eq!(
        ativar(&c, "11222333000181", Numeracao::INICIAL, &sefaz).await,
        Ok(Ambiente::Producao)
    );
}

/// CA4: série 2 e número 1.501 fazem a primeira nota de Produção ser a 1.501 da série 2; série ou
/// número fora da faixa são recusados antes de consultar a SEFAZ.
#[tokio::test]
async fn ca4_numeracao_de_producao() {
    let c = cenario("ambiente-ca4").await;
    for errada in [
        Numeracao {
            serie: 890,
            proximo_numero: 1,
        },
        Numeracao {
            serie: 1,
            proximo_numero: 0,
        },
        Numeracao {
            serie: 1,
            proximo_numero: 1_000_000_000,
        },
    ] {
        let sefaz = SefazSimulada::com(vec![status_107()]);
        assert!(ativar(&c, CNPJ, errada, &sefaz).await.is_err(), "{errada:?}");
        recusada_sem_consultar(&c, &sefaz, "numeração de Produção recusada").await;
    }

    let pedida = Numeracao {
        serie: 2,
        proximo_numero: 1_501,
    };
    let sefaz = SefazSimulada::com(vec![status_107()]);
    assert_eq!(ativar(&c, CNPJ, pedida, &sefaz).await, Ok(Ambiente::Producao));
    let nota = emitir(&c, autorizacao()).await;
    assert_eq!((nota.ambiente, nota.serie, nota.numero), (Ambiente::Producao, 2, 1_501));
}

/// CA5: com uma nota incerta em homologação, a ativação é recusada sem consultar; com uma nota
/// incerta em Produção, a volta é recusada. (Cancelamento e CC-e pendentes: `nfe-db/tests/ambiente.rs`.)
#[tokio::test]
async fn ca5_envio_sem_resposta() {
    let c = cenario("ambiente-ca5").await;
    let incerta = emitir(&c, Err(ErroSefaz::Incerto("tempo esgotado".into()))).await;
    assert_eq!(incerta.situacao, Situacao::Incerta);
    let preparo = ambiente::preparar_ativacao(&c.estado, c.empresa).await.unwrap();
    assert!(preparo.pendencia.unwrap().contains("sem resposta"));
    let sefaz = SefazSimulada::com(vec![status_107()]);
    let erro = ativar(&c, CNPJ, Numeracao::INICIAL, &sefaz).await.unwrap_err();
    assert!(erro.contains("série 1, número 1 (Homologação)"), "{erro}");
    recusada_sem_consultar(&c, &sefaz, "sem resposta da SEFAZ").await;

    let c = cenario("ambiente-ca5-volta").await;
    let sefaz = SefazSimulada::com(vec![status_107()]);
    ativar(&c, CNPJ, Numeracao::INICIAL, &sefaz).await.unwrap();
    emitir(&c, Err(ErroSefaz::Incerto("tempo esgotado".into()))).await;
    let erro = ambiente::voltar_homologacao(&c.estado, c.empresa).await.unwrap_err();
    assert!(erro.contains("(Produção)"), "{erro}");
    assert_eq!(ambiente_de(&c).await, Ambiente::Producao);
}

/// CA6: sem certificado ativo, com o certificado vencido ou sem responsável técnico, a ativação é
/// recusada sem consultar a SEFAZ.
#[tokio::test]
async fn ca6_precondicoes() {
    let c = cenario_com("ambiente-ca6-sem-cert", false, true).await;
    let sefaz = SefazSimulada::com(vec![status_107()]);
    let erro = ativar(&c, CNPJ, Numeracao::INICIAL, &sefaz).await.unwrap_err();
    assert!(erro.contains("sem certificado ativo"), "{erro}");
    recusada_sem_consultar(&c, &sefaz, "sem certificado ativo").await;

    let c = cenario_com("ambiente-ca6-sem-resp", true, false).await;
    let sefaz = SefazSimulada::com(vec![status_107()]);
    let erro = ativar(&c, CNPJ, Numeracao::INICIAL, &sefaz).await.unwrap_err();
    assert!(erro.contains("responsável técnico"), "{erro}");
    recusada_sem_consultar(&c, &sefaz, "responsável técnico não cadastrado").await;

    let c = cenario("ambiente-ca6-vencido").await;
    let vence: DateTime<Utc> = empresas::detalhe(&c.estado, c.empresa).await.unwrap().certificados[0].valido_ate;
    let sefaz = SefazSimulada::com(vec![status_107()]);
    let erro = ambiente::ativar_producao_em(
        &c.estado,
        c.empresa,
        CNPJ,
        Numeracao::INICIAL,
        vence + Duration::days(1),
        sefaz.cliente(),
    )
    .await
    .unwrap_err();
    assert!(erro.contains("vencido"), "{erro}");
    recusada_sem_consultar(&c, &sefaz, "vencido").await;
}

/// CA7: o status vai à Produção com `tpAmb` 1; com 107 ativa e audita série, número e cStat; com
/// 108 ou sem conexão, recusa com o motivo e o emitente segue em homologação.
#[tokio::test]
async fn ca7_status_da_producao() {
    let c = cenario("ambiente-ca7").await;
    let sefaz = SefazSimulada::com(vec![Ok(ret_status("108", "Servico Paralisado Momentaneamente"))]);
    let erro = ativar(&c, CNPJ, Numeracao::INICIAL, &sefaz).await.unwrap_err();
    assert!(erro.contains("cStat 108") && erro.contains("Paralisado"), "{erro}");
    assert_eq!(*sefaz.ambientes.borrow(), [Ambiente::Producao]);
    assert_eq!(ambiente_de(&c).await, Ambiente::Homologacao);
    assert_eq!(
        ultima_auditoria(&c).await,
        (
            "producao_recusada".into(),
            Some("status da SEFAZ de Produção: cStat 108 (Servico Paralisado Momentaneamente)".into())
        )
    );

    let sefaz = SefazSimulada::com(vec![Err(ErroSefaz::SemConexao("dns".into()))]);
    let erro = ativar(&c, CNPJ, Numeracao::INICIAL, &sefaz).await.unwrap_err();
    assert!(erro.contains("não respondeu"), "{erro}");
    assert_eq!(ambiente_de(&c).await, Ambiente::Homologacao);
    assert_eq!(
        ultima_auditoria(&c).await,
        (
            "producao_recusada".into(),
            Some("status da SEFAZ de Produção: falha: sem conexão".into())
        )
    );

    let sefaz = SefazSimulada::com(vec![status_107()]);
    assert_eq!(
        ativar(&c, CNPJ, Numeracao::INICIAL, &sefaz).await,
        Ok(Ambiente::Producao)
    );
    assert_eq!(*sefaz.ambientes.borrow(), [Ambiente::Producao]);
    assert_eq!(sefaz.servicos(), [Servico::StatusServico]);
    assert!(sefaz.pedido(0).contains("<tpAmb>1</tpAmb>"));
    assert_eq!(
        ultima_auditoria(&c).await,
        (
            "producao_ativada".into(),
            Some("série 1, próximo número 1, status cStat 107".into())
        )
    );
    assert!(
        ambiente::preparar_ativacao(&c.estado, c.empresa).await.is_err(),
        "já em Produção"
    );
}

/// CA8: voltar para homologação e ativar de novo preserva a numeração de cada ambiente, e o
/// diálogo mostra a de Produção guardada.
#[tokio::test]
async fn ca8_trocas_preservam_a_numeracao() {
    let c = cenario("ambiente-ca8").await;
    emitir(&c, autorizacao()).await;
    let preparo = ambiente::preparar_ativacao(&c.estado, c.empresa).await.unwrap();
    assert_eq!(preparo.numeracao, Numeracao::INICIAL);
    assert_eq!(preparo.cnpj, CNPJ);
    assert_eq!(preparo.pendencia, None);
    let sefaz = SefazSimulada::com(vec![status_107()]);
    ativar(&c, CNPJ, Numeracao::INICIAL, &sefaz).await.unwrap();
    emitir(&c, autorizacao()).await;

    let empresa = ambiente::voltar_homologacao(&c.estado, c.empresa).await.unwrap();
    assert_eq!(empresa.ambiente, Ambiente::Homologacao);
    assert_eq!(ultima_auditoria(&c).await.0, "homologacao_retomada");
    assert!(ambiente::voltar_homologacao(&c.estado, c.empresa).await.is_err());
    assert_eq!(
        notas::preparar(&c.estado, c.empresa, formulario(&c))
            .await
            .unwrap()
            .numero,
        2
    );

    let preparo = ambiente::preparar_ativacao(&c.estado, c.empresa).await.unwrap();
    let guardada = Numeracao {
        serie: 1,
        proximo_numero: 2,
    };
    assert_eq!(preparo.numeracao, guardada);
    let sefaz = SefazSimulada::com(vec![status_107()]);
    ativar(&c, CNPJ, preparo.numeracao, &sefaz).await.unwrap();
    let r = notas::preparar(&c.estado, c.empresa, formulario(&c)).await.unwrap();
    assert_eq!((r.ambiente, r.serie, r.numero), (Ambiente::Producao, 1, 2));
}

/// Com uma emissão em andamento, a ativação e a volta são recusadas sem consultar a SEFAZ.
#[tokio::test]
async fn troca_espera_a_operacao_em_andamento() {
    let c = cenario("ambiente-concorrencia").await;
    let (liberar, portao) = tokio::sync::oneshot::channel();
    let sefaz = SefazSimulada::com(vec![autorizacao()]);
    *sefaz.portao.borrow_mut() = Some(portao);
    let primeira = notas::confirmar(
        &c.estado,
        c.empresa,
        formulario(&c),
        comum::esperado(1),
        &ValidadorAceita,
        sefaz.cliente(),
    );
    let outras = async {
        while sefaz.pedidos.borrow().is_empty() {
            tokio::task::yield_now().await;
        }
        let outra = SefazSimulada::com(vec![status_107()]);
        let ativacao = ativar(&c, CNPJ, Numeracao::INICIAL, &outra).await;
        let volta = ambiente::voltar_homologacao(&c.estado, c.empresa).await;
        let _ = liberar.send(());
        assert!(outra.pedidos.borrow().is_empty());
        (ativacao, volta)
    };
    let (nota, (ativacao, volta)) = tokio::join!(primeira, outras);
    assert_eq!(nota.unwrap().situacao, Situacao::Autorizada);
    assert!(ativacao.unwrap_err().contains("em andamento"));
    assert!(volta.unwrap_err().contains("em andamento"));
    assert_eq!(ambiente_de(&c).await, Ambiente::Homologacao);
}
