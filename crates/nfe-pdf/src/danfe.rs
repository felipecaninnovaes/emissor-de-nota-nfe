//! DANFE simples: folhas A4 com emitente, chave em grupos de 4, código de barras CODE-128C da
//! chave, protocolo, destinatário, totais (com IBS/CBS), os itens e a marca "SEM VALOR FISCAL" em
//! homologação. Não é o leiaute completo do MOC.
//!
//! A 1ª folha tem todos os quadros e os itens que couberem; as seguintes repetem o cabeçalho
//! (emitente, número, série, chave com código de barras) e continuam os itens. Toda folha mostra
//! "Folha X/Y" e o texto de cada célula quebra em linhas, sem cortar (spec 0004, R8).

use std::ops::Range;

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
    /// Um por `det`, na ordem do XML.
    pub itens: Vec<ItemDanfe>,
    pub total_produtos: String,
    pub total_nota: String,
    pub total_ibs: String,
    pub total_cbs: String,
    pub protocolo: String,
    pub data_autorizacao: String,
    /// Nota com cancelamento registrado: o DANFE leva a marca "CANCELADA" (spec 0005, R9). Não vem
    /// do `nfeProc`; quem gera decide.
    pub cancelada: bool,
}

/// Campos de um `det/prod` que vão para o quadro de produtos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemDanfe {
    pub codigo: String,
    pub descricao: String,
    pub ncm: String,
    pub cfop: String,
    pub unidade: String,
    pub quantidade: String,
    pub valor_unitario: String,
    pub valor: String,
}

impl ItemDanfe {
    /// Valores na ordem das [`COLUNAS`].
    fn celulas(&self) -> [&str; 8] {
        [
            &self.codigo,
            &self.descricao,
            &self.ncm,
            &self.cfop,
            &self.unidade,
            &self.quantidade,
            &self.valor_unitario,
            &self.valor,
        ]
    }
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
    let itens: Vec<ItemDanfe> = inf
        .children()
        .filter(|n| e(n, "det"))
        .map(|det| {
            let t = |c: &str| texto(det, &["prod", c]);
            ItemDanfe {
                codigo: t("cProd"),
                descricao: t("xProd"),
                ncm: t("NCM"),
                cfop: t("CFOP"),
                unidade: t("uCom"),
                quantidade: t("qCom"),
                valor_unitario: t("vUnCom"),
                valor: t("vProd"),
            }
        })
        .collect();
    if itens.is_empty() {
        return Err(ErroPdf::Campo("det"));
    }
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
        itens,
        total_produtos: texto(inf, &["total", "ICMSTot", "vProd"]),
        total_nota: texto(inf, &["total", "ICMSTot", "vNF"]),
        total_ibs: texto(inf, &["total", "IBSCBSTot", "gIBS", "vIBS"]),
        total_cbs: texto(inf, &["total", "IBSCBSTot", "gCBS", "vCBS"]),
        protocolo: texto(prot, &["nProt"]),
        data_autorizacao: texto(prot, &["dhRecbto"]),
        cancelada: false,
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

/// Quadro de produtos: largura (cm) e rótulo de cada coluna; somam [`LARGURA`].
const COLUNAS: [(f32, &str); 8] = [
    (2.0, "CÓDIGO"),
    (6.5, "DESCRIÇÃO"),
    (1.8, "NCM"),
    (1.2, "CFOP"),
    (1.2, "UN"),
    (2.0, "QUANT."),
    (2.1, "V. UNITÁRIO"),
    (2.2, "V. TOTAL"),
];
/// Corpo do texto das linhas de item, em pontos.
const TAMANHO_ITEM: f32 = 7.0;
/// Margem interna de cada lado da célula, em cm.
const MARGEM_CELULA: f32 = 0.1;
/// Altura de uma linha de texto do item e o respiro da célula, em cm.
const ALTURA_TEXTO: f32 = 0.32;
const RESPIRO: f32 = 0.18;
/// Linha com os rótulos das colunas, repetida em toda folha.
const ALTURA_ROTULOS: f32 = 0.45;
/// Onde começa o quadro de produtos na 1ª folha e nas de continuação, e onde a folha acaba (cm).
const INICIO_ITENS_PRIMEIRA: f32 = 9.5;
const INICIO_ITENS_DEMAIS: f32 = 5.15;
const FIM_DA_FOLHA: f32 = 28.7;

/// Quebra `texto` em linhas que cabem em `largura`, medindo com `medir` (mesma unidade). Quebra nos
/// espaços; uma palavra mais larga que a coluna é partida entre letras. Nada é cortado: juntar as
/// linhas (com espaço onde a quebra foi num espaço) devolve as palavras do texto.
pub(crate) fn quebrar(texto: &str, largura: f32, medir: &impl Fn(&str) -> f32) -> Vec<String> {
    let mut linhas = Vec::new();
    let mut atual = String::new();
    for palavra in texto.split_whitespace() {
        let candidata = if atual.is_empty() {
            palavra.to_owned()
        } else {
            format!("{atual} {palavra}")
        };
        if medir(&candidata) <= largura {
            atual = candidata;
            continue;
        }
        if !atual.is_empty() {
            linhas.push(std::mem::take(&mut atual));
        }
        // A palavra sozinha: se não cabe, parte entre letras (ao menos uma letra por linha).
        for c in palavra.chars() {
            let mut com = atual.clone();
            com.push(c);
            if !atual.is_empty() && medir(&com) > largura {
                linhas.push(std::mem::replace(&mut atual, c.to_string()));
            } else {
                atual = com;
            }
        }
    }
    if !atual.is_empty() || linhas.is_empty() {
        linhas.push(atual);
    }
    linhas
}

/// Uma linha do quadro de produtos: o texto de cada coluna já quebrado e a altura (cm).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LinhaItem {
    pub celulas: Vec<Vec<String>>,
    pub altura: f32,
}

/// Quebra as células de cada item; `medir` dá a largura em cm no corpo [`TAMANHO_ITEM`].
pub(crate) fn linhas_dos_itens(itens: &[ItemDanfe], medir: &impl Fn(&str) -> f32) -> Vec<LinhaItem> {
    itens
        .iter()
        .map(|it| {
            let celulas: Vec<Vec<String>> = COLUNAS
                .iter()
                .zip(it.celulas())
                .map(|((w, _), valor)| quebrar(valor, w - 2.0 * MARGEM_CELULA, medir))
                .collect();
            let n = celulas.iter().map(Vec::len).max().unwrap_or(1);
            LinhaItem {
                altura: RESPIRO + ALTURA_TEXTO * n as f32,
                celulas,
            }
        })
        .collect()
}

/// Distribui as linhas (pelas alturas, em cm) nas folhas: quantas couberem na área de itens da 1ª
/// folha, depois nas de continuação. Devolve, por folha, o intervalo de itens; sempre ao menos uma
/// folha, e uma linha mais alta que a área inteira ainda ganha uma folha só para ela.
pub(crate) fn paginar(alturas: &[f32]) -> Vec<Range<usize>> {
    let area = |folha: usize| {
        let inicio = if folha == 0 {
            INICIO_ITENS_PRIMEIRA
        } else {
            INICIO_ITENS_DEMAIS
        };
        FIM_DA_FOLHA - inicio - ALTURA_ROTULOS
    };
    let mut folhas = Vec::new();
    let mut inicio = 0;
    let mut usado = 0.0;
    for (i, &h) in alturas.iter().enumerate() {
        // Tolerância para a soma de `f32`: um item que fecha a folha exatamente ainda cabe nela.
        if i > inicio && usado + h > area(folhas.len()) + 1e-4 {
            folhas.push(inicio..i);
            inicio = i;
            usado = 0.0;
        }
        usado += h;
    }
    folhas.push(inicio..alturas.len());
    folhas
}

struct Pintor<'s> {
    s: Surface<'s>,
    /// Textos desenhados nesta folha, na ordem (os testes conferem o conteúdo de cada folha).
    textos: Vec<String>,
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
        self.textos.push(texto.to_owned());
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

    /// Marca d'água inclinada, centrada em (10,5 cm; `centro_y` cm).
    fn marca(&mut self, fonte: &Fonte, texto: &str, centro_y: f32) {
        self.textos.push(texto.to_owned());
        let tamanho = 60.0;
        let largura = fonte.largura(texto, tamanho);
        let (cx, cy) = (10.5 * CM, centro_y * CM);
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

/// Cabeçalho de toda folha: marca de homologação, emitente, DANFE com número, série e folha, e a
/// chave com o código de barras.
fn cabecalho(p: &mut Pintor, f: &Fontes, d: &DadosDanfe, barras: &[u8], folha: usize, total: usize) {
    if d.homologacao {
        p.marca(&f.titulo_negrito, "SEM VALOR FISCAL", 16.0);
    }
    if d.cancelada {
        p.marca(&f.titulo_negrito, "CANCELADA", 22.0);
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
    p.texto(
        ESQ + 9.15,
        3.95,
        &f.titulo_negrito,
        8.0,
        &format!("Folha {folha}/{total}"),
    );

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
}

/// Quadros que só a 1ª folha tem: natureza e protocolo, destinatário e cálculo do imposto.
fn quadros_da_primeira(p: &mut Pintor, f: &Fontes, d: &DadosDanfe) {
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
    debug_assert!((y + 0.15 - INICIO_ITENS_PRIMEIRA).abs() < 0.01);
}

/// Quadro de produtos a partir de `y`: rótulos das colunas e as linhas, cada uma com a altura do
/// texto mais longo dela.
fn itens(p: &mut Pintor, f: &Fontes, titulo: &str, mut y: f32, linhas: &[LinhaItem]) {
    p.texto(ESQ, y - 0.15, &f.titulo_negrito, 7.0, titulo);
    let mut x = ESQ;
    for (w, rotulo) in COLUNAS {
        p.caixa(x, y, w, ALTURA_ROTULOS);
        p.texto(x + MARGEM_CELULA, y + 0.3, &f.titulo, 5.5, rotulo);
        x += w;
    }
    debug_assert!((x - ESQ - LARGURA).abs() < 0.01);
    y += ALTURA_ROTULOS;
    for linha in linhas {
        let mut x = ESQ;
        for ((w, _), texto) in COLUNAS.iter().zip(&linha.celulas) {
            p.caixa(x, y, *w, linha.altura);
            for (i, t) in texto.iter().enumerate() {
                let base = y + RESPIRO / 2.0 + ALTURA_TEXTO * (i as f32 + 1.0) - 0.07;
                p.texto(x + MARGEM_CELULA, base, &f.conteudo, TAMANHO_ITEM, t);
            }
            x += w;
        }
        y += linha.altura;
    }
}

/// Gera o PDF do DANFE a partir do `nfeProc`.
pub fn gerar_danfe(proc_xml: &str, fontes: &Fontes) -> Result<Vec<u8>, ErroPdf> {
    gerar_com_textos(proc_xml, fontes, false).map(|(pdf, _)| pdf)
}

/// Gera o PDF do DANFE de uma nota cancelada: o mesmo da [`gerar_danfe`], com a marca "CANCELADA"
/// em todas as folhas (spec 0005, R9).
pub fn gerar_danfe_cancelada(proc_xml: &str, fontes: &Fontes) -> Result<Vec<u8>, ErroPdf> {
    gerar_com_textos(proc_xml, fontes, true).map(|(pdf, _)| pdf)
}

/// Gera o PDF e devolve também os textos desenhados em cada folha.
fn gerar_com_textos(proc_xml: &str, fontes: &Fontes, cancelada: bool) -> Result<(Vec<u8>, Vec<Vec<String>>), ErroPdf> {
    let d = DadosDanfe {
        cancelada,
        ..ler(proc_xml)?
    };
    let barras = code128::codificar(&d.chave)?;
    let medir = |t: &str| fontes.conteudo.largura(t, TAMANHO_ITEM) / CM;
    let linhas = linhas_dos_itens(&d.itens, &medir);
    let folhas = paginar(&linhas.iter().map(|l| l.altura).collect::<Vec<_>>());
    let mut documento = Document::new();
    let mut textos = Vec::with_capacity(folhas.len());
    for (n, faixa) in folhas.iter().enumerate() {
        let mut pagina = documento.start_page_with(PageSettings::from_wh(595.28, 841.89).expect("A4"));
        {
            let mut p = Pintor {
                s: pagina.surface(),
                textos: Vec::new(),
            };
            p.preto();
            cabecalho(&mut p, fontes, &d, &barras, n + 1, folhas.len());
            if n == 0 {
                quadros_da_primeira(&mut p, fontes, &d);
                itens(
                    &mut p,
                    fontes,
                    "DADOS DO PRODUTO",
                    INICIO_ITENS_PRIMEIRA,
                    &linhas[faixa.clone()],
                );
            } else {
                let titulo = "DADOS DO PRODUTO (CONTINUAÇÃO)";
                itens(&mut p, fontes, titulo, INICIO_ITENS_DEMAIS, &linhas[faixa.clone()]);
            }
            p.s.finish();
            textos.push(p.textos);
        }
        pagina.finish();
    }
    let pdf = documento.finish().map_err(|e| ErroPdf::Pdf(format!("{e:?}")))?;
    Ok((pdf, textos))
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

    const DET: &str = concat!(
        r#"<det nItem="1"><prod><cProd>001</cProd><xProd>Produto de teste</xProd><NCM>61091000</NCM><CFOP>5102</CFOP>"#,
        r#"<uCom>UN</uCom><qCom>2.0000</qCom><vUnCom>50.00</vUnCom><vProd>100.00</vProd></prod></det>"#
    );

    /// Descrição no limite do leiaute (120 caracteres), com palavras.
    fn descricao_longa() -> String {
        let d = "Camiseta de algodao penteado manga longa gola careca tamanho GG cor azul marinho com estampa frontal e bolso lateral XYZ";
        assert_eq!(d.chars().count(), 120);
        d.to_owned()
    }

    /// procNFe com `n` itens (código `Cn`); o item `longo` (1 a n) tem a descrição de 120 caracteres.
    fn proc_com(n: usize, longo: usize) -> String {
        let dets: String = (1..=n)
            .map(|i| {
                let descricao = if i == longo {
                    descricao_longa()
                } else {
                    format!("Produto {i}")
                };
                format!(
                    r#"<det nItem="{i}"><prod><cProd>C{i}</cProd><xProd>{descricao}</xProd><NCM>61091000</NCM><CFOP>5102</CFOP><uCom>UN</uCom><qCom>1.0000</qCom><vUnCom>1.00</vUnCom><vProd>1.00</vProd></prod></det>"#
                )
            })
            .collect();
        PROC.replace(DET, &dets)
    }

    /// Medida de teste: 0,1 cm por caractere (63 caracteres na descrição, 19 no código).
    fn medir(t: &str) -> f32 {
        t.chars().count() as f32 * 0.1
    }

    #[test]
    fn le_todos_os_det_na_ordem() {
        let d = ler(&proc_com(3, 2)).unwrap();
        let codigos: Vec<&str> = d.itens.iter().map(|i| i.codigo.as_str()).collect();
        assert_eq!(codigos, ["C1", "C2", "C3"]);
        assert_eq!(d.itens[1].descricao, descricao_longa());
        let sem_det = PROC.replace(DET, "");
        assert!(matches!(ler(&sem_det), Err(ErroPdf::Campo("det"))));
    }

    #[test]
    fn quebra_descricao_longa() {
        let linhas = quebrar(&descricao_longa(), 6.3, &medir);
        assert!(linhas.len() >= 2, "{linhas:?}");
        assert!(linhas.iter().all(|l| medir(l) <= 6.3), "{linhas:?}");
        assert_eq!(linhas.join(" "), descricao_longa());
        // Palavra maior que a coluna: partida entre letras, sem perder nenhuma.
        let palavra = "X".repeat(120);
        let linhas = quebrar(&palavra, 6.3, &medir);
        assert_eq!(linhas.len(), 2);
        assert_eq!(linhas.concat(), palavra);
        assert_eq!(quebrar("", 6.3, &medir), [""]);
        assert_eq!(quebrar("cabe", 6.3, &medir), ["cabe"]);
    }

    /// Spec 0004, CA13: 1 item cabe numa folha só.
    #[test]
    fn um_item_uma_folha() {
        let d = ler(PROC).unwrap();
        let linhas = linhas_dos_itens(&d.itens, &medir);
        let folhas = paginar(&linhas.iter().map(|l| l.altura).collect::<Vec<_>>());
        assert_eq!(folhas.len(), 1);
        assert_eq!(folhas[0], 0..1);
    }

    /// Spec 0004, CA13: itens para 3 folhas aparecem uma vez cada, na ordem, e a descrição longa
    /// aparece inteira.
    #[test]
    fn tres_folhas_em_ordem() {
        let d = ler(&proc_com(100, 50)).unwrap();
        let linhas = linhas_dos_itens(&d.itens, &medir);
        let folhas = paginar(&linhas.iter().map(|l| l.altura).collect::<Vec<_>>());
        assert_eq!(folhas.len(), 3, "{folhas:?}");
        assert_eq!(folhas[0].start, 0);
        assert!(folhas.windows(2).all(|f| f[0].end == f[1].start));
        assert_eq!(folhas[2].end, 100);
        assert!(folhas.iter().all(|f| !f.is_empty()));
        let codigos: Vec<String> = folhas
            .iter()
            .flat_map(|f| linhas[f.clone()].iter().map(|l| l.celulas[0].concat()))
            .collect();
        assert_eq!(codigos, (1..=100).map(|i| format!("C{i}")).collect::<Vec<_>>());
        let longa = &linhas[49];
        assert!(longa.celulas[1].len() > 1);
        assert_eq!(longa.celulas[1].join(" "), descricao_longa());
        assert!(longa.altura > linhas[0].altura);
    }

    /// Spec 0004, caso de borda: o item que fecha a área exatamente fica na folha; o seguinte vai
    /// para a próxima.
    #[test]
    fn item_no_fim_da_folha() {
        let area = FIM_DA_FOLHA - INICIO_ITENS_PRIMEIRA - ALTURA_ROTULOS;
        let mut alturas = vec![0.5; 36];
        alturas.push(area - 18.0);
        alturas.push(0.5);
        let folhas = paginar(&alturas);
        assert_eq!(folhas, [0..37, 37..38]);
        assert_eq!(paginar(&[]).first(), Some(&(0..0)));
        // Item mais alto que a folha inteira: fica sozinho, sem laço infinito.
        assert_eq!(paginar(&[0.5, 40.0, 0.5]), [0..1, 1..2, 2..3]);
    }

    fn fontes_ou_pula() -> Option<Fontes> {
        match Fontes::do_sistema() {
            Ok(f) => Some(f),
            // Fora do Windows as fontes podem faltar (Liberation Sans); no Windows têm de existir.
            Err(e) if !cfg!(windows) => {
                eprintln!("teste pulado: {e}");
                None
            }
            Err(e) => panic!("{e}"),
        }
    }

    /// Páginas do PDF pelos objetos `/Type /Page` (o krilla não os comprime).
    fn paginas(pdf: &[u8]) -> usize {
        let marca = b"/Type /Page";
        pdf.windows(marca.len() + 1)
            .filter(|w| w.starts_with(marca) && w[marca.len()] != b's')
            .count()
    }

    #[test]
    fn gera_pdf_de_varias_folhas() {
        let Some(fontes) = fontes_ou_pula() else { return };
        let (pdf, textos) = gerar_com_textos(&proc_com(100, 50), &fontes, false).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        // Toda folha tem o cabeçalho completo e "Folha X/3"; só a 1ª tem os quadros da nota.
        assert_eq!(textos.len(), 3);
        let chave = chave_formatada("35261211222333000181550010000001231123456780");
        for (i, folha) in textos.iter().enumerate() {
            for esperado in [
                format!("Folha {}/3", i + 1),
                "DANFE".to_owned(),
                "Empresa de Teste Ltda".to_owned(),
                "Nº 123".to_owned(),
                "Série 1".to_owned(),
                "CHAVE DE ACESSO".to_owned(),
                chave.clone(),
                "SEM VALOR FISCAL".to_owned(),
            ] {
                assert!(folha.contains(&esperado), "folha {}: falta {esperado}", i + 1);
            }
            assert_eq!(folha.contains(&"DESTINATÁRIO".to_owned()), i == 0, "folha {}", i + 1);
        }
        assert!(textos[1].contains(&"DADOS DO PRODUTO (CONTINUAÇÃO)".to_owned()));
        // Cada item aparece uma vez, na ordem, e a descrição longa inteira.
        let codigos: Vec<&String> = textos
            .iter()
            .flatten()
            .filter(|t| t.starts_with('C') && t[1..].chars().all(|c| c.is_ascii_digit()) && t.len() > 1)
            .collect();
        assert_eq!(
            codigos,
            (1..=100)
                .map(|i| format!("C{i}"))
                .collect::<Vec<_>>()
                .iter()
                .collect::<Vec<_>>()
        );
        let todos: Vec<&str> = textos.iter().flatten().map(String::as_str).collect();
        let inicio = todos
            .iter()
            .position(|t| descricao_longa().starts_with(t) && t.len() > 10)
            .unwrap();
        let mut juntas = String::new();
        for t in &todos[inicio..] {
            if juntas.len() >= descricao_longa().len() {
                break;
            }
            if !juntas.is_empty() {
                juntas.push(' ');
            }
            juntas.push_str(t);
        }
        assert_eq!(juntas, descricao_longa());
        let d = ler(&proc_com(100, 50)).unwrap();
        let medir = |t: &str| fontes.conteudo.largura(t, TAMANHO_ITEM) / CM;
        let folhas = paginar(
            &linhas_dos_itens(&d.itens, &medir)
                .iter()
                .map(|l| l.altura)
                .collect::<Vec<_>>(),
        );
        assert_eq!(folhas.len(), 3);
        assert_eq!(paginas(&pdf), 3);
        // 990 itens também saem (limite do leiaute).
        let pdf = gerar_danfe(&proc_com(990, 1), &fontes).unwrap();
        assert!(paginas(&pdf) > 3);
    }

    /// Spec 0005, R9: a cancelada tem "CANCELADA" em todas as folhas, além de "SEM VALOR FISCAL".
    #[test]
    fn cancelada_tem_a_marca_em_todas_as_folhas() {
        let Some(fontes) = fontes_ou_pula() else { return };
        let (pdf, textos) = gerar_com_textos(&proc_com(100, 50), &fontes, true).unwrap();
        assert_eq!(paginas(&pdf), 3);
        for (i, folha) in textos.iter().enumerate() {
            assert!(folha.contains(&"CANCELADA".to_owned()), "folha {}", i + 1);
            assert!(folha.contains(&"SEM VALOR FISCAL".to_owned()), "folha {}", i + 1);
        }
        assert!(gerar_danfe_cancelada(PROC, &fontes).unwrap().starts_with(b"%PDF-"));
    }

    #[test]
    fn autorizada_nao_tem_marca_de_cancelada() {
        let Some(fontes) = fontes_ou_pula() else { return };
        let (_, textos) = gerar_com_textos(&proc_com(100, 50), &fontes, false).unwrap();
        assert!(textos.iter().flatten().all(|t| t != "CANCELADA"));
        assert!(!ler(PROC).unwrap().cancelada);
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
        let (pdf, textos) = gerar_com_textos(PROC, &fontes, false).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 1000);
        assert_eq!(paginas(&pdf), 1);
        assert!(textos[0].contains(&"Folha 1/1".to_owned()));
    }
}
