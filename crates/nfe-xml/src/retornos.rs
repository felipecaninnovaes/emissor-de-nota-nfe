//! Leitura dos retornos da SEFAZ (spec 0001, R9): `cStat`, `xMotivo`, `nProt`, `dhRecbto`, `nRec` e
//! os grupos `protNFe`, `retEvento` e `retInutNFe` **recortados byte a byte** do XML recebido, para
//! montar os arquivos `proc` sem re-serializar.
//!
//! Os leitores aceitam tanto o elemento de retorno sozinho quanto o envelope SOAP inteiro: procuram
//! o elemento pelo nome no namespace da NF-e.

use roxmltree::{Document, Node};

use crate::nfe::NS_NFE;

#[derive(Debug, thiserror::Error)]
pub enum ErroRetorno {
    #[error("XML de retorno ilegível: {0}")]
    Xml(#[from] roxmltree::Error),
    #[error("o retorno não contém {0}")]
    SemElemento(&'static str),
    #[error("cStat inválido no retorno: {0:?}")]
    CStat(String),
}

/// `cStat` e `xMotivo` de um retorno ou de um protocolo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Situacao {
    pub c_stat: u16,
    pub x_motivo: String,
}

/// `protNFe` de uma NF-e.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Protocolo {
    pub situacao: Situacao,
    pub chave: String,
    pub n_prot: Option<String>,
    pub dh_recbto: Option<String>,
    /// O elemento `protNFe` exatamente como veio.
    pub xml: String,
}

impl Protocolo {
    /// 100 (autorizado o uso) ou 150 (autorizado fora de prazo).
    pub fn autorizado(&self) -> bool {
        matches!(self.situacao.c_stat, 100 | 150)
    }

    /// Uso denegado (110, 301, 302 ou 303): o número foi consumido e a NF-e não pode circular, mas o
    /// `nfeProc` precisa ser guardado.
    pub fn denegado(&self) -> bool {
        matches!(self.situacao.c_stat, 110 | 301 | 302 | 303)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetornoStatus {
    pub situacao: Situacao,
    pub dh_recbto: Option<String>,
    pub t_med: Option<String>,
}

/// `retEnviNFe`: protocolo (envio síncrono processado) ou recibo (103, processar depois).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetornoAutorizacao {
    pub situacao: Situacao,
    pub dh_recbto: Option<String>,
    pub recibo: Option<String>,
    pub protocolo: Option<Protocolo>,
}

/// `retConsReciNFe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetornoConsultaRecibo {
    pub situacao: Situacao,
    pub protocolos: Vec<Protocolo>,
}

/// `retConsSitNFe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetornoConsultaProtocolo {
    pub situacao: Situacao,
    pub protocolo: Option<Protocolo>,
}

/// `retEvento` de um evento do lote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetEvento {
    pub situacao: Situacao,
    pub n_prot: Option<String>,
    pub dh_reg_evento: Option<String>,
    pub ch_nfe: Option<String>,
    pub tp_evento: Option<String>,
    pub n_seq_evento: Option<String>,
    /// O elemento `retEvento` exatamente como veio.
    pub xml: String,
    /// Na consulta: o `evento` do mesmo `procEventoNFe`, exatamente como veio (o que a SEFAZ
    /// registrou). No retorno do envio não existe.
    pub evento: Option<String>,
}

impl RetEvento {
    /// 135 (registrado e vinculado), 136 (registrado, não vinculado) ou 155 (cancelamento fora de prazo).
    pub fn registrado(&self) -> bool {
        matches!(self.situacao.c_stat, 135 | 136 | 155)
    }
}

/// `retEnvEvento`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetornoEvento {
    pub situacao: Situacao,
    pub eventos: Vec<RetEvento>,
}

/// `retInutNFe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetornoInutilizacao {
    pub situacao: Situacao,
    pub n_prot: Option<String>,
    pub dh_recbto: Option<String>,
    /// O elemento `retInutNFe` exatamente como veio.
    pub xml: String,
}

impl RetornoInutilizacao {
    /// 102: inutilização homologada.
    pub fn homologada(&self) -> bool {
        self.situacao.c_stat == 102
    }
}

fn e_nfe(no: &Node<'_, '_>, nome: &str) -> bool {
    no.is_element() && no.tag_name().name() == nome && no.tag_name().namespace() == Some(NS_NFE)
}

fn primeiro<'a, 'i>(doc: &'a Document<'i>, nome: &'static str) -> Result<Node<'a, 'i>, ErroRetorno> {
    doc.descendants()
        .find(|n| e_nfe(n, nome))
        .ok_or(ErroRetorno::SemElemento(nome))
}

fn filho<'a, 'i>(no: Node<'a, 'i>, nome: &str) -> Option<Node<'a, 'i>> {
    no.children().find(|n| e_nfe(n, nome))
}

fn texto(no: Node<'_, '_>, nome: &str) -> Option<String> {
    filho(no, nome).and_then(|n| n.text()).map(|t| t.trim().to_string())
}

fn situacao(no: Node<'_, '_>) -> Result<Situacao, ErroRetorno> {
    let c_stat = texto(no, "cStat").ok_or(ErroRetorno::SemElemento("cStat"))?;
    Ok(Situacao {
        c_stat: c_stat.parse().map_err(|_| ErroRetorno::CStat(c_stat.clone()))?,
        x_motivo: texto(no, "xMotivo").unwrap_or_default(),
    })
}

fn recorte(xml: &str, no: Node<'_, '_>) -> String {
    xml[no.range()].to_string()
}

fn protocolo(xml: &str, prot: Node<'_, '_>) -> Result<Protocolo, ErroRetorno> {
    let inf = filho(prot, "infProt").ok_or(ErroRetorno::SemElemento("infProt"))?;
    Ok(Protocolo {
        situacao: situacao(inf)?,
        chave: texto(inf, "chNFe").unwrap_or_default(),
        n_prot: texto(inf, "nProt"),
        dh_recbto: texto(inf, "dhRecbto"),
        xml: recorte(xml, prot),
    })
}

pub fn ler_status(xml: &str) -> Result<RetornoStatus, ErroRetorno> {
    let doc = Document::parse(xml)?;
    let r = primeiro(&doc, "retConsStatServ")?;
    Ok(RetornoStatus {
        situacao: situacao(r)?,
        dh_recbto: texto(r, "dhRecbto"),
        t_med: texto(r, "tMed"),
    })
}

pub fn ler_autorizacao(xml: &str) -> Result<RetornoAutorizacao, ErroRetorno> {
    let doc = Document::parse(xml)?;
    let r = primeiro(&doc, "retEnviNFe")?;
    Ok(RetornoAutorizacao {
        situacao: situacao(r)?,
        dh_recbto: texto(r, "dhRecbto"),
        recibo: filho(r, "infRec").and_then(|i| texto(i, "nRec")),
        protocolo: filho(r, "protNFe").map(|p| protocolo(xml, p)).transpose()?,
    })
}

pub fn ler_consulta_recibo(xml: &str) -> Result<RetornoConsultaRecibo, ErroRetorno> {
    let doc = Document::parse(xml)?;
    let r = primeiro(&doc, "retConsReciNFe")?;
    Ok(RetornoConsultaRecibo {
        situacao: situacao(r)?,
        protocolos: r
            .children()
            .filter(|n| e_nfe(n, "protNFe"))
            .map(|p| protocolo(xml, p))
            .collect::<Result<_, _>>()?,
    })
}

pub fn ler_consulta_protocolo(xml: &str) -> Result<RetornoConsultaProtocolo, ErroRetorno> {
    let doc = Document::parse(xml)?;
    let r = primeiro(&doc, "retConsSitNFe")?;
    Ok(RetornoConsultaProtocolo {
        situacao: situacao(r)?,
        protocolo: filho(r, "protNFe").map(|p| protocolo(xml, p)).transpose()?,
    })
}

fn evento_do_retorno(xml: &str, ret: Node<'_, '_>, evento: Option<Node<'_, '_>>) -> Result<RetEvento, ErroRetorno> {
    let inf = filho(ret, "infEvento").ok_or(ErroRetorno::SemElemento("infEvento"))?;
    Ok(RetEvento {
        situacao: situacao(inf)?,
        n_prot: texto(inf, "nProt"),
        dh_reg_evento: texto(inf, "dhRegEvento"),
        ch_nfe: texto(inf, "chNFe"),
        tp_evento: texto(inf, "tpEvento"),
        n_seq_evento: texto(inf, "nSeqEvento"),
        xml: recorte(xml, ret),
        evento: evento.map(|e| recorte(xml, e)),
    })
}

pub fn ler_evento(xml: &str) -> Result<RetornoEvento, ErroRetorno> {
    let doc = Document::parse(xml)?;
    let r = primeiro(&doc, "retEnvEvento")?;
    let eventos = r
        .children()
        .filter(|n| e_nfe(n, "retEvento"))
        .map(|ret| evento_do_retorno(xml, ret, None))
        .collect::<Result<_, _>>()?;
    Ok(RetornoEvento {
        situacao: situacao(r)?,
        eventos,
    })
}

/// Os `retEvento` de cada `procEventoNFe` de um `retConsSitNFe` (101 ou 151 trazem o cancelamento),
/// com o `evento` do mesmo proc, recortados byte a byte. Consulta sem evento devolve a lista vazia.
pub fn eventos_da_consulta(xml: &str) -> Result<Vec<RetEvento>, ErroRetorno> {
    let doc = Document::parse(xml)?;
    let r = primeiro(&doc, "retConsSitNFe")?;
    r.children()
        .filter(|n| e_nfe(n, "procEventoNFe"))
        .filter_map(|proc| filho(proc, "retEvento").map(|ret| (ret, filho(proc, "evento"))))
        .map(|(ret, evento)| evento_do_retorno(xml, ret, evento))
        .collect()
}

pub fn ler_inutilizacao(xml: &str) -> Result<RetornoInutilizacao, ErroRetorno> {
    let doc = Document::parse(xml)?;
    let r = primeiro(&doc, "retInutNFe")?;
    let inf = filho(r, "infInut").ok_or(ErroRetorno::SemElemento("infInut"))?;
    Ok(RetornoInutilizacao {
        situacao: situacao(inf)?,
        n_prot: texto(inf, "nProt"),
        dh_recbto: texto(inf, "dhRecbto"),
        xml: recorte(xml, r),
    })
}

/// Protocolo de um `nfeProc` gravado (para cancelar ou gerar o DANFE).
pub fn ler_proc_nfe(xml: &str) -> Result<Protocolo, ErroRetorno> {
    let doc = Document::parse(xml)?;
    let proc = primeiro(&doc, "nfeProc")?;
    let prot = filho(proc, "protNFe").ok_or(ErroRetorno::SemElemento("protNFe"))?;
    protocolo(xml, prot)
}

/// Retornos sintéticos (sem dados reais) para os testes deste crate e da CLI com SEFAZ simulada.
#[doc(hidden)]
pub mod exemplos {
    const NS: &str = r#"xmlns="http://www.portalfiscal.inf.br/nfe""#;

    fn com(modelo: &str, trocas: &[(&str, &str)]) -> String {
        let mut s = modelo.replace("{NS}", NS);
        for (de, para) in trocas {
            s = s.replace(de, para);
        }
        s
    }

    pub fn ret_status(c_stat: &str, x_motivo: &str) -> String {
        com(
            r#"<retConsStatServ {NS} versao="4.00"><tpAmb>2</tpAmb><verAplic>SP_NFE_PL009_V4</verAplic><cStat>{C}</cStat><xMotivo>{M}</xMotivo><cUF>35</cUF><dhRecbto>2026-12-01T10:00:01-03:00</dhRecbto><tMed>1</tMed></retConsStatServ>"#,
            &[("{C}", c_stat), ("{M}", x_motivo)],
        )
    }

    pub fn prot_nfe(chave: &str, c_stat: &str, x_motivo: &str, n_prot: Option<&str>) -> String {
        let prot = n_prot.map(|p| format!("<nProt>{p}</nProt>")).unwrap_or_default();
        com(
            r#"<protNFe versao="4.00"><infProt><tpAmb>2</tpAmb><verAplic>SP_NFE_PL009_V4</verAplic><chNFe>{K}</chNFe><dhRecbto>2026-12-01T10:00:02-03:00</dhRecbto>{P}<digVal>AAAAAAAAAAAAAAAAAAAAAAAAAAA=</digVal><cStat>{C}</cStat><xMotivo>{M}</xMotivo></infProt></protNFe>"#,
            &[("{K}", chave), ("{C}", c_stat), ("{M}", x_motivo), ("{P}", &prot)],
        )
    }

    pub fn ret_envi_protocolo(prot: &str) -> String {
        com(
            r#"<retEnviNFe {NS} versao="4.00"><tpAmb>2</tpAmb><verAplic>SP_NFE_PL009_V4</verAplic><cStat>104</cStat><xMotivo>Lote processado</xMotivo><cUF>35</cUF><dhRecbto>2026-12-01T10:00:02-03:00</dhRecbto>{PROT}</retEnviNFe>"#,
            &[("{PROT}", prot)],
        )
    }

    pub fn ret_envi_recibo(n_rec: &str) -> String {
        com(
            r#"<retEnviNFe {NS} versao="4.00"><tpAmb>2</tpAmb><verAplic>SP_NFE_PL009_V4</verAplic><cStat>103</cStat><xMotivo>Lote recebido com sucesso</xMotivo><cUF>35</cUF><dhRecbto>2026-12-01T10:00:02-03:00</dhRecbto><infRec><nRec>{R}</nRec><tMed>1</tMed></infRec></retEnviNFe>"#,
            &[("{R}", n_rec)],
        )
    }

    pub fn ret_envi_rejeicao(c_stat: &str, x_motivo: &str) -> String {
        com(
            r#"<retEnviNFe {NS} versao="4.00"><tpAmb>2</tpAmb><verAplic>SP_NFE_PL009_V4</verAplic><cStat>{C}</cStat><xMotivo>{M}</xMotivo><cUF>35</cUF><dhRecbto>2026-12-01T10:00:02-03:00</dhRecbto></retEnviNFe>"#,
            &[("{C}", c_stat), ("{M}", x_motivo)],
        )
    }

    pub fn ret_cons_reci(prot: &str) -> String {
        com(
            r#"<retConsReciNFe {NS} versao="4.00"><tpAmb>2</tpAmb><verAplic>SP_NFE_PL009_V4</verAplic><nRec>351000000000001</nRec><cStat>104</cStat><xMotivo>Lote processado</xMotivo><cUF>35</cUF><dhRecbto>2026-12-01T10:00:03-03:00</dhRecbto>{PROT}</retConsReciNFe>"#,
            &[("{PROT}", prot)],
        )
    }

    pub fn ret_cons_sit(chave: &str, c_stat: &str, x_motivo: &str, prot: &str) -> String {
        com(
            r#"<retConsSitNFe {NS} versao="4.00"><tpAmb>2</tpAmb><verAplic>SP_NFE_PL009_V4</verAplic><cStat>{C}</cStat><xMotivo>{M}</xMotivo><cUF>35</cUF><dhRecbto>2026-12-01T10:00:04-03:00</dhRecbto><chNFe>{K}</chNFe>{PROT}</retConsSitNFe>"#,
            &[("{C}", c_stat), ("{M}", x_motivo), ("{K}", chave), ("{PROT}", prot)],
        )
    }

    /// `retConsSitNFe` com o `protNFe` autorizado e um `procEventoNFe` (a declaração XML, se houver,
    /// é tirada).
    pub fn ret_cons_sit_com_evento(chave: &str, c_stat: &str, proc_evento: &str) -> String {
        ret_cons_sit_com_eventos(chave, c_stat, &[proc_evento])
    }

    /// `retConsSitNFe` com o `protNFe` autorizado e os `procEventoNFe` dados, na ordem (a
    /// declaração XML de cada um, se houver, é tirada).
    pub fn ret_cons_sit_com_eventos(chave: &str, c_stat: &str, procs: &[&str]) -> String {
        let prot = prot_nfe(chave, "100", "Autorizado o uso da NF-e", Some("135260000000001"));
        let mut corpo = prot;
        for proc_evento in procs {
            let proc = match proc_evento.strip_prefix("<?xml") {
                Some(resto) => &resto[resto.find("?>").map_or(0, |i| i + 2)..],
                None => proc_evento,
            };
            corpo.push_str(proc);
        }
        let x_motivo = if c_stat == "100" {
            "Autorizado o uso da NF-e"
        } else {
            "Cancelamento de NF-e homologado"
        };
        ret_cons_sit(chave, c_stat, x_motivo, &corpo)
    }

    pub fn ret_evento(chave: &str, c_stat: &str, x_motivo: &str, n_prot: Option<&str>) -> String {
        ret_evento_de(chave, "110111", 1, c_stat, x_motivo, n_prot)
    }

    /// `retEnvEvento` de um evento qualquer (`tpEvento` e `nSeqEvento` dados).
    pub fn ret_evento_de(
        chave: &str,
        tp_evento: &str,
        n_seq: u8,
        c_stat: &str,
        x_motivo: &str,
        n_prot: Option<&str>,
    ) -> String {
        let prot = n_prot.map(|p| format!("<nProt>{p}</nProt>")).unwrap_or_default();
        let x_evento = if tp_evento == "110110" {
            "Carta de Correcao registrada"
        } else {
            "Cancelamento registrado"
        };
        com(
            r#"<retEnvEvento {NS} versao="1.00"><idLote>1</idLote><tpAmb>2</tpAmb><verAplic>SP_EVENTOS_PL_100</verAplic><cOrgao>35</cOrgao><cStat>128</cStat><xMotivo>Lote de Evento Processado</xMotivo><retEvento versao="1.00"><infEvento><tpAmb>2</tpAmb><verAplic>SP_EVENTOS_PL_100</verAplic><cOrgao>35</cOrgao><cStat>{C}</cStat><xMotivo>{M}</xMotivo><chNFe>{K}</chNFe><tpEvento>{T}</tpEvento><xEvento>{X}</xEvento><nSeqEvento>{S}</nSeqEvento><dhRegEvento>2026-12-01T10:05:01-03:00</dhRegEvento>{P}</infEvento></retEvento></retEnvEvento>"#,
            &[
                ("{C}", c_stat),
                ("{M}", x_motivo),
                ("{K}", chave),
                ("{T}", tp_evento),
                ("{X}", x_evento),
                ("{S}", &n_seq.to_string()),
                ("{P}", &prot),
            ],
        )
    }

    pub fn ret_inut(c_stat: &str, x_motivo: &str, n_prot: Option<&str>) -> String {
        let prot = n_prot.map(|p| format!("<nProt>{p}</nProt>")).unwrap_or_default();
        com(
            r#"<retInutNFe {NS} versao="4.00"><infInut><tpAmb>2</tpAmb><verAplic>SP_NFE_PL009_V4</verAplic><cStat>{C}</cStat><xMotivo>{M}</xMotivo><cUF>35</cUF><ano>26</ano><CNPJ>11222333000181</CNPJ><mod>55</mod><serie>1</serie><nNFIni>124</nNFIni><nNFFin>125</nNFFin><dhRecbto>2026-12-01T10:06:00-03:00</dhRecbto>{P}</infInut></retInutNFe>"#,
            &[("{C}", c_stat), ("{M}", x_motivo), ("{P}", &prot)],
        )
    }

    /// Envelope SOAP 1.2 em volta de um retorno, como a SEFAZ devolve.
    pub fn em_soap(corpo: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="utf-8"?><soap:Envelope xmlns:soap="http://www.w3.org/2003/05/soap-envelope"><soap:Body><nfeResultMsg xmlns="http://www.portalfiscal.inf.br/nfe/wsdl/NFeAutorizacao4">{corpo}</nfeResultMsg></soap:Body></soap:Envelope>"#
        )
    }
}

#[cfg(test)]
mod tests {
    use super::exemplos::*;
    use super::*;

    const CHAVE: &str = "35261211222333000181550010000001231123456780";

    #[test]
    fn le_status_dentro_do_envelope_soap() {
        let r = ler_status(&em_soap(&ret_status("107", "Servico em Operacao"))).unwrap();
        assert_eq!(r.situacao.c_stat, 107);
        assert_eq!(r.situacao.x_motivo, "Servico em Operacao");
        assert_eq!(r.dh_recbto.as_deref(), Some("2026-12-01T10:00:01-03:00"));
    }

    #[test]
    fn le_autorizacao_com_protocolo_e_recorta_os_bytes() {
        let prot = prot_nfe(CHAVE, "100", "Autorizado o uso da NF-e", Some("135260000000001"));
        let r = ler_autorizacao(&em_soap(&ret_envi_protocolo(&prot))).unwrap();
        assert_eq!(r.situacao.c_stat, 104);
        let p = r.protocolo.unwrap();
        assert!(p.autorizado());
        assert_eq!(p.n_prot.as_deref(), Some("135260000000001"));
        assert_eq!(p.chave, CHAVE);
        assert_eq!(p.xml, prot);
    }

    #[test]
    fn le_recibo_e_rejeicao() {
        let r = ler_autorizacao(&ret_envi_recibo("351000000000001")).unwrap();
        assert_eq!(r.situacao.c_stat, 103);
        assert_eq!(r.recibo.as_deref(), Some("351000000000001"));
        assert!(r.protocolo.is_none());

        let prot = prot_nfe(CHAVE, "233", "Rejeicao: IE do destinatario nao cadastrada", None);
        let r = ler_autorizacao(&ret_envi_protocolo(&prot)).unwrap();
        assert!(!r.protocolo.unwrap().autorizado());
    }

    #[test]
    fn le_consultas_evento_e_inutilizacao() {
        let prot = prot_nfe(CHAVE, "100", "Autorizado o uso da NF-e", Some("135260000000001"));
        assert_eq!(ler_consulta_recibo(&ret_cons_reci(&prot)).unwrap().protocolos.len(), 1);
        let c = ler_consulta_protocolo(&ret_cons_sit(CHAVE, "100", "Autorizado", &prot)).unwrap();
        assert_eq!(c.protocolo.unwrap().n_prot.as_deref(), Some("135260000000001"));

        let e = ler_evento(&ret_evento(CHAVE, "135", "Evento registrado", Some("135260000000002"))).unwrap();
        assert!(e.eventos[0].registrado());
        assert!(e.eventos[0].xml.starts_with("<retEvento versao=\"1.00\">"));
        let e = ler_evento(&ret_evento(CHAVE, "573", "Rejeicao: Duplicidade de evento", None)).unwrap();
        assert!(!e.eventos[0].registrado());

        let i = ler_inutilizacao(&ret_inut(
            "102",
            "Inutilizacao de numero homologado",
            Some("135260000000003"),
        ))
        .unwrap();
        assert!(i.homologada());
        assert!(i.xml.starts_with("<retInutNFe "));
    }

    #[test]
    fn le_eventos_da_consulta_e_recorta_os_bytes() {
        let ret = ret_evento(CHAVE, "135", "Evento registrado", Some("135260000000002"));
        let ret_evento_xml = &ret[ret.find("<retEvento ").unwrap()..ret.find("</retEnvEvento>").unwrap()];
        let proc = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><procEventoNFe xmlns="http://www.portalfiscal.inf.br/nfe" versao="1.00"><evento versao="1.00"/>{ret_evento_xml}</procEventoNFe>"#
        );
        let xml = em_soap(&ret_cons_sit_com_evento(CHAVE, "101", &proc));
        let eventos = eventos_da_consulta(&xml).unwrap();
        assert_eq!(eventos.len(), 1);
        let e = &eventos[0];
        assert!(e.registrado());
        assert_eq!(e.ch_nfe.as_deref(), Some(CHAVE));
        assert_eq!(e.tp_evento.as_deref(), Some("110111"));
        assert_eq!(e.n_seq_evento.as_deref(), Some("1"));
        assert_eq!(e.n_prot.as_deref(), Some("135260000000002"));
        assert_eq!(e.xml, ret_evento_xml);
        assert_eq!(e.evento.as_deref(), Some(r#"<evento versao="1.00"/>"#));
        let c = ler_consulta_protocolo(&xml).unwrap();
        assert_eq!(c.situacao.c_stat, 101);
        assert!(c.protocolo.is_some());
    }

    #[test]
    fn consulta_sem_evento_devolve_vazio() {
        let prot = prot_nfe(CHAVE, "100", "Autorizado o uso da NF-e", Some("135260000000001"));
        assert!(
            eventos_da_consulta(&ret_cons_sit(CHAVE, "100", "Autorizado", &prot))
                .unwrap()
                .is_empty()
        );
        assert!(eventos_da_consulta("<retEnviNFe/>").is_err());
        let e = ler_evento(&ret_evento(CHAVE, "135", "ok", None)).unwrap();
        assert_eq!(e.eventos[0].tp_evento.as_deref(), Some("110111"));
        // No retorno do envio não há `evento`: o app usa os bytes que enviou.
        assert!(e.eventos[0].evento.is_none());
    }

    #[test]
    fn le_protocolo_do_proc() {
        let prot = prot_nfe(CHAVE, "100", "Autorizado o uso da NF-e", Some("135260000000001"));
        let proc =
            format!(r#"<nfeProc xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00"><NFe/>{prot}</nfeProc>"#);
        assert_eq!(ler_proc_nfe(&proc).unwrap().n_prot.as_deref(), Some("135260000000001"));
        assert!(ler_proc_nfe("<nfeProc/>").is_err());
    }

    #[test]
    fn retorno_ilegivel_ou_incompleto() {
        assert!(matches!(ler_status("<isto nao e xml"), Err(ErroRetorno::Xml(_))));
        assert!(matches!(
            ler_status("<retEnviNFe/>"),
            Err(ErroRetorno::SemElemento("retConsStatServ"))
        ));
        let sem_cstat = ret_status("107", "ok").replace("<cStat>107</cStat>", "");
        assert!(matches!(ler_status(&sem_cstat), Err(ErroRetorno::SemElemento("cStat"))));
    }
}
