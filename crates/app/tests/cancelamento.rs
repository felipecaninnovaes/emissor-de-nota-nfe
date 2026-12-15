//! Cancelamento no app com SEFAZ simulada, sem janela (spec 0005, R1 a R7 e R10; CA1 a CA12 e CA14).

mod comum;

use chrono::{DateTime, Duration, Utc};
use comum::*;
use emissor_nfe::emissao::montagem::FormularioEmissao;
use emissor_nfe::servicos::{cancelamento, cofre, empresas, notas, status};
use nfe_db::cancelamentos::{Cancelamento, SituacaoCancelamento, TipoXmlCancelamento};
use nfe_db::notas::{DadosTentativa, Desfecho, Nota, Situacao};
use nfe_sefaz::{ErroSefaz, Servico};
use nfe_xml::retornos::exemplos::*;
use nfe_xml::{Esquema, ValidadorXsd, Xmllint};

const JUSTIFICATIVA: &str = "Nota emitida com o destinatario errado & <teste>";
/// `dhRecbto` do protocolo dos exemplos.
const AUTORIZADA_EM: &str = "2026-12-01T10:00:02-03:00";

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

/// Emite uma nota com a resposta dada para a autorização.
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

fn ret_cancelamento(c_stat: &str, x_motivo: &str) -> Result<String, ErroSefaz> {
    let prot = (matches!(c_stat, "135" | "136" | "155")).then_some("135260000000002");
    Ok(ret_evento("{CHAVE}", c_stat, x_motivo, prot))
}

async fn cancelar_com(
    c: &Cenario,
    nota: &Nota,
    justificativa: &str,
    sefaz: &SefazSimulada,
) -> Result<Cancelamento, String> {
    cancelamento::cancelar(
        &c.estado,
        c.empresa,
        nota.id,
        justificativa,
        &ValidadorAceita,
        |_, _| Ok(sefaz),
    )
    .await
    .map(|r| r.valor)
}

async fn cancelar(c: &Cenario, nota: &Nota, resposta: Result<String, ErroSefaz>) -> (Cancelamento, SefazSimulada) {
    let sefaz = SefazSimulada::com(vec![resposta]);
    let r = cancelar_com(c, nota, JUSTIFICATIVA, &sefaz).await.unwrap();
    (r, sefaz)
}

async fn situacao(c: &Cenario, nota: &Nota) -> Situacao {
    c.estado.sessao().unwrap().banco.nota(nota.id).await.unwrap().situacao
}

/// CA1: denegada, rejeitada, incerta e cancelada não oferecem "Cancelar nota", e o serviço recusa.
#[tokio::test]
async fn ca1_so_a_autorizada_e_cancelavel() {
    let c = cenario("cancelamento-ca1").await;
    let denegada = emitir(&c, Ok(protocolo("302", "Uso Denegado"))).await;
    let rejeitada = emitir(&c, Ok(protocolo("225", "Rejeicao: Falha no Schema XML"))).await;
    let cancelada = autorizada(&c).await;
    cancelar(&c, &cancelada, ret_cancelamento("135", "Evento registrado")).await;
    let incerta = emitir(&c, Err(ErroSefaz::Incerto("tempo esgotado".into()))).await;
    assert_eq!(
        [&denegada, &rejeitada, &incerta].map(|n| n.situacao),
        [Situacao::Denegada, Situacao::Rejeitada, Situacao::Incerta]
    );
    assert_eq!(situacao(&c, &cancelada).await, Situacao::Cancelada);
    for nota in [&denegada, &rejeitada, &cancelada, &incerta] {
        let d = notas::detalhe(&c.estado, nota.id).await.unwrap();
        assert!(!d.pode_cancelar, "{:?}", nota.situacao);
        assert!(cancelamento::preparar(&c.estado, c.empresa, nota.id).await.is_err());
        let sefaz = SefazSimulada::default();
        let erro = cancelar_com(&c, nota, JUSTIFICATIVA, &sefaz).await.unwrap_err();
        assert!(erro.contains("cancelad"), "{erro}");
        assert!(sefaz.pedidos.borrow().is_empty());
    }
    let d = notas::detalhe(&c.estado, cancelada.id).await.unwrap();
    assert_eq!(d.nota.situacao, Situacao::Cancelada);
    assert!(!d.pode_consultar && !d.pode_reenviar && !d.pode_consultar_cancelamento);
}

/// CA2: 14, 256 e 15 com espaços nas pontas (menos de 15 úteis) são recusados sem gravar nem enviar;
/// 15 e 255 passam.
#[tokio::test]
async fn ca2_justificativa_de_15_a_255() {
    let c = cenario("cancelamento-ca2").await;
    let nota = autorizada(&c).await;
    let banco = c.estado.sessao().unwrap().banco;
    for ruim in ["a".repeat(14), "a".repeat(256), format!("  {}  ", "a".repeat(11))] {
        let sefaz = SefazSimulada::default();
        let erro = cancelar_com(&c, &nota, &ruim, &sefaz).await.unwrap_err();
        assert!(erro.contains("justificativa"), "{erro}");
        assert!(sefaz.pedidos.borrow().is_empty());
        assert!(banco.cancelamentos(nota.id).await.unwrap().is_empty());
    }
    let sefaz = SefazSimulada::com(vec![ret_cancelamento("501", "Rejeicao: Prazo")]);
    let r = cancelar_com(&c, &nota, &format!(" {} ", "a".repeat(15)), &sefaz)
        .await
        .unwrap();
    assert_eq!(r.justificativa, "a".repeat(15));
    let sefaz = SefazSimulada::com(vec![ret_cancelamento("135", "Evento registrado")]);
    let r = cancelar_com(&c, &nota, &"b".repeat(255), &sefaz).await.unwrap();
    assert_eq!(r.situacao, SituacaoCancelamento::Registrado);
}

/// CA3: autorizada há 25 h mostra o aviso de prazo; há 1 h, não.
#[tokio::test]
async fn ca3_aviso_de_prazo() {
    let c = cenario("cancelamento-ca3").await;
    let nota = autorizada(&c).await;
    let base = DateTime::parse_from_rfc3339(AUTORIZADA_EM).unwrap().with_timezone(&Utc);
    let p = cancelamento::preparar_em(&c.estado, c.empresa, nota.id, base + Duration::hours(25))
        .await
        .unwrap();
    assert!(p.aviso_prazo.unwrap().contains("24 horas"));
    assert_eq!((p.serie, p.numero, p.chave.as_str()), (1, 1, nota.chave.as_str()));
    assert_eq!(p.destinatario, "Maria & Filhos <Teste>");
    assert_eq!(p.valor_total_centavos, 10_000);
    assert_eq!(p.autorizada_em.as_deref(), Some(AUTORIZADA_EM));
    let p = cancelamento::preparar_em(&c.estado, c.empresa, nota.id, base + Duration::hours(1))
        .await
        .unwrap();
    assert!(p.aviso_prazo.is_none());
    // Preparar não grava nada.
    let banco = c.estado.sessao().unwrap().banco;
    assert!(banco.cancelamentos(nota.id).await.unwrap().is_empty());
}

/// CA5: certificado vencido, XSD recusado ou `xmllint` ausente recusam sem gravar nem enviar.
#[tokio::test]
async fn ca5_recusa_antes_de_gravar() {
    let c = cenario("cancelamento-ca5").await;
    let nota = autorizada(&c).await;
    let banco = c.estado.sessao().unwrap().banco;
    let vence = empresas::detalhe(&c.estado, c.empresa).await.unwrap().certificados[0].valido_ate;
    let sefaz = SefazSimulada::default();
    let erro = cancelamento::cancelar_em(
        &c.estado,
        c.empresa,
        nota.id,
        JUSTIFICATIVA,
        vence + Duration::days(1),
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap_err();
    assert!(erro.contains("vencido"), "{erro}");

    let erro = cancelamento::cancelar(
        &c.estado,
        c.empresa,
        nota.id,
        JUSTIFICATIVA,
        &ValidadorRecusa,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap_err();
    assert!(erro.contains("nada foi gravado"), "{erro}");

    let pasta = emissor_nfe::xsd::extrair(&c.estado.dados.join("xsd")).unwrap();
    let sem_xmllint = Xmllint::new(c.estado.dados.join("xmllint-que-nao-existe"), pasta);
    let erro = cancelamento::cancelar(&c.estado, c.empresa, nota.id, JUSTIFICATIVA, &sem_xmllint, |_, _| {
        Ok(&sefaz)
    })
    .await
    .unwrap_err();
    assert!(erro.contains("xmllint"), "{erro}");

    assert!(sefaz.pedidos.borrow().is_empty());
    assert!(banco.cancelamentos(nota.id).await.unwrap().is_empty());
    assert_eq!(situacao(&c, &nota).await, Situacao::Autorizada);
}

/// CA5: emitente sem certificado ativo recusa sem gravar nem enviar. A nota autorizada entra direto
/// pelo banco, porque a emissão já exige o certificado.
#[tokio::test]
async fn ca5_sem_certificado_ativo() {
    let c = cenario_com("cancelamento-ca5-sem-cert", false, true).await;
    let banco = c.estado.sessao().unwrap().banco;
    let chave = "35261211222333000181550010000000011000000011";
    let (nota_id, tentativa) = banco
        .reservar_numero(
            c.empresa,
            nfe_db::empresas::Ambiente::Homologacao,
            1,
            1,
            &DadosTentativa {
                chave,
                nfe_assinada: "<NFe/>",
                destinatario_nome: "Cliente",
                valor_total_centavos: 10_000,
                emitida_em: AUTORIZADA_EM,
                formulario: "{}",
            },
        )
        .await
        .unwrap();
    banco
        .registrar_desfecho(
            nota_id,
            tentativa,
            &[],
            &Desfecho::Autorizada {
                chave: chave.into(),
                protocolo: "135260000000001".into(),
                c_stat: 100,
                x_motivo: "Autorizado o uso da NF-e".into(),
                proc_nfe: "<nfeProc/>".into(),
            },
            "nfe_enviada",
        )
        .await
        .unwrap();
    let nota = banco.nota(nota_id).await.unwrap();
    assert_eq!(nota.situacao, Situacao::Autorizada);

    let sefaz = SefazSimulada::default();
    let erro = cancelar_com(&c, &nota, JUSTIFICATIVA, &sefaz).await.unwrap_err();
    assert!(erro.contains("sem certificado ativo"), "{erro}");
    assert!(sefaz.pedidos.borrow().is_empty());
    assert!(banco.cancelamentos(nota.id).await.unwrap().is_empty());
    assert_eq!(situacao(&c, &nota).await, Situacao::Autorizada);
}

/// CA6: quando a SEFAZ recebe o pedido, o evento assinado já está gravado em "enviando".
#[tokio::test]
async fn ca6_evento_gravado_antes_do_envio() {
    let c = cenario("cancelamento-ca6").await;
    let nota = autorizada(&c).await;
    let (liberar, portao) = tokio::sync::oneshot::channel();
    let sefaz = SefazSimulada::com(vec![ret_cancelamento("135", "Evento registrado")]);
    *sefaz.portao.borrow_mut() = Some(portao);
    let pedido = cancelar_com(&c, &nota, JUSTIFICATIVA, &sefaz);
    let conferir = async {
        while sefaz.pedidos.borrow().is_empty() {
            tokio::task::yield_now().await;
        }
        let banco = c.estado.sessao().unwrap().banco;
        let p = banco.cancelamento_pendente(nota.id).await.unwrap().unwrap();
        assert_eq!(p.situacao, SituacaoCancelamento::Enviando);
        let evento = banco
            .xml_do_cancelamento(p.id, TipoXmlCancelamento::Evento)
            .await
            .unwrap()
            .unwrap();
        let (servico, lote) = sefaz.pedidos.borrow()[0].clone();
        assert_eq!(servico, Servico::RecepcaoEvento);
        assert!(lote.contains(&evento[evento.find("<evento").unwrap()..]));
        let _ = liberar.send(());
    };
    let (r, ()) = tokio::join!(pedido, conferir);
    assert_eq!(r.unwrap().situacao, SituacaoCancelamento::Registrado);
}

/// CA7: 135 deixa a nota cancelada, com o `procEventoNFe` sobre os bytes enviados, e o detalhe
/// mostra o protocolo do evento.
#[tokio::test]
async fn ca7_registrado_135() {
    let c = cenario("cancelamento-ca7").await;
    let nota = autorizada(&c).await;
    let (r, sefaz) = cancelar(&c, &nota, ret_cancelamento("135", "Evento registrado")).await;
    assert_eq!(r.situacao, SituacaoCancelamento::Registrado);
    assert_eq!(situacao(&c, &nota).await, Situacao::Cancelada);
    let banco = c.estado.sessao().unwrap().banco;
    let evento = banco
        .xml_do_cancelamento(r.id, TipoXmlCancelamento::Evento)
        .await
        .unwrap()
        .unwrap();
    let proc = banco
        .xml_do_cancelamento(r.id, TipoXmlCancelamento::ProcEvento)
        .await
        .unwrap()
        .unwrap();
    let enviado = &evento[evento.find("<evento").unwrap()..];
    assert!(sefaz.pedidos.borrow()[0].1.contains(enviado));
    assert!(proc.contains(enviado));
    assert!(proc.contains("<retEvento "));
    // O pedido leva a chave, o protocolo da nota, nSeqEvento 1 e tpAmb 2.
    assert!(enviado.contains(&format!("<chNFe>{}</chNFe>", nota.chave)));
    assert!(enviado.contains("<nProt>135260000000001</nProt>"));
    assert!(enviado.contains("<nSeqEvento>1</nSeqEvento>"));
    assert!(enviado.contains("<tpAmb>2</tpAmb>"));
    assert!(enviado.contains("<xJust>Nota emitida com o destinatario errado &amp; &lt;teste&gt;</xJust>"));
    let d = notas::detalhe(&c.estado, nota.id).await.unwrap();
    assert_eq!(d.eventos.len(), 1);
    assert_eq!(d.eventos[0].protocolo.as_deref(), Some("135260000000002"));
    assert_eq!(d.eventos[0].c_stat, Some(135));
    // R8: a cancelada só oferece exportar.
    assert!(d.pode_exportar);
    assert!(!d.pode_cancelar && !d.pode_reenviar && !d.pode_consultar && !d.pode_consultar_cancelamento);
}

/// CA8: 155 (fora de prazo) também deixa a nota cancelada.
#[tokio::test]
async fn ca8_registrado_155() {
    let c = cenario("cancelamento-ca8").await;
    let nota = autorizada(&c).await;
    let (r, _) = cancelar(
        &c,
        &nota,
        ret_cancelamento("155", "Cancelamento homologado fora de prazo"),
    )
    .await;
    assert_eq!(r.situacao, SituacaoCancelamento::Registrado);
    assert_eq!(situacao(&c, &nota).await, Situacao::Cancelada);
}

/// CA9: rejeitado mantém a autorizada, fica no histórico e aceita outro pedido, com nSeqEvento 1.
#[tokio::test]
async fn ca9_rejeitado_e_novo_pedido() {
    let c = cenario("cancelamento-ca9").await;
    let nota = autorizada(&c).await;
    let motivo = "Rejeicao: Prazo de Cancelamento superior ao previsto na Legislacao";
    let (r, _) = cancelar(&c, &nota, ret_cancelamento("501", motivo)).await;
    assert_eq!(r.situacao, SituacaoCancelamento::Rejeitado);
    assert_eq!(situacao(&c, &nota).await, Situacao::Autorizada);
    let d = notas::detalhe(&c.estado, nota.id).await.unwrap();
    assert!(d.pode_cancelar && d.pode_exportar);
    assert_eq!(d.eventos[0].c_stat, Some(501));
    assert_eq!(d.eventos[0].x_motivo.as_deref(), Some(motivo));

    let sefaz = SefazSimulada::com(vec![ret_cancelamento("135", "Evento registrado")]);
    let r = cancelar_com(&c, &nota, "Outra justificativa para cancelar", &sefaz)
        .await
        .unwrap();
    assert_eq!(r.situacao, SituacaoCancelamento::Registrado);
    assert!(sefaz.pedidos.borrow()[0].1.contains("<nSeqEvento>1</nSeqEvento>"));
    assert_eq!(notas::detalhe(&c.estado, nota.id).await.unwrap().eventos.len(), 2);
}

/// Falha de conexão que garante que nada saiu: rejeitado, sem cStat, e pode pedir de novo.
#[tokio::test]
async fn sem_conexao_e_rejeitado() {
    let c = cenario("cancelamento-sem-conexao").await;
    let nota = autorizada(&c).await;
    let (r, _) = cancelar(&c, &nota, Err(ErroSefaz::SemConexao("dns".into()))).await;
    assert_eq!(r.situacao, SituacaoCancelamento::Rejeitado);
    assert_eq!((r.c_stat, r.falha.as_deref()), (None, Some("sem conexão")));
    assert!(notas::detalhe(&c.estado, nota.id).await.unwrap().pode_cancelar);
}

/// CA12: cancelamento incerto num emitente não impede emitir nesse emitente.
#[tokio::test]
async fn ca12_incerto_nao_bloqueia_a_emissao() {
    let c = cenario("cancelamento-ca12").await;
    let nota = autorizada(&c).await;
    let (r, _) = cancelar(&c, &nota, Err(ErroSefaz::Incerto("tempo esgotado".into()))).await;
    assert_eq!(r.situacao, SituacaoCancelamento::Incerto);
    assert!(notas::disponibilidade(&c.estado, c.empresa).await.unwrap().disponivel);
    assert_eq!(autorizada(&c).await.numero, 2);
}

/// CA14: com um cancelamento em andamento, emissão, consulta, outro cancelamento, status e
/// "Bloquear" do mesmo emitente são recusados.
#[tokio::test]
async fn ca14_concorrencia_recusada() {
    let c = cenario("cancelamento-ca14").await;
    let nota = autorizada(&c).await;
    let outra_nota = autorizada(&c).await;
    let (liberar, portao) = tokio::sync::oneshot::channel();
    let sefaz = SefazSimulada::com(vec![ret_cancelamento("135", "Evento registrado")]);
    *sefaz.portao.borrow_mut() = Some(portao);
    let primeiro = cancelar_com(&c, &nota, JUSTIFICATIVA, &sefaz);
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
        let segundo = cancelar_com(&c, &outra_nota, JUSTIFICATIVA, &outra).await;
        let mesmo = cancelar_com(&c, &nota, JUSTIFICATIVA, &outra).await;
        let st = status::consultar(&c.estado, c.empresa, |_, _| Ok(&outra)).await;
        let bloqueio = cofre::bloquear(&c.estado).await;
        let _ = liberar.send(());
        assert!(outra.pedidos.borrow().is_empty());
        (emissao, consulta, segundo, mesmo, st, bloqueio)
    };
    let (r1, (emissao, consulta, segundo, mesmo, st, bloqueio)) = tokio::join!(primeiro, outras);
    assert_eq!(r1.unwrap().situacao, SituacaoCancelamento::Registrado);
    for erro in [
        emissao.unwrap_err(),
        consulta.unwrap_err(),
        segundo.unwrap_err(),
        mesmo.unwrap_err(),
        st.unwrap_err(),
    ] {
        assert!(erro.contains("em andamento"), "{erro}");
    }
    assert!(bloqueio.unwrap_err().contains("aguarde"));
    assert_eq!(sefaz.pedidos.borrow().len(), 1);
    // Terminado, o outro cancelamento é aceito.
    let (r, _) = cancelar(&c, &outra_nota, ret_cancelamento("135", "Evento registrado")).await;
    assert_eq!(r.situacao, SituacaoCancelamento::Registrado);
    cofre::bloquear(&c.estado).await.unwrap();
    let sefaz = SefazSimulada::default();
    assert_eq!(
        cancelar_com(&c, &nota, JUSTIFICATIVA, &sefaz).await.unwrap_err(),
        emissor_nfe::COFRE_BLOQUEADO
    );
}

/// Consulta do cancelamento incerto, com a resposta dada.
async fn consultar(c: &Cenario, nota: &Nota, sefaz: &SefazSimulada) -> Result<Cancelamento, String> {
    cancelamento::consultar(&c.estado, c.empresa, nota.id, &ValidadorAceita, |_, _| Ok(sefaz))
        .await
        .map(|r| r.valor)
}

/// `retConsSitNFe` 101 com o `procEventoNFe` do cancelamento da chave (como a SEFAZ devolve).
/// O `evento` que a SEFAZ registrou para `chave`, com uma justificativa que o app não pediu (573).
fn evento_de_fora(chave: &str) -> String {
    format!(
        r#"<evento versao="1.00"><infEvento Id="ID110111{chave}01"><xJust>Cancelamento registrado pela CLI</xJust></infEvento></evento>"#
    )
}

fn consulta_101(chave: &str) -> Result<String, ErroSefaz> {
    let ret = ret_evento(chave, "135", "Evento registrado", Some("135260000000002"));
    let ret = &ret[ret.find("<retEvento ").unwrap()..ret.find("</retEnvEvento>").unwrap()];
    let evento = evento_de_fora(chave);
    let proc = format!(
        r#"<procEventoNFe xmlns="http://www.portalfiscal.inf.br/nfe" versao="1.00">{evento}{ret}</procEventoNFe>"#
    );
    Ok(ret_cons_sit_com_evento(chave, "101", &proc))
}

/// CA10: a falha depois do envio deixa o cancelamento incerto, sem reenvio, e a nota só oferece
/// "Consultar na SEFAZ"; a consulta com 101 e o evento deixa a nota cancelada, com o proc montado
/// sobre o evento devolvido pela consulta (o registrado na SEFAZ), não sobre o guardado.
#[tokio::test]
async fn ca10_incerto_e_consulta_101() {
    let c = cenario("cancelamento-ca10").await;
    let nota = autorizada(&c).await;
    let (r, sefaz) = cancelar(&c, &nota, Err(ErroSefaz::Incerto("tempo esgotado".into()))).await;
    assert_eq!(r.situacao, SituacaoCancelamento::Incerto);
    assert_eq!(sefaz.pedidos.borrow().len(), 1);
    let d = notas::detalhe(&c.estado, nota.id).await.unwrap();
    assert_eq!(d.nota.situacao, Situacao::Autorizada);
    assert!(d.pode_consultar_cancelamento);
    assert!(!d.pode_cancelar && !d.pode_exportar);
    // Novo pedido é recusado enquanto o incerto não se resolve.
    let outra = SefazSimulada::default();
    let erro = cancelar_com(&c, &nota, JUSTIFICATIVA, &outra).await.unwrap_err();
    assert!(erro.contains("Consultar na SEFAZ"), "{erro}");
    assert!(outra.pedidos.borrow().is_empty());

    let sefaz = SefazSimulada::com(vec![consulta_101(&nota.chave)]);
    let r = consultar(&c, &nota, &sefaz).await.unwrap();
    assert_eq!(r.situacao, SituacaoCancelamento::Registrado);
    assert_eq!(sefaz.servicos(), [Servico::ConsultaProtocolo]);
    assert_eq!(situacao(&c, &nota).await, Situacao::Cancelada);
    let banco = c.estado.sessao().unwrap().banco;
    let evento = banco
        .xml_do_cancelamento(r.id, TipoXmlCancelamento::Evento)
        .await
        .unwrap()
        .unwrap();
    let proc = banco
        .xml_do_cancelamento(r.id, TipoXmlCancelamento::ProcEvento)
        .await
        .unwrap()
        .unwrap();
    assert!(proc.contains(&evento_de_fora(&nota.chave)), "{proc}");
    assert!(!proc.contains(&evento[evento.find("<evento").unwrap()..]));
    assert!(
        banco
            .xml_do_cancelamento(r.id, TipoXmlCancelamento::ConsultaRet)
            .await
            .unwrap()
            .is_some()
    );
    // Já resolvido, não há o que consultar.
    let sefaz = SefazSimulada::default();
    assert!(consultar(&c, &nota, &sefaz).await.is_err());
    assert!(sefaz.pedidos.borrow().is_empty());
}

/// CA11: consulta com 100 sem o evento vira rejeitado e a nota volta a ser cancelável; falha na
/// consulta mantém incerto.
#[tokio::test]
async fn ca11_consulta_100_e_falha() {
    let c = cenario("cancelamento-ca11").await;
    let nota = autorizada(&c).await;
    cancelar(&c, &nota, Err(ErroSefaz::SoapFault("<Fault/>".into()))).await;

    let sefaz = SefazSimulada::com(vec![Err(ErroSefaz::Incerto("tempo esgotado".into()))]);
    let r = consultar(&c, &nota, &sefaz).await.unwrap();
    assert_eq!(r.situacao, SituacaoCancelamento::Incerto);
    assert!(
        notas::detalhe(&c.estado, nota.id)
            .await
            .unwrap()
            .pode_consultar_cancelamento
    );

    let prot = prot_nfe(&nota.chave, "100", "Autorizado o uso da NF-e", Some("135260000000001"));
    let sefaz = SefazSimulada::com(vec![Ok(ret_cons_sit(
        &nota.chave,
        "100",
        "Autorizado o uso da NF-e",
        &prot,
    ))]);
    let r = consultar(&c, &nota, &sefaz).await.unwrap();
    assert_eq!(r.situacao, SituacaoCancelamento::Rejeitado);
    assert!(r.x_motivo.unwrap().contains("não foi registrado"));
    assert_eq!(situacao(&c, &nota).await, Situacao::Autorizada);
    let d = notas::detalhe(&c.estado, nota.id).await.unwrap();
    assert!(d.pode_cancelar && !d.pode_consultar_cancelamento);
    let (r, _) = cancelar(&c, &nota, ret_cancelamento("135", "Evento registrado")).await;
    assert_eq!(r.situacao, SituacaoCancelamento::Registrado);
}

/// CA14: um cancelamento gravado em "enviando" (o app fechou no envio) fica incerto quando o cofre
/// abre de novo.
#[tokio::test]
async fn ca14_enviando_vira_incerto_na_abertura() {
    let c = cenario("cancelamento-ca14-abertura").await;
    let nota = autorizada(&c).await;
    let banco = c.estado.sessao().unwrap().banco;
    banco
        .registrar_pedido_cancelamento(nota.id, JUSTIFICATIVA, "<evento/>")
        .await
        .unwrap();
    drop(banco);
    cofre::bloquear(&c.estado).await.unwrap();
    cofre::abrir(&c.estado, SENHA.into()).await.unwrap();
    let d = notas::detalhe(&c.estado, nota.id).await.unwrap();
    assert_eq!(d.eventos[0].situacao, SituacaoCancelamento::Incerto);
    assert!(d.pode_consultar_cancelamento);
}

/// Cancela com o validador de verdade (XSD embutido e `xmllint` do PATH) e uma SEFAZ que responde
/// 135; devolve o lote enviado e o `procEventoNFe` guardado.
async fn cancelar_com_xmllint(nome: &str) -> (Cenario, String, String) {
    let c = cenario(nome).await;
    let nota = autorizada(&c).await;
    let validador = emissor_nfe::xsd::validador(&c.estado.dados).unwrap();
    let sefaz = SefazSimulada::com(vec![ret_cancelamento("135", "Evento registrado e vinculado a NF-e")]);
    let r = cancelamento::cancelar(&c.estado, c.empresa, nota.id, JUSTIFICATIVA, &validador, |_, _| {
        Ok(&sefaz)
    })
    .await
    .unwrap();
    assert_eq!(r.situacao, SituacaoCancelamento::Registrado);
    let lote = sefaz.pedidos.borrow()[0].1.clone();
    let proc = c
        .estado
        .sessao()
        .unwrap()
        .banco
        .xml_do_cancelamento(r.id, TipoXmlCancelamento::ProcEvento)
        .await
        .unwrap()
        .unwrap();
    (c, lote, proc)
}

/// CA4 e CA7: o lote enviado passa no XSD de `envEventoCancNFe`, e o `procEventoNFe` guardado, no de
/// `procEventoCancNFe`.
#[tokio::test]
#[ignore = "precisa do xmllint no PATH (just test-xml)"]
async fn ca4_ca7_lote_e_proc_validam_no_xsd() {
    let (c, lote, proc) = cancelar_com_xmllint("cancelamento-ca4-xsd").await;
    let validador = emissor_nfe::xsd::validador(&c.estado.dados).unwrap();
    validador.validar(&lote, Esquema::EnvEventoCancelamento).unwrap();
    validador.validar(&proc, Esquema::ProcEventoCancelamento).unwrap();
}

/// CA4: a assinatura do evento enviado confere com o `xmlsec1`.
#[tokio::test]
#[ignore = "precisa do xmllint e do xmlsec1 no PATH (just test-xml)"]
async fn ca4_assinatura_confere_xmlsec1() {
    let (c, lote, _) = cancelar_com_xmllint("cancelamento-ca4-xmlsec1").await;
    let arquivo = c.estado.dados.join("lote-evento.xml");
    std::fs::write(&arquivo, &lote).unwrap();
    let saida = std::process::Command::new("xmlsec1")
        .args(["--verify", "--insecure", "--id-attr:Id"])
        .arg("http://www.portalfiscal.inf.br/nfe:infEvento")
        .arg(&arquivo)
        .output()
        .expect("xmlsec1 no PATH");
    assert!(saida.status.success(), "{}", String::from_utf8_lossy(&saida.stderr));
}
