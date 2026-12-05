//! Exportação do procNFe e do DANFE (spec 0003, R12; CA13 parte e CA18).

mod comum;

use std::path::PathBuf;

use comum::*;
use emissor_nfe::emissao::montagem::FormularioEmissao;
use emissor_nfe::servicos::exportar;
use emissor_nfe::servicos::notas;
use nfe_db::notas::{Nota, TipoXml};
use nfe_pdf::{ErroFonte, Fontes};
use nfe_xml::retornos::exemplos::*;

async fn emitir(c: &Cenario, c_stat: &str, x_motivo: &str) -> Nota {
    let f = FormularioEmissao {
        destinatario_id: c.destinatario,
        produto_id: c.produto,
        quantidade: "2".into(),
        preco_unitario: "50,00".into(),
        natureza_operacao: "Venda de mercadoria".into(),
        forma_pagamento: "17".into(),
        consumidor_final: true,
    };
    let prot = prot_nfe("{CHAVE}", c_stat, x_motivo, Some("135260000000001"));
    let sefaz = SefazSimulada::com(vec![Ok(ret_envi_protocolo(&prot))]);
    notas::confirmar(&c.estado, c.empresa, f, 1, &ValidadorAceita, |_| Ok(&sefaz))
        .await
        .unwrap()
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
        produto_id: c.produto,
        quantidade: "1".into(),
        preco_unitario: "50,00".into(),
        natureza_operacao: "Venda de mercadoria".into(),
        forma_pagamento: "17".into(),
        consumidor_final: true,
    };
    let rejeitada = notas::confirmar(&c.estado, c.empresa, f, 1, &ValidadorAceita, |_| Ok(&sefaz))
        .await
        .unwrap();
    let erro = exportar::exportar_com(&c.estado, c.empresa, rejeitada.id, &destino, sem_fontes)
        .await
        .unwrap_err();
    assert!(erro.contains("autorizada ou denegada"), "{erro}");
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
