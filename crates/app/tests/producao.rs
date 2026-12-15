//! Roteamento pelo ambiente no app (spec 0008, R2, R6, R7, R9, R11; CA2, CA9, CA10, CA13, CA15): emissão e
//! status no ambiente do emitente, consulta e eventos no ambiente da nota, com a SEFAZ simulada
//! gravando o ambiente pedido, e, com o relógio injetado, a virada para as regras de 2027 e a
//! barreira de 2029 (spec 0012). Nenhum teste fala com
//! a SEFAZ de verdade.

mod comum;

use chrono::{DateTime, Utc};
use comum::*;
use emissor_nfe::emissao::barreira::MENSAGEM_2029;
use emissor_nfe::emissao::montagem::SEM_ALIQUOTAS_DO_SIMPLES;
use emissor_nfe::emissao::montagem::{Esperado, FormularioEmissao};
use emissor_nfe::servicos::{cadastros, cancelamento, carta_correcao, empresas, notas, status};
use nfe_db::Banco;
use nfe_db::empresas::Ambiente;
use nfe_db::notas::{Nota, Situacao};
use nfe_db::numeracao::Numeracao;
use nfe_sefaz::{ErroSefaz, Servico};
use nfe_xml::retornos::exemplos::*;
use nfe_xml::{Esquema, ValidadorXsd};

const XNOME_HOMOLOGACAO: &str = "NF-E EMITIDA EM AMBIENTE DE HOMOLOGACAO - SEM VALOR FISCAL";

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
    emitir_com(c, vec![resposta]).await
}

/// Como [`emitir`], com várias respostas (ex.: recibo e consulta do recibo).
async fn emitir_com(c: &Cenario, respostas: Vec<Result<String, ErroSefaz>>) -> (Nota, SefazSimulada) {
    let r = notas::preparar(&c.estado, c.empresa, formulario(c)).await.unwrap();
    let esperado = Esperado {
        ambiente: r.ambiente,
        serie: r.serie,
        numero: r.numero,
    };
    let sefaz = SefazSimulada::com(respostas);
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
    (nota.valor, sefaz)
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

fn instante(texto: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(texto).unwrap().with_timezone(&Utc)
}

/// 01/01/2027 00:00 em Brasília e o segundo antes (spec 0012, CA1).
const MEIA_NOITE_2027: &str = "2027-01-01T00:00:00-03:00";
const ULTIMO_SEGUNDO_2026: &str = "2026-12-31T23:59:59-03:00";
/// 01/01/2029 00:00 em Brasília e o segundo antes (spec 0012, CA14).
const MEIA_NOITE_2029: &str = "2029-01-01T00:00:00-03:00";
const ULTIMO_SEGUNDO_2028: &str = "2028-12-31T23:59:59-03:00";

fn producao(numero: u32) -> Esperado {
    Esperado {
        ambiente: Ambiente::Producao,
        serie: 1,
        numero,
    }
}

/// O `dhEmi` do lote enviado.
fn dh_emi(lote: &str) -> DateTime<Utc> {
    let inicio = lote.find("<dhEmi>").unwrap() + "<dhEmi>".len();
    let fim = lote[inicio..].find("</dhEmi>").unwrap() + inicio;
    instante(&lote[inicio..fim])
}

async fn certificado_valido_ate(c: &Cenario, momento: &str) {
    let vence = empresas::detalhe(&c.estado, c.empresa).await.unwrap().certificados[0].valido_ate;
    assert!(vence > instante(momento), "certificado de teste vence em {vence}");
}

/// Tira as alíquotas do Simples do emitente.
async fn sem_aliquotas(c: &Cenario) {
    let f = nfe_db::empresas::FormularioEmpresa {
        aliquota_ibs_simples: None,
        aliquota_cbs_simples: None,
        ..formulario_empresa()
    };
    empresas::salvar(&c.estado, Some(c.empresa), f).await.unwrap();
}

/// Revisa e confirma em Produção no instante dado; devolve a revisão, a nota e o lote enviado.
async fn emitir_em(c: &Cenario, numero: u32, momento: &str) -> (Vec<String>, Nota, String) {
    let agora = instante(momento);
    let r = notas::preparar_em(&c.estado, c.empresa, formulario(c), agora)
        .await
        .unwrap();
    let sefaz = SefazSimulada::com(vec![autorizacao()]);
    let nota = notas::confirmar_em(
        &c.estado,
        c.empresa,
        formulario(c),
        producao(numero),
        agora,
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap()
    .valor;
    assert_eq!(nota.situacao, Situacao::Autorizada);
    let lote = sefaz.pedido(0);
    assert_eq!(dh_emi(&lote), agora, "o dhEmi sai do relógio injetado");
    (r.tributos, nota, lote)
}

/// Spec 0012, CA1 e CA10: em Produção, a nota de 31/12/2026 23:59:59 sai com as regras de 2026,
/// mesmo sem as alíquotas do Simples; a de 01/01/2027 00:00 (Brasília) exige as alíquotas e sai com
/// o `gTribSN`.
#[tokio::test]
async fn ca1_virada_de_2027_em_producao() {
    let c = cenario("producao-0012-ca1").await;
    certificado_valido_ate(&c, "2027-01-02T00:00:00-03:00").await;
    ativar(&c, Numeracao::INICIAL).await;
    sem_aliquotas(&c).await;

    let (tributos, _, lote) = emitir_em(&c, 1, ULTIMO_SEGUNDO_2026).await;
    assert!(tributos.contains(&"CBS 0,9%: R$ 0,90".to_owned()), "{tributos:?}");
    assert!(lote.contains("<gIBSCBS>") && !lote.contains("gTribSN") && !lote.contains("cAtivSN"));

    let meia_noite = instante(MEIA_NOITE_2027);
    assert!(
        notas::disponibilidade_em(&c.estado, c.empresa, meia_noite)
            .await
            .unwrap()
            .disponivel,
        "2027 não tem mais barreira"
    );
    let erro = notas::preparar_em(&c.estado, c.empresa, formulario(&c), meia_noite)
        .await
        .unwrap_err();
    assert_eq!(erro, SEM_ALIQUOTAS_DO_SIMPLES);

    empresas::salvar(&c.estado, Some(c.empresa), formulario_empresa())
        .await
        .unwrap();
    let (tributos, _, lote) = emitir_em(&c, 2, MEIA_NOITE_2027).await;
    assert!(
        tributos.contains(&"CBS no Simples (3,25%): R$ 3,25".to_owned()),
        "{tributos:?}"
    );
    assert!(lote.contains("<gTribSN><gIBSSN><pIBSSN>0.5000</pIBSSN><vIBSSN>0.50</vIBSSN></gIBSSN>"));
    assert!(lote.contains("<cAtivSN>01</cAtivSN>") && !lote.contains("<gIBSCBS>"));
    assert!(lote.contains("<tpAmb>1</tpAmb>"));
}

/// Spec 0013, CA19: em Produção, o Regime Normal é recusado em 31/12/2026 23:59:59 de Brasília,
/// sem reservar, e sai em 01/01/2027 00:00 com as regras de 2027.
#[tokio::test]
async fn ca19_virada_do_regime_normal() {
    use emissor_nfe::emissao::montagem::REGIME_NORMAL_SO_EM_2027;
    let c = cenario("producao-0013-ca19").await;
    certificado_valido_ate(&c, "2027-01-02T00:00:00-03:00").await;
    ativar(&c, Numeracao::INICIAL).await;
    regime_normal(&c).await;

    let antes = instante(ULTIMO_SEGUNDO_2026);
    let erro = notas::preparar_em(&c.estado, c.empresa, formulario(&c), antes)
        .await
        .unwrap_err();
    assert_eq!(erro, REGIME_NORMAL_SO_EM_2027);
    let sefaz = SefazSimulada::com(vec![autorizacao()]);
    let erro = notas::confirmar_em(
        &c.estado,
        c.empresa,
        formulario(&c),
        producao(1),
        antes,
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap_err();
    assert_eq!(erro, REGIME_NORMAL_SO_EM_2027);
    assert!(sefaz.pedidos.borrow().is_empty());
    assert_eq!(
        banco(&c).numeracao(c.empresa, Ambiente::Producao).await.unwrap(),
        Numeracao::INICIAL
    );

    let (_, nota, lote) = emitir_em(&c, 1, MEIA_NOITE_2027).await;
    assert_eq!(nota.numero, 1);
    assert!(lote.contains("<CRT>3</CRT>") && lote.contains("<tpAmb>1</tpAmb>"));
    assert!(lote.contains("<ICMS00>") && lote.contains("<gIBSCBS><vBC>82.00</vBC>"));
}

/// Spec 0012, CA3: a rejeitada de Produção de 2026, reenviada em 2027, sai com as regras de 2027 e
/// exige as alíquotas do emitente.
#[tokio::test]
async fn ca3_reenvio_de_2026_em_2027() {
    let c = cenario("producao-0012-ca3").await;
    certificado_valido_ate(&c, "2027-01-02T00:00:00-03:00").await;
    ativar(&c, Numeracao::INICIAL).await;
    sem_aliquotas(&c).await;
    let sefaz = SefazSimulada::com(vec![Ok(ret_envi_rejeicao("629", "Rejeicao: Valor do Produto difere"))]);
    let rejeitada = notas::confirmar_em(
        &c.estado,
        c.empresa,
        formulario(&c),
        producao(1),
        instante(ULTIMO_SEGUNDO_2026),
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap();
    assert_eq!(rejeitada.situacao, Situacao::Rejeitada);
    assert!(sefaz.pedido(0).contains("<gIBSCBS>"));

    let sefaz = SefazSimulada::default();
    let erro = notas::reenviar_em(
        &c.estado,
        c.empresa,
        rejeitada.id,
        formulario(&c),
        instante(MEIA_NOITE_2027),
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap_err();
    assert_eq!(erro, SEM_ALIQUOTAS_DO_SIMPLES);
    assert!(sefaz.pedidos.borrow().is_empty());
    assert_eq!(
        notas::detalhe(&c.estado, rejeitada.id).await.unwrap().tentativas.len(),
        1
    );

    empresas::salvar(&c.estado, Some(c.empresa), formulario_empresa())
        .await
        .unwrap();
    let sefaz = SefazSimulada::com(vec![autorizacao()]);
    let nota = notas::reenviar_em(
        &c.estado,
        c.empresa,
        rejeitada.id,
        formulario(&c),
        instante(MEIA_NOITE_2027),
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap()
    .valor;
    assert_eq!((nota.situacao, nota.numero), (Situacao::Autorizada, 1));
    let lote = sefaz.pedido(0);
    assert!(lote.contains("<gTribSN>") && lote.contains("<cAtivSN>01</cAtivSN>"));
}

/// Spec 0012, CA14: em Produção, 31/12/2028 23:59:59 ainda emite; à 00:00 de 01/01/2029
/// (Brasília), revisar e confirmar são recusados com a mensagem das regras de 2029, sem gravar nem
/// enviar.
#[tokio::test]
async fn ca14_barreira_de_2029_na_emissao() {
    let c = cenario("producao-0012-ca14").await;
    certificado_valido_ate(&c, "2029-01-02T00:00:00-03:00").await;
    ativar(&c, Numeracao::INICIAL).await;
    let meia_noite = instante(MEIA_NOITE_2029);

    let erro = notas::preparar_em(&c.estado, c.empresa, formulario(&c), meia_noite)
        .await
        .unwrap_err();
    assert_eq!(erro, MENSAGEM_2029);
    let d = notas::disponibilidade_em(&c.estado, c.empresa, meia_noite)
        .await
        .unwrap();
    assert!(!d.disponivel);
    assert_eq!(d.motivos, [MENSAGEM_2029]);

    let sefaz = SefazSimulada::com(vec![autorizacao()]);
    let erro = notas::confirmar_em(
        &c.estado,
        c.empresa,
        formulario(&c),
        producao(1),
        meia_noite,
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap_err();
    assert_eq!(erro, MENSAGEM_2029);
    assert!(sefaz.pedidos.borrow().is_empty());
    assert!(sefaz.ambientes.borrow().is_empty());
    assert!(notas::listar(&c.estado, c.empresa, None).await.unwrap().is_empty());
    assert_eq!(
        banco(&c).numeracao(c.empresa, Ambiente::Producao).await.unwrap(),
        Numeracao::INICIAL
    );

    let (_, nota, lote) = emitir_em(&c, 1, ULTIMO_SEGUNDO_2028).await;
    assert_eq!(nota.ambiente, Ambiente::Producao);
    assert!(lote.contains("<gTribSN>"));
}

/// Spec 0012, CA14: o reenvio de uma rejeitada de Produção em 2029 também é recusado.
#[tokio::test]
async fn ca14_barreira_de_2029_no_reenvio() {
    let c = cenario("producao-0012-ca14-reenvio").await;
    certificado_valido_ate(&c, "2029-01-02T00:00:00-03:00").await;
    ativar(&c, Numeracao::INICIAL).await;
    let sefaz = SefazSimulada::com(vec![Ok(ret_envi_rejeicao("629", "Rejeicao: Valor do Produto difere"))]);
    let rejeitada = notas::confirmar_em(
        &c.estado,
        c.empresa,
        formulario(&c),
        producao(1),
        instante(ULTIMO_SEGUNDO_2028),
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap();
    assert_eq!(rejeitada.situacao, Situacao::Rejeitada);

    let sefaz = SefazSimulada::default();
    let erro = notas::reenviar_em(
        &c.estado,
        c.empresa,
        rejeitada.id,
        formulario(&c),
        instante(MEIA_NOITE_2029),
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap_err();
    assert_eq!(erro, MENSAGEM_2029);
    assert!(sefaz.pedidos.borrow().is_empty());
}

/// Spec 0012, CA14: em homologação, 2029 não é barrado.
#[tokio::test]
async fn ca14_homologacao_em_2029_segue() {
    let c = cenario("producao-0012-ca14-homologacao").await;
    certificado_valido_ate(&c, "2029-01-02T00:00:00-03:00").await;
    let meia_noite = instante(MEIA_NOITE_2029);
    assert!(
        notas::disponibilidade_em(&c.estado, c.empresa, meia_noite)
            .await
            .unwrap()
            .disponivel
    );
    notas::preparar_em(&c.estado, c.empresa, formulario(&c), meia_noite)
        .await
        .unwrap();
    let sefaz = SefazSimulada::com(vec![autorizacao()]);
    let nota = notas::confirmar_em(
        &c.estado,
        c.empresa,
        formulario(&c),
        comum::esperado(1),
        meia_noite,
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap();
    assert_eq!(
        (nota.ambiente, nota.situacao),
        (Ambiente::Homologacao, Situacao::Autorizada)
    );
    assert_eq!(dh_emi(&sefaz.pedido(0)), meia_noite);
}

/// Duas notas de Produção com o XSD de verdade (`xmllint`): a primeira cancelada e a segunda com
/// CC-e. Devolve o cenário e os lotes enviados: NF-e, cancelamento e CC-e.
async fn producao_com_xmllint(nome: &str) -> (Cenario, String, String, String) {
    let c = cenario(nome).await;
    let validador = emissor_nfe::xsd::validador(&c.estado.dados).unwrap();
    ativar(&c, Numeracao::INICIAL).await;
    let mut lotes = Vec::new();
    let mut ids = Vec::new();
    for numero in [1, 2] {
        let sefaz = SefazSimulada::com(vec![autorizacao()]);
        let nota = notas::confirmar(
            &c.estado,
            c.empresa,
            formulario(&c),
            producao(numero),
            &validador,
            sefaz.cliente(),
        )
        .await
        .unwrap();
        assert_eq!(
            (nota.ambiente, nota.situacao),
            (Ambiente::Producao, Situacao::Autorizada)
        );
        lotes.push(sefaz.pedido(0));
        ids.push(nota.id);
    }
    let sefaz = SefazSimulada::com(vec![Ok(ret_evento(
        "{CHAVE}",
        "135",
        "Evento registrado e vinculado a NF-e",
        Some("135260000000002"),
    ))]);
    cancelamento::cancelar(
        &c.estado,
        c.empresa,
        ids[0],
        "Nota emitida com o destinatario errado",
        &validador,
        sefaz.cliente(),
    )
    .await
    .unwrap();
    let cancelamento = sefaz.pedido(0);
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
        ids[1],
        "Correcao do endereco de entrega",
        &validador,
        sefaz.cliente(),
    )
    .await
    .unwrap();
    let carta = sefaz.pedido(0);
    for lote in [&lotes[0], &cancelamento, &carta] {
        assert!(lote.contains("<tpAmb>1</tpAmb>") && !lote.contains("<tpAmb>2</tpAmb>"));
    }
    (c, lotes.remove(0), cancelamento, carta)
}

/// CA10: em Produção, o lote da NF-e e os eventos de cancelamento e de CC-e passam no XSD oficial.
#[tokio::test]
#[ignore = "precisa do xmllint no PATH (just test-xml)"]
async fn ca10_producao_valida_no_xsd() {
    let (c, nfe, cancelamento, carta) = producao_com_xmllint("producao-ca10-xsd").await;
    let validador = emissor_nfe::xsd::validador(&c.estado.dados).unwrap();
    validador.validar(&nfe, Esquema::EnviNFe).unwrap();
    validador
        .validar(&cancelamento, Esquema::EnvEventoCancelamento)
        .unwrap();
    validador.validar(&carta, Esquema::EnvEventoCartaCorrecao).unwrap();
}

/// CA10: as assinaturas da NF-e e dos eventos de Produção conferem com o `xmlsec1`.
#[tokio::test]
#[ignore = "precisa do xmllint e do xmlsec1 no PATH (just test-xml)"]
async fn ca10_producao_assinaturas_conferem_xmlsec1() {
    let (c, nfe, cancelamento, carta) = producao_com_xmllint("producao-ca10-xmlsec1").await;
    for (nome, xml, elemento) in [
        ("lote-nfe.xml", &nfe, "infNFe"),
        ("lote-cancelamento.xml", &cancelamento, "infEvento"),
        ("lote-carta.xml", &carta, "infEvento"),
    ] {
        let arquivo = c.estado.dados.join(nome);
        std::fs::write(&arquivo, xml).unwrap();
        let saida = std::process::Command::new("xmlsec1")
            .args(["--verify", "--insecure", "--id-attr:Id"])
            .arg(format!("http://www.portalfiscal.inf.br/nfe:{elemento}"))
            .arg(&arquivo)
            .output()
            .expect("xmlsec1 no PATH");
        assert!(
            saida.status.success(),
            "{nome}: {}",
            String::from_utf8_lossy(&saida.stderr)
        );
    }
}

fn rejeicao_629() -> Result<String, ErroSefaz> {
    Ok(ret_envi_rejeicao("629", "Rejeicao: Valor do Produto difere"))
}

/// Revisão: o reenvio só sai com o emitente no ambiente da nota. Rejeitada em Produção e o emitente
/// de volta em homologação, "Corrigir e reenviar" é recusado sem enviar; reativada a Produção, o
/// reenvio vai à Produção com `tpAmb` 1, na mesma série e número.
#[tokio::test]
async fn reenvio_so_no_ambiente_do_emitente() {
    let c = cenario("producao-reenvio").await;
    ativar(&c, Numeracao::INICIAL).await;
    let (rejeitada, _) = emitir(&c, rejeicao_629()).await;
    assert_eq!(
        (rejeitada.ambiente, rejeitada.situacao),
        (Ambiente::Producao, Situacao::Rejeitada)
    );
    banco(&c).voltar_homologacao(c.empresa).await.unwrap();

    let sefaz = SefazSimulada::com(vec![autorizacao()]);
    let erro = notas::reenviar(
        &c.estado,
        c.empresa,
        rejeitada.id,
        formulario(&c),
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap_err();
    assert!(erro.contains("Produção") && erro.contains("Homologação"), "{erro}");
    assert!(sefaz.pedidos.borrow().is_empty());
    assert!(sefaz.ambientes.borrow().is_empty());
    assert_eq!(
        notas::detalhe(&c.estado, rejeitada.id).await.unwrap().tentativas.len(),
        1
    );

    let guardada = banco(&c).numeracao(c.empresa, Ambiente::Producao).await.unwrap();
    ativar(&c, guardada).await;
    let nota = notas::reenviar(
        &c.estado,
        c.empresa,
        rejeitada.id,
        formulario(&c),
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap();
    assert_eq!(nota.situacao, Situacao::Autorizada);
    assert_eq!((nota.ambiente, nota.serie, nota.numero), (Ambiente::Producao, 1, 1));
    assert_eq!(*sefaz.ambientes.borrow(), [Ambiente::Producao]);
    assert!(sefaz.pedido(0).contains("<tpAmb>1</tpAmb>"));
}

/// R7: o lote em Produção que volta com recibo (103) é consultado na Produção, com `tpAmb` 1.
#[tokio::test]
async fn recibo_em_producao() {
    let c = cenario("producao-recibo").await;
    ativar(&c, Numeracao::INICIAL).await;
    let prot = prot_nfe("{CHAVE}", "100", "Autorizado o uso da NF-e", Some("135260000000001"));
    let (nota, sefaz) = emitir_com(
        &c,
        vec![Ok(ret_envi_recibo("351000000000001")), Ok(ret_cons_reci(&prot))],
    )
    .await;
    assert_eq!(nota.situacao, Situacao::Autorizada);
    assert_eq!(sefaz.servicos(), [Servico::Autorizacao, Servico::RetAutorizacao]);
    let pedido = sefaz.pedido(1);
    assert!(
        pedido.contains("<tpAmb>1</tpAmb>") && !pedido.contains("<tpAmb>2</tpAmb>"),
        "{pedido}"
    );
}

/// CA9 (consultas de evento): o cancelamento e a CC-e incertos de uma nota de Produção são
/// consultados na Produção, com `tpAmb` 1.
#[tokio::test]
async fn consultas_de_evento_no_ambiente_da_nota() {
    let c = cenario("producao-consulta-eventos").await;
    ativar(&c, Numeracao::INICIAL).await;
    let (cancelar, _) = emitir(&c, autorizacao()).await;
    let (corrigir, _) = emitir(&c, autorizacao()).await;
    let incerto = || SefazSimulada::com(vec![Err(ErroSefaz::Incerto("tempo esgotado".into()))]);

    let sefaz = incerto();
    cancelamento::cancelar(
        &c.estado,
        c.empresa,
        cancelar.id,
        "Nota emitida com o destinatario errado",
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap();
    let sefaz = incerto();
    let _ = cancelamento::consultar(&c.estado, c.empresa, cancelar.id, &ValidadorAceita, sefaz.cliente()).await;
    assert_eq!(sefaz.servicos(), [Servico::ConsultaProtocolo]);
    assert_eq!(*sefaz.ambientes.borrow(), [Ambiente::Producao]);
    assert!(sefaz.pedido(0).contains("<tpAmb>1</tpAmb>"));

    let sefaz = incerto();
    carta_correcao::enviar(
        &c.estado,
        c.empresa,
        corrigir.id,
        "Correcao do endereco de entrega",
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap();
    let sefaz = incerto();
    let _ = carta_correcao::consultar(&c.estado, c.empresa, corrigir.id, &ValidadorAceita, sefaz.cliente()).await;
    assert_eq!(sefaz.servicos(), [Servico::ConsultaProtocolo]);
    assert_eq!(*sefaz.ambientes.borrow(), [Ambiente::Producao]);
    assert!(sefaz.pedido(0).contains("<tpAmb>1</tpAmb>"));
}

/// Liga a dispensa do Simples (spec 0015), com ou sem as alíquotas efetivas.
async fn com_dispensa(c: &Cenario, com_aliquotas: bool) {
    let f = nfe_db::empresas::FormularioEmpresa {
        dispensa_ibs_cbs_simples: true,
        ..formulario_empresa()
    };
    let f = if com_aliquotas {
        f
    } else {
        nfe_db::empresas::FormularioEmpresa {
            aliquota_ibs_simples: None,
            aliquota_cbs_simples: None,
            ..f
        }
    };
    empresas::salvar(&c.estado, Some(c.empresa), f).await.unwrap();
}

/// Spec 0015, CA2: em Produção, com a opção ligada, a nota de 31/12/2026 23:59:59 de Brasília sai
/// sem o grupo; a de 01/01/2027 00:00, com o `gTribSN` das regras de 2027.
#[tokio::test]
async fn ca2_dispensa_ate_31_12_em_producao() {
    use emissor_nfe::emissao::montagem::IBS_CBS_NAO_INFORMADO;
    let c = cenario("producao-0015-ca2").await;
    certificado_valido_ate(&c, "2027-01-02T00:00:00-03:00").await;
    ativar(&c, Numeracao::INICIAL).await;
    com_dispensa(&c, true).await;

    let (tributos, _, lote) = emitir_em(&c, 1, ULTIMO_SEGUNDO_2026).await;
    assert!(tributos.contains(&IBS_CBS_NAO_INFORMADO.to_owned()), "{tributos:?}");
    assert!(!lote.contains("IBSCBS") && !lote.contains("cAtivSN"), "{lote}");
    assert!(lote.contains("<tpAmb>1</tpAmb>") && lote.contains("<CRT>1</CRT>"));

    let (tributos, _, lote) = emitir_em(&c, 2, MEIA_NOITE_2027).await;
    assert!(!tributos.contains(&IBS_CBS_NAO_INFORMADO.to_owned()), "{tributos:?}");
    assert!(lote.contains("<gTribSN>") && lote.contains("<cAtivSN>01</cAtivSN>"));
}

/// Spec 0015, CA4: o emitente que passou a CRT 3 com a opção ligada emite como o Regime Normal: em
/// 2026 é recusado, e em 2027 sai com o `gIBSCBS` do regime regular.
#[tokio::test]
async fn ca4_dispensa_sem_efeito_no_crt_3() {
    use emissor_nfe::emissao::montagem::REGIME_NORMAL_SO_EM_2027;
    let c = cenario("producao-0015-ca4").await;
    certificado_valido_ate(&c, "2027-01-02T00:00:00-03:00").await;
    ativar(&c, Numeracao::INICIAL).await;
    regime_normal(&c).await;
    let f = nfe_db::empresas::FormularioEmpresa {
        crt: 3,
        dispensa_ibs_cbs_simples: true,
        ..formulario_empresa()
    };
    let e = empresas::salvar(&c.estado, Some(c.empresa), f).await.unwrap();
    assert!(e.dispensa_ibs_cbs_sn);

    let erro = notas::preparar_em(&c.estado, c.empresa, formulario(&c), instante(ULTIMO_SEGUNDO_2026))
        .await
        .unwrap_err();
    assert_eq!(erro, REGIME_NORMAL_SO_EM_2027);
    let (_, _, lote) = emitir_em(&c, 1, MEIA_NOITE_2027).await;
    assert!(lote.contains("<CRT>3</CRT>") && lote.contains("<gIBSCBS><vBC>82.00</vBC>"));
}

/// Spec 0015, CA9: revisada na dispensa em 31/12/2026 23:59 e confirmada em 01/01/2027 00:00, a
/// nota segue as regras de 2027 e exige as alíquotas efetivas, sem reservar nem enviar.
#[tokio::test]
async fn ca9_dispensa_conferida_na_confirmacao() {
    let c = cenario("producao-0015-ca9").await;
    certificado_valido_ate(&c, "2027-01-02T00:00:00-03:00").await;
    ativar(&c, Numeracao::INICIAL).await;
    com_dispensa(&c, false).await;

    let r = notas::preparar_em(
        &c.estado,
        c.empresa,
        formulario(&c),
        instante("2026-12-31T23:59:00-03:00"),
    )
    .await
    .unwrap();
    assert!(!r.ibs_cbs_informado);
    let sefaz = SefazSimulada::com(vec![autorizacao()]);
    let erro = notas::confirmar_em(
        &c.estado,
        c.empresa,
        formulario(&c),
        producao(r.numero),
        instante(MEIA_NOITE_2027),
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap_err();
    assert_eq!(erro, SEM_ALIQUOTAS_DO_SIMPLES);
    assert!(sefaz.pedidos.borrow().is_empty());
    assert_eq!(
        banco(&c).numeracao(c.empresa, Ambiente::Producao).await.unwrap(),
        Numeracao::INICIAL
    );
}

/// Spec 0015, R3 (casos de borda): a rejeitada sem o grupo em 2026, reenviada em 2027, volta com
/// o `gTribSN`.
#[tokio::test]
async fn reenvio_da_dispensa_em_2027() {
    let c = cenario("producao-0015-reenvio").await;
    certificado_valido_ate(&c, "2027-01-02T00:00:00-03:00").await;
    ativar(&c, Numeracao::INICIAL).await;
    com_dispensa(&c, true).await;
    let sefaz = SefazSimulada::com(vec![Ok(ret_envi_rejeicao("629", "Rejeicao: Valor do Produto difere"))]);
    let rejeitada = notas::confirmar_em(
        &c.estado,
        c.empresa,
        formulario(&c),
        producao(1),
        instante(ULTIMO_SEGUNDO_2026),
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap();
    assert_eq!(rejeitada.situacao, Situacao::Rejeitada);
    assert!(!sefaz.pedido(0).contains("IBSCBS"));

    let sefaz = SefazSimulada::com(vec![autorizacao()]);
    let nota = notas::reenviar_em(
        &c.estado,
        c.empresa,
        rejeitada.id,
        formulario(&c),
        instante(MEIA_NOITE_2027),
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap()
    .valor;
    assert_eq!((nota.situacao, nota.numero), (Situacao::Autorizada, 1));
    assert!(sefaz.pedido(0).contains("<gTribSN>"));
}
