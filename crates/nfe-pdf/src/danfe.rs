//! DANFE simples (Fase 0): página A4 com emitente, chave em grupos de 4, código de barras
//! CODE-128C da chave, protocolo, destinatário, item, totais (com IBS/CBS) e a marca
//! "SEM VALOR FISCAL" em homologação. Não é o leiaute completo do MOC.

use krilla::Document;
use krilla::color::luma;
use krilla::geom::{PathBuilder, Point, Rect, Transform};
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, Paint, Stroke};
use krilla::surface::Surface;
use krilla::text::TextDirection;
use roxmltree::{Document as Xml, Node};

use crate::code128;
use crate::fontes::{ErroFonte, Fonte, Fontes};

const NS_NFE: &str = "http://www.portalfiscal.inf.br/nfe";
const CM: f32 = 72.0 / 2.54;
const ESQ: f32 = 1.0;
const LARGURA: f32 = 19.0;

#[derive(Debug, thiserror::Error)]
pub enum ErroPdf {
    #[error("procNFe ilegível: {0}")]
    Xml(#[from] roxmltree::Error),
    #[error("o procNFe não tem {0}")]
    Campo(&'static str),
    #[error("a NF-e não está autorizada (cStat {0}); não há DANFE para nota denegada ou rejeitada")]
    NaoAutorizada(String),
    #[error(transparent)]
    Fonte(#[from] ErroFonte),
    #[error(transparent)]
    CodigoBarras(#[from] code128::ErroCodigoBarras),
    #[error("falha ao gerar o PDF: {0}")]
    Pdf(String),
}

/// Campos do `nfeProc` que vão para o DANFE.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DadosDanfe {
    pub chave: String,
    pub numero: String,
    pub serie: String,
    pub emissao: String,
    pub natureza_operacao: String,
    pub homologacao: bool,
    pub emitente_nome: String,
    pub emitente_cnpj: String,
    pub emitente_ie: String,
    pub emitente_endereco: String,
    pub destinatario_nome: String,
    pub destinatario_documento: String,
    pub destinatario_endereco: String,
    pub item_codigo: String,
    pub item_descricao: String,
    pub item_ncm: String,
    pub item_cfop: String,
    pub item_unidade: String,
    pub item_quantidade: String,
    pub item_valor_unitario: String,
    pub item_valor: String,
    pub total_produtos: String,
    pub total_nota: String,
    pub total_ibs: String,
    pub total_cbs: String,
    pub protocolo: String,
    pub data_autorizacao: String,
}

fn e(no: &Node<'_, '_>, nome: &str) -> bool {
    no.is_element() && no.tag_name().name() == nome && no.tag_name().namespace() == Some(NS_NFE)
}

fn achar<'a, 'i>(no: Node<'a, 'i>, caminho: &[&str]) -> Option<Node<'a, 'i>> {
    caminho
        .iter()
        .try_fold(no, |atual, nome| atual.children().find(|n| e(n, nome)))
}

fn texto(no: Node<'_, '_>, caminho: &[&str]) -> String {
    achar(no, caminho)
        .and_then(|n| n.text())
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn endereco(no: Option<Node<'_, '_>>) -> String {
    let Some(n) = no else { return String::new() };
    let t = |c: &str| texto(n, &[c]);
    format!(
        "{}, {} — {} — {}/{} — CEP {}",
        t("xLgr"),
        t("nro"),
        t("xBairro"),
        t("xMun"),
        t("UF"),
        t("CEP")
    )
}

/// Lê do `nfeProc` os campos do DANFE.
pub fn ler(proc_xml: &str) -> Result<DadosDanfe, ErroPdf> {
    let doc = Xml::parse(proc_xml)?;
    let raiz = doc
        .descendants()
        .find(|n| e(n, "nfeProc"))
        .ok_or(ErroPdf::Campo("nfeProc"))?;
    let inf = achar(raiz, &["NFe", "infNFe"]).ok_or(ErroPdf::Campo("infNFe"))?;
    let chave = inf
        .attribute("Id")
        .and_then(|id| id.strip_prefix("NFe"))
        .ok_or(ErroPdf::Campo("infNFe/@Id"))?
        .to_string();
    let prot = achar(raiz, &["protNFe", "infProt"]).ok_or(ErroPdf::Campo("protNFe"))?;
    let c_stat = texto(prot, &["cStat"]);
    if !matches!(c_stat.as_str(), "100" | "150") {
        return Err(ErroPdf::NaoAutorizada(c_stat));
    }
    let dest = achar(inf, &["dest"]);
    let documento_dest = dest
        .map(|d| {
            let cnpj = texto(d, &["CNPJ"]);
            if cnpj.is_empty() { texto(d, &["CPF"]) } else { cnpj }
        })
        .unwrap_or_default();
    let det = achar(inf, &["det"]).ok_or(ErroPdf::Campo("det"))?;
    Ok(DadosDanfe {
        chave,
        numero: texto(inf, &["ide", "nNF"]),
        serie: texto(inf, &["ide", "serie"]),
        emissao: texto(inf, &["ide", "dhEmi"]),
        natureza_operacao: texto(inf, &["ide", "natOp"]),
        homologacao: texto(inf, &["ide", "tpAmb"]) == "2",
        emitente_nome: texto(inf, &["emit", "xNome"]),
        emitente_cnpj: texto(inf, &["emit", "CNPJ"]),
        emitente_ie: texto(inf, &["emit", "IE"]),
        emitente_endereco: endereco(achar(inf, &["emit", "enderEmit"])),
        destinatario_nome: dest.map(|d| texto(d, &["xNome"])).unwrap_or_default(),
        destinatario_documento: documento_dest,
        destinatario_endereco: endereco(dest.and_then(|d| achar(d, &["enderDest"]))),
        item_codigo: texto(det, &["prod", "cProd"]),
        item_descricao: texto(det, &["prod", "xProd"]),
        item_ncm: texto(det, &["prod", "NCM"]),
        item_cfop: texto(det, &["prod", "CFOP"]),
        item_unidade: texto(det, &["prod", "uCom"]),
        item_quantidade: texto(det, &["prod", "qCom"]),
        item_valor_unitario: texto(det, &["prod", "vUnCom"]),
        item_valor: texto(det, &["prod", "vProd"]),
        total_produtos: texto(inf, &["total", "ICMSTot", "vProd"]),
        total_nota: texto(inf, &["total", "ICMSTot", "vNF"]),
        total_ibs: texto(inf, &["total", "IBSCBSTot", "gIBS", "vIBS"]),
        total_cbs: texto(inf, &["total", "IBSCBSTot", "gCBS", "vCBS"]),
        protocolo: texto(prot, &["nProt"]),
        data_autorizacao: texto(prot, &["dhRecbto"]),
    })
}

/// Chave em 11 grupos de 4.
pub fn chave_formatada(chave: &str) -> String {
    chave
        .as_bytes()
        .chunks(4)
        .map(|g| String::from_utf8_lossy(g).into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

struct Pintor<'s> {
    s: Surface<'s>,
}

impl Pintor<'_> {
    fn preencher(&mut self, paint: Paint) {
        self.s.set_fill(Some(Fill {
            paint,
            opacity: NormalizedF32::ONE,
            rule: Default::default(),
        }));
    }

    fn preto(&mut self) {
        self.preencher(luma::Color::black().into());
    }

    fn caixa(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let Some(rect) = Rect::from_xywh(x * CM, y * CM, w * CM, h * CM) else {
            return;
        };
        let mut pb = PathBuilder::new();
        pb.push_rect(rect);
        let Some(caminho) = pb.finish() else { return };
        self.s.set_fill(None);
        self.s.set_stroke(Some(Stroke {
            width: 0.5,
            ..Default::default()
        }));
        self.s.draw_path(&caminho);
        self.s.set_stroke(None);
        self.preto();
    }

    fn texto(&mut self, x: f32, base: f32, fonte: &Fonte, tamanho: f32, texto: &str) {
        if texto.is_empty() {
            return;
        }
        self.s.draw_text(
            Point::from_xy(x * CM, base * CM),
            fonte.krilla.clone(),
            tamanho,
            texto,
            false,
            TextDirection::Auto,
        );
    }

    /// Rótulo pequeno em cima e valor embaixo, dentro de uma caixa.
    fn campo(&mut self, f: &Fontes, x: f32, y: f32, w: f32, rotulo: &str, valor: &str) {
        self.caixa(x, y, w, 0.85);
        self.texto(x + 0.1, y + 0.3, &f.titulo, 5.5, rotulo);
        self.texto(x + 0.1, y + 0.7, &f.conteudo, 8.0, valor);
    }

    fn barras(&mut self, x: f32, y: f32, largura: f32, altura: f32, larguras: &[u8]) {
        let modulo = largura / code128::modulos(larguras) as f32;
        let mut pb = PathBuilder::new();
        let mut cursor = x;
        for (i, &w) in larguras.iter().enumerate() {
            let w = f32::from(w) * modulo;
            if i % 2 == 0
                && let Some(r) = Rect::from_xywh(cursor * CM, y * CM, w * CM, altura * CM)
            {
                pb.push_rect(r);
            }
            cursor += w;
        }
        if let Some(caminho) = pb.finish() {
            self.preto();
            self.s.draw_path(&caminho);
        }
    }

    fn marca(&mut self, fonte: &Fonte, texto: &str) {
        let tamanho = 60.0;
        let largura = fonte.largura(texto, tamanho);
        let (cx, cy) = (10.5 * CM, 16.0 * CM);
        self.preencher(luma::Color::new(190).into());
        self.s.push_transform(&Transform::from_rotate_at(-35.0, cx, cy));
        self.s.draw_text(
            Point::from_xy(cx - largura / 2.0, cy),
            fonte.krilla.clone(),
            tamanho,
            texto,
            false,
            TextDirection::Auto,
        );
        self.s.pop();
        self.preto();
    }
}

fn desenhar(p: &mut Pintor, f: &Fontes, d: &DadosDanfe, barras: &[u8]) {
    if d.homologacao {
        p.marca(&f.titulo_negrito, "SEM VALOR FISCAL");
    }
    // Cabeçalho: emitente à esquerda, DANFE no meio, código de barras à direita.
    p.caixa(ESQ, 1.0, 7.5, 3.4);
    p.texto(ESQ + 0.2, 1.6, &f.titulo_negrito, 9.0, &d.emitente_nome);
    p.texto(ESQ + 0.2, 2.2, &f.conteudo, 6.5, &d.emitente_endereco);
    p.texto(ESQ + 0.2, 2.7, &f.conteudo, 7.0, &format!("CNPJ {}", d.emitente_cnpj));
    p.texto(ESQ + 0.2, 3.2, &f.conteudo, 7.0, &format!("IE {}", d.emitente_ie));

    p.caixa(ESQ + 7.5, 1.0, 3.2, 3.4);
    p.texto(ESQ + 8.3, 1.7, &f.titulo_negrito, 13.0, "DANFE");
    p.texto(ESQ + 7.65, 2.2, &f.conteudo, 5.5, "Documento Auxiliar da");
    p.texto(ESQ + 7.65, 2.5, &f.conteudo, 5.5, "Nota Fiscal Eletrônica");
    p.texto(ESQ + 7.65, 3.0, &f.conteudo, 7.0, "1 - Saída");
    p.texto(ESQ + 7.65, 3.5, &f.titulo_negrito, 8.0, &format!("Nº {}", d.numero));
    p.texto(ESQ + 7.65, 3.95, &f.titulo_negrito, 8.0, &format!("Série {}", d.serie));

    p.caixa(ESQ + 10.7, 1.0, 8.3, 3.4);
    p.barras(ESQ + 11.1, 1.2, 7.5, 1.2, barras);
    p.texto(ESQ + 10.8, 2.8, &f.titulo, 5.5, "CHAVE DE ACESSO");
    p.texto(ESQ + 10.8, 3.2, &f.conteudo, 7.5, &chave_formatada(&d.chave));
    p.texto(
        ESQ + 10.8,
        3.85,
        &f.conteudo,
        6.5,
        "Consulta em www.nfe.fazenda.gov.br/portal",
    );

    let mut y = 4.6;
    p.campo(f, ESQ, y, 11.0, "NATUREZA DA OPERAÇÃO", &d.natureza_operacao);
    p.campo(
        f,
        ESQ + 11.0,
        y,
        8.0,
        "PROTOCOLO DE AUTORIZAÇÃO DE USO",
        &format!("{} {}", d.protocolo, d.data_autorizacao),
    );
    y += 1.2;
    p.texto(ESQ, y, &f.titulo_negrito, 7.0, "DESTINATÁRIO");
    y += 0.15;
    p.campo(f, ESQ, y, 13.0, "NOME / RAZÃO SOCIAL", &d.destinatario_nome);
    p.campo(f, ESQ + 13.0, y, 6.0, "CNPJ / CPF", &d.destinatario_documento);
    y += 0.85;
    p.campo(f, ESQ, y, 13.0, "ENDEREÇO", &d.destinatario_endereco);
    p.campo(f, ESQ + 13.0, y, 6.0, "DATA DE EMISSÃO", &d.emissao);
    y += 1.2;
    p.texto(ESQ, y, &f.titulo_negrito, 7.0, "CÁLCULO DO IMPOSTO");
    y += 0.15;
    p.campo(f, ESQ, y, 4.75, "VALOR TOTAL DOS PRODUTOS", &d.total_produtos);
    p.campo(f, ESQ + 4.75, y, 4.75, "VALOR DO IBS", &d.total_ibs);
    p.campo(f, ESQ + 9.5, y, 4.75, "VALOR DA CBS", &d.total_cbs);
    p.campo(f, ESQ + 14.25, y, 4.75, "VALOR TOTAL DA NOTA", &d.total_nota);
    y += 1.2;
    p.texto(ESQ, y, &f.titulo_negrito, 7.0, "DADOS DO PRODUTO");
    y += 0.15;
    let colunas: [(f32, &str, &str); 8] = [
        (2.0, "CÓDIGO", &d.item_codigo),
        (6.5, "DESCRIÇÃO", &d.item_descricao),
        (1.8, "NCM", &d.item_ncm),
        (1.2, "CFOP", &d.item_cfop),
        (1.2, "UN", &d.item_unidade),
        (2.0, "QUANT.", &d.item_quantidade),
        (2.1, "V. UNITÁRIO", &d.item_valor_unitario),
        (2.2, "V. TOTAL", &d.item_valor),
    ];
    let mut x = ESQ;
    for (w, rotulo, valor) in colunas {
        p.campo(f, x, y, w, rotulo, valor);
        x += w;
    }
    debug_assert!((x - ESQ - LARGURA).abs() < 0.01);
}

/// Gera o PDF do DANFE a partir do `nfeProc`.
pub fn gerar_danfe(proc_xml: &str, fontes: &Fontes) -> Result<Vec<u8>, ErroPdf> {
    let d = ler(proc_xml)?;
    let barras = code128::codificar(&d.chave)?;
    let mut documento = Document::new();
    let mut pagina = documento.start_page_with(PageSettings::from_wh(595.28, 841.89).expect("A4"));
    {
        let mut p = Pintor { s: pagina.surface() };
        p.preto();
        desenhar(&mut p, fontes, &d, &barras);
        p.s.finish();
    }
    pagina.finish();
    documento.finish().map_err(|e| ErroPdf::Pdf(format!("{e:?}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROC: &str = concat!(
        r#"<?xml version="1.0" encoding="UTF-8"?><nfeProc xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00">"#,
        r#"<NFe><infNFe versao="4.00" Id="NFe35261211222333000181550010000001231123456780">"#,
        r#"<ide><natOp>Venda de mercadoria</natOp><serie>1</serie><nNF>123</nNF><dhEmi>2026-12-01T10:00:00-03:00</dhEmi><tpAmb>2</tpAmb></ide>"#,
        r#"<emit><CNPJ>11222333000181</CNPJ><xNome>Empresa de Teste Ltda</xNome><enderEmit><xLgr>Rua de Teste</xLgr><nro>100</nro>"#,
        r#"<xBairro>Centro</xBairro><xMun>Sao Paulo</xMun><UF>SP</UF><CEP>01001000</CEP></enderEmit><IE>111111111119</IE></emit>"#,
        r#"<dest><CNPJ>12ABC34501DE35</CNPJ><xNome>NF-E EMITIDA EM AMBIENTE DE HOMOLOGACAO - SEM VALOR FISCAL</xNome></dest>"#,
        r#"<det nItem="1"><prod><cProd>001</cProd><xProd>Produto de teste</xProd><NCM>61091000</NCM><CFOP>5102</CFOP>"#,
        r#"<uCom>UN</uCom><qCom>2.0000</qCom><vUnCom>50.00</vUnCom><vProd>100.00</vProd></prod></det>"#,
        r#"<total><ICMSTot><vProd>100.00</vProd><vNF>100.00</vNF></ICMSTot><IBSCBSTot><gIBS><vIBS>0.10</vIBS></gIBS><gCBS><vCBS>0.90</vCBS></gCBS></IBSCBSTot></total>"#,
        r#"</infNFe></NFe><protNFe versao="4.00"><infProt><nProt>135260000000001</nProt><dhRecbto>2026-12-01T10:00:02-03:00</dhRecbto><cStat>100</cStat></infProt></protNFe></nfeProc>"#
    );

    #[test]
    fn le_dados_do_proc() {
        let d = ler(PROC).unwrap();
        assert_eq!(d.chave, "35261211222333000181550010000001231123456780");
        assert!(d.homologacao);
        assert_eq!(d.protocolo, "135260000000001");
        assert_eq!(d.total_ibs, "0.10");
        assert_eq!(d.total_cbs, "0.90");
        assert_eq!(d.destinatario_documento, "12ABC34501DE35");
        assert_eq!(
            chave_formatada(&d.chave),
            "3526 1211 2223 3300 0181 5500 1000 0001 2311 2345 6780"
        );
        assert_eq!(
            code128::decodificar(&code128::codificar(&d.chave).unwrap()).unwrap(),
            d.chave
        );
    }

    #[test]
    fn recusa_proc_sem_protocolo() {
        let sem = PROC.replace(
            r#"<protNFe versao="4.00"><infProt><nProt>135260000000001</nProt><dhRecbto>2026-12-01T10:00:02-03:00</dhRecbto><cStat>100</cStat></infProt></protNFe>"#,
            "",
        );
        assert!(matches!(ler(&sem), Err(ErroPdf::Campo("protNFe"))));
    }

    #[test]
    fn recusa_nota_denegada() {
        let denegada = PROC.replace("<cStat>100</cStat>", "<cStat>302</cStat>");
        assert!(matches!(ler(&denegada), Err(ErroPdf::NaoAutorizada(c)) if c == "302"));
    }

    #[test]
    fn gera_pdf() {
        let fontes = match Fontes::do_sistema() {
            Ok(f) => f,
            // Fora do Windows as fontes podem faltar (Liberation Sans); no Windows têm de existir.
            Err(e) if !cfg!(windows) => {
                eprintln!("teste pulado: {e}");
                return;
            }
            Err(e) => panic!("{e}"),
        };
        let pdf = gerar_danfe(PROC, &fontes).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 1000);
    }
}
