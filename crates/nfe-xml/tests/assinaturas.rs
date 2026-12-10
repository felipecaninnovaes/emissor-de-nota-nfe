//! CA7 (R6) e R7: NF-e, eventos de cancelamento e de carta de correção (spec 0006) e inutilização assinados conferem (pelo nosso
//! verificador e pelo `xmlsec1`), e cada pedido enviado passa no XSD oficial (`xmllint`).

use chrono::DateTime;
use nfe_cert::CertificadoA1;
use nfe_core::{Ambiente, ChaveAcesso, Cnpj, Correcao, FaixaInutilizacao, Justificativa, NumeroNf, Serie, Uf};
use nfe_xml::nfe::dados_de_exemplo;
use nfe_xml::{
    DocumentoAssinado, Esquema, PedidoCancelamento, PedidoCartaCorrecao, PedidoInutilizacao, ValidadorXsd, Xmllint,
    gerar_evento_cancelamento, gerar_evento_carta_correcao, gerar_inutilizacao, gerar_nfe, lote_evento, lote_nfe,
    pedido_consulta_protocolo, pedido_consulta_recibo, pedido_status, verificar,
};

const PFX: &[u8] = include_bytes!("../../nfe-cert/tests/fixtures/teste-ecnpj-aes.pfx");

fn certificado() -> CertificadoA1 {
    CertificadoA1::carregar(PFX, "1234").unwrap()
}

fn nfe_assinada(ambiente: Ambiente) -> (ChaveAcesso, String) {
    let mut dados = dados_de_exemplo();
    dados.ambiente = ambiente;
    let nfe = gerar_nfe(&dados).unwrap();
    let xml = nfe.assinar(&certificado()).unwrap();
    (nfe.chave, xml)
}

fn cancelamento(chave: ChaveAcesso, ambiente: Ambiente) -> DocumentoAssinado {
    let p = PedidoCancelamento {
        ambiente,
        chave,
        cnpj: Cnpj::parse("11222333000181").unwrap(),
        protocolo: "135260000000001".into(),
        justificativa: Justificativa::new("Nota emitida em teste de homologacao").unwrap(),
        data: DateTime::parse_from_rfc3339("2026-12-01T10:05:00-03:00").unwrap(),
        sequencia: 1,
    };
    gerar_evento_cancelamento(&p, &certificado()).unwrap()
}

fn carta_correcao(chave: ChaveAcesso, ambiente: Ambiente) -> DocumentoAssinado {
    let p = PedidoCartaCorrecao {
        ambiente,
        chave,
        cnpj: Cnpj::parse("11222333000181").unwrap(),
        correcao: Correcao::new("Endereço de entrega: Rua A & B < 10, São Paulo").unwrap(),
        data: DateTime::parse_from_rfc3339("2026-12-01T10:05:00-03:00").unwrap(),
        sequencia: 2,
    };
    gerar_evento_carta_correcao(&p, &certificado()).unwrap()
}

fn inutilizacao() -> DocumentoAssinado {
    let n = |v| NumeroNf::new(v).unwrap();
    let p = PedidoInutilizacao {
        uf: Uf::Sp,
        ano: 2026,
        cnpj: Cnpj::parse("11222333000181").unwrap(),
        serie: Serie::new(1).unwrap(),
        faixa: FaixaInutilizacao::new(n(124), n(125)).unwrap(),
        justificativa: Justificativa::new("Numeracao pulada em teste de homologacao").unwrap(),
    };
    gerar_inutilizacao(&p, &certificado()).unwrap()
}

const AMBIENTES: [Ambiente; 2] = [Ambiente::Homologacao, Ambiente::Producao];

#[test]
fn tres_assinaturas_conferem() {
    for ambiente in AMBIENTES {
        let (chave, nfe) = nfe_assinada(ambiente);
        let evento = cancelamento(chave.clone(), ambiente);
        let carta = carta_correcao(chave, ambiente);
        let inut = inutilizacao();
        for xml in [&nfe, &evento.xml, &carta.xml, &inut.xml] {
            assert_eq!(verificar(xml).unwrap().len(), 1);
        }
        // Dentro do lote a assinatura continua valendo (mesmo namespace herdado).
        verificar(&lote_nfe(&nfe, 1)).unwrap();
        verificar(&lote_evento(&evento.xml, 1)).unwrap();
        verificar(&lote_evento(&carta.xml, 1)).unwrap();
    }
}

#[test]
#[ignore = "requer xmlsec1 no PATH"]
fn tres_assinaturas_conferem_xmlsec1() {
    for ambiente in AMBIENTES {
        assinaturas_conferem_xmlsec1(ambiente);
    }
}

fn assinaturas_conferem_xmlsec1(ambiente: Ambiente) {
    let (chave, nfe) = nfe_assinada(ambiente);
    let evento = cancelamento(chave.clone(), ambiente);
    let carta = carta_correcao(chave, ambiente);
    let inut = inutilizacao();
    let dir = std::env::temp_dir().join(format!("nfe-xml-xmlsec1-pedidos-{}", ambiente.texto()));
    std::fs::create_dir_all(&dir).unwrap();
    for (nome, xml, grupo) in [
        ("nfe.xml", nfe.as_str(), "infNFe"),
        ("evento.xml", evento.xml.as_str(), "infEvento"),
        ("carta.xml", carta.xml.as_str(), "infEvento"),
        ("inut.xml", inut.xml.as_str(), "infInut"),
    ] {
        let arquivo = dir.join(nome);
        std::fs::write(&arquivo, xml).unwrap();
        let saida = std::process::Command::new("xmlsec1")
            .args(["--verify", "--insecure", "--id-attr:Id"])
            .arg(format!("http://www.portalfiscal.inf.br/nfe:{grupo}"))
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

#[test]
#[ignore = "requer xmllint no PATH"]
fn pedidos_validam_no_xsd_oficial() {
    let v = Xmllint::padrao();
    for ambiente in AMBIENTES {
        let (chave, nfe) = nfe_assinada(ambiente);
        let evento = cancelamento(chave.clone(), ambiente);
        let casos = [
            (lote_nfe(&nfe, 1), Esquema::EnviNFe),
            (pedido_status(ambiente, Uf::Sp), Esquema::ConsStatServ),
            (pedido_consulta_protocolo(ambiente, &chave), Esquema::ConsSitNFe),
            (
                pedido_consulta_recibo(ambiente, "351000000000001").unwrap(),
                Esquema::ConsReciNFe,
            ),
            (inutilizacao().xml, Esquema::InutNFe),
            (lote_evento(&evento.xml, 1), Esquema::EnvEventoCancelamento),
            (
                lote_evento(&carta_correcao(chave.clone(), ambiente).xml, 1),
                Esquema::EnvEventoCartaCorrecao,
            ),
        ];
        for (xml, esquema) in casos {
            v.validar(&xml, esquema)
                .unwrap_or_else(|e| panic!("{ambiente:?} {esquema:?}: {e}"));
        }
    }
}
