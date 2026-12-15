//! Exportação do procNFe e do DANFE (spec 0003, R12; CA13 parte e CA18) e da nota cancelada
//! (spec 0005, R9 e R11; CA13) e das cartas de correção (spec 0006, R9; CA13 e CA14).

mod comum;

use std::path::PathBuf;

use comum::*;
use emissor_nfe::emissao::montagem::FormularioEmissao;
use emissor_nfe::servicos::notas;
use emissor_nfe::servicos::{cancelamento, carta_correcao, exportar};
use nfe_db::cancelamentos::TipoXmlCancelamento;
use nfe_db::cartas_correcao::{CartaCorrecao, SituacaoCartaCorrecao, TipoXmlCartaCorrecao};
use nfe_db::notas::{Nota, TipoXml};
use nfe_pdf::{ErroFonte, Fontes};
use nfe_sefaz::ErroSefaz;
use nfe_xml::retornos::exemplos::*;

async fn emitir(c: &Cenario, c_stat: &str, x_motivo: &str) -> Nota {
    let f = FormularioEmissao {
        destinatario_id: c.destinatario,
        itens: vec![linha(c.produto, "2", "50,00")],
        natureza_operacao: "Venda de mercadoria".into(),
        forma_pagamento: "17".into(),
        consumidor_final: true,
        informacoes_complementares: String::new(),
    };
    let prot = prot_nfe("{CHAVE}", c_stat, x_motivo, Some("135260000000001"));
    let sefaz = SefazSimulada::com(vec![Ok(ret_envi_protocolo(&prot))]);
    notas::confirmar(&c.estado, c.empresa, f, comum::esperado(1), &ValidadorAceita, |_, _| {
        Ok(&sefaz)
    })
    .await
    .unwrap()
    .valor
}

fn pasta(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("emissor-nfe-exportar-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn sem_fontes() -> Result<Fontes, ErroFonte> {
    Err(ErroFonte::NaoEncontrada("Liberation Sans", "teste".into()))
}

/// CA18: na pasta vazia ficam o procNFe idêntico ao guardado e o DANFE; de novo na mesma pasta,
/// nada é sobrescrito e o app avisa.
#[tokio::test]
async fn exporta_xml_e_danfe_sem_sobrescrever() {
    if Fontes::do_sistema().is_err() {
        eprintln!("sem as fontes do DANFE neste sistema; teste pulado (como no nfe-pdf)");
        return;
    }
    let c = cenario("exportar-ca18").await;
    let nota = emitir(&c, "100", "Autorizado o uso da NF-e").await;
    let destino = pasta("ca18");
    let r = exportar::exportar(&c.estado, c.empresa, nota.id, &destino)
        .await
        .unwrap();
    let xml = format!("{}-procNFe.xml", nota.chave);
    let pdf = format!("{}-danfe.pdf", nota.chave);
    assert_eq!(r.arquivos, [xml.clone(), pdf.clone()]);

    let banco = c.estado.sessao().unwrap().banco;
    let guardado = banco
        .xml_da_nota(nota.id, &nota.chave, TipoXml::ProcNfe)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(std::fs::read(destino.join(&xml)).unwrap(), guardado.as_bytes());
    let danfe = std::fs::read(destino.join(&pdf)).unwrap();
    assert!(danfe.starts_with(b"%PDF"));

    // Muda o XML exportado para provar que a segunda exportação não toca nele.
    std::fs::write(destino.join(&xml), "alterado").unwrap();
    let erro = exportar::exportar(&c.estado, c.empresa, nota.id, &destino)
        .await
        .unwrap_err();
    assert!(erro.contains("nada foi sobrescrito"), "{erro}");
    assert_eq!(std::fs::read_to_string(destino.join(&xml)).unwrap(), "alterado");
    assert_eq!(std::fs::read(destino.join(&pdf)).unwrap(), danfe);
}

/// Se só um dos arquivos existe, nenhum é gravado.
#[tokio::test]
async fn um_existente_bloqueia_os_dois() {
    let c = cenario("exportar-um").await;
    let nota = emitir(&c, "302", "Uso Denegado: Irregularidade fiscal do destinatario").await;
    let destino = pasta("um");
    let xml = destino.join(format!("{}-procNFe.xml", nota.chave));
    std::fs::write(&xml, "já estava").unwrap();
    let erro = exportar::exportar_com(&c.estado, c.empresa, nota.id, &destino, sem_fontes)
        .await
        .unwrap_err();
    assert!(erro.contains("procNFe.xml"), "{erro}");
    assert_eq!(std::fs::read_to_string(&xml).unwrap(), "já estava");
}

/// CA13: a denegada exporta só o XML (sem DANFE), sem precisar das fontes.
#[tokio::test]
async fn denegada_so_xml() {
    let c = cenario("exportar-denegada").await;
    let nota = emitir(&c, "302", "Uso Denegado: Irregularidade fiscal do destinatario").await;
    let destino = pasta("denegada");
    let r = exportar::exportar_com(&c.estado, c.empresa, nota.id, &destino, sem_fontes)
        .await
        .unwrap();
    assert_eq!(r.arquivos, [format!("{}-procNFe.xml", nota.chave)]);
    assert_eq!(std::fs::read_dir(&destino).unwrap().count(), 1);
}

/// Sem fontes, a autorizada não grava nada (nem o XML pela metade do par).
#[tokio::test]
async fn sem_fontes_nada_gravado() {
    let c = cenario("exportar-sem-fontes").await;
    let nota = emitir(&c, "100", "Autorizado o uso da NF-e").await;
    let destino = pasta("sem-fontes");
    let erro = exportar::exportar_com(&c.estado, c.empresa, nota.id, &destino, sem_fontes)
        .await
        .unwrap_err();
    assert!(erro.contains("DANFE"), "{erro}");
    assert_eq!(std::fs::read_dir(&destino).unwrap().count(), 0);
}

/// Rejeitada não é exportada; nem nota de outro emitente.
#[tokio::test]
async fn so_autorizada_ou_denegada_do_emitente() {
    let c = cenario("exportar-recusa").await;
    let nota = emitir(&c, "100", "Autorizado o uso da NF-e").await;
    let destino = pasta("recusa");
    let erro = exportar::exportar_com(&c.estado, c.empresa + 1, nota.id, &destino, sem_fontes)
        .await
        .unwrap_err();
    assert!(erro.contains("não é do emitente"), "{erro}");

    let c = cenario("exportar-rejeitada").await;
    let sefaz = SefazSimulada::com(vec![Ok(ret_envi_rejeicao("225", "Rejeicao: Falha no Schema XML"))]);
    let f = FormularioEmissao {
        destinatario_id: c.destinatario,
        itens: vec![linha(c.produto, "1", "50,00")],
        natureza_operacao: "Venda de mercadoria".into(),
        forma_pagamento: "17".into(),
        consumidor_final: true,
        informacoes_complementares: String::new(),
    };
    let rejeitada = notas::confirmar(&c.estado, c.empresa, f, comum::esperado(1), &ValidadorAceita, |_, _| {
        Ok(&sefaz)
    })
    .await
    .unwrap();
    let erro = exportar::exportar_com(&c.estado, c.empresa, rejeitada.id, &destino, sem_fontes)
        .await
        .unwrap_err();
    assert!(erro.contains("autorizada, denegada ou cancelada"), "{erro}");
}

/// A exportação fica na auditoria, sem o XML.
#[tokio::test]
async fn auditada() {
    let c = cenario("exportar-auditoria").await;
    let nota = emitir(&c, "302", "Uso Denegado: Irregularidade fiscal do destinatario").await;
    let destino = pasta("auditoria");
    exportar::exportar_com(&c.estado, c.empresa, nota.id, &destino, sem_fontes)
        .await
        .unwrap();
    let banco = c.estado.sessao().unwrap().banco;
    let auditoria = banco.auditoria(50).await.unwrap();
    let (_, _, empresa, detalhe) = auditoria
        .iter()
        .find(|(_, acao, _, _)| acao == "nfe_exportada")
        .expect("auditada");
    assert_eq!(*empresa, Some(c.empresa));
    let detalhe = detalhe.as_deref().unwrap();
    assert!(detalhe.contains(&nota.chave) && detalhe.ends_with("XML"), "{detalhe}");
    assert!(!detalhe.contains('<'));
}

/// Cancela a nota com a resposta dada para o evento.
async fn cancelar(c: &Cenario, nota: &Nota, resposta: Result<String, ErroSefaz>) {
    let sefaz = SefazSimulada::com(vec![resposta]);
    cancelamento::cancelar(
        &c.estado,
        c.empresa,
        nota.id,
        "Nota emitida com o destinatario errado",
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap();
}

fn registrado() -> Result<String, ErroSefaz> {
    Ok(ret_evento(
        "{CHAVE}",
        "135",
        "Evento registrado",
        Some("135260000000002"),
    ))
}

/// Spec 0005, CA13: a cancelada grava o procNFe e o procEventoNFe idênticos aos guardados e o DANFE
/// com "CANCELADA"; exportando de novo, nada é sobrescrito.
#[tokio::test]
async fn cancelada_exporta_os_tres_sem_sobrescrever() {
    if Fontes::do_sistema().is_err() {
        eprintln!("sem as fontes do DANFE neste sistema; teste pulado (como no nfe-pdf)");
        return;
    }
    let c = cenario("exportar-cancelada").await;
    let nota = emitir(&c, "100", "Autorizado o uso da NF-e").await;
    cancelar(&c, &nota, registrado()).await;
    let destino = pasta("cancelada");
    let r = exportar::exportar(&c.estado, c.empresa, nota.id, &destino)
        .await
        .unwrap();
    let xml = format!("{}-procNFe.xml", nota.chave);
    let evento = format!("{}-110111-01-procEventoNFe.xml", nota.chave);
    let pdf = format!("{}-danfe.pdf", nota.chave);
    assert_eq!(r.arquivos, [xml.clone(), evento.clone(), pdf.clone()]);

    let banco = c.estado.sessao().unwrap().banco;
    let proc_nfe = banco
        .xml_da_nota(nota.id, &nota.chave, TipoXml::ProcNfe)
        .await
        .unwrap()
        .unwrap();
    let pedido = banco.cancelamento_registrado(nota.id).await.unwrap().unwrap();
    let proc_evento = banco
        .xml_do_cancelamento(pedido.id, TipoXmlCancelamento::ProcEvento)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(std::fs::read(destino.join(&xml)).unwrap(), proc_nfe.as_bytes());
    assert_eq!(std::fs::read(destino.join(&evento)).unwrap(), proc_evento.as_bytes());
    let danfe = std::fs::read(destino.join(&pdf)).unwrap();
    assert!(danfe.starts_with(b"%PDF"));
    // O PDF da cancelada não é o da autorizada (tem a marca).
    assert_ne!(
        danfe,
        nfe_pdf::gerar_danfe(&proc_nfe, &Fontes::do_sistema().unwrap()).unwrap()
    );

    std::fs::write(destino.join(&evento), "alterado").unwrap();
    let erro = exportar::exportar(&c.estado, c.empresa, nota.id, &destino)
        .await
        .unwrap_err();
    assert!(erro.contains("nada foi sobrescrito"), "{erro}");
    assert_eq!(std::fs::read_to_string(destino.join(&evento)).unwrap(), "alterado");
    assert_eq!(std::fs::read(destino.join(&xml)).unwrap(), proc_nfe.as_bytes());

    let auditoria = banco.auditoria(50).await.unwrap();
    let (_, _, _, detalhe) = auditoria
        .iter()
        .find(|(_, acao, _, _)| acao == "nfe_cancelada_exportada")
        .expect("auditada");
    let detalhe = detalhe.as_deref().unwrap();
    assert!(detalhe.contains(&nota.chave), "{detalhe}");
    assert!(detalhe.contains("cStat 135"), "{detalhe}");
    assert!(
        !detalhe.contains('<') && !detalhe.contains("destinatario errado"),
        "{detalhe}"
    );
}

/// Sem fontes, a cancelada não grava nada.
#[tokio::test]
async fn cancelada_sem_fontes_nada_gravado() {
    let c = cenario("exportar-cancelada-sem-fontes").await;
    let nota = emitir(&c, "100", "Autorizado o uso da NF-e").await;
    cancelar(&c, &nota, registrado()).await;
    let destino = pasta("cancelada-sem-fontes");
    let erro = exportar::exportar_com(&c.estado, c.empresa, nota.id, &destino, sem_fontes)
        .await
        .unwrap_err();
    assert!(erro.contains("DANFE"), "{erro}");
    assert_eq!(std::fs::read_dir(&destino).unwrap().count(), 0);
}

/// Spec 0005, R6: com o cancelamento pendente de confirmação, a nota não é exportada.
#[tokio::test]
async fn cancelamento_incerto_nao_exporta() {
    let c = cenario("exportar-cancelamento-incerto").await;
    let nota = emitir(&c, "100", "Autorizado o uso da NF-e").await;
    cancelar(&c, &nota, Err(ErroSefaz::Incerto("tempo esgotado".into()))).await;
    let destino = pasta("cancelamento-incerto");
    let erro = exportar::exportar_com(&c.estado, c.empresa, nota.id, &destino, sem_fontes)
        .await
        .unwrap_err();
    assert!(erro.contains("Consultar na SEFAZ"), "{erro}");
    assert_eq!(std::fs::read_dir(&destino).unwrap().count(), 0);
}

/// Envia uma carta de correção da nota com a resposta dada.
async fn corrigir(c: &Cenario, nota: &Nota, resposta: Result<String, ErroSefaz>) -> CartaCorrecao {
    let sefaz = SefazSimulada::com(vec![resposta]);
    carta_correcao::enviar(
        &c.estado,
        c.empresa,
        nota.id,
        "Endereco de entrega: Rua Segredo, 10",
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap()
    .valor
}

fn carta_registrada(seq: u8) -> Result<String, ErroSefaz> {
    Ok(ret_evento_de(
        "{CHAVE}",
        "110110",
        seq,
        "135",
        "Evento registrado",
        Some("135260000000003"),
    ))
}

/// O `procEventoNFe` guardado da carta.
async fn proc_da_carta(c: &Cenario, carta: &CartaCorrecao) -> String {
    c.estado
        .sessao()
        .unwrap()
        .banco
        .xml_da_carta_correcao(carta.id, TipoXmlCartaCorrecao::ProcEvento)
        .await
        .unwrap()
        .unwrap()
}

/// Spec 0006, CA13: a autorizada com as cartas 1 e 2 registradas e uma rejeitada grava o procNFe, o
/// DANFE de hoje e os dois procEventoNFe da CC-e, idênticos aos guardados; de novo, nada é
/// sobrescrito.
#[tokio::test]
async fn autorizada_com_cartas_exporta_cada_carta_registrada() {
    if Fontes::do_sistema().is_err() {
        eprintln!("sem as fontes do DANFE neste sistema; teste pulado (como no nfe-pdf)");
        return;
    }
    let c = cenario("exportar-cce").await;
    let nota = emitir(&c, "100", "Autorizado o uso da NF-e").await;
    let primeira = corrigir(&c, &nota, carta_registrada(1)).await;
    let rejeitada = corrigir(
        &c,
        &nota,
        Ok(ret_evento_de("{CHAVE}", "110110", 2, "490", "Rejeicao", None)),
    )
    .await;
    assert_eq!(rejeitada.situacao, SituacaoCartaCorrecao::Rejeitado);
    let segunda = corrigir(&c, &nota, carta_registrada(2)).await;
    let destino = pasta("cce");
    let r = exportar::exportar(&c.estado, c.empresa, nota.id, &destino)
        .await
        .unwrap();
    let xml = format!("{}-procNFe.xml", nota.chave);
    let cce1 = format!("{}-110110-01-procEventoNFe.xml", nota.chave);
    let cce2 = format!("{}-110110-02-procEventoNFe.xml", nota.chave);
    let pdf = format!("{}-danfe.pdf", nota.chave);
    assert_eq!(r.arquivos, [xml.clone(), cce1.clone(), cce2.clone(), pdf.clone()]);
    assert_eq!(std::fs::read_dir(&destino).unwrap().count(), 4);
    assert_eq!(
        std::fs::read(destino.join(&cce1)).unwrap(),
        proc_da_carta(&c, &primeira).await.as_bytes()
    );
    assert_eq!(
        std::fs::read(destino.join(&cce2)).unwrap(),
        proc_da_carta(&c, &segunda).await.as_bytes()
    );
    // O DANFE não muda com a carta de correção.
    let banco = c.estado.sessao().unwrap().banco;
    let proc_nfe = banco
        .xml_da_nota(nota.id, &nota.chave, TipoXml::ProcNfe)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        std::fs::read(destino.join(&pdf)).unwrap(),
        nfe_pdf::gerar_danfe(&proc_nfe, &Fontes::do_sistema().unwrap()).unwrap()
    );

    std::fs::remove_file(destino.join(&xml)).unwrap();
    let erro = exportar::exportar(&c.estado, c.empresa, nota.id, &destino)
        .await
        .unwrap_err();
    assert!(erro.contains("nada foi sobrescrito") && erro.contains(&cce2), "{erro}");
    assert!(!destino.join(&xml).exists());

    let auditoria = banco.auditoria(50).await.unwrap();
    let (_, _, _, detalhe) = auditoria
        .iter()
        .find(|(_, acao, _, _)| acao == "nfe_exportada")
        .expect("auditada");
    let detalhe = detalhe.as_deref().unwrap();
    assert!(detalhe.contains("cartas de correção nSeqEvento 1, 2"), "{detalhe}");
    assert!(!detalhe.contains("Segredo") && !detalhe.contains('<'), "{detalhe}");
}

/// Spec 0006, CA14: a cancelada com uma carta registrada grava os arquivos da cancelada e o
/// procEventoNFe da carta.
#[tokio::test]
async fn cancelada_com_carta_exporta_os_quatro() {
    if Fontes::do_sistema().is_err() {
        eprintln!("sem as fontes do DANFE neste sistema; teste pulado (como no nfe-pdf)");
        return;
    }
    let c = cenario("exportar-cancelada-cce").await;
    let nota = emitir(&c, "100", "Autorizado o uso da NF-e").await;
    let carta = corrigir(&c, &nota, carta_registrada(1)).await;
    cancelar(&c, &nota, registrado()).await;
    let destino = pasta("cancelada-cce");
    let r = exportar::exportar(&c.estado, c.empresa, nota.id, &destino)
        .await
        .unwrap();
    let cce = format!("{}-110110-01-procEventoNFe.xml", nota.chave);
    assert_eq!(
        r.arquivos,
        [
            format!("{}-procNFe.xml", nota.chave),
            format!("{}-110111-01-procEventoNFe.xml", nota.chave),
            cce.clone(),
            format!("{}-danfe.pdf", nota.chave),
        ]
    );
    assert_eq!(
        std::fs::read(destino.join(&cce)).unwrap(),
        proc_da_carta(&c, &carta).await.as_bytes()
    );
}

/// Spec 0006, R6 e CA14: a carta pendente não impede exportar nem entra; sem fontes, a autorizada
/// com carta não grava nada.
#[tokio::test]
async fn carta_incerta_exporta_sem_ela_e_sem_fontes_nada_gravado() {
    let c = cenario("exportar-cce-incerta").await;
    let nota = emitir(&c, "100", "Autorizado o uso da NF-e").await;
    corrigir(&c, &nota, carta_registrada(1)).await;
    let incerta = corrigir(&c, &nota, Err(ErroSefaz::Incerto("tempo esgotado".into()))).await;
    assert_eq!(incerta.situacao, SituacaoCartaCorrecao::Incerto);
    let destino = pasta("cce-incerta");
    let erro = exportar::exportar_com(&c.estado, c.empresa, nota.id, &destino, sem_fontes)
        .await
        .unwrap_err();
    assert!(erro.contains("DANFE"), "{erro}");
    assert_eq!(std::fs::read_dir(&destino).unwrap().count(), 0);
    if Fontes::do_sistema().is_err() {
        return;
    }
    let r = exportar::exportar(&c.estado, c.empresa, nota.id, &destino)
        .await
        .unwrap();
    assert_eq!(r.arquivos.len(), 3);
    assert!(r.arquivos[1].ends_with("-110110-01-procEventoNFe.xml"));
}
