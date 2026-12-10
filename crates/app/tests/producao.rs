//! Roteamento pelo ambiente no app (spec 0008, R2, R6, R7, R11; CA2, CA9, CA10, CA15): emissão e
//! status no ambiente do emitente, consulta e eventos no ambiente da nota, com a SEFAZ simulada
//! gravando o ambiente pedido. Nenhum teste fala com a SEFAZ de verdade.

mod comum;

use comum::*;
use emissor_nfe::emissao::montagem::{Esperado, FormularioEmissao};
use emissor_nfe::servicos::{cadastros, cancelamento, carta_correcao, notas, status};
use nfe_db::Banco;
use nfe_db::empresas::Ambiente;
use nfe_db::notas::{Nota, Situacao};
use nfe_db::numeracao::Numeracao;
use nfe_sefaz::{ErroSefaz, Servico};
use nfe_xml::retornos::exemplos::*;

const XNOME_HOMOLOGACAO: &str = "NF-E EMITIDA EM AMBIENTE DE HOMOLOGACAO - SEM VALOR FISCAL";

fn formulario(c: &Cenario) -> FormularioEmissao {
    FormularioEmissao {
        destinatario_id: c.destinatario,
        itens: vec![linha(c.produto, "2", "50,00")],
        natureza_operacao: "Venda de mercadoria".into(),
        forma_pagamento: "17".into(),
        consumidor_final: true,
    }
}

fn autorizacao() -> Result<String, ErroSefaz> {
    Ok(ret_envi_protocolo(&prot_nfe(
        "{CHAVE}",
        "100",
        "Autorizado o uso da NF-e",
        Some("135260000000001"),
    )))
}

fn banco(c: &Cenario) -> Banco {
    c.estado.sessao().unwrap().banco.clone()
}

async fn ativar(c: &Cenario, numeracao: Numeracao) {
    banco(c).ativar_producao(c.empresa, numeracao, 107).await.unwrap();
}

/// Revisa e confirma no ambiente atual do emitente; devolve a nota e a SEFAZ usada.
async fn emitir(c: &Cenario, resposta: Result<String, ErroSefaz>) -> (Nota, SefazSimulada) {
    let r = notas::preparar(&c.estado, c.empresa, formulario(c)).await.unwrap();
    let esperado = Esperado {
        ambiente: r.ambiente,
        serie: r.serie,
        numero: r.numero,
    };
    let sefaz = SefazSimulada::com(vec![resposta]);
    let nota = notas::confirmar(
        &c.estado,
        c.empresa,
        formulario(c),
        esperado,
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap();
    (nota, sefaz)
}

/// CA2 e CA10: com a nota 1 da série 1 em homologação, a nota 1 da série 1 de Produção é aceita, vai
/// à Produção com `tpAmb` 1 e o nome real do destinatário, e a numeração de homologação não muda.
/// CA15 (serviço): a lista abre no ambiente do emitente e filtra o outro.
#[tokio::test]
async fn ca2_ca10_emissao_em_producao() {
    let c = cenario("producao-ca2").await;
    let (h, sefaz_h) = emitir(&c, autorizacao()).await;
    assert_eq!((h.ambiente, h.serie, h.numero), (Ambiente::Homologacao, 1, 1));
    assert_eq!(*sefaz_h.ambientes.borrow(), [Ambiente::Homologacao]);
    assert!(sefaz_h.pedido(0).contains("<tpAmb>2</tpAmb>"));
    assert!(sefaz_h.pedido(0).contains(XNOME_HOMOLOGACAO));

    ativar(&c, Numeracao::INICIAL).await;
    let revisao = notas::preparar(&c.estado, c.empresa, formulario(&c)).await.unwrap();
    assert_eq!(
        (revisao.ambiente, revisao.serie, revisao.numero),
        (Ambiente::Producao, 1, 1)
    );
    let (p, sefaz_p) = emitir(&c, autorizacao()).await;
    assert_eq!(p.situacao, Situacao::Autorizada);
    assert_eq!((p.ambiente, p.serie, p.numero), (Ambiente::Producao, 1, 1));
    assert_eq!(*sefaz_p.ambientes.borrow(), [Ambiente::Producao]);
    let lote = sefaz_p.pedido(0);
    assert!(lote.contains("<tpAmb>1</tpAmb>"), "{lote}");
    assert!(!lote.contains("<tpAmb>2</tpAmb>"));
    assert!(
        lote.contains("<xNome>Maria &amp; Filhos &lt;Teste&gt;</xNome>"),
        "{lote}"
    );
    assert!(!lote.contains(XNOME_HOMOLOGACAO));

    let b = banco(&c);
    assert_eq!(
        b.numeracao(c.empresa, Ambiente::Homologacao)
            .await
            .unwrap()
            .proximo_numero,
        2
    );
    assert_eq!(
        b.numeracao(c.empresa, Ambiente::Producao).await.unwrap().proximo_numero,
        2
    );
    assert_eq!(
        cadastros::numeracao(&c.estado, c.empresa).await.unwrap().proximo_numero,
        2
    );

    let atuais = notas::listar(&c.estado, c.empresa, None).await.unwrap();
    assert_eq!(atuais.iter().map(|n| n.id).collect::<Vec<_>>(), [p.id]);
    let de_teste = notas::listar(&c.estado, c.empresa, Some(Ambiente::Homologacao))
        .await
        .unwrap();
    assert_eq!(de_teste.iter().map(|n| n.id).collect::<Vec<_>>(), [h.id]);
    assert!(de_teste.iter().all(|n| n.ambiente == Ambiente::Homologacao));
}

/// CA9: com o emitente em Produção, o cancelamento de uma nota de homologação vai à homologação com
/// `tpAmb` 2; de volta em homologação, a CC-e de uma nota de Produção vai à Produção com `tpAmb` 1.
#[tokio::test]
async fn ca9_eventos_no_ambiente_da_nota() {
    let c = cenario("producao-ca9").await;
    let (h, _) = emitir(&c, autorizacao()).await;
    ativar(&c, Numeracao::INICIAL).await;
    let (p, _) = emitir(&c, autorizacao()).await;
    assert_eq!(p.ambiente, Ambiente::Producao);

    let sefaz = SefazSimulada::com(vec![Ok(ret_evento(
        "{CHAVE}",
        "135",
        "Evento registrado e vinculado a NF-e",
        Some("135260000000002"),
    ))]);
    cancelamento::cancelar(
        &c.estado,
        c.empresa,
        h.id,
        "Nota emitida com o destinatario errado",
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap();
    assert_eq!(*sefaz.ambientes.borrow(), [Ambiente::Homologacao]);
    assert_eq!(sefaz.servicos(), [Servico::RecepcaoEvento]);
    assert!(sefaz.pedido(0).contains("<tpAmb>2</tpAmb>"));
    assert!(!sefaz.pedido(0).contains("<tpAmb>1</tpAmb>"));

    banco(&c).voltar_homologacao(c.empresa).await.unwrap();
    let sefaz = SefazSimulada::com(vec![Ok(ret_evento_de(
        "{CHAVE}",
        "110110",
        1,
        "135",
        "Evento registrado e vinculado a NF-e",
        Some("135260000000003"),
    ))]);
    carta_correcao::enviar(
        &c.estado,
        c.empresa,
        p.id,
        "Correcao do endereco de entrega",
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap();
    assert_eq!(*sefaz.ambientes.borrow(), [Ambiente::Producao]);
    assert!(sefaz.pedido(0).contains("<tpAmb>1</tpAmb>"));
    assert!(!sefaz.pedido(0).contains("<tpAmb>2</tpAmb>"));
}

/// CA9 (consulta): a nota incerta de Produção é consultada na Produção, com `tpAmb` 1. (O caso
/// cruzado não acontece: com envio sem resposta o emitente não troca de ambiente, R4.)
#[tokio::test]
async fn consulta_no_ambiente_da_nota() {
    let c = cenario("producao-consulta").await;
    ativar(&c, Numeracao::INICIAL).await;
    let (p, _) = emitir(&c, Err(ErroSefaz::Incerto("tempo esgotado".into()))).await;
    assert_eq!((p.ambiente, p.situacao), (Ambiente::Producao, Situacao::Incerta));
    let sefaz = SefazSimulada::com(vec![Ok(ret_cons_sit(
        "{CHAVE}",
        "100",
        "Autorizado o uso da NF-e",
        &prot_nfe("{CHAVE}", "100", "Autorizado o uso da NF-e", Some("135260000000001")),
    ))]);
    let nota = notas::consultar(&c.estado, c.empresa, p.id, &ValidadorAceita, sefaz.cliente())
        .await
        .unwrap();
    assert_eq!(nota.situacao, Situacao::Autorizada);
    assert_eq!(*sefaz.ambientes.borrow(), [Ambiente::Producao]);
    assert!(sefaz.pedido(0).contains("<tpAmb>1</tpAmb>"));
}

/// Revisada em homologação e confirmada depois da ativação: recusada, sem gravar nem enviar.
#[tokio::test]
async fn revisao_em_homologacao_confirmada_em_producao_e_recusada() {
    let c = cenario("producao-revisao").await;
    let r = notas::preparar(&c.estado, c.empresa, formulario(&c)).await.unwrap();
    assert_eq!(r.ambiente, Ambiente::Homologacao);
    ativar(&c, Numeracao::INICIAL).await;
    let sefaz = SefazSimulada::default();
    let erro = notas::confirmar(
        &c.estado,
        c.empresa,
        formulario(&c),
        Esperado {
            ambiente: r.ambiente,
            serie: r.serie,
            numero: r.numero,
        },
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap_err();
    assert!(erro.contains("o emitente agora está em Produção"), "{erro}");
    assert!(sefaz.pedidos.borrow().is_empty());
    assert!(sefaz.ambientes.borrow().is_empty());
    for ambiente in [Ambiente::Homologacao, Ambiente::Producao] {
        assert!(
            notas::listar(&c.estado, c.empresa, Some(ambiente))
                .await
                .unwrap()
                .is_empty()
        );
    }

    // Mesma série e número, outra série esperada: também recusada.
    let erro = notas::confirmar(
        &c.estado,
        c.empresa,
        formulario(&c),
        Esperado {
            ambiente: Ambiente::Producao,
            serie: 2,
            numero: 1,
        },
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap_err();
    assert!(erro.contains("a numeração mudou desde a revisão"), "{erro}");
    assert!(sefaz.pedidos.borrow().is_empty());
}

/// R6: o "Status da SEFAZ" vai ao ambiente do emitente, e a auditoria registra o ambiente.
#[tokio::test]
async fn status_no_ambiente_do_emitente() {
    let c = cenario("producao-status").await;
    ativar(&c, Numeracao::INICIAL).await;
    let sefaz = SefazSimulada::com(vec![Ok(ret_status("107", "Servico em Operacao"))]);
    status::consultar(&c.estado, c.empresa, sefaz.cliente()).await.unwrap();
    assert_eq!(*sefaz.ambientes.borrow(), [Ambiente::Producao]);
    assert!(sefaz.pedido(0).contains("<tpAmb>1</tpAmb>"));
    let auditoria = banco(&c).auditoria(1).await.unwrap();
    assert_eq!(auditoria[0].1, "status_consultado");
    assert_eq!(auditoria[0].3.as_deref(), Some("ambiente producao; cStat 107; tMed 1"));
}
