//! Carta de correção no app com SEFAZ simulada, sem janela (spec 0006, R1 a R7 e R10; CA1 a CA12
//! e CA15; CA4 e CA7 com o `xmllint` e o `xmlsec1`).

mod comum;

use chrono::Duration;
use comum::*;
use emissor_nfe::emissao::montagem::FormularioEmissao;
use emissor_nfe::servicos::{cancelamento, carta_correcao, cofre, empresas, notas, status};
use nfe_db::cancelamentos::SituacaoCancelamento;
use nfe_db::cartas_correcao::{CartaCorrecao, DesfechoCartaCorrecao, SituacaoCartaCorrecao, TipoXmlCartaCorrecao};
use nfe_db::notas::{Nota, Situacao};
use nfe_sefaz::{ErroSefaz, Servico};
use nfe_xml::retornos::exemplos::*;
use nfe_xml::{Esquema, ValidadorXsd, X_COND_USO, Xmllint};

const CORRECAO: &str = "Endereco de entrega: Rua das Flores & <Cia>, 10";
const JUSTIFICATIVA: &str = "Nota emitida com o destinatario errado";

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

fn protocolo(c_stat: &str, x_motivo: &str) -> String {
    ret_envi_protocolo(&prot_nfe("{CHAVE}", c_stat, x_motivo, Some("135260000000001")))
}

async fn emitir(c: &Cenario, resposta: Result<String, ErroSefaz>) -> Nota {
    let sefaz = SefazSimulada::com(vec![resposta]);
    let n = emissor_nfe::servicos::cadastros::numeracao(&c.estado, c.empresa)
        .await
        .unwrap()
        .proximo_numero;
    notas::confirmar(
        &c.estado,
        c.empresa,
        formulario(c),
        comum::esperado(n),
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap()
    .valor
}

async fn autorizada(c: &Cenario) -> Nota {
    let nota = emitir(c, Ok(protocolo("100", "Autorizado o uso da NF-e"))).await;
    assert_eq!(nota.situacao, Situacao::Autorizada);
    nota
}

/// `retEnvEvento` da carta `seq`, com protocolo quando registrada.
fn ret_carta(seq: u8, c_stat: &str, x_motivo: &str) -> Result<String, ErroSefaz> {
    let prot = (matches!(c_stat, "135" | "136")).then_some("135260000000003");
    Ok(ret_evento_de("{CHAVE}", "110110", seq, c_stat, x_motivo, prot))
}

async fn enviar_com(c: &Cenario, nota: &Nota, correcao: &str, sefaz: &SefazSimulada) -> Result<CartaCorrecao, String> {
    carta_correcao::enviar(&c.estado, c.empresa, nota.id, correcao, &ValidadorAceita, |_, _| {
        Ok(sefaz)
    })
    .await
    .map(|r| r.valor)
}

async fn enviar(c: &Cenario, nota: &Nota, resposta: Result<String, ErroSefaz>) -> (CartaCorrecao, SefazSimulada) {
    let sefaz = SefazSimulada::com(vec![resposta]);
    let r = enviar_com(c, nota, CORRECAO, &sefaz).await.unwrap();
    (r, sefaz)
}

async fn consultar(c: &Cenario, nota: &Nota, sefaz: &SefazSimulada) -> Result<CartaCorrecao, String> {
    carta_correcao::consultar(&c.estado, c.empresa, nota.id, &ValidadorAceita, |_, _| Ok(sefaz))
        .await
        .map(|r| r.valor)
}

/// O evento enviado no primeiro pedido da SEFAZ simulada.
fn enviado(sefaz: &SefazSimulada) -> String {
    let lote = sefaz.pedidos.borrow()[0].1.clone();
    lote[lote.find("<evento").unwrap()..lote.find("</envEvento>").unwrap()].to_owned()
}

/// CA1: denegada, rejeitada, incerta, cancelada, autorizada com cancelamento incerto e autorizada
/// com 20 cartas registradas não oferecem "Carta de correção", e o serviço recusa sem gravar nem
/// enviar.
#[tokio::test]
async fn ca1_so_a_autorizada_sem_pendencia_e_abaixo_de_20() {
    let c = cenario("cce-ca1").await;
    let banco = c.estado.sessao().unwrap().banco;
    let denegada = emitir(&c, Ok(protocolo("302", "Uso Denegado"))).await;
    let rejeitada = emitir(&c, Ok(protocolo("225", "Rejeicao: Falha no Schema XML"))).await;

    let cancelada = autorizada(&c).await;
    let s = SefazSimulada::com(vec![Ok(ret_evento(
        "{CHAVE}",
        "135",
        "Evento registrado",
        Some("135260000000002"),
    ))]);
    cancelamento::cancelar(
        &c.estado,
        c.empresa,
        cancelada.id,
        JUSTIFICATIVA,
        &ValidadorAceita,
        |_, _| Ok(&s),
    )
    .await
    .unwrap();
    let com_cancelamento_incerto = autorizada(&c).await;
    let s = SefazSimulada::com(vec![Err(ErroSefaz::Incerto("tempo esgotado".into()))]);
    let r = cancelamento::cancelar(
        &c.estado,
        c.empresa,
        com_cancelamento_incerto.id,
        JUSTIFICATIVA,
        &ValidadorAceita,
        |_, _| Ok(&s),
    )
    .await
    .unwrap();
    assert_eq!(r.situacao, SituacaoCancelamento::Incerto);
    let com_20 = autorizada(&c).await;
    for seq in 1..=20 {
        let id = banco
            .registrar_pedido_carta_correcao(com_20.id, CORRECAO, seq, "<evento/>")
            .await
            .unwrap();
        banco
            .registrar_desfecho_carta_correcao(
                id,
                &[],
                &DesfechoCartaCorrecao::Registrado {
                    c_stat: 135,
                    x_motivo: "Evento registrado".into(),
                    n_prot: "135260000000003".into(),
                    dh_reg_evento: None,
                    proc_evento: "<procEventoNFe/>".into(),
                },
                "nfe_carta_correcao_enviada",
            )
            .await
            .unwrap();
    }

    // A autorizada sem pendência, que oferece a ação no fim.
    let livre = autorizada(&c).await;
    // A incerta por último: ela bloqueia a emissão de outras notas do emitente.
    let incerta = emitir(&c, Err(ErroSefaz::Incerto("tempo esgotado".into()))).await;
    assert_eq!(incerta.situacao, Situacao::Incerta);

    for nota in [
        &denegada,
        &rejeitada,
        &incerta,
        &cancelada,
        &com_cancelamento_incerto,
        &com_20,
    ] {
        let d = notas::detalhe(&c.estado, nota.id).await.unwrap();
        assert!(!d.pode_corrigir, "{}", nota.numero);
        assert!(carta_correcao::preparar(&c.estado, c.empresa, nota.id).await.is_err());
        let antes = banco.cartas_correcao(nota.id).await.unwrap().len();
        let sefaz = SefazSimulada::default();
        let erro = enviar_com(&c, nota, CORRECAO, &sefaz).await.unwrap_err();
        assert!(sefaz.pedidos.borrow().is_empty(), "{erro}");
        assert_eq!(banco.cartas_correcao(nota.id).await.unwrap().len(), antes);
    }
    let erro = enviar_com(&c, &com_20, CORRECAO, &SefazSimulada::default())
        .await
        .unwrap_err();
    assert!(erro.contains("20 cartas"), "{erro}");
    // A autorizada sem pendência oferece a ação.
    assert!(notas::detalhe(&c.estado, livre.id).await.unwrap().pode_corrigir);
}

/// CA2: 14 úteis (com ou sem espaços nas pontas), 1001, quebra de linha ou caractere fora do XSD
/// são recusados antes de gravar; 15 e 1000, e `&` e `<`, são aceitos e saem escapados.
#[tokio::test]
async fn ca2_correcao_de_15_a_1000() {
    let c = cenario("cce-ca2").await;
    let nota = autorizada(&c).await;
    let banco = c.estado.sessao().unwrap().banco;
    for ruim in [
        "a".repeat(14),
        format!("  {}  ", "a".repeat(14)),
        "a".repeat(1001),
        "Endereco de entrega\nRua A, 10".into(),
        "Endereco de entrega: \u{201C}Rua A\u{201D}".into(),
    ] {
        let sefaz = SefazSimulada::default();
        let erro = enviar_com(&c, &nota, &ruim, &sefaz).await.unwrap_err();
        assert!(erro.contains("correção inválida"), "{erro}");
        assert!(sefaz.pedidos.borrow().is_empty());
        assert!(banco.cartas_correcao(nota.id).await.unwrap().is_empty());
    }
    let sefaz = SefazSimulada::com(vec![ret_carta(1, "135", "Evento registrado")]);
    let r = enviar_com(&c, &nota, &format!(" {} ", "a".repeat(15)), &sefaz)
        .await
        .unwrap();
    assert_eq!(r.correcao, "a".repeat(15));
    let sefaz = SefazSimulada::com(vec![ret_carta(2, "135", "Evento registrado")]);
    let r = enviar_com(&c, &nota, &"b".repeat(1000), &sefaz).await.unwrap();
    assert_eq!(r.situacao, SituacaoCartaCorrecao::Registrado);
    let (r, sefaz) = enviar(&c, &nota, ret_carta(3, "135", "Evento registrado")).await;
    assert_eq!(r.correcao, CORRECAO);
    assert!(
        enviado(&sefaz).contains("<xCorrecao>Endereco de entrega: Rua das Flores &amp; &lt;Cia&gt;, 10</xCorrecao>")
    );
}

/// CA3: sem carta, o diálogo vem vazio e na sequência 1; com a 1 registrada e um pedido 2
/// rejeitado, vem com a correção da 1, o aviso de substituição e a sequência 2.
#[tokio::test]
async fn ca3_preparo_e_substituicao() {
    let c = cenario("cce-ca3").await;
    let nota = autorizada(&c).await;
    let p = carta_correcao::preparar(&c.estado, c.empresa, nota.id).await.unwrap();
    assert_eq!((p.serie, p.numero, p.chave.as_str()), (1, 1, nota.chave.as_str()));
    assert_eq!((p.sequencia, p.maximo), (1, 20));
    assert_eq!(p.correcao_anterior, None);
    assert_eq!(p.condicoes_de_uso, X_COND_USO);
    assert_eq!(p.destinatario, nota.destinatario_nome);

    enviar(&c, &nota, ret_carta(1, "135", "Evento registrado")).await;
    let sefaz = SefazSimulada::com(vec![ret_carta(2, "594", "Rejeicao: sequencia")]);
    enviar_com(&c, &nota, "Outra correcao que foi rejeitada", &sefaz)
        .await
        .unwrap();
    let p = carta_correcao::preparar(&c.estado, c.empresa, nota.id).await.unwrap();
    assert_eq!(p.sequencia, 2);
    assert_eq!(p.correcao_anterior.as_deref(), Some(CORRECAO));
    // Preparar não grava nada.
    let banco = c.estado.sessao().unwrap().banco;
    assert_eq!(banco.cartas_correcao(nota.id).await.unwrap().len(), 2);
}

/// CA5: certificado vencido, XSD recusado ou `xmllint` ausente recusam sem gravar nem enviar.
#[tokio::test]
async fn ca5_recusa_antes_de_gravar() {
    let c = cenario("cce-ca5").await;
    let nota = autorizada(&c).await;
    let banco = c.estado.sessao().unwrap().banco;
    let vence = empresas::detalhe(&c.estado, c.empresa).await.unwrap().certificados[0].valido_ate;
    let sefaz = SefazSimulada::default();
    let erro = carta_correcao::enviar_em(
        &c.estado,
        c.empresa,
        nota.id,
        CORRECAO,
        vence + Duration::days(1),
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap_err();
    assert!(erro.contains("vencido"), "{erro}");

    let erro = carta_correcao::enviar(&c.estado, c.empresa, nota.id, CORRECAO, &ValidadorRecusa, |_, _| {
        Ok(&sefaz)
    })
    .await
    .unwrap_err();
    assert!(erro.contains("nada foi gravado"), "{erro}");

    let pasta = emissor_nfe::xsd::extrair(&c.estado.dados.join("xsd")).unwrap();
    let sem_xmllint = Xmllint::new(c.estado.dados.join("xmllint-que-nao-existe"), pasta);
    let erro = carta_correcao::enviar(&c.estado, c.empresa, nota.id, CORRECAO, &sem_xmllint, |_, _| Ok(&sefaz))
        .await
        .unwrap_err();
    assert!(erro.contains("xmllint"), "{erro}");

    assert!(sefaz.pedidos.borrow().is_empty());
    assert!(banco.cartas_correcao(nota.id).await.unwrap().is_empty());
}

/// CA6: quando a SEFAZ recebe o pedido, o evento assinado já está gravado em "enviando".
#[tokio::test]
async fn ca6_evento_gravado_antes_do_envio() {
    let c = cenario("cce-ca6").await;
    let nota = autorizada(&c).await;
    let (liberar, portao) = tokio::sync::oneshot::channel();
    let sefaz = SefazSimulada::com(vec![ret_carta(1, "135", "Evento registrado")]);
    *sefaz.portao.borrow_mut() = Some(portao);
    let pedido = enviar_com(&c, &nota, CORRECAO, &sefaz);
    let conferir = async {
        while sefaz.pedidos.borrow().is_empty() {
            tokio::task::yield_now().await;
        }
        let banco = c.estado.sessao().unwrap().banco;
        let p = banco.carta_correcao_pendente(nota.id).await.unwrap().unwrap();
        assert_eq!(p.situacao, SituacaoCartaCorrecao::Enviando);
        let evento = banco
            .xml_da_carta_correcao(p.id, TipoXmlCartaCorrecao::Evento)
            .await
            .unwrap()
            .unwrap();
        let (servico, lote) = sefaz.pedidos.borrow()[0].clone();
        assert_eq!(servico, Servico::RecepcaoEvento);
        assert!(lote.contains(&evento[evento.find("<evento").unwrap()..]));
        let _ = liberar.send(());
    };
    let (r, ()) = tokio::join!(pedido, conferir);
    assert_eq!(r.unwrap().situacao, SituacaoCartaCorrecao::Registrado);
}

/// CA7: 135 deixa a carta registrada, com o `procEventoNFe` sobre os bytes enviados; o detalhe
/// mostra o protocolo, a lista mostra o selo, e a nota continua autorizada.
#[tokio::test]
async fn ca7_registrada_135() {
    let c = cenario("cce-ca7").await;
    let nota = autorizada(&c).await;
    assert!(!notas::listar(&c.estado, c.empresa, None).await.unwrap()[0].tem_carta_correcao);
    let (r, sefaz) = enviar(&c, &nota, ret_carta(1, "135", "Evento registrado")).await;
    assert_eq!(r.situacao, SituacaoCartaCorrecao::Registrado);
    let banco = c.estado.sessao().unwrap().banco;
    let evento = banco
        .xml_da_carta_correcao(r.id, TipoXmlCartaCorrecao::Evento)
        .await
        .unwrap()
        .unwrap();
    let proc = banco
        .xml_da_carta_correcao(r.id, TipoXmlCartaCorrecao::ProcEvento)
        .await
        .unwrap()
        .unwrap();
    let ev = &evento[evento.find("<evento").unwrap()..];
    assert_eq!(enviado(&sefaz), ev);
    assert!(proc.contains(ev));
    assert!(proc.contains("<retEvento "));
    // O pedido leva a chave, nSeqEvento 1, tpAmb 2, o CNPJ do emitente e o xCondUso.
    assert!(ev.contains(&format!("<chNFe>{}</chNFe>", nota.chave)));
    assert!(ev.contains("<tpEvento>110110</tpEvento><nSeqEvento>1</nSeqEvento>"));
    assert!(ev.contains("<tpAmb>2</tpAmb>"));
    assert!(ev.contains("<CNPJ>"));
    assert!(ev.contains("<descEvento>Carta de Correcao</descEvento>"));
    assert!(ev.contains(&format!("<xCondUso>{X_COND_USO}</xCondUso>")));

    let d = notas::detalhe(&c.estado, nota.id).await.unwrap();
    assert_eq!(d.nota.situacao, Situacao::Autorizada);
    assert_eq!(d.cartas_correcao.len(), 1);
    assert_eq!(d.cartas_correcao[0].protocolo.as_deref(), Some("135260000000003"));
    assert_eq!(d.cartas_correcao[0].c_stat, Some(135));
    assert!(d.pode_corrigir && d.pode_cancelar && d.pode_exportar);
    assert!(!d.pode_consultar_carta_correcao);
    let lista = notas::listar(&c.estado, c.empresa, None).await.unwrap();
    assert!(lista[0].tem_carta_correcao);
    assert_eq!(lista[0].situacao, Situacao::Autorizada);
}

/// CA8: com a carta 1 registrada, a próxima sai com nSeqEvento 2 e as duas ficam no histórico.
#[tokio::test]
async fn ca8_segunda_carta_com_sequencia_2() {
    let c = cenario("cce-ca8").await;
    let nota = autorizada(&c).await;
    enviar(&c, &nota, ret_carta(1, "135", "Evento registrado")).await;
    let sefaz = SefazSimulada::com(vec![ret_carta(2, "135", "Evento registrado")]);
    let r = enviar_com(&c, &nota, "Correcao completa: endereco e dados adicionais", &sefaz)
        .await
        .unwrap();
    assert_eq!((r.n_seq_evento, r.situacao), (2, SituacaoCartaCorrecao::Registrado));
    let ev = enviado(&sefaz);
    assert!(ev.contains("<nSeqEvento>2</nSeqEvento>"));
    assert!(ev.contains(&format!(r#"Id="ID110110{}02""#, nota.chave)));
    let d = notas::detalhe(&c.estado, nota.id).await.unwrap();
    assert_eq!(
        d.cartas_correcao.iter().map(|c| c.n_seq_evento).collect::<Vec<_>>(),
        [1, 2]
    );
}

/// CA9: rejeitada fica no histórico com cStat e xMotivo, e um novo pedido sai com a mesma sequência.
#[tokio::test]
async fn ca9_rejeitada_e_novo_pedido_com_a_mesma_sequencia() {
    let c = cenario("cce-ca9").await;
    let nota = autorizada(&c).await;
    let motivo = "Rejeicao: Evento nao permitido";
    let (r, _) = enviar(&c, &nota, ret_carta(1, "490", motivo)).await;
    assert_eq!(r.situacao, SituacaoCartaCorrecao::Rejeitado);
    let d = notas::detalhe(&c.estado, nota.id).await.unwrap();
    assert!(d.pode_corrigir && d.pode_cancelar);
    assert_eq!(d.cartas_correcao[0].c_stat, Some(490));
    assert_eq!(d.cartas_correcao[0].x_motivo.as_deref(), Some(motivo));
    assert!(!d.nota.tem_carta_correcao);

    let (r, sefaz) = enviar(&c, &nota, ret_carta(1, "135", "Evento registrado")).await;
    assert_eq!((r.n_seq_evento, r.situacao), (1, SituacaoCartaCorrecao::Registrado));
    assert!(enviado(&sefaz).contains("<nSeqEvento>1</nSeqEvento>"));
    assert_eq!(
        notas::detalhe(&c.estado, nota.id).await.unwrap().cartas_correcao.len(),
        2
    );
}

/// Falha de conexão que garante que nada saiu: rejeitada, sem cStat, e pode enviar de novo.
#[tokio::test]
async fn sem_conexao_e_rejeitada() {
    let c = cenario("cce-sem-conexao").await;
    let nota = autorizada(&c).await;
    let (r, _) = enviar(&c, &nota, Err(ErroSefaz::SemConexao("dns".into()))).await;
    assert_eq!(r.situacao, SituacaoCartaCorrecao::Rejeitado);
    assert_eq!((r.c_stat, r.falha.as_deref()), (None, Some("sem conexão")));
    assert!(notas::detalhe(&c.estado, nota.id).await.unwrap().pode_corrigir);
}

/// CA12: carta incerta impede cancelar; cancelamento incerto impede a carta; e, nos dois casos, a
/// emissão de nota nova segue.
#[tokio::test]
async fn ca12_um_evento_pendente_por_nota() {
    let c = cenario("cce-ca12").await;
    let banco = c.estado.sessao().unwrap().banco;
    let nota = autorizada(&c).await;
    let (r, _) = enviar(&c, &nota, Err(ErroSefaz::Incerto("tempo esgotado".into()))).await;
    assert_eq!(r.situacao, SituacaoCartaCorrecao::Incerto);
    let d = notas::detalhe(&c.estado, nota.id).await.unwrap();
    assert!(!d.pode_cancelar && !d.pode_corrigir);
    let sefaz = SefazSimulada::default();
    let erro = cancelamento::cancelar(
        &c.estado,
        c.empresa,
        nota.id,
        JUSTIFICATIVA,
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap_err();
    assert!(erro.contains("carta de correção sem resposta"), "{erro}");
    assert!(sefaz.pedidos.borrow().is_empty());
    assert!(banco.cancelamentos(nota.id).await.unwrap().is_empty());
    assert_eq!(autorizada(&c).await.numero, 2);

    let outra = autorizada(&c).await;
    let s = SefazSimulada::com(vec![Err(ErroSefaz::Incerto("tempo esgotado".into()))]);
    cancelamento::cancelar(
        &c.estado,
        c.empresa,
        outra.id,
        JUSTIFICATIVA,
        &ValidadorAceita,
        |_, _| Ok(&s),
    )
    .await
    .unwrap();
    let sefaz = SefazSimulada::default();
    let erro = enviar_com(&c, &outra, CORRECAO, &sefaz).await.unwrap_err();
    assert!(erro.contains("cancelamento sem resposta"), "{erro}");
    assert!(sefaz.pedidos.borrow().is_empty());
    assert!(banco.cartas_correcao(outra.id).await.unwrap().is_empty());
    assert_eq!(autorizada(&c).await.numero, 4);
}

/// CA15: com uma carta em andamento, emissão, consulta, cancelamento, outra carta, status e
/// "Bloquear" do mesmo emitente são recusados; com o cofre bloqueado, "cofre bloqueado".
#[tokio::test]
async fn ca15_concorrencia_recusada() {
    let c = cenario("cce-ca15").await;
    let nota = autorizada(&c).await;
    let outra_nota = autorizada(&c).await;
    let (liberar, portao) = tokio::sync::oneshot::channel();
    let sefaz = SefazSimulada::com(vec![ret_carta(1, "135", "Evento registrado")]);
    *sefaz.portao.borrow_mut() = Some(portao);
    let primeiro = enviar_com(&c, &nota, CORRECAO, &sefaz);
    let outras = async {
        while sefaz.pedidos.borrow().is_empty() {
            tokio::task::yield_now().await;
        }
        let outra = SefazSimulada::default();
        let emissao = notas::confirmar(
            &c.estado,
            c.empresa,
            formulario(&c),
            comum::esperado(3),
            &ValidadorAceita,
            |_, _| Ok(&outra),
        )
        .await;
        let consulta = notas::consultar(&c.estado, c.empresa, nota.id, &ValidadorAceita, |_, _| Ok(&outra)).await;
        let cancelar = cancelamento::cancelar(
            &c.estado,
            c.empresa,
            outra_nota.id,
            JUSTIFICATIVA,
            &ValidadorAceita,
            |_, _| Ok(&outra),
        )
        .await
        .map(|_| ());
        let segunda = enviar_com(&c, &outra_nota, CORRECAO, &outra).await.map(|_| ());
        let mesma = enviar_com(&c, &nota, CORRECAO, &outra).await.map(|_| ());
        let st = status::consultar(&c.estado, c.empresa, |_, _| Ok(&outra))
            .await
            .map(|_| ());
        let bloqueio = cofre::bloquear(&c.estado).await;
        let _ = liberar.send(());
        assert!(outra.pedidos.borrow().is_empty());
        (
            emissao.map(|_| ()),
            consulta.map(|_| ()),
            cancelar,
            segunda,
            mesma,
            st,
            bloqueio,
        )
    };
    let (r1, (emissao, consulta, cancelar, segunda, mesma, st, bloqueio)) = tokio::join!(primeiro, outras);
    assert_eq!(r1.unwrap().situacao, SituacaoCartaCorrecao::Registrado);
    for erro in [emissao, consulta, cancelar, segunda, mesma, st] {
        let erro = erro.unwrap_err();
        assert!(erro.contains("em andamento"), "{erro}");
    }
    let erro = bloqueio.unwrap_err();
    assert!(erro.contains("aguarde") && erro.contains("carta de correção"), "{erro}");
    assert_eq!(sefaz.pedidos.borrow().len(), 1);
    // Terminada, a outra carta é aceita.
    let (r, _) = enviar(&c, &outra_nota, ret_carta(1, "135", "Evento registrado")).await;
    assert_eq!(r.situacao, SituacaoCartaCorrecao::Registrado);
    cofre::bloquear(&c.estado).await.unwrap();
    let sefaz = SefazSimulada::default();
    assert_eq!(
        enviar_com(&c, &nota, CORRECAO, &sefaz).await.unwrap_err(),
        emissor_nfe::COFRE_BLOQUEADO
    );
}

/// O `evento` que a SEFAZ registrou para `chave` na sequência `seq`, com uma correção que o app não
/// pediu (carta feita por fora: 573 no envio do app).
fn evento_de_fora(chave: &str, seq: u8) -> String {
    format!(
        r#"<evento versao="1.00"><infEvento Id="ID110110{chave}{seq:02}"><xCorrecao>Registrada por fora do app</xCorrecao></infEvento></evento>"#
    )
}

/// `retConsSitNFe` com o `c_stat` da nota e o `procEventoNFe` da carta `seq` registrada por fora.
fn consulta_com_carta(chave: &str, c_stat: &str, seq: u8) -> Result<String, ErroSefaz> {
    let ret = ret_evento_de(
        chave,
        "110110",
        seq,
        "135",
        "Evento registrado",
        Some("135260000000004"),
    );
    let ret = &ret[ret.find("<retEvento ").unwrap()..ret.find("</retEnvEvento>").unwrap()];
    let evento = evento_de_fora(chave, seq);
    let proc = format!(
        r#"<procEventoNFe xmlns="http://www.portalfiscal.inf.br/nfe" versao="1.00">{evento}{ret}</procEventoNFe>"#
    );
    Ok(ret_cons_sit_com_eventos(chave, c_stat, &[&proc]))
}

/// CA10: a falha depois do envio (e o 573) deixa a carta incerta, sem reenvio, e a nota só oferece
/// "Consultar na SEFAZ" e exportar; a consulta com 100 e o evento de mesma sequência deixa a carta
/// registrada, com o proc montado sobre o evento devolvido, mesmo quando ele difere do guardado.
#[tokio::test]
async fn ca10_incerta_e_consulta_100_com_o_evento() {
    let c = cenario("cce-ca10").await;
    let nota = autorizada(&c).await;
    let (r, sefaz) = enviar(&c, &nota, Err(ErroSefaz::Incerto("tempo esgotado".into()))).await;
    assert_eq!(r.situacao, SituacaoCartaCorrecao::Incerto);
    assert_eq!(sefaz.pedidos.borrow().len(), 1);
    let d = notas::detalhe(&c.estado, nota.id).await.unwrap();
    assert_eq!(d.nota.situacao, Situacao::Autorizada);
    assert!(d.pode_consultar_carta_correcao && d.pode_exportar);
    assert!(!d.pode_corrigir && !d.pode_cancelar && !d.pode_consultar_cancelamento);
    let outra = SefazSimulada::default();
    let erro = enviar_com(&c, &nota, CORRECAO, &outra).await.unwrap_err();
    assert!(erro.contains("Consultar na SEFAZ"), "{erro}");
    assert!(outra.pedidos.borrow().is_empty());

    let sefaz = SefazSimulada::com(vec![consulta_com_carta(&nota.chave, "100", 1)]);
    let r = consultar(&c, &nota, &sefaz).await.unwrap();
    assert_eq!(r.situacao, SituacaoCartaCorrecao::Registrado);
    assert_eq!(r.protocolo.as_deref(), Some("135260000000004"));
    assert_eq!(sefaz.servicos(), [Servico::ConsultaProtocolo]);
    let banco = c.estado.sessao().unwrap().banco;
    let evento = banco
        .xml_da_carta_correcao(r.id, TipoXmlCartaCorrecao::Evento)
        .await
        .unwrap()
        .unwrap();
    let proc = banco
        .xml_da_carta_correcao(r.id, TipoXmlCartaCorrecao::ProcEvento)
        .await
        .unwrap()
        .unwrap();
    assert!(proc.contains(&evento_de_fora(&nota.chave, 1)), "{proc}");
    assert!(!proc.contains(&evento[evento.find("<evento").unwrap()..]));
    // A correção do histórico segue a do pedido do app.
    assert_eq!(r.correcao, CORRECAO);
    let d = notas::detalhe(&c.estado, nota.id).await.unwrap();
    assert!(d.pode_corrigir && d.pode_cancelar && d.nota.tem_carta_correcao);
    // Já resolvida, não há o que consultar.
    let sefaz = SefazSimulada::default();
    assert!(consultar(&c, &nota, &sefaz).await.is_err());
    assert!(sefaz.pedidos.borrow().is_empty());

    // 573 (carta 2 registrada por fora): incerta, e a consulta resolve.
    let (r, _) = enviar(&c, &nota, ret_carta(2, "573", "Rejeicao: Duplicidade de Evento")).await;
    assert!(matches!(r.situacao, SituacaoCartaCorrecao::Incerto) && r.c_stat == Some(573));
    let sefaz = SefazSimulada::com(vec![consulta_com_carta(&nota.chave, "100", 2)]);
    assert_eq!(
        consultar(&c, &nota, &sefaz).await.unwrap().situacao,
        SituacaoCartaCorrecao::Registrado
    );
}

/// CA11: a consulta com 100 sem o evento de mesma sequência deixa o pedido rejeitado ("não
/// registrada") e a nota volta a aceitar a carta com a mesma sequência; falha na consulta mantém
/// incerta.
#[tokio::test]
async fn ca11_consulta_sem_o_evento_e_falha() {
    let c = cenario("cce-ca11").await;
    let nota = autorizada(&c).await;
    enviar(&c, &nota, Err(ErroSefaz::SoapFault("<Fault/>".into()))).await;

    let sefaz = SefazSimulada::com(vec![Err(ErroSefaz::Incerto("tempo esgotado".into()))]);
    let r = consultar(&c, &nota, &sefaz).await.unwrap();
    assert_eq!(r.situacao, SituacaoCartaCorrecao::Incerto);
    assert!(
        notas::detalhe(&c.estado, nota.id)
            .await
            .unwrap()
            .pode_consultar_carta_correcao
    );

    let sefaz = SefazSimulada::com(vec![Ok(ret_cons_sit_com_eventos(&nota.chave, "100", &[]))]);
    let r = consultar(&c, &nota, &sefaz).await.unwrap();
    assert_eq!(r.situacao, SituacaoCartaCorrecao::Rejeitado);
    assert!(r.x_motivo.unwrap().contains("não foi registrada"));
    let d = notas::detalhe(&c.estado, nota.id).await.unwrap();
    assert!(d.pode_corrigir && !d.pode_consultar_carta_correcao);
    let p = carta_correcao::preparar(&c.estado, c.empresa, nota.id).await.unwrap();
    assert_eq!(p.sequencia, 1);
    let (r, sefaz) = enviar(&c, &nota, ret_carta(1, "135", "Evento registrado")).await;
    assert_eq!(r.situacao, SituacaoCartaCorrecao::Registrado);
    assert!(enviado(&sefaz).contains("<nSeqEvento>1</nSeqEvento>"));
}

/// CA15: uma carta gravada em "enviando" (o app fechou no envio) fica incerta quando o cofre abre de
/// novo.
#[tokio::test]
async fn ca15_enviando_vira_incerta_na_abertura() {
    let c = cenario("cce-ca15-abertura").await;
    let nota = autorizada(&c).await;
    let banco = c.estado.sessao().unwrap().banco;
    banco
        .registrar_pedido_carta_correcao(nota.id, CORRECAO, 1, "<evento/>")
        .await
        .unwrap();
    drop(banco);
    cofre::bloquear(&c.estado).await.unwrap();
    cofre::abrir(&c.estado, SENHA.into()).await.unwrap();
    let d = notas::detalhe(&c.estado, nota.id).await.unwrap();
    assert_eq!(d.cartas_correcao[0].situacao, SituacaoCartaCorrecao::Incerto);
    assert!(d.pode_consultar_carta_correcao && !d.pode_cancelar);
}

/// Envia duas cartas com o validador de verdade (XSD embutido e `xmllint` do PATH) e uma SEFAZ que
/// responde 135; devolve os lotes enviados e os `procEventoNFe` guardados.
async fn corrigir_com_xmllint(nome: &str) -> (Cenario, Vec<String>, Vec<String>) {
    let c = cenario(nome).await;
    let nota = autorizada(&c).await;
    let validador = emissor_nfe::xsd::validador(&c.estado.dados).unwrap();
    let (mut lotes, mut procs) = (Vec::new(), Vec::new());
    for (seq, texto) in [
        (1, CORRECAO),
        (2, "Correção com acentuação: endereço, nº 10 & <bloco B>"),
    ] {
        let sefaz = SefazSimulada::com(vec![ret_carta(seq, "135", "Evento registrado e vinculado a NF-e")]);
        let r = carta_correcao::enviar(&c.estado, c.empresa, nota.id, texto, &validador, |_, _| Ok(&sefaz))
            .await
            .unwrap();
        assert_eq!(r.situacao, SituacaoCartaCorrecao::Registrado);
        lotes.push(sefaz.pedidos.borrow()[0].1.clone());
        procs.push(
            c.estado
                .sessao()
                .unwrap()
                .banco
                .xml_da_carta_correcao(r.id, TipoXmlCartaCorrecao::ProcEvento)
                .await
                .unwrap()
                .unwrap(),
        );
    }
    (c, lotes, procs)
}

/// CA4 e CA7: os lotes enviados passam no XSD do `envEvento` da CC-e, e os `procEventoNFe`
/// guardados, no do `procEventoNFe` da CC-e.
#[tokio::test]
#[ignore = "precisa do xmllint no PATH (just test-xml)"]
async fn ca4_ca7_lote_e_proc_validam_no_xsd() {
    let (c, lotes, procs) = corrigir_com_xmllint("cce-ca4-xsd").await;
    let validador = emissor_nfe::xsd::validador(&c.estado.dados).unwrap();
    for lote in &lotes {
        validador.validar(lote, Esquema::EnvEventoCartaCorrecao).unwrap();
    }
    for proc in &procs {
        validador.validar(proc, Esquema::ProcEventoCartaCorrecao).unwrap();
    }
}

/// CA4: a assinatura do evento enviado confere com o `xmlsec1`.
#[tokio::test]
#[ignore = "precisa do xmllint e do xmlsec1 no PATH (just test-xml)"]
async fn ca4_assinatura_confere_xmlsec1() {
    let (c, lotes, _) = corrigir_com_xmllint("cce-ca4-xmlsec1").await;
    for (i, lote) in lotes.iter().enumerate() {
        let arquivo = c.estado.dados.join(format!("lote-cce-{i}.xml"));
        std::fs::write(&arquivo, lote).unwrap();
        let saida = std::process::Command::new("xmlsec1")
            .args(["--verify", "--insecure", "--id-attr:Id"])
            .arg("http://www.portalfiscal.inf.br/nfe:infEvento")
            .arg(&arquivo)
            .output()
            .expect("xmlsec1 no PATH");
        assert!(saida.status.success(), "{}", String::from_utf8_lossy(&saida.stderr));
    }
}
