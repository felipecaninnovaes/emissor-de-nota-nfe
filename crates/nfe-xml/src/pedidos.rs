//! Pedidos aos web services (spec 0001, R6 e R8): lote de autorização (`enviNFe`), status do
//! serviço, consulta de protocolo e de recibo, evento de cancelamento (110111) e inutilização.
//! Evento e inutilização saem assinados; a NF-e entra no lote já assinada.

use chrono::{DateTime, FixedOffset};
use nfe_core::{ChaveAcesso, Cnpj, FaixaInutilizacao, Justificativa, MODELO_NFE, Serie, Uf};

use crate::assinatura::{Assinante, ErroAssinatura, assinar};
use crate::escrita::Xml;
use crate::nfe::{NS_NFE, TP_AMB_HOMOLOGACAO, VERSAO_NFE};

/// Versão do leiaute de eventos.
pub const VERSAO_EVENTO: &str = "1.00";

/// `tpEvento` do cancelamento.
pub const TP_EVENTO_CANCELAMENTO: &str = "110111";

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PedidoInvalido {
    #[error("{campo}: esperado {esperado}")]
    Formato {
        campo: &'static str,
        esperado: &'static str,
    },
}

fn so_digitos(campo: &'static str, valor: &str, tamanho: usize, esperado: &'static str) -> Result<(), PedidoInvalido> {
    if valor.len() == tamanho && valor.chars().all(|c| c.is_ascii_digit()) {
        Ok(())
    } else {
        Err(PedidoInvalido::Formato { campo, esperado })
    }
}

fn data_hora(d: &DateTime<FixedOffset>) -> String {
    d.format("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

/// `consStatServ`: status do serviço de autorização da UF.
pub fn pedido_status(uf: Uf) -> String {
    let mut x = Xml::com_declaracao(256);
    x.abrir_com("consStatServ", &[("xmlns", NS_NFE), ("versao", VERSAO_NFE)]);
    x.campo("tpAmb", TP_AMB_HOMOLOGACAO);
    x.campo("cUF", uf.codigo().to_string());
    x.campo("xServ", "STATUS");
    x.fechar("consStatServ");
    x.0
}

/// `consSitNFe`: situação e protocolo de uma NF-e pela chave.
pub fn pedido_consulta_protocolo(chave: &ChaveAcesso) -> String {
    let mut x = Xml::com_declaracao(256);
    x.abrir_com("consSitNFe", &[("xmlns", NS_NFE), ("versao", VERSAO_NFE)]);
    x.campo("tpAmb", TP_AMB_HOMOLOGACAO);
    x.campo("xServ", "CONSULTAR");
    x.campo("chNFe", chave.as_str());
    x.fechar("consSitNFe");
    x.0
}

/// `consReciNFe`: resultado do processamento de um lote pelo número do recibo.
pub fn pedido_consulta_recibo(recibo: &str) -> Result<String, PedidoInvalido> {
    so_digitos("nRec", recibo, 15, "15 dígitos")?;
    let mut x = Xml::com_declaracao(256);
    x.abrir_com("consReciNFe", &[("xmlns", NS_NFE), ("versao", VERSAO_NFE)]);
    x.campo("tpAmb", TP_AMB_HOMOLOGACAO);
    x.campo("nRec", recibo);
    x.fechar("consReciNFe");
    Ok(x.0)
}

/// `enviNFe` síncrono (`indSinc` 1) com uma NF-e já assinada por este crate.
pub fn lote_nfe(nfe_assinada: &str, id_lote: u64) -> String {
    let mut x = Xml::com_declaracao(nfe_assinada.len() + 256);
    x.abrir_com("enviNFe", &[("xmlns", NS_NFE), ("versao", VERSAO_NFE)]);
    x.campo("idLote", id_lote.to_string());
    x.campo("indSinc", "1");
    x.embutir(nfe_assinada);
    x.fechar("enviNFe");
    x.0
}

/// Dados do pedido de cancelamento.
#[derive(Debug, Clone)]
pub struct PedidoCancelamento {
    pub chave: ChaveAcesso,
    pub cnpj: Cnpj,
    /// Protocolo de autorização (`nProt`, 15 dígitos).
    pub protocolo: String,
    pub justificativa: Justificativa,
    pub data: DateTime<FixedOffset>,
    /// `nSeqEvento` (1 para o primeiro pedido).
    pub sequencia: u8,
}

/// Documento montado e assinado, com o `Id` do grupo assinado.
#[derive(Debug, Clone)]
pub struct DocumentoAssinado {
    pub id: String,
    pub xml: String,
}

/// Monta e assina o `evento` de cancelamento (sem o lote).
pub fn gerar_evento_cancelamento(
    p: &PedidoCancelamento,
    assinante: &impl Assinante,
) -> Result<DocumentoAssinado, ErroPedido> {
    so_digitos("nProt", &p.protocolo, 15, "15 dígitos")?;
    if !(1..=20).contains(&p.sequencia) {
        return Err(PedidoInvalido::Formato {
            campo: "nSeqEvento",
            esperado: "1 a 20",
        }
        .into());
    }
    let id = format!("ID{TP_EVENTO_CANCELAMENTO}{}{:02}", p.chave, p.sequencia);
    let mut x = Xml::com_declaracao(1024);
    x.abrir_com("evento", &[("xmlns", NS_NFE), ("versao", VERSAO_EVENTO)]);
    x.abrir_com("infEvento", &[("Id", &id)]);
    // Órgão autor do evento: a UF da chave.
    x.campo("cOrgao", &p.chave.as_str()[..2]);
    x.campo("tpAmb", TP_AMB_HOMOLOGACAO);
    x.campo("CNPJ", p.cnpj.as_str());
    x.campo("chNFe", p.chave.as_str());
    x.campo("dhEvento", data_hora(&p.data));
    x.campo("tpEvento", TP_EVENTO_CANCELAMENTO);
    x.campo("nSeqEvento", p.sequencia.to_string());
    x.campo("verEvento", VERSAO_EVENTO);
    x.abrir_com("detEvento", &[("versao", VERSAO_EVENTO)]);
    x.campo("descEvento", "Cancelamento");
    x.campo("nProt", &p.protocolo);
    x.campo("xJust", p.justificativa.as_str());
    x.fechar("detEvento");
    x.fechar("infEvento");
    x.fechar("evento");
    let xml = assinar(&x.0, &id, assinante)?;
    Ok(DocumentoAssinado { id, xml })
}

/// `envEvento` com um evento já assinado por este crate.
pub fn lote_evento(evento_assinado: &str, id_lote: u64) -> String {
    let mut x = Xml::com_declaracao(evento_assinado.len() + 256);
    x.abrir_com("envEvento", &[("xmlns", NS_NFE), ("versao", VERSAO_EVENTO)]);
    x.campo("idLote", id_lote.to_string());
    x.embutir(evento_assinado);
    x.fechar("envEvento");
    x.0
}

/// Dados do pedido de inutilização de uma faixa de numeração.
#[derive(Debug, Clone)]
pub struct PedidoInutilizacao {
    pub uf: Uf,
    /// Ano da inutilização (4 dígitos; vai com 2 no XML).
    pub ano: i32,
    pub cnpj: Cnpj,
    pub serie: Serie,
    pub faixa: FaixaInutilizacao,
    pub justificativa: Justificativa,
}

/// Monta e assina o `inutNFe`.
pub fn gerar_inutilizacao(p: &PedidoInutilizacao, assinante: &impl Assinante) -> Result<DocumentoAssinado, ErroPedido> {
    if !(2000..=2099).contains(&p.ano) {
        return Err(PedidoInvalido::Formato {
            campo: "ano",
            esperado: "2000 a 2099",
        }
        .into());
    }
    let ano = format!("{:02}", p.ano % 100);
    let id = format!(
        "ID{:02}{ano}{}{:02}{:03}{:09}{:09}",
        p.uf.codigo(),
        p.cnpj.as_str(),
        MODELO_NFE,
        p.serie.valor(),
        p.faixa.inicio.valor(),
        p.faixa.fim.valor(),
    );
    let mut x = Xml::com_declaracao(1024);
    x.abrir_com("inutNFe", &[("xmlns", NS_NFE), ("versao", VERSAO_NFE)]);
    x.abrir_com("infInut", &[("Id", &id)]);
    x.campo("tpAmb", TP_AMB_HOMOLOGACAO);
    x.campo("xServ", "INUTILIZAR");
    x.campo("cUF", p.uf.codigo().to_string());
    x.campo("ano", &ano);
    x.campo("CNPJ", p.cnpj.as_str());
    x.campo("mod", MODELO_NFE.to_string());
    x.campo("serie", p.serie.to_string());
    x.campo("nNFIni", p.faixa.inicio.to_string());
    x.campo("nNFFin", p.faixa.fim.to_string());
    x.campo("xJust", p.justificativa.as_str());
    x.fechar("infInut");
    x.fechar("inutNFe");
    let xml = assinar(&x.0, &id, assinante)?;
    Ok(DocumentoAssinado { id, xml })
}

#[derive(Debug, thiserror::Error)]
pub enum ErroPedido {
    #[error(transparent)]
    Invalido(#[from] PedidoInvalido),
    #[error(transparent)]
    Assinatura(#[from] ErroAssinatura),
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfe_core::NumeroNf;

    fn chave() -> ChaveAcesso {
        ChaveAcesso::parse("35261211222333000181550010000001231123456780").unwrap()
    }

    #[test]
    fn status_consulta_e_recibo() {
        assert_eq!(
            pedido_status(Uf::Sp),
            r#"<?xml version="1.0" encoding="UTF-8"?><consStatServ xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00"><tpAmb>2</tpAmb><cUF>35</cUF><xServ>STATUS</xServ></consStatServ>"#
        );
        assert!(
            pedido_consulta_protocolo(&chave()).contains("<chNFe>35261211222333000181550010000001231123456780</chNFe>")
        );
        assert!(
            pedido_consulta_recibo("351000000000001")
                .unwrap()
                .contains("<nRec>351000000000001</nRec>")
        );
        assert!(pedido_consulta_recibo("123").is_err());
    }

    #[test]
    fn lote_embute_a_nfe_sem_declaracao() {
        let lote = lote_nfe(
            r#"<?xml version="1.0" encoding="UTF-8"?><NFe xmlns="http://www.portalfiscal.inf.br/nfe"/>"#,
            7,
        );
        assert!(lote.contains(r#"<idLote>7</idLote><indSinc>1</indSinc><NFe xmlns="#));
        assert_eq!(lote.matches("<?xml").count(), 1);
    }

    #[test]
    fn id_da_inutilizacao_tem_id_mais_41_digitos() {
        struct SemAssinar;
        impl Assinante for SemAssinar {
            fn certificado_der(&self) -> &[u8] {
                &[]
            }
            fn assinar_rsa_sha1(&self, _: &[u8]) -> Result<Vec<u8>, ErroAssinatura> {
                Ok(vec![0])
            }
        }
        let n = |v| NumeroNf::new(v).unwrap();
        let p = PedidoInutilizacao {
            uf: Uf::Sp,
            ano: 2026,
            cnpj: Cnpj::parse("11222333000181").unwrap(),
            serie: Serie::new(1).unwrap(),
            faixa: FaixaInutilizacao::new(n(10), n(12)).unwrap(),
            justificativa: Justificativa::new("Numeração pulada por falha no sistema").unwrap(),
        };
        let doc = gerar_inutilizacao(&p, &SemAssinar).unwrap();
        assert_eq!(doc.id, "ID35261122233300018155001000000010000000012");
        assert_eq!(doc.id.len(), 43);
        assert!(doc.xml.contains("<ano>26</ano>"));
    }
}
