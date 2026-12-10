//! Pedidos aos web services (spec 0001, R6 e R8): lote de autorização (`enviNFe`), status do
//! serviço, consulta de protocolo e de recibo, eventos de cancelamento (110111) e de carta de
//! correção (110110, spec 0006) e inutilização.
//! Evento e inutilização saem assinados; a NF-e entra no lote já assinada.

use chrono::{DateTime, FixedOffset};
use nfe_core::{Ambiente, ChaveAcesso, Cnpj, Correcao, FaixaInutilizacao, Justificativa, MODELO_NFE, Serie, Uf};

use crate::assinatura::{Assinante, ErroAssinatura, assinar};
use crate::escrita::Xml;
use crate::nfe::{NS_NFE, VERSAO_NFE};

/// Versão do leiaute de eventos.
pub const VERSAO_EVENTO: &str = "1.00";

/// `tpEvento` do cancelamento.
pub const TP_EVENTO_CANCELAMENTO: &str = "110111";

/// `tpEvento` da carta de correção.
pub const TP_EVENTO_CARTA_CORRECAO: &str = "110110";

/// `descEvento` da carta de correção, na variante sem acento que o XSD aceita (`e110110_v1.00.xsd`).
pub const DESC_EVENTO_CARTA_CORRECAO: &str = "Carta de Correcao";

/// `xCondUso` da carta de correção: texto fixo do leiaute, na variante sem acento
/// (`e110110_v1.00.xsd`), coerente com o [`DESC_EVENTO_CARTA_CORRECAO`].
pub const X_COND_USO: &str = "A Carta de Correcao e disciplinada pelo paragrafo 1o-A do art. 7o do Convenio S/N, de 15 de dezembro de 1970 e pode ser utilizada para regularizacao de erro ocorrido na emissao de documento fiscal, desde que o erro nao esteja relacionado com: I - as variaveis que determinam o valor do imposto tais como: base de calculo, aliquota, diferenca de preco, quantidade, valor da operacao ou da prestacao; II - a correcao de dados cadastrais que implique mudanca do remetente ou do destinatario; III - a data de emissao ou de saida.";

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
pub fn pedido_status(ambiente: Ambiente, uf: Uf) -> String {
    let mut x = Xml::com_declaracao(256);
    x.abrir_com("consStatServ", &[("xmlns", NS_NFE), ("versao", VERSAO_NFE)]);
    x.campo("tpAmb", ambiente.tp_amb());
    x.campo("cUF", uf.codigo().to_string());
    x.campo("xServ", "STATUS");
    x.fechar("consStatServ");
    x.0
}

/// `consSitNFe`: situação e protocolo de uma NF-e pela chave, no ambiente da nota.
pub fn pedido_consulta_protocolo(ambiente: Ambiente, chave: &ChaveAcesso) -> String {
    let mut x = Xml::com_declaracao(256);
    x.abrir_com("consSitNFe", &[("xmlns", NS_NFE), ("versao", VERSAO_NFE)]);
    x.campo("tpAmb", ambiente.tp_amb());
    x.campo("xServ", "CONSULTAR");
    x.campo("chNFe", chave.as_str());
    x.fechar("consSitNFe");
    x.0
}

/// `consReciNFe`: resultado do processamento de um lote pelo número do recibo.
pub fn pedido_consulta_recibo(ambiente: Ambiente, recibo: &str) -> Result<String, PedidoInvalido> {
    so_digitos("nRec", recibo, 15, "15 dígitos")?;
    let mut x = Xml::com_declaracao(256);
    x.abrir_com("consReciNFe", &[("xmlns", NS_NFE), ("versao", VERSAO_NFE)]);
    x.campo("tpAmb", ambiente.tp_amb());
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
    /// Ambiente da nota cancelada.
    pub ambiente: Ambiente,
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

/// Campos comuns do `infEvento` de qualquer evento do emitente.
struct CabecalhoEvento<'a> {
    ambiente: Ambiente,
    chave: &'a ChaveAcesso,
    cnpj: &'a Cnpj,
    data: &'a DateTime<FixedOffset>,
    tp_evento: &'static str,
    sequencia: u8,
}

/// Monta e assina um `evento`: o cabeçalho do `infEvento` é comum, e `det` escreve o conteúdo do
/// `detEvento` próprio de cada tipo.
fn gerar_evento(
    c: CabecalhoEvento<'_>,
    tamanho: usize,
    det: impl FnOnce(&mut Xml),
    assinante: &impl Assinante,
) -> Result<DocumentoAssinado, ErroPedido> {
    if !(1..=20).contains(&c.sequencia) {
        return Err(PedidoInvalido::Formato {
            campo: "nSeqEvento",
            esperado: "1 a 20",
        }
        .into());
    }
    let id = format!("ID{}{}{:02}", c.tp_evento, c.chave, c.sequencia);
    let mut x = Xml::com_declaracao(tamanho);
    x.abrir_com("evento", &[("xmlns", NS_NFE), ("versao", VERSAO_EVENTO)]);
    x.abrir_com("infEvento", &[("Id", &id)]);
    // Órgão autor do evento: a UF da chave.
    x.campo("cOrgao", &c.chave.as_str()[..2]);
    x.campo("tpAmb", c.ambiente.tp_amb());
    x.campo("CNPJ", c.cnpj.as_str());
    x.campo("chNFe", c.chave.as_str());
    x.campo("dhEvento", data_hora(c.data));
    x.campo("tpEvento", c.tp_evento);
    x.campo("nSeqEvento", c.sequencia.to_string());
    x.campo("verEvento", VERSAO_EVENTO);
    x.abrir_com("detEvento", &[("versao", VERSAO_EVENTO)]);
    det(&mut x);
    x.fechar("detEvento");
    x.fechar("infEvento");
    x.fechar("evento");
    let xml = assinar(&x.0, &id, assinante)?;
    Ok(DocumentoAssinado { id, xml })
}

/// Monta e assina o `evento` de cancelamento (sem o lote).
pub fn gerar_evento_cancelamento(
    p: &PedidoCancelamento,
    assinante: &impl Assinante,
) -> Result<DocumentoAssinado, ErroPedido> {
    so_digitos("nProt", &p.protocolo, 15, "15 dígitos")?;
    let cabecalho = CabecalhoEvento {
        ambiente: p.ambiente,
        chave: &p.chave,
        cnpj: &p.cnpj,
        data: &p.data,
        tp_evento: TP_EVENTO_CANCELAMENTO,
        sequencia: p.sequencia,
    };
    let det = |x: &mut Xml| {
        x.campo("descEvento", "Cancelamento");
        x.campo("nProt", &p.protocolo);
        x.campo("xJust", p.justificativa.as_str());
    };
    gerar_evento(cabecalho, 1024, det, assinante)
}

/// Dados do pedido de carta de correção (spec 0006).
#[derive(Debug, Clone)]
pub struct PedidoCartaCorrecao {
    /// Ambiente da nota corrigida.
    pub ambiente: Ambiente,
    pub chave: ChaveAcesso,
    pub cnpj: Cnpj,
    pub correcao: Correcao,
    pub data: DateTime<FixedOffset>,
    /// `nSeqEvento`: 1 a 20, uma a mais que as cartas já registradas.
    pub sequencia: u8,
}

/// Monta e assina o `evento` de carta de correção (sem o lote), com o `xCondUso` fixo do leiaute.
pub fn gerar_evento_carta_correcao(
    p: &PedidoCartaCorrecao,
    assinante: &impl Assinante,
) -> Result<DocumentoAssinado, ErroPedido> {
    let cabecalho = CabecalhoEvento {
        ambiente: p.ambiente,
        chave: &p.chave,
        cnpj: &p.cnpj,
        data: &p.data,
        tp_evento: TP_EVENTO_CARTA_CORRECAO,
        sequencia: p.sequencia,
    };
    let det = |x: &mut Xml| {
        x.campo("descEvento", DESC_EVENTO_CARTA_CORRECAO);
        x.campo("xCorrecao", p.correcao.as_str());
        x.campo("xCondUso", X_COND_USO);
    };
    gerar_evento(cabecalho, 2048 + p.correcao.as_str().len(), det, assinante)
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
    // A inutilização só existe na CLI, que só conhece homologação.
    x.campo("tpAmb", Ambiente::Homologacao.tp_amb());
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
            pedido_status(nfe_core::Ambiente::Homologacao, Uf::Sp),
            r#"<?xml version="1.0" encoding="UTF-8"?><consStatServ xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00"><tpAmb>2</tpAmb><cUF>35</cUF><xServ>STATUS</xServ></consStatServ>"#
        );
        assert!(
            pedido_consulta_protocolo(nfe_core::Ambiente::Homologacao, &chave())
                .contains("<chNFe>35261211222333000181550010000001231123456780</chNFe>")
        );
        assert!(
            pedido_consulta_recibo(nfe_core::Ambiente::Homologacao, "351000000000001")
                .unwrap()
                .contains("<nRec>351000000000001</nRec>")
        );
        assert!(pedido_consulta_recibo(nfe_core::Ambiente::Homologacao, "123").is_err());
    }

    /// Spec 0008, R7: os pedidos em Produção levam `tpAmb` 1 e, fora isso, são iguais.
    #[test]
    fn pedidos_em_producao_tem_tpamb_1() {
        let pares = [
            (
                pedido_status(Ambiente::Producao, Uf::Sp),
                pedido_status(Ambiente::Homologacao, Uf::Sp),
            ),
            (
                pedido_consulta_protocolo(Ambiente::Producao, &chave()),
                pedido_consulta_protocolo(Ambiente::Homologacao, &chave()),
            ),
            (
                pedido_consulta_recibo(Ambiente::Producao, "351000000000001").unwrap(),
                pedido_consulta_recibo(Ambiente::Homologacao, "351000000000001").unwrap(),
            ),
        ];
        for (producao, homologacao) in pares {
            assert_eq!(producao.matches("<tpAmb>1</tpAmb>").count(), 1, "{producao}");
            assert_eq!(producao.replace("<tpAmb>1</tpAmb>", "<tpAmb>2</tpAmb>"), homologacao);
        }
    }

    #[test]
    fn evento_em_producao_tem_tpamb_1() {
        let mut cancelamento = PedidoCancelamento {
            ambiente: Ambiente::Producao,
            chave: chave(),
            cnpj: Cnpj::parse("11222333000181").unwrap(),
            protocolo: "135260000000001".into(),
            justificativa: Justificativa::new("Nota emitida com erro de digitação").unwrap(),
            data: data(),
            sequencia: 1,
        };
        let mut carta = carta("Dados adicionais corrigidos", 1);
        carta.ambiente = Ambiente::Producao;
        let producao = [
            gerar_evento_cancelamento(&cancelamento, &SemAssinar).unwrap(),
            gerar_evento_carta_correcao(&carta, &SemAssinar).unwrap(),
        ];
        cancelamento.ambiente = Ambiente::Homologacao;
        carta.ambiente = Ambiente::Homologacao;
        let homologacao = [
            gerar_evento_cancelamento(&cancelamento, &SemAssinar).unwrap(),
            gerar_evento_carta_correcao(&carta, &SemAssinar).unwrap(),
        ];
        for (p, h) in producao.iter().zip(&homologacao) {
            assert_eq!(p.id, h.id, "o Id do evento não depende do ambiente");
            let sem_assinatura = |x: &str| x[..x.find("<Signature").unwrap()].to_owned();
            assert!(sem_assinatura(&p.xml).contains("<tpAmb>1</tpAmb>"));
            assert_eq!(
                sem_assinatura(&p.xml).replace("<tpAmb>1</tpAmb>", "<tpAmb>2</tpAmb>"),
                sem_assinatura(&h.xml)
            );
        }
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

    struct SemAssinar;
    impl Assinante for SemAssinar {
        fn certificado_der(&self) -> &[u8] {
            &[]
        }
        fn assinar_rsa_sha1(&self, _: &[u8]) -> Result<Vec<u8>, ErroAssinatura> {
            Ok(vec![0])
        }
    }

    fn data() -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339("2026-12-08T10:00:00-03:00").unwrap()
    }

    /// Caracterização: o evento de cancelamento não muda com a carta de correção (spec 0006).
    #[test]
    fn evento_de_cancelamento_nao_muda() {
        let p = PedidoCancelamento {
            ambiente: nfe_core::Ambiente::Homologacao,
            chave: chave(),
            cnpj: Cnpj::parse("11222333000181").unwrap(),
            protocolo: "135260000000001".into(),
            justificativa: Justificativa::new("Nota emitida com erro de digitação").unwrap(),
            data: data(),
            sequencia: 1,
        };
        let doc = gerar_evento_cancelamento(&p, &SemAssinar).unwrap();
        assert_eq!(doc.id, "ID1101113526121122233300018155001000000123112345678001");
        let sem_assinatura = &doc.xml[..doc.xml.find("<Signature").unwrap()];
        assert_eq!(
            sem_assinatura,
            r#"<?xml version="1.0" encoding="UTF-8"?><evento xmlns="http://www.portalfiscal.inf.br/nfe" versao="1.00"><infEvento Id="ID1101113526121122233300018155001000000123112345678001"><cOrgao>35</cOrgao><tpAmb>2</tpAmb><CNPJ>11222333000181</CNPJ><chNFe>35261211222333000181550010000001231123456780</chNFe><dhEvento>2026-12-08T10:00:00-03:00</dhEvento><tpEvento>110111</tpEvento><nSeqEvento>1</nSeqEvento><verEvento>1.00</verEvento><detEvento versao="1.00"><descEvento>Cancelamento</descEvento><nProt>135260000000001</nProt><xJust>Nota emitida com erro de digitação</xJust></detEvento></infEvento>"#
        );
        assert!(doc.xml.ends_with("</Signature></evento>"));
    }

    fn carta(texto: &str, sequencia: u8) -> PedidoCartaCorrecao {
        PedidoCartaCorrecao {
            ambiente: nfe_core::Ambiente::Homologacao,
            chave: chave(),
            cnpj: Cnpj::parse("11222333000181").unwrap(),
            correcao: Correcao::new(texto).unwrap(),
            data: data(),
            sequencia,
        }
    }

    #[test]
    fn evento_de_carta_correcao() {
        let doc = gerar_evento_carta_correcao(&carta("Endereço de entrega: Rua A & B < 10", 2), &SemAssinar).unwrap();
        assert_eq!(doc.id, "ID1101103526121122233300018155001000000123112345678002");
        let sem_assinatura = &doc.xml[..doc.xml.find("<Signature").unwrap()];
        assert_eq!(
            sem_assinatura,
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?><evento xmlns="http://www.portalfiscal.inf.br/nfe" versao="1.00"><infEvento Id="ID1101103526121122233300018155001000000123112345678002"><cOrgao>35</cOrgao><tpAmb>2</tpAmb><CNPJ>11222333000181</CNPJ><chNFe>35261211222333000181550010000001231123456780</chNFe><dhEvento>2026-12-08T10:00:00-03:00</dhEvento><tpEvento>110110</tpEvento><nSeqEvento>2</nSeqEvento><verEvento>1.00</verEvento><detEvento versao="1.00"><descEvento>Carta de Correcao</descEvento><xCorrecao>Endereço de entrega: Rua A &amp; B &lt; 10</xCorrecao><xCondUso>{X_COND_USO}</xCondUso></detEvento></infEvento>"#
            )
        );
    }

    #[test]
    fn carta_correcao_aceita_sequencia_de_1_a_20() {
        let texto = "Dados adicionais corrigidos";
        assert!(gerar_evento_carta_correcao(&carta(texto, 1), &SemAssinar).is_ok());
        assert!(gerar_evento_carta_correcao(&carta(texto, 20), &SemAssinar).is_ok());
        for fora in [0, 21] {
            let erro = gerar_evento_carta_correcao(&carta(texto, fora), &SemAssinar).unwrap_err();
            assert!(erro.to_string().contains("nSeqEvento"), "{erro}");
        }
    }

    #[test]
    fn id_da_inutilizacao_tem_id_mais_41_digitos() {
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
