//! DANFE retrato no leiaute do MOC (Anexo II) e da NT 2026.010 (DANFE da Reforma Tributária).
//!
//! A 1ª folha tem o canhoto, o cabeçalho (emitente com CRT, DANFE com tipo, número, série e folha,
//! chave com o código de barras CODE-128C), natureza e protocolo, inscrições, destinatário, os
//! blocos de totais da NT, transportador e volumes, os itens que couberem e os dados adicionais.
//! As folhas seguintes repetem o cabeçalho e continuam os itens. O texto nunca é cortado: cada
//! campo quebra em linhas e cresce na altura (spec 0004, R8; spec 0007).
//!
//! O acabamento segue o modelo retrato da NT: cada quadro tem moldura com o título em negrito
//! dentro, as linhas de campos ocupam a largura toda e as células dos itens ligam rótulo e valor
//! com pontilhado.
//!
//! Tudo o que é impresso vem do `procNFe` ([`crate::leitura`]); campo sem tag sai vazio, e campo
//! condicionado sem tag não aparece (NT 2026.010, 4.4). As únicas marcas que não vêm do XML são
//! "CANCELADA", decidida por quem gera, e "SEM VALOR FISCAL", de `tpAmb`.

use std::ops::Range;

use krilla::Document;
use krilla::color::luma;
use krilla::geom::{PathBuilder, Point, Rect, Transform};
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, Paint, Stroke, StrokeDash};
use krilla::surface::Surface;
use krilla::text::TextDirection;

use crate::code128;
use crate::fontes::{ErroFonte, Fonte, Fontes};
use crate::formato;
pub use crate::leitura::{DadosDanfe, Endereco, ItemDanfe, Participante, Totais, Transporte, Volume, ler};

const CM: f32 = 72.0 / 2.54;
const ESQ: f32 = 1.0;
const LARGURA: f32 = 19.0;
/// Margem de cima e onde a folha acaba (A4 com 1 cm de margem), em cm.
const TOPO: f32 = 1.0;
const FIM_DA_FOLHA: f32 = 28.7;
/// Espaço entre um quadro e o seguinte, em cm.
const ESPACO: f32 = 0.15;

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

/// Chave em 11 grupos de 4.
pub fn chave_formatada(chave: &str) -> String {
    chave
        .as_bytes()
        .chunks(4)
        .map(|g| String::from_utf8_lossy(g).into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Código do regime tributário com a descrição (NT 2026.010, 4.2).
fn regime_tributario(crt: &str) -> String {
    let descricao = match crt {
        "1" => "SIMPLES NACIONAL",
        "2" => "SIMPLES NACIONAL - EXCESSO DE SUBLIMITE",
        "3" => "REGIME NORMAL",
        "4" => "SIMPLES NACIONAL - MEI",
        _ => return crt.to_owned(),
    };
    format!("{crt} - {descricao}")
}

/// Modalidade do frete com a descrição.
fn modalidade_frete(m: &str) -> String {
    let descricao = match m {
        "0" => "Remetente",
        "1" => "Destinatário",
        "2" => "Terceiros",
        "3" => "Próprio por conta do Remetente",
        "4" => "Próprio por conta do Destinatário",
        "9" => "Sem Ocorrência de Transporte",
        _ => return m.to_owned(),
    };
    format!("{m} - {descricao}")
}

/// Junta as partes não vazias com `sep`.
fn juntar(partes: &[&str], sep: &str) -> String {
    partes
        .iter()
        .filter(|p| !p.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(sep)
}

/// "{xLgr}, {nro} {xCpl}", sem as partes que faltam.
fn logradouro(e: &Endereco) -> String {
    let rua = juntar(&[&e.logradouro, &e.numero], ", ");
    juntar(&[&rua, &e.complemento], " ")
}

fn peso(v: &str) -> String {
    if v.is_empty() {
        String::new()
    } else {
        format!("{} kg", formato::decimal(v))
    }
}

/// Alinhamento de um texto na sua largura.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Alinhamento {
    Esquerda,
    Centro,
    Direita,
}

/// Uma linha da célula de um item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Linha {
    /// Texto corrido, que quebra na largura da coluna.
    Texto(String, Alinhamento),
    /// O `infAdProd` do item: texto corrido à esquerda, que quebra como o [`Linha::Texto`], na
    /// mesma fonte e tamanho, desenhado em cinza (spec 0018, R8).
    Info(String),
    /// Grupos que ficam juntos numa linha se couberem; se não, um por linha, sem partir nenhum
    /// ("[NCM 61091000] [cClassTrib 000001]").
    Grupos(Vec<String>),
    /// Rótulos com valor ligados por pontilhado, como no modelo da NT ("ICMS.....0,00"); dois numa
    /// linha formam um par ("ICMS....18,00% / CBS....0,90%"). O rótulo fica sempre; o valor fica
    /// vazio quando a tag falta no item, sem "0,00" deduzido (NT 2026.010, 4.4).
    Pontilhado(Vec<(&'static str, String)>),
}

/// Linha de texto, ou nada se o texto for vazio.
fn corrido(t: String, a: Alinhamento) -> Option<Linha> {
    (!t.is_empty()).then_some(Linha::Texto(t, a))
}

/// "[{prefixo}{valor}]", ou nada sem o valor.
fn colchetes(prefixo: &str, valor: &str) -> String {
    if valor.is_empty() {
        String::new()
    } else {
        format!("[{prefixo}{valor}]")
    }
}

fn descricao_do_item(it: &ItemDanfe) -> Vec<Linha> {
    let grupos: Vec<String> = [colchetes("NCM ", &it.ncm), colchetes("cClassTrib ", &it.c_class_trib)]
        .into_iter()
        .filter(|g| !g.is_empty())
        .collect();
    [
        corrido(juntar(&[&it.codigo, &it.descricao], " - "), Alinhamento::Esquerda),
        (!it.info_adicional.is_empty()).then(|| Linha::Info(it.info_adicional.clone())),
        (!grupos.is_empty()).then_some(Linha::Grupos(grupos)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn cst_cfop(it: &ItemDanfe) -> Vec<Linha> {
    // No Simples Nacional o item tem CSOSN no lugar do CST, com a origem à frente.
    let cst = if it.csosn.is_empty() {
        ("CST", it.cst.clone())
    } else {
        ("CSOSN", it.csosn.clone())
    };
    vec![
        Linha::Pontilhado(vec![cst]),
        Linha::Pontilhado(vec![("CFOP", it.cfop.clone())]),
    ]
}

fn quantidade_unidade(it: &ItemDanfe) -> Vec<Linha> {
    [
        corrido(formato::decimal(&it.quantidade), Alinhamento::Centro),
        corrido(colchetes("", &it.unidade), Alinhamento::Centro),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn valor_unitario(it: &ItemDanfe) -> Vec<Linha> {
    corrido(formato::decimal(&it.valor_unitario), Alinhamento::Direita)
        .into_iter()
        .collect()
}

fn valor_total(it: &ItemDanfe) -> Vec<Linha> {
    corrido(formato::decimal(&it.valor), Alinhamento::Direita)
        .into_iter()
        .collect()
}

fn bases(it: &ItemDanfe) -> Vec<Linha> {
    [
        ("ICMS", &it.icms_bc),
        ("IBS / CBS", &it.ibs_cbs_bc),
        ("IS", &it.is_bc),
        ("IPI", &it.ipi_bc),
    ]
    .into_iter()
    .map(|(r, v)| Linha::Pontilhado(vec![(r, formato::decimal(v))]))
    .collect()
}

/// Rótulo e texto do IBS estadual do item: no Simples de 2027, o "IBS SN" do `gTribSN` no lugar
/// do "IBS UF" (spec 0012, R9); `parte` escolhe a alíquota ou o valor.
fn ibs_do_item<'a>(it: &'a ItemDanfe, parte: fn(&(String, String)) -> &String, uf: &'a str) -> (&'static str, &'a str) {
    match &it.ibs_sn {
        Some(sn) => ("IBS SN", parte(sn).as_str()),
        None => ("IBS UF", uf),
    }
}

fn aliquotas(it: &ItemDanfe) -> Vec<Linha> {
    let a = formato::aliquota;
    let (ibs, aliquota) = ibs_do_item(it, |sn| &sn.0, &it.ibs_uf_aliquota);
    vec![
        Linha::Pontilhado(vec![("ICMS", a(&it.icms_aliquota)), ("CBS", a(&it.cbs_aliquota))]),
        Linha::Pontilhado(vec![(ibs, a(aliquota)), ("IPI", a(&it.ipi_aliquota))]),
        Linha::Pontilhado(vec![("IBS MUN", a(&it.ibs_mun_aliquota)), ("IS", a(&it.is_aliquota))]),
    ]
}

fn valores(it: &ItemDanfe) -> Vec<Linha> {
    let d = formato::decimal;
    let (ibs, valor) = ibs_do_item(it, |sn| &sn.1, &it.ibs_uf_valor);
    vec![
        Linha::Pontilhado(vec![("ICMS", d(&it.icms_valor)), ("CBS", d(&it.cbs_valor))]),
        Linha::Pontilhado(vec![(ibs, d(valor)), ("IPI", d(&it.ipi_valor))]),
        Linha::Pontilhado(vec![("IBS MUN", d(&it.ibs_mun_valor)), ("IS", d(&it.is_valor))]),
    ]
}

/// Rótulo do IBS estadual nos totais: no Simples de 2027, o do `gTribSN` (spec 0012, R9).
const ROTULO_IBS_SN: &str = "VALOR DO IBS (SIMPLES NACIONAL)";

/// Uma coluna do quadro de produtos: largura (cm), rótulo e as linhas da célula de cada item.
struct Coluna {
    largura: f32,
    rotulo: &'static str,
    linhas: fn(&ItemDanfe) -> Vec<Linha>,
}

/// Colunas do quadro de produtos na disposição da NT 2026.010 (modelo retrato); as larguras
/// somam [`LARGURA`]. O código do produto, que o modelo não tem e o MOC exige, abre a descrição.
const COLUNAS: [Coluna; 8] = [
    Coluna {
        largura: 3.8,
        rotulo: "DESCRIÇÃO DO PRODUTO / SERVIÇO",
        linhas: descricao_do_item,
    },
    Coluna {
        largura: 1.5,
        rotulo: "CST / CFOP",
        linhas: cst_cfop,
    },
    Coluna {
        largura: 1.2,
        rotulo: "QTD / UN",
        linhas: quantidade_unidade,
    },
    Coluna {
        largura: 1.4,
        rotulo: "VLR UNIT",
        linhas: valor_unitario,
    },
    Coluna {
        largura: 1.5,
        rotulo: "VLR TOTAL",
        linhas: valor_total,
    },
    Coluna {
        largura: 2.2,
        rotulo: "BASES DE CÁLCULO",
        linhas: bases,
    },
    Coluna {
        largura: 3.5,
        rotulo: "ALÍQUOTAS",
        linhas: aliquotas,
    },
    Coluna {
        largura: 3.9,
        rotulo: "VALOR DOS TRIBUTOS",
        linhas: valores,
    },
];
/// Corpo do texto das células dos itens, em pontos: pequeno como no modelo da NT, para o par de
/// tributos caber numa linha.
const TAMANHO_ITEM: f32 = 6.0;
/// Margem interna de cada lado da célula, em cm.
const MARGEM_CELULA: f32 = 0.1;
/// Altura de uma linha de texto do item e o respiro da célula, em cm.
const ALTURA_TEXTO: f32 = 0.27;
const RESPIRO: f32 = 0.16;
/// Linha com os rótulos das colunas, repetida em toda folha: altura com uma linha de rótulo; cada
/// linha a mais (rótulo quebrado) soma [`ROTULO_PASSO`].
const ALTURA_ROTULOS: f32 = 0.42;
/// Faixa de título de um quadro ("DESTINATÁRIO / REMETENTE"), dentro da moldura: altura (cm) e
/// corpo (pt).
const ALTURA_TITULO: f32 = 0.42;
const TAMANHO_TITULO: f32 = 7.0;

/// Dados adicionais: largura de "INFORMAÇÕES COMPLEMENTARES" (o resto é "RESERVADO AO FISCO"),
/// linhas de texto que cabem na 1ª folha, o passo entre linhas e a altura da caixa sem nenhuma
/// linha (rótulo e respiro), em cm.
const LARGURA_COMPLEMENTARES: f32 = 12.5;
const LINHAS_DADOS: usize = 7;
const PASSO_DADOS: f32 = 0.3;
const CAIXA_DADOS: f32 = 0.45;
const TAMANHO_DADOS: f32 = 7.0;
/// Altura do quadro de dados adicionais da 1ª folha, com o título e o espaço acima.
const ALTURA_DADOS: f32 = ESPACO + ALTURA_TITULO + CAIXA_DADOS + PASSO_DADOS * LINHAS_DADOS as f32;

/// Campo com rótulo e valor: corpos (pt) e, em cm, a base da 1ª linha do rótulo, o passo entre
/// linhas do rótulo, a distância da última linha do rótulo à 1ª do valor, o passo entre linhas do
/// valor e o espaço abaixo. Um campo de uma linha de cada tem [`ALTURA_CAMPO`].
const TAMANHO_ROTULO: f32 = 5.5;
const TAMANHOS_VALOR: [f32; 2] = [7.5, 7.0];
const ROTULO_BASE: f32 = 0.25;
const ROTULO_PASSO: f32 = 0.22;
const VALOR_DESCIDA: f32 = 0.37;
const VALOR_PASSO: f32 = 0.3;
const CAMPO_FUNDO: f32 = 0.16;
const ALTURA_CAMPO: f32 = 0.78;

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

/// Larguras de texto em cm: do rótulo (corpo [`TAMANHO_ROTULO`]) e do valor no corpo pedido.
pub(crate) struct Medida<'a> {
    pub rotulo: &'a dyn Fn(&str) -> f32,
    pub valor: &'a dyn Fn(&str, f32) -> f32,
}

/// Um campo já arrumado na largura: linhas do rótulo e do valor, corpo do valor e altura (cm).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CampoMedido {
    pub rotulo: Vec<String>,
    pub valor: Vec<String>,
    pub tamanho: f32,
    pub altura: f32,
}

/// Arruma um campo de largura `w` (cm): o valor fica numa linha no maior corpo que couber (7,5 ou
/// 7 pt); se nem em 7 pt couber, quebra em linhas de 7 pt. O rótulo quebra se for mais largo que o
/// campo. Nada é cortado: o campo cresce para baixo.
pub(crate) fn medir_campo(rotulo: &str, valor: &str, w: f32, m: &Medida) -> CampoMedido {
    let util = w - 2.0 * MARGEM_CELULA;
    let rotulo = quebrar(rotulo, util, &|t| (m.rotulo)(t));
    let valor = valor.trim();
    let menor = TAMANHOS_VALOR[TAMANHOS_VALOR.len() - 1];
    let (valor, tamanho) = if valor.is_empty() {
        (Vec::new(), TAMANHOS_VALOR[0])
    } else if let Some(&t) = TAMANHOS_VALOR.iter().find(|&&t| (m.valor)(valor, t) <= util) {
        (vec![valor.to_owned()], t)
    } else {
        (quebrar(valor, util, &|s| (m.valor)(s, menor)), menor)
    };
    let linhas_rotulo = rotulo.len().max(1) as f32;
    let linhas_valor = valor.len().max(1) as f32;
    let altura = ROTULO_BASE
        + ROTULO_PASSO * (linhas_rotulo - 1.0)
        + VALOR_DESCIDA
        + VALOR_PASSO * (linhas_valor - 1.0)
        + CAMPO_FUNDO;
    CampoMedido {
        rotulo,
        valor,
        tamanho,
        altura: altura.max(ALTURA_CAMPO),
    }
}

/// Larguras (cm) de uma linha de campos esticadas para ocupar a largura toda: a linha nunca fica
/// com buraco à direita, nem quando um campo condicionado não aparece.
pub(crate) fn esticar(larguras: &[f32]) -> Vec<f32> {
    let soma: f32 = larguras.iter().sum();
    if soma <= 0.0 {
        return larguras.to_vec();
    }
    larguras.iter().map(|w| w * LARGURA / soma).collect()
}

/// Separador dos trechos de um par e a menor folga entre rótulo e valor de um pontilhado.
const SEPARADOR: &str = " / ";
const PONTOS_MINIMOS: &str = ".";

/// Largura de cada trecho de um pontilhado de `n` trechos numa linha de largura `util`.
fn largura_do_trecho(n: usize, util: f32, medir: &impl Fn(&str) -> f32) -> f32 {
    let n = n.max(1) as f32;
    (util - medir(SEPARADOR) * (n - 1.0)) / n
}

/// Se o pontilhado cabe numa linha de largura `util`: cada trecho fica com a mesma parte da
/// largura, e nela precisam caber o rótulo, um ponto e o valor.
fn pontilhado_cabe(trechos: &[(&'static str, String)], util: f32, medir: &impl Fn(&str) -> f32) -> bool {
    let parte = largura_do_trecho(trechos.len(), util, medir);
    trechos
        .iter()
        .all(|(r, v)| medir(r) + medir(PONTOS_MINIMOS) + medir(v) <= parte)
}

/// Arruma as linhas de uma célula na largura útil `util`. O texto corrido quebra; o par de
/// pontilhados que não cabe numa linha vira duas, e o pontilhado que nem sozinho cabe vira texto
/// corrido ("rótulo valor"), que quebra. Nada é cortado.
pub(crate) fn arrumar(linhas: Vec<Linha>, util: f32, medir: &impl Fn(&str) -> f32) -> Vec<Linha> {
    let mut saida = Vec::new();
    for linha in linhas {
        match linha {
            Linha::Texto(t, a) => {
                saida.extend(quebrar(&t, util, medir).into_iter().map(|l| Linha::Texto(l, a)));
            }
            Linha::Info(t) => saida.extend(quebrar(&t, util, medir).into_iter().map(Linha::Info)),
            Linha::Grupos(grupos) => {
                let juntos = grupos.join(" ");
                let separados = if medir(&juntos) <= util { vec![juntos] } else { grupos };
                for g in separados {
                    let quebradas = quebrar(&g, util, medir);
                    saida.extend(quebradas.into_iter().map(|l| Linha::Texto(l, Alinhamento::Esquerda)));
                }
            }
            Linha::Pontilhado(trechos) if pontilhado_cabe(&trechos, util, medir) => {
                saida.push(Linha::Pontilhado(trechos));
            }
            Linha::Pontilhado(trechos) => {
                for (r, v) in trechos {
                    let um = vec![(r, v)];
                    if pontilhado_cabe(&um, util, medir) {
                        saida.push(Linha::Pontilhado(um));
                    } else {
                        let t = juntar(&[r, &um[0].1], " ");
                        let quebradas = quebrar(&t, util, medir);
                        saida.extend(quebradas.into_iter().map(|l| Linha::Texto(l, Alinhamento::Esquerda)));
                    }
                }
            }
        }
    }
    saida
}

/// Uma linha do quadro de produtos: as linhas de cada coluna já arrumadas e a altura (cm).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LinhaItem {
    pub celulas: Vec<Vec<Linha>>,
    pub altura: f32,
}

/// Monta e arruma as células de cada item; `medir` dá a largura em cm no corpo [`TAMANHO_ITEM`].
pub(crate) fn linhas_dos_itens(itens: &[ItemDanfe], medir: &impl Fn(&str) -> f32) -> Vec<LinhaItem> {
    itens
        .iter()
        .map(|it| {
            let celulas: Vec<Vec<Linha>> = COLUNAS
                .iter()
                .map(|c| arrumar((c.linhas)(it), c.largura - 2.0 * MARGEM_CELULA, medir))
                .collect();
            let n = celulas.iter().map(Vec::len).max().unwrap_or(1).max(1);
            LinhaItem {
                altura: RESPIRO + ALTURA_TEXTO * n as f32,
                celulas,
            }
        })
        .collect()
}

/// Espaço das folhas para a paginação, em cm: a área de itens da 1ª folha (abaixo do título e
/// dos rótulos das colunas, acima dos dados adicionais), a área útil das folhas de continuação
/// (abaixo do cabeçalho) e quanto custa abrir ali um bloco de dados adicionais ou de itens.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Areas {
    pub primeira: f32,
    pub demais: f32,
    pub abre_dados: f32,
    pub abre_itens: f32,
}

/// O que vai em cada folha: as linhas de continuação dos dados adicionais e os itens.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Folha {
    pub dados: Range<usize>,
    pub itens: Range<usize>,
}

/// Distribui as peças nas folhas, pelas alturas (cm). A 1ª folha leva os itens que couberem
/// (talvez nenhum). As seguintes levam, nesta ordem, as linhas de continuação dos dados adicionais
/// e os itens restantes; cada bloco paga a abertura (título e rótulos) na folha em que começa ou
/// continua. Sempre há ao menos uma folha, e uma peça mais alta que uma folha inteira ganha uma
/// folha só para ela.
pub(crate) fn paginar(dados: &[f32], itens: &[f32], a: &Areas) -> Vec<Folha> {
    // Tolerância para a soma de `f32`: a peça que fecha a área exatamente ainda cabe.
    const FOLGA: f32 = 1e-4;
    let mut na_primeira = 0;
    let mut usado = 0.0;
    while na_primeira < itens.len() && usado + itens[na_primeira] <= a.primeira + FOLGA {
        usado += itens[na_primeira];
        na_primeira += 1;
    }
    let mut folhas = vec![Folha {
        dados: 0..0,
        itens: 0..na_primeira,
    }];
    let (mut prox_dado, mut prox_item) = (0, na_primeira);
    let nova = |d: usize, i: usize| Folha {
        dados: d..d,
        itens: i..i,
    };
    let mut atual = nova(prox_dado, prox_item);
    let mut usado = 0.0;
    let pecas = dados
        .iter()
        .map(|&h| (true, h))
        .chain(itens[na_primeira..].iter().map(|&h| (false, h)));
    for (e_dado, h) in pecas {
        let abertura = if e_dado { a.abre_dados } else { a.abre_itens };
        let aberto = if e_dado {
            !atual.dados.is_empty()
        } else {
            !atual.itens.is_empty()
        };
        let mut custo = h + if aberto { 0.0 } else { abertura };
        let vazia = atual.dados.is_empty() && atual.itens.is_empty();
        if !vazia && usado + custo > a.demais + FOLGA {
            folhas.push(std::mem::replace(&mut atual, nova(prox_dado, prox_item)));
            usado = 0.0;
            custo = h + abertura;
        }
        usado += custo;
        if e_dado {
            prox_dado += 1;
            atual.dados.end = prox_dado;
        } else {
            prox_item += 1;
            atual.itens.end = prox_item;
        }
    }
    if !(atual.dados.is_empty() && atual.itens.is_empty()) {
        folhas.push(atual);
    }
    folhas
}

/// O que cada folha desenhou, na ordem: os textos e, de cada campo, o rótulo e o valor (os testes
/// conferem o conteúdo de cada folha). Cada trecho de um pontilhado entra como "rótulo valor".
#[derive(Debug, Clone, Default)]
struct Registro {
    textos: Vec<String>,
    campos: Vec<(String, String)>,
    /// Linhas de informações complementares e do fisco desenhadas na folha.
    complementares: Vec<String>,
    fisco: Vec<String>,
    /// Textos desenhados com o preenchimento diferente do preto, conforme a cor ativa no momento
    /// do desenho (o `infAdProd` dos itens, spec 0018, R8).
    cinzas: Vec<String>,
}

/// Desenha numa folha; sem superfície, só mede (para saber onde os quadros acabam antes de
/// paginar).
struct Pintor<'s, 'f> {
    s: Option<Surface<'s>>,
    f: &'f Fontes,
    reg: Registro,
    /// Nível de cinza do preenchimento ativo (0 é o preto), mesmo sem superfície.
    nivel: u8,
}

impl Pintor<'_, '_> {
    fn preencher(&mut self, nivel: u8) {
        self.nivel = nivel;
        if let Some(s) = &mut self.s {
            s.set_fill(Some(Fill {
                paint: Paint::from(luma::Color::new(nivel)),
                opacity: NormalizedF32::ONE,
                rule: Default::default(),
            }));
        }
    }

    fn preto(&mut self) {
        self.preencher(0);
    }

    /// Cinza do `infAdProd` (spec 0018, R8): mais claro que o preto do resto, legível impresso.
    fn cinza(&mut self) {
        self.preencher(100);
    }

    fn contorno(&mut self, pb: PathBuilder, tracejado: bool) {
        let (Some(s), Some(caminho)) = (&mut self.s, pb.finish()) else {
            return;
        };
        s.set_fill(None);
        s.set_stroke(Some(Stroke {
            width: 0.5,
            dash: tracejado.then(|| StrokeDash {
                array: vec![3.0, 2.0],
                offset: 0.0,
            }),
            ..Default::default()
        }));
        s.draw_path(&caminho);
        s.set_stroke(None);
        self.preto();
    }

    fn caixa(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let Some(rect) = Rect::from_xywh(x * CM, y * CM, w * CM, h * CM) else {
            return;
        };
        let mut pb = PathBuilder::new();
        pb.push_rect(rect);
        self.contorno(pb, false);
    }

    fn tracejado(&mut self, y: f32) {
        let mut pb = PathBuilder::new();
        pb.move_to(ESQ * CM, y * CM);
        pb.line_to((ESQ + LARGURA) * CM, y * CM);
        self.contorno(pb, true);
    }

    /// Desenha um texto sem registrá-lo em `textos`; o que sai fora do preto vai para `cinzas`.
    fn desenhar(&mut self, x: f32, base: f32, fonte: &Fonte, tamanho: f32, texto: &str) {
        if texto.is_empty() {
            return;
        }
        if self.nivel != 0 {
            self.reg.cinzas.push(texto.to_owned());
        }
        if let Some(s) = &mut self.s {
            s.draw_text(
                Point::from_xy(x * CM, base * CM),
                fonte.krilla.clone(),
                tamanho,
                texto,
                false,
                TextDirection::Auto,
            );
        }
    }

    fn texto(&mut self, x: f32, base: f32, fonte: &Fonte, tamanho: f32, texto: &str) {
        if texto.is_empty() {
            return;
        }
        self.reg.textos.push(texto.to_owned());
        self.desenhar(x, base, fonte, tamanho, texto);
    }

    /// Texto alinhado na faixa de `x` a `x + w`.
    #[allow(clippy::too_many_arguments)]
    fn alinhado(&mut self, x: f32, w: f32, base: f32, fonte: &Fonte, tamanho: f32, a: Alinhamento, texto: &str) {
        let largura = fonte.largura(texto, tamanho) / CM;
        let x = match a {
            Alinhamento::Esquerda => x,
            Alinhamento::Centro => x + (w - largura) / 2.0,
            Alinhamento::Direita => x + w - largura,
        };
        self.texto(x, base, fonte, tamanho, texto);
    }

    /// Texto que quebra em `largura`, da base `base` para baixo, com `passo` entre as linhas, cada
    /// linha alinhada na largura. Devolve a base da última linha.
    #[allow(clippy::too_many_arguments)]
    fn paragrafo(
        &mut self,
        x: f32,
        base: f32,
        largura: f32,
        fonte: &Fonte,
        tamanho: f32,
        passo: f32,
        a: Alinhamento,
        texto: &str,
    ) -> f32 {
        let linhas = quebrar(texto, largura, &|t| fonte.largura(t, tamanho) / CM);
        let mut b = base;
        for (i, l) in linhas.iter().enumerate() {
            b = base + passo * i as f32;
            self.alinhado(x, largura, b, fonte, tamanho, a, l);
        }
        b
    }

    /// Faixa de título de um quadro, com moldura na largura toda e o título em negrito dentro;
    /// devolve a altura.
    fn titulo(&mut self, y: f32, titulo: &str) -> f32 {
        let f = self.f;
        self.caixa(ESQ, y, LARGURA, ALTURA_TITULO);
        let base = y + 0.3;
        self.texto(ESQ + MARGEM_CELULA, base, &f.titulo_negrito, TAMANHO_TITULO, titulo);
        ALTURA_TITULO
    }

    /// Uma linha de campos lado a lado, a partir de [`ESQ`], esticados para ocupar a largura toda
    /// e todos com a altura do mais alto. Devolve essa altura.
    fn campos(&mut self, y: f32, campos: &[(f32, &str, String)]) -> f32 {
        let f = self.f;
        let larguras = esticar(&campos.iter().map(|c| c.0).collect::<Vec<_>>());
        let rotulo = |t: &str| f.titulo.largura(t, TAMANHO_ROTULO) / CM;
        let valor = |t: &str, tamanho: f32| f.conteudo.largura(t, tamanho) / CM;
        let m = Medida {
            rotulo: &rotulo,
            valor: &valor,
        };
        let medidos: Vec<CampoMedido> = campos
            .iter()
            .zip(&larguras)
            .map(|((_, r, v), w)| medir_campo(r, v, *w, &m))
            .collect();
        let altura = medidos.iter().map(|c| c.altura).fold(ALTURA_CAMPO, f32::max);
        let mut x = ESQ;
        for (((_, rotulo, valor), c), w) in campos.iter().zip(&medidos).zip(&larguras) {
            self.reg.campos.push(((*rotulo).to_owned(), valor.clone()));
            self.caixa(x, y, *w, altura);
            for (i, l) in c.rotulo.iter().enumerate() {
                let base = y + ROTULO_BASE + ROTULO_PASSO * i as f32;
                self.texto(x + MARGEM_CELULA, base, &f.titulo, TAMANHO_ROTULO, l);
            }
            let base = y + ROTULO_BASE + ROTULO_PASSO * (c.rotulo.len().max(1) - 1) as f32 + VALOR_DESCIDA;
            for (i, l) in c.valor.iter().enumerate() {
                let b = base + VALOR_PASSO * i as f32;
                self.texto(x + MARGEM_CELULA, b, &f.conteudo, c.tamanho, l);
            }
            x += w;
        }
        altura
    }

    /// Uma linha de pontilhados na faixa de `x` a `x + w`: cada trecho com o rótulo à esquerda, o
    /// valor à direita e pontos no meio; os trechos de um par separados por " / ".
    fn pontilhado(&mut self, x: f32, w: f32, base: f32, trechos: &[(&'static str, String)]) {
        let f = self.f;
        let fonte = &f.conteudo;
        let medir = |t: &str| fonte.largura(t, TAMANHO_ITEM) / CM;
        let parte = largura_do_trecho(trechos.len(), w, &medir);
        let sep = medir(SEPARADOR);
        let ponto = medir(".");
        for (i, (rotulo, valor)) in trechos.iter().enumerate() {
            let x0 = x + (parte + sep) * i as f32;
            let (lr, lv) = (medir(rotulo), medir(valor));
            let pontos = ((parte - lr - lv) / ponto).floor().max(0.0) as usize;
            self.desenhar(x0, base, fonte, TAMANHO_ITEM, rotulo);
            self.desenhar(x0 + lr, base, fonte, TAMANHO_ITEM, &".".repeat(pontos));
            self.desenhar(x0 + parte - lv, base, fonte, TAMANHO_ITEM, valor);
            if i + 1 < trechos.len() {
                self.desenhar(x0 + parte, base, fonte, TAMANHO_ITEM, SEPARADOR);
            }
            self.reg.textos.push(juntar(&[rotulo, valor], " "));
        }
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
        if let (Some(s), Some(caminho)) = (&mut self.s, pb.finish()) {
            s.draw_path(&caminho);
        }
    }

    /// Marca d'água inclinada, centrada em (10,5 cm; `centro_y` cm).
    fn marca(&mut self, texto: &str, centro_y: f32) {
        self.reg.textos.push(texto.to_owned());
        let fonte = &self.f.titulo_negrito;
        let tamanho = 60.0;
        let largura = fonte.largura(texto, tamanho);
        let (cx, cy) = (10.5 * CM, centro_y * CM);
        self.preencher(190);
        if let Some(s) = &mut self.s {
            s.push_transform(&Transform::from_rotate_at(-35.0, cx, cy));
            s.draw_text(
                Point::from_xy(cx - largura / 2.0, cy),
                fonte.krilla.clone(),
                tamanho,
                texto,
                false,
                TextDirection::Auto,
            );
            s.pop();
        }
        self.preto();
    }
}

/// Canhoto no topo da 1ª folha, com a linha tracejada; devolve onde o resto começa.
fn canhoto(p: &mut Pintor, d: &DadosDanfe, y: f32) -> f32 {
    let f = p.f;
    let w = 15.5;
    let recebemos = format!(
        "RECEBEMOS DE {} OS PRODUTOS/SERVIÇOS CONSTANTES DA NOTA FISCAL ELETRÔNICA INDICADA AO LADO",
        d.emitente.nome
    );
    let util = w - 2.0 * MARGEM_CELULA;
    let esquerda = Alinhamento::Esquerda;
    let ultima = p.paragrafo(
        ESQ + MARGEM_CELULA,
        y + 0.32,
        util,
        &f.titulo,
        6.0,
        0.25,
        esquerda,
        &recebemos,
    );
    let topo = ultima - y + 0.18;
    let altura = (topo + 0.8).max(1.5);
    p.caixa(ESQ, y, w, topo);
    p.caixa(ESQ, y + topo, 4.0, altura - topo);
    let base = y + topo + ROTULO_BASE;
    p.texto(
        ESQ + MARGEM_CELULA,
        base,
        &f.titulo,
        TAMANHO_ROTULO,
        "DATA DE RECEBIMENTO",
    );
    p.caixa(ESQ + 4.0, y + topo, w - 4.0, altura - topo);
    let rotulo = "IDENTIFICAÇÃO E ASSINATURA DO RECEBEDOR";
    p.texto(ESQ + 4.0 + MARGEM_CELULA, base, &f.titulo, TAMANHO_ROTULO, rotulo);
    let (x, wn) = (ESQ + w, LARGURA - w);
    let c = Alinhamento::Centro;
    p.caixa(x, y, wn, altura);
    let meio = y + altura / 2.0;
    p.alinhado(x, wn, meio - 0.15, &f.titulo_negrito, 11.0, c, "NF-e");
    let numero = format!("Nº {}", formato::numero_nf(&d.numero));
    p.alinhado(x, wn, meio + 0.25, &f.titulo_negrito, 7.5, c, &numero);
    let serie = format!("SÉRIE {}", formato::serie(&d.serie));
    p.alinhado(x, wn, meio + 0.55, &f.titulo_negrito, 7.5, c, &serie);
    p.tracejado(y + altura + 0.2);
    y + altura + 0.4
}

/// Cabeçalho de toda folha: marcas, emitente, DANFE com tipo, número, série e folha, e a chave com
/// o código de barras. Devolve onde ele acaba; na 1ª folha, natureza e inscrições continuam logo
/// abaixo, na mesma moldura.
fn cabecalho(p: &mut Pintor, d: &DadosDanfe, barras: &[u8], folha: usize, total: usize, y: f32) -> f32 {
    let f = p.f;
    if d.homologacao {
        p.marca("SEM VALOR FISCAL", 16.0);
    }
    if d.cancelada {
        p.marca("CANCELADA", 22.0);
    }
    let (w_emit, w_danfe) = (6.4, 3.4);
    let w_chave = LARGURA - w_emit - w_danfe;
    let c = Alinhamento::Centro;

    // Emitente: razão social em negrito (9 pt; 7 pt se passar de 2 linhas) e o endereço, tudo
    // centralizado, como no modelo.
    let util = w_emit - 2.0 * MARGEM_CELULA;
    let nome = &d.emitente.nome;
    let em_9 = quebrar(nome, util, &|t| f.titulo_negrito.largura(t, 9.0) / CM).len();
    let (tamanho_nome, passo_nome) = if em_9 > 2 { (7.0, 0.3) } else { (9.0, 0.38) };
    let linhas_nome = quebrar(nome, util, &|t| f.titulo_negrito.largura(t, tamanho_nome) / CM);
    let e = &d.emitente.endereco;
    let cep = if e.cep.is_empty() {
        String::new()
    } else {
        format!("CEP {}", formato::cep(&e.cep))
    };
    let fone = if e.fone.is_empty() {
        String::new()
    } else {
        format!("Fone: {}", formato::fone(&e.fone))
    };
    let endereco: Vec<String> = [
        juntar(&[&logradouro(e), &e.bairro], " – "),
        juntar(&[&juntar(&[&e.municipio, &e.uf], "/"), &cep], " – "),
        fone,
    ]
    .iter()
    .filter(|l| !l.is_empty())
    .flat_map(|l| quebrar(l, util, &|t| f.conteudo.largura(t, 7.0) / CM))
    .collect();
    let passo_endereco = 0.3;
    let alto_texto = passo_nome * linhas_nome.len() as f32 + 0.1 + passo_endereco * endereco.len() as f32;
    let altura = (alto_texto + 0.6).max(3.3);
    let mut base = y + (altura - alto_texto) / 2.0 + passo_nome * 0.8;
    for l in &linhas_nome {
        p.alinhado(ESQ + MARGEM_CELULA, util, base, &f.titulo_negrito, tamanho_nome, c, l);
        base += passo_nome;
    }
    base += 0.1 - passo_nome + passo_endereco;
    for l in &endereco {
        p.alinhado(ESQ + MARGEM_CELULA, util, base, &f.conteudo, 7.0, c, l);
        base += passo_endereco;
    }
    p.caixa(ESQ, y, w_emit, altura);

    // DANFE no meio, centralizado; o tipo da nota numa caixa à direita de "0 - ENTRADA / 1 - SAÍDA".
    let x = ESQ + w_emit;
    p.caixa(x, y, w_danfe, altura);
    p.alinhado(x, w_danfe, y + 0.55, &f.titulo_negrito, 12.0, c, "DANFE");
    let util_danfe = w_danfe - 2.0 * MARGEM_CELULA;
    let doc = "DOCUMENTO AUXILIAR DA NOTA FISCAL ELETRÔNICA";
    p.paragrafo(x + MARGEM_CELULA, y + 0.85, util_danfe, &f.titulo, 5.5, 0.22, c, doc);
    p.texto(x + 0.35, y + 1.5, &f.conteudo, 6.5, "0 - ENTRADA");
    p.texto(x + 0.35, y + 1.8, &f.conteudo, 6.5, "1 - SAÍDA");
    let (lado, x_tipo) = (0.55, x + w_danfe - 1.0);
    p.caixa(x_tipo, y + 1.3, lado, lado);
    p.alinhado(x_tipo, lado, y + 1.73, &f.titulo_negrito, 9.0, c, &d.tipo_nf);
    let numero = format!("Nº {}", formato::numero_nf(&d.numero));
    p.alinhado(x, w_danfe, y + 2.35, &f.titulo_negrito, 7.5, c, &numero);
    let serie = format!("SÉRIE {}", formato::serie(&d.serie));
    p.alinhado(x, w_danfe, y + 2.67, &f.titulo_negrito, 7.5, c, &serie);
    let folhas = format!("FOLHA {folha}/{total}");
    p.alinhado(x, w_danfe, y + 2.99, &f.titulo_negrito, 7.5, c, &folhas);

    // Chave à direita: código de barras, faixa da chave em negrito e a orientação de consulta.
    let x = x + w_danfe;
    p.caixa(x, y, w_chave, altura);
    p.barras(x + 0.4, y + 0.2, w_chave - 0.8, 1.0, barras);
    let faixa = y + 1.35;
    p.caixa(x, faixa, w_chave, 0.95);
    p.texto(
        x + MARGEM_CELULA,
        faixa + ROTULO_BASE,
        &f.titulo,
        TAMANHO_ROTULO,
        "CHAVE DE ACESSO",
    );
    let chave = chave_formatada(&d.chave);
    p.alinhado(x, w_chave, faixa + 0.7, &f.titulo_negrito, 8.0, c, &chave);
    let consulte = "Consulte a autenticidade no portal nacional da NF-e";
    p.alinhado(x, w_chave, faixa + 1.35, &f.conteudo, 6.5, c, consulte);
    let portal = "www.nfe.fazenda.gov.br/portal ou no site da SEFAZ autorizadora";
    p.alinhado(x, w_chave, faixa + 1.65, &f.conteudo, 6.5, c, portal);
    y + altura
}

/// Campos condicionados (NT 2026.010, 4.4): só entram os que têm a tag no XML.
fn condicionados(w: f32, lista: &[(&'static str, &Option<String>)]) -> Vec<(f32, &'static str, String)> {
    lista
        .iter()
        .filter_map(|(r, v)| v.as_deref().map(|v| (w, *r, formato::decimal(v))))
        .collect()
}

/// Quadros que só a 1ª folha tem, de natureza e protocolo até transportador e volumes. Devolve
/// onde o último acaba.
fn quadros_da_primeira(p: &mut Pintor, d: &DadosDanfe, mut y: f32) -> f32 {
    let dec = formato::decimal;
    let protocolo = if d.protocolo.is_empty() {
        String::new()
    } else {
        let quando = &d.data_autorizacao;
        format!("{} – {} {}", d.protocolo, formato::data(quando), formato::hora(quando))
    };
    // Natureza, protocolo e inscrições continuam a moldura do cabeçalho (modelo da NT).
    y += p.campos(
        y,
        &[
            (11.0, "NATUREZA DA OPERAÇÃO", d.natureza_operacao.clone()),
            (8.0, "PROTOCOLO DE AUTORIZAÇÃO DE USO", protocolo),
        ],
    );
    let em = &d.emitente;
    y += p.campos(
        y,
        &[
            (6.4, "INSCRIÇÃO ESTADUAL", em.ie.clone()),
            (6.6, "INSCRIÇÃO ESTADUAL DO SUBSTITUTO TRIBUTÁRIO", em.iest.clone()),
            (6.0, "CNPJ / CPF", formato::documento(&em.documento)),
        ],
    );
    y += p.campos(
        y,
        &[
            (9.0, "CÓDIGO DO REGIME TRIBUTÁRIO", regime_tributario(&em.crt)),
            // Campo reservado: a NT 2026.010 ainda não definiu a tag (4.2 e 4.4).
            (10.0, "TIPO DE REGIME DE APURAÇÃO DO IBS E DA CBS", String::new()),
        ],
    );

    let de = &d.destinatario;
    let e = &de.endereco;
    y += ESPACO;
    y += p.titulo(y, "DESTINATÁRIO / REMETENTE");
    y += p.campos(
        y,
        &[
            (11.4, "NOME / RAZÃO SOCIAL", de.nome.clone()),
            (4.4, "CNPJ / CPF", formato::documento(&de.documento)),
            (3.2, "DATA DE EMISSÃO", formato::data(&d.emissao)),
        ],
    );
    y += p.campos(
        y,
        &[
            (9.0, "ENDEREÇO", logradouro(e)),
            (4.2, "BAIRRO / DISTRITO", e.bairro.clone()),
            (2.6, "CEP", formato::cep(&e.cep)),
            (3.2, "DATA DE ENTRADA / SAÍDA", formato::data(&d.saida_entrada)),
        ],
    );
    y += p.campos(
        y,
        &[
            (6.6, "MUNICÍPIO", e.municipio.clone()),
            (3.4, "FONE / FAX", formato::fone(&e.fone)),
            (1.0, "UF", e.uf.clone()),
            (4.8, "INSCRIÇÃO ESTADUAL", de.ie.clone()),
            (3.2, "HORA DE SAÍDA", formato::hora(&d.saida_entrada)),
        ],
    );

    let t = &d.totais;
    let quinto = LARGURA / 5.0;
    let quarto = LARGURA / 4.0;
    y += ESPACO;
    y += p.titulo(y, "TOTAL DOS PRODUTOS E TOTAL DA NOTA");
    y += p.campos(
        y,
        &[
            (quinto, "VALOR TOTAL DOS PRODUTOS", dec(&t.v_prod)),
            (quinto, "VALOR DO FRETE", dec(&t.v_frete)),
            (quinto, "VALOR DO SEGURO", dec(&t.v_seg)),
            (quinto, "DESCONTO", dec(&t.v_desc)),
            (quinto, "OUTRAS DESPESAS", dec(&t.v_outro)),
        ],
    );
    y += p.campos(y, &[(LARGURA, "VALOR TOTAL DA NOTA", dec(&t.v_nf))]);

    y += ESPACO;
    y += p.titulo(y, "TOTAL DO ICMS / IPI");
    y += p.campos(
        y,
        &[
            (quinto, "BASE DE CÁLCULO DO ICMS", dec(&t.v_bc)),
            (quinto, "VALOR DO ICMS", dec(&t.v_icms)),
            (quinto, "BASE DE CÁLCULO DO ICMS ST", dec(&t.v_bc_st)),
            (quinto, "VALOR DO ICMS ST", dec(&t.v_st)),
            (quinto, "VALOR DO IPI", dec(&t.v_ipi)),
        ],
    );
    let mut fcp = vec![
        (quarto, "VALOR DO FCP", dec(&t.v_fcp)),
        (quarto, "VALOR DO FCP RETIDO POR ST", dec(&t.v_fcp_st)),
    ];
    fcp.extend(condicionados(
        quarto,
        &[
            ("VALOR DO DIFAL NA UF DE DESTINO", &t.v_icms_uf_dest),
            ("VALOR DO FCP NA UF DE DESTINO", &t.v_fcp_uf_dest),
        ],
    ));
    y += p.campos(y, &fcp);
    let mono_icms = condicionados(
        quarto,
        &[
            ("BC DO ICMS MONOFÁSICO", &t.q_bc_mono),
            ("VALOR DO ICMS MONOFÁSICO", &t.v_icms_mono),
            ("BC DO ICMS MONOFÁSICO POR RETENÇÃO", &t.q_bc_mono_reten),
            ("VALOR DO ICMS MONOFÁSICO POR RETENÇÃO", &t.v_icms_mono_reten),
        ],
    );
    if !mono_icms.is_empty() {
        y += p.campos(y, &mono_icms);
    }

    y += ESPACO;
    y += p.titulo(y, "TOTAL DO IBS / CBS / IS");
    y += p.campos(
        y,
        &[
            (quarto, "VALOR DA CBS", dec(&t.v_cbs)),
            match &t.v_ibs_sn {
                Some(sn) => (quarto, ROTULO_IBS_SN, dec(sn)),
                None => (quarto, "VALOR DO IBS UF", dec(&t.v_ibs_uf)),
            },
            (quarto, "VALOR DO IBS MUNICÍPIO", dec(&t.v_ibs_mun)),
            (quarto, "VALOR DO IMPOSTO SELETIVO", dec(&t.v_is)),
        ],
    );
    let mono = condicionados(
        quarto,
        &[
            ("VALOR DO IBS MONOFÁSICO", &t.v_ibs_mono),
            ("VALOR DA CBS MONOFÁSICA", &t.v_cbs_mono),
            ("VALOR DO IBS MONOFÁSICO POR RETENÇÃO", &t.v_ibs_mono_reten),
            ("VALOR DA CBS MONOFÁSICA POR RETENÇÃO", &t.v_cbs_mono_reten),
        ],
    );
    if !mono.is_empty() {
        y += p.campos(y, &mono);
    }

    let tr = &d.transporte;
    y += ESPACO;
    y += p.titulo(y, "TRANSPORTADOR / VOLUMES TRANSPORTADOS");
    y += p.campos(
        y,
        &[
            (5.4, "RAZÃO SOCIAL", tr.nome.clone()),
            (4.2, "FRETE POR CONTA", modalidade_frete(&tr.modalidade)),
            (2.2, "CÓDIGO ANTT", tr.antt.clone()),
            (2.2, "PLACA DO VEÍCULO", tr.placa.clone()),
            (1.0, "UF", tr.uf_veiculo.clone()),
            (4.0, "CNPJ / CPF", formato::documento(&tr.documento)),
        ],
    );
    y += p.campos(
        y,
        &[
            (8.6, "ENDEREÇO", tr.endereco.clone()),
            (5.0, "MUNICÍPIO", tr.municipio.clone()),
            (1.0, "UF", tr.uf.clone()),
            (4.4, "INSCRIÇÃO ESTADUAL", tr.ie.clone()),
        ],
    );
    let sem_volume = [Volume::default()];
    let volumes = if tr.volumes.is_empty() {
        &sem_volume[..]
    } else {
        &tr.volumes[..]
    };
    for v in volumes {
        y += p.campos(
            y,
            &[
                (2.4, "QUANTIDADE", v.quantidade.clone()),
                (3.6, "ESPÉCIE", v.especie.clone()),
                (3.4, "MARCA", v.marca.clone()),
                (3.4, "NUMERAÇÃO", v.numeracao.clone()),
                (3.1, "PESO BRUTO", peso(&v.peso_bruto)),
                (3.1, "PESO LÍQUIDO", peso(&v.peso_liquido)),
            ],
        );
    }
    y
}

/// Quadro de dados adicionais com o título em `y`, as linhas já quebradas de cada lado e ao menos
/// `minimo` linhas de altura; devolve onde acaba.
fn dados_adicionais(
    p: &mut Pintor,
    titulo: &str,
    mut y: f32,
    complementares: &[String],
    fisco: &[String],
    minimo: usize,
) -> f32 {
    let f = p.f;
    y += p.titulo(y, titulo);
    let n = complementares.len().max(fisco.len()).max(minimo);
    let altura = CAIXA_DADOS + PASSO_DADOS * n as f32;
    let lados = [
        (
            ESQ,
            LARGURA_COMPLEMENTARES,
            "INFORMAÇÕES COMPLEMENTARES",
            complementares,
        ),
        (
            ESQ + LARGURA_COMPLEMENTARES,
            LARGURA - LARGURA_COMPLEMENTARES,
            "RESERVADO AO FISCO",
            fisco,
        ),
    ];
    for (x, w, rotulo, linhas) in lados {
        p.caixa(x, y, w, altura);
        p.texto(x + MARGEM_CELULA, y + ROTULO_BASE, &f.titulo, TAMANHO_ROTULO, rotulo);
        for (i, l) in linhas.iter().enumerate() {
            let base = y + CAIXA_DADOS - 0.15 + PASSO_DADOS * (i + 1) as f32;
            p.texto(x + MARGEM_CELULA, base, &f.conteudo, TAMANHO_DADOS, l);
        }
    }
    p.reg.complementares.extend_from_slice(complementares);
    p.reg.fisco.extend_from_slice(fisco);
    y + altura
}

/// Rótulos das colunas, em negrito, quebrados na largura de cada uma e a altura da linha de
/// rótulos (cm).
fn rotulos_das_colunas(f: &Fontes) -> (Vec<Vec<String>>, f32) {
    let medir = |t: &str| f.titulo_negrito.largura(t, TAMANHO_ROTULO) / CM;
    let rotulos: Vec<Vec<String>> = COLUNAS
        .iter()
        .map(|c| quebrar(c.rotulo, c.largura - 2.0 * MARGEM_CELULA, &medir))
        .collect();
    let n = rotulos.iter().map(Vec::len).max().unwrap_or(1).max(1);
    (rotulos, ALTURA_ROTULOS + ROTULO_PASSO * (n - 1) as f32)
}

/// Quadro de produtos com o título em `y`: rótulos das colunas centralizados e as linhas, cada uma
/// com a altura da célula mais alta. Devolve onde acaba.
fn itens(p: &mut Pintor, titulo: &str, mut y: f32, linhas: &[LinhaItem]) -> f32 {
    let f = p.f;
    y += p.titulo(y, titulo);
    let (rotulos, altura) = rotulos_das_colunas(f);
    let mut x = ESQ;
    for (c, rotulo) in COLUNAS.iter().zip(&rotulos) {
        p.caixa(x, y, c.largura, altura);
        let util = c.largura - 2.0 * MARGEM_CELULA;
        for (i, l) in rotulo.iter().enumerate() {
            let base = y + ROTULO_BASE + 0.03 + ROTULO_PASSO * i as f32;
            let centro = Alinhamento::Centro;
            p.alinhado(
                x + MARGEM_CELULA,
                util,
                base,
                &f.titulo_negrito,
                TAMANHO_ROTULO,
                centro,
                l,
            );
        }
        x += c.largura;
    }
    debug_assert!((x - ESQ - LARGURA).abs() < 0.01);
    y += altura;
    for linha in linhas {
        let mut x = ESQ;
        for (c, celula) in COLUNAS.iter().zip(&linha.celulas) {
            let w = c.largura;
            let util = w - 2.0 * MARGEM_CELULA;
            p.caixa(x, y, w, linha.altura);
            for (i, l) in celula.iter().enumerate() {
                let base = y + RESPIRO / 2.0 + ALTURA_TEXTO * (i as f32 + 1.0) - 0.06;
                match l {
                    Linha::Texto(t, a) => {
                        p.alinhado(x + MARGEM_CELULA, util, base, &f.conteudo, TAMANHO_ITEM, *a, t);
                    }
                    Linha::Info(t) => {
                        p.cinza();
                        p.texto(x + MARGEM_CELULA, base, &f.conteudo, TAMANHO_ITEM, t);
                        p.preto();
                    }
                    Linha::Pontilhado(trechos) => p.pontilhado(x + MARGEM_CELULA, util, base, trechos),
                    Linha::Grupos(grupos) => {
                        let t = grupos.join(" ");
                        p.texto(x + MARGEM_CELULA, base, &f.conteudo, TAMANHO_ITEM, &t);
                    }
                }
            }
            x += w;
        }
        y += linha.altura;
    }
    y
}

const TITULO_ITENS: &str = "DADOS DOS PRODUTOS / SERVIÇOS";
const TITULO_ITENS_CONTINUACAO: &str = "DADOS DOS PRODUTOS / SERVIÇOS (CONTINUAÇÃO)";
const TITULO_DADOS: &str = "DADOS ADICIONAIS";
const TITULO_DADOS_CONTINUACAO: &str = "DADOS ADICIONAIS (CONTINUAÇÃO)";

/// Gera o PDF do DANFE a partir do `nfeProc`.
pub fn gerar_danfe(proc_xml: &str, fontes: &Fontes) -> Result<Vec<u8>, ErroPdf> {
    gerar_com_registro(proc_xml, fontes, false).map(|(pdf, _)| pdf)
}

/// Gera o PDF do DANFE de uma nota cancelada: o mesmo da [`gerar_danfe`], com a marca "CANCELADA"
/// em todas as folhas (spec 0005, R9).
pub fn gerar_danfe_cancelada(proc_xml: &str, fontes: &Fontes) -> Result<Vec<u8>, ErroPdf> {
    gerar_com_registro(proc_xml, fontes, true).map(|(pdf, _)| pdf)
}

/// Onde os quadros fixos acabam na 1ª folha e o cabeçalho nas de continuação, medido sem desenhar.
fn inicio_dos_itens(d: &DadosDanfe, fontes: &Fontes, barras: &[u8]) -> (f32, f32) {
    let mut p = Pintor {
        s: None,
        f: fontes,
        reg: Registro::default(),
        nivel: 0,
    };
    let y = canhoto(&mut p, d, TOPO);
    let y = cabecalho(&mut p, d, barras, 1, 1, y);
    let primeira = quadros_da_primeira(&mut p, d, y);
    let demais = cabecalho(&mut p, d, barras, 1, 1, TOPO);
    (primeira, demais)
}

/// Gera o PDF e devolve também o que foi desenhado em cada folha.
fn gerar_com_registro(proc_xml: &str, fontes: &Fontes, cancelada: bool) -> Result<(Vec<u8>, Vec<Registro>), ErroPdf> {
    let d = DadosDanfe {
        cancelada,
        ..ler(proc_xml)?
    };
    let barras = code128::codificar(&d.chave)?;
    let medir = |t: &str| fontes.conteudo.largura(t, TAMANHO_ITEM) / CM;
    let linhas = linhas_dos_itens(&d.itens, &medir);

    // Dados adicionais quebrados na largura de cada lado: as primeiras linhas ficam na 1ª folha,
    // logo abaixo dos itens; o resto continua, linha a linha, nas folhas seguintes.
    let medir_dados = |t: &str| fontes.conteudo.largura(t, TAMANHO_DADOS) / CM;
    let quebrar_dados = |texto: &str, w: f32| -> Vec<String> {
        if texto.trim().is_empty() {
            Vec::new()
        } else {
            quebrar(texto, w - 2.0 * MARGEM_CELULA, &medir_dados)
        }
    };
    let complementares = quebrar_dados(&d.info_complementar, LARGURA_COMPLEMENTARES);
    let fisco = quebrar_dados(&d.info_fisco, LARGURA - LARGURA_COMPLEMENTARES);
    let resto = |v: &[String]| v.get(LINHAS_DADOS..).unwrap_or_default().to_vec();
    let (resto_complementares, resto_fisco) = (resto(&complementares), resto(&fisco));
    let continuacao = resto_complementares.len().max(resto_fisco.len());

    let (inicio_primeira, inicio_demais) = inicio_dos_itens(&d, fontes, &barras);
    let (_, altura_rotulos) = rotulos_das_colunas(fontes);
    let abre_itens = ESPACO + ALTURA_TITULO + altura_rotulos;
    let areas = Areas {
        primeira: FIM_DA_FOLHA - inicio_primeira - abre_itens - ALTURA_DADOS,
        demais: FIM_DA_FOLHA - inicio_demais,
        abre_dados: ESPACO + ALTURA_TITULO + CAIXA_DADOS,
        abre_itens,
    };
    let folhas = paginar(
        &vec![PASSO_DADOS; continuacao],
        &linhas.iter().map(|l| l.altura).collect::<Vec<_>>(),
        &areas,
    );
    // Um lado pode ter menos linhas que o outro: a faixa dele termina antes.
    let fatia =
        |v: &[String], r: &Range<usize>| -> Vec<String> { v.iter().skip(r.start).take(r.len()).cloned().collect() };
    let mut documento = Document::new();
    let mut registros = Vec::with_capacity(folhas.len());
    for (n, folha) in folhas.iter().enumerate() {
        let mut pagina = documento.start_page_with(PageSettings::from_wh(595.28, 841.89).expect("A4"));
        {
            let mut p = Pintor {
                s: Some(pagina.surface()),
                f: fontes,
                reg: Registro::default(),
                nivel: 0,
            };
            p.preto();
            if n == 0 {
                let y = canhoto(&mut p, &d, TOPO);
                let y = cabecalho(&mut p, &d, &barras, n + 1, folhas.len(), y);
                let y = quadros_da_primeira(&mut p, &d, y);
                let y = itens(&mut p, TITULO_ITENS, y + ESPACO, &linhas[folha.itens.clone()]);
                let primeiras = |v: &[String]| v[..v.len().min(LINHAS_DADOS)].to_vec();
                let (c, f) = (primeiras(&complementares), primeiras(&fisco));
                dados_adicionais(&mut p, TITULO_DADOS, y + ESPACO, &c, &f, LINHAS_DADOS);
            } else {
                let mut y = cabecalho(&mut p, &d, &barras, n + 1, folhas.len(), TOPO);
                if !folha.dados.is_empty() {
                    let (c, f) = (
                        fatia(&resto_complementares, &folha.dados),
                        fatia(&resto_fisco, &folha.dados),
                    );
                    y = dados_adicionais(&mut p, TITULO_DADOS_CONTINUACAO, y + ESPACO, &c, &f, 0);
                }
                if !folha.itens.is_empty() {
                    itens(
                        &mut p,
                        TITULO_ITENS_CONTINUACAO,
                        y + ESPACO,
                        &linhas[folha.itens.clone()],
                    );
                }
            }
            if let Some(s) = p.s.take() {
                s.finish();
            }
            registros.push(p.reg);
        }
        pagina.finish();
    }
    let pdf = documento.finish().map_err(|e| ErroPdf::Pdf(format!("{e:?}")))?;
    Ok((pdf, registros))
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::leitura::tests::{PROC, det_do_proc, proc_regime_normal};

    /// Spec 0007, CA11: a chave e o código de barras continuam os da spec 0001.
    #[test]
    fn chave_e_codigo_de_barras() {
        let d = ler(PROC).unwrap();
        assert_eq!(
            chave_formatada(&d.chave),
            "3526 1211 2223 3300 0181 5500 1000 0001 2311 2345 6780"
        );
        assert_eq!(
            code128::decodificar(&code128::codificar(&d.chave).unwrap()).unwrap(),
            d.chave
        );
    }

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
        PROC.replace(det_do_proc(), &dets)
    }

    /// Medida de teste: 0,1 cm por caractere (63 caracteres na descrição, 19 no código).
    fn medir(t: &str) -> f32 {
        t.chars().count() as f32 * 0.1
    }

    /// Áreas de teste (cm): sem custo de abertura, a continuação comporta 22 cm de peças.
    const AREA_PRIMEIRA: f32 = 8.0;
    const AREA_DEMAIS: f32 = 22.0;
    const AREAS: Areas = Areas {
        primeira: AREA_PRIMEIRA,
        demais: AREA_DEMAIS,
        abre_dados: 0.0,
        abre_itens: 0.0,
    };

    /// Os intervalos de itens por folha, para quando não há dados adicionais.
    fn so_itens(alturas: &[f32], areas: &Areas) -> Vec<Range<usize>> {
        paginar(&[], alturas, areas).into_iter().map(|f| f.itens).collect()
    }

    #[test]
    fn le_todos_os_det_na_ordem() {
        let d = ler(&proc_com(3, 2)).unwrap();
        let codigos: Vec<&str> = d.itens.iter().map(|i| i.codigo.as_str()).collect();
        assert_eq!(codigos, ["C1", "C2", "C3"]);
        assert_eq!(d.itens[1].descricao, descricao_longa());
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

    /// Spec 0007, caso de borda: texto longo num campo de uma linha quebra dentro da largura do
    /// campo, sem cortar, e o campo cresce para baixo em vez de invadir o vizinho.
    #[test]
    fn campo_longo_nao_invade() {
        // 0,1 cm por caractere a 7,5 pt, 0,09 a 7 pt; rótulo 0,05.
        let rotulo = |t: &str| t.chars().count() as f32 * 0.05;
        let valor = |t: &str, tamanho: f32| t.chars().count() as f32 * if tamanho >= 7.5 { 0.1 } else { 0.09 };
        let m = Medida {
            rotulo: &rotulo,
            valor: &valor,
        };
        let curto = medir_campo("CNPJ / CPF", "11.222.333/0001-81", 3.4, &m);
        assert_eq!(curto.valor, ["11.222.333/0001-81"]);
        assert_eq!(curto.tamanho, TAMANHOS_VALOR[0]);
        assert_eq!(curto.altura, ALTURA_CAMPO);
        // Não cabe em 7,5 pt, cabe em 7 pt: uma linha só, corpo menor.
        let medio = medir_campo("X", &"a".repeat(35), 3.4, &m);
        assert_eq!((medio.valor.len(), medio.tamanho), (1, 7.0));
        // Nem em 7 pt: quebra em linhas de 7 pt que cabem na largura útil.
        let longo = medir_campo("NOME / RAZÃO SOCIAL", &descricao_longa(), 5.0, &m);
        assert!(longo.valor.len() > 1);
        assert!(longo.valor.iter().all(|l| valor(l, 7.0) <= 5.0 - 2.0 * MARGEM_CELULA));
        assert_eq!(longo.valor.join(" "), descricao_longa());
        assert!(longo.altura > ALTURA_CAMPO);
        // Rótulo mais largo que o campo também quebra.
        let rotulo_longo = medir_campo("INSCRIÇÃO ESTADUAL DO SUBSTITUTO TRIBUTÁRIO", "", 1.5, &m);
        assert!(rotulo_longo.rotulo.len() > 1);
        assert!(rotulo_longo.valor.is_empty());
    }

    /// Spec 0012, CA13: no item do Simples de 2027, "IBS SN" com o `gIBSSN` no lugar do "IBS UF",
    /// a CBS do `gCBSSN` e o IBS MUN vazio; nos totais, o rótulo do Simples, que cabe numa linha do
    /// quarto da página.
    #[test]
    fn quadro_do_simples() {
        let proc = crate::leitura::tests::proc_simples_2027();
        let c = celulas(&proc);
        assert_eq!(c[5], ["ICMS", "IBS / CBS", "IS", "IPI"]);
        assert_eq!(c[6], ["ICMS / CBS 3,25%", "IBS SN 0,50% / IPI", "IBS MUN / IS"]);
        assert_eq!(c[7], ["ICMS / CBS 3,25", "IBS SN 0,50 / IPI", "IBS MUN / IS"]);
        let Some(folhas) = registro(&proc) else {
            return;
        };
        let f = &folhas[0];
        assert_eq!(f.valor(ROTULO_IBS_SN), "0,50");
        assert_eq!(f.valor("VALOR DA CBS"), "3,25");
        assert_eq!(f.valor("VALOR DO IBS MUNICÍPIO"), "");
        assert!(f.valores("VALOR DO IBS UF").is_empty());
        let fontes = fontes_ou_pula().unwrap();
        let largura = fontes.titulo.largura(ROTULO_IBS_SN, TAMANHO_ROTULO) / CM;
        assert!(largura < LARGURA / 4.0 - 2.0 * MARGEM_CELULA, "{largura} cm");
    }

    /// Spec 0015, CA8: sem o grupo IBS/CBS, o item e os totais ficam com os rótulos e os valores
    /// vazios, e o PDF sai numa folha.
    #[test]
    fn quadro_sem_ibs_cbs() {
        let proc = crate::leitura::tests::proc_sem_ibs_cbs();
        let c = celulas(&proc);
        assert_eq!(c[0], ["001 - Produto de teste", "[NCM 61091000]"]);
        assert_eq!(c[5], ["ICMS", "IBS / CBS", "IS", "IPI"]);
        assert_eq!(c[6], ["ICMS / CBS", "IBS UF / IPI", "IBS MUN / IS"]);
        assert_eq!(c[7], c[6]);
        let Some(folhas) = registro(&proc) else {
            return;
        };
        assert_eq!(folhas.len(), 1);
        let f = &folhas[0];
        for rotulo in [
            "VALOR DA CBS",
            "VALOR DO IBS UF",
            "VALOR DO IBS MUNICÍPIO",
            "VALOR DO IMPOSTO SELETIVO",
        ] {
            assert_eq!(f.valor(rotulo), "", "{rotulo}");
        }
        assert_eq!(f.valor("VALOR TOTAL DA NOTA"), "100,00");
        let pdf = gerar_danfe(&proc, &fontes_ou_pula().unwrap()).unwrap();
        assert_eq!(paginas(&pdf), 1);
    }

    /// Linhas de campos sempre ocupam a largura toda, mesmo sem os campos condicionados.
    #[test]
    fn linha_de_campos_sem_buraco() {
        let quarto = LARGURA / 4.0;
        let w = esticar(&[quarto, quarto]);
        assert_eq!(w, [LARGURA / 2.0, LARGURA / 2.0]);
        let w = esticar(&[11.0, 8.0]);
        assert_eq!(w, [11.0, 8.0]);
        let w = esticar(&[2.0, 6.0]);
        assert!((w.iter().sum::<f32>() - LARGURA).abs() < 1e-4);
        assert!((w[1] / w[0] - 3.0).abs() < 1e-4);
    }

    /// O par de pontilhados fica numa linha se couber; senão vira duas, e o que nem sozinho cabe
    /// vira texto corrido que quebra, sem perder nada. NCM e cClassTrib não se partem.
    #[test]
    fn celula_arrumada_sem_corte() {
        let par = || Linha::Pontilhado(vec![("ICMS", "18,00%".to_owned()), ("CBS", "0,90%".to_owned())]);
        assert_eq!(arrumar(vec![par()], 3.0, &medir), [par()]);
        assert_eq!(
            arrumar(vec![par()], 2.0, &medir),
            [
                Linha::Pontilhado(vec![("ICMS", "18,00%".to_owned())]),
                Linha::Pontilhado(vec![("CBS", "0,90%".to_owned())]),
            ]
        );
        let estreita: Vec<String> = arrumar(vec![par()], 0.8, &medir).iter().map(escrita).collect();
        assert!(estreita.iter().all(|l| medir(l) <= 0.8), "{estreita:?}");
        assert_eq!(estreita.concat().replace(' ', ""), "ICMS18,00%CBS0,90%");
        let grupos = || Linha::Grupos(vec!["[NCM 61091000]".to_owned(), "[cClassTrib 000001]".to_owned()]);
        let largas: Vec<String> = arrumar(vec![grupos()], 4.0, &medir).iter().map(escrita).collect();
        assert_eq!(largas, ["[NCM 61091000] [cClassTrib 000001]"]);
        let estreitas: Vec<String> = arrumar(vec![grupos()], 2.0, &medir).iter().map(escrita).collect();
        assert_eq!(estreitas, ["[NCM 61091000]", "[cClassTrib 000001]"]);
    }

    /// O texto de uma linha de célula; cada trecho de pontilhado vira "rótulo valor".
    fn escrita(l: &Linha) -> String {
        match l {
            Linha::Texto(t, _) | Linha::Info(t) => t.clone(),
            Linha::Grupos(g) => g.join(" "),
            Linha::Pontilhado(trechos) => trechos
                .iter()
                .map(|(r, v)| juntar(&[r, v], " "))
                .collect::<Vec<_>>()
                .join(" / "),
        }
    }

    /// As linhas de cada coluna do 1º item, na ordem das [`COLUNAS`].
    fn celulas(proc: &str) -> Vec<Vec<String>> {
        let it = &ler(proc).unwrap().itens[0];
        COLUNAS
            .iter()
            .map(|c| (c.linhas)(it).iter().map(escrita).collect())
            .collect()
    }

    /// Spec 0007, CA6: as colunas da NT por item. Na nota do Simples, ICMS, IPI e IS não estão no
    /// XML: o rótulo fica, com o valor vazio; no regime normal, os pares completos, com a alíquota
    /// efetiva do `gRed`.
    #[test]
    fn colunas_fiscais_do_item() {
        let rotulos: Vec<&str> = COLUNAS.iter().map(|c| c.rotulo).collect();
        assert_eq!(
            rotulos,
            [
                "DESCRIÇÃO DO PRODUTO / SERVIÇO",
                "CST / CFOP",
                "QTD / UN",
                "VLR UNIT",
                "VLR TOTAL",
                "BASES DE CÁLCULO",
                "ALÍQUOTAS",
                "VALOR DOS TRIBUTOS",
            ]
        );
        let soma: f32 = COLUNAS.iter().map(|c| c.largura).sum();
        assert!((soma - LARGURA).abs() < 0.01, "{soma}");
        assert_eq!(
            celulas(PROC),
            [
                vec!["001 - Produto de teste", "[NCM 61091000] [cClassTrib 000001]"],
                vec!["CSOSN 0102", "CFOP 5102"],
                vec!["2,0000", "[UN]"],
                vec!["50,00"],
                vec!["100,00"],
                vec!["ICMS", "IBS / CBS 100,00", "IS", "IPI"],
                vec!["ICMS / CBS 0,90%", "IBS UF 0,10% / IPI", "IBS MUN 0,00% / IS"],
                vec!["ICMS / CBS 0,90", "IBS UF 0,10 / IPI", "IBS MUN 0,00 / IS"],
            ]
        );
        assert_eq!(
            celulas(&proc_regime_normal()),
            [
                vec![
                    "001 - Produto de teste",
                    "Lote 42",
                    "[NCM 61091000] [cClassTrib 000001]"
                ],
                vec!["CST 100", "CFOP 5102"],
                vec!["2,0000", "[UN]"],
                vec!["50,00"],
                vec!["100,00"],
                vec!["ICMS 100,00", "IBS / CBS 100,00", "IS 100,00", "IPI 100,00"],
                vec![
                    "ICMS 18,00% / CBS 0,36%",
                    "IBS UF 0,10% / IPI 5,00%",
                    "IBS MUN 0,00% / IS 2,00%"
                ],
                vec![
                    "ICMS 18,00 / CBS 0,90",
                    "IBS UF 0,10 / IPI 5,00",
                    "IBS MUN 0,00 / IS 2,00"
                ],
            ]
        );
        // Item sem nenhum tributo no XML: só os rótulos, sem "0,00" deduzido.
        let sem = celulas(&proc_com(1, 0));
        assert_eq!(sem[1], ["CST", "CFOP 5102"]);
        assert_eq!(sem[5], ["ICMS", "IBS / CBS", "IS", "IPI"]);
        assert_eq!(sem[6], ["ICMS / CBS", "IBS UF / IPI", "IBS MUN / IS"]);
        assert_eq!(sem[7], sem[6]);
        // Como no modelo: quantidade e unidade centralizadas e os valores à direita.
        let it = &ler(PROC).unwrap().itens[0];
        let alinhamentos = |c: usize| -> Vec<Alinhamento> {
            (COLUNAS[c].linhas)(it)
                .iter()
                .map(|l| match l {
                    Linha::Texto(_, a) => *a,
                    _ => panic!("{l:?}"),
                })
                .collect()
        };
        assert_eq!(alinhamentos(2), [Alinhamento::Centro, Alinhamento::Centro]);
        assert_eq!(alinhamentos(3), [Alinhamento::Direita]);
        assert_eq!(alinhamentos(4), [Alinhamento::Direita]);
    }

    /// Spec 0004, CA13: 1 item cabe numa folha só.
    #[test]
    fn um_item_uma_folha() {
        let d = ler(PROC).unwrap();
        let linhas = linhas_dos_itens(&d.itens, &medir);
        let alturas: Vec<f32> = linhas.iter().map(|l| l.altura).collect();
        let folhas = so_itens(&alturas, &AREAS);
        assert_eq!(folhas, vec![0..1]);
    }

    /// Spec 0004, CA13: itens para 3 folhas aparecem uma vez cada, na ordem, e a descrição longa
    /// aparece inteira.
    #[test]
    fn tres_folhas_em_ordem() {
        let d = ler(&proc_com(36, 20)).unwrap();
        let linhas = linhas_dos_itens(&d.itens, &medir);
        let alturas: Vec<f32> = linhas.iter().map(|l| l.altura).collect();
        let folhas = so_itens(&alturas, &AREAS);
        assert_eq!(folhas.len(), 3, "{folhas:?}");
        assert_eq!(folhas[0].start, 0);
        assert!(folhas.windows(2).all(|f| f[0].end == f[1].start));
        assert_eq!(folhas[2].end, 36);
        assert!(folhas.iter().all(|f| !f.is_empty()));
        let codigos: Vec<String> = folhas
            .iter()
            .flat_map(|f| {
                linhas[f.clone()]
                    .iter()
                    .map(|l| codigo(&escrita(&l.celulas[0][0])).unwrap().to_owned())
            })
            .collect();
        assert_eq!(codigos, (1..=36).map(|i| format!("C{i}")).collect::<Vec<_>>());
        let longa = &linhas[19];
        assert!(longa.celulas[0].len() > 2);
        assert_eq!(
            longa.celulas[0].iter().map(escrita).collect::<Vec<_>>().join(" "),
            format!("C20 - {} [NCM 61091000]", descricao_longa())
        );
        assert!(longa.altura > linhas[0].altura);
    }

    /// Spec 0004, caso de borda: o item que fecha a área exatamente fica na folha; o seguinte vai
    /// para a próxima.
    #[test]
    fn item_no_fim_da_folha() {
        let mut alturas = vec![0.5; 10];
        alturas.push(AREA_PRIMEIRA - 5.0);
        alturas.push(0.5);
        assert_eq!(so_itens(&alturas, &AREAS), [0..11, 11..12]);
        assert_eq!(so_itens(&[], &AREAS), vec![0..0]);
        // Item mais alto que a folha inteira: fica sozinho, sem laço infinito.
        assert_eq!(so_itens(&[0.5, 40.0, 0.5], &AREAS), [0..1, 1..2, 2..3]);
        // Sem espaço para nenhum item na 1ª folha: os itens vão todos para a continuação.
        let apertada = Areas { primeira: 0.2, ..AREAS };
        assert_eq!(so_itens(&[0.5, 0.5], &apertada), [0..0, 0..2]);
    }

    /// Spec 0007, R7: a continuação dos dados adicionais vem antes dos itens que sobraram, cada
    /// bloco paga o seu título na folha em que aparece, e pode haver folha só de dados adicionais.
    #[test]
    fn paginar_dados_e_itens() {
        let areas = Areas {
            primeira: 1.0,
            demais: 10.0,
            abre_dados: 1.0,
            abre_itens: 1.0,
        };
        let folha = |dados: Range<usize>, itens: Range<usize>| Folha { dados, itens };
        // 2 itens na 1ª; na 2ª, 1 + 4 linhas de dados e 1 + 4 itens.
        let f = paginar(&[1.0; 4], &[0.5, 0.5, 1.0, 1.0, 1.0, 1.0, 1.0], &areas);
        assert_eq!(f, [folha(0..0, 0..2), folha(0..4, 2..6), folha(4..4, 6..7)]);
        // Dados que enchem a folha: uma folha só de dados, e o título dos dados repete.
        let f = paginar(&[1.0; 12], &[0.5], &areas);
        assert_eq!(f, [folha(0..0, 0..1), folha(0..9, 1..1), folha(9..12, 1..1)]);
        // Sem continuação: uma folha.
        assert_eq!(paginar(&[], &[0.5], &areas), [folha(0..0, 0..1)]);
    }

    /// O código `Cn` do início da 1ª linha da descrição ("C12 - Produto 12").
    fn codigo(t: &str) -> Option<&str> {
        let (c, _) = t.split_once(" - ")?;
        (c.len() > 1 && c.starts_with('C') && c[1..].bytes().all(|b| b.is_ascii_digit())).then_some(c)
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

    impl Registro {
        /// Valores dos campos com este rótulo, na ordem em que foram desenhados.
        fn valores(&self, rotulo: &str) -> Vec<&str> {
            self.campos
                .iter()
                .filter(|(r, _)| r == rotulo)
                .map(|(_, v)| v.as_str())
                .collect()
        }

        /// O valor do único campo com este rótulo.
        fn valor(&self, rotulo: &str) -> &str {
            match self.valores(rotulo)[..] {
                [v] => v,
                ref outros => panic!("{rotulo}: esperado 1 campo, há {outros:?}"),
            }
        }

        fn tem(&self, texto: &str) -> bool {
            self.textos.iter().any(|t| t == texto)
        }

        /// O texto desenhado logo depois de `texto`.
        fn depois_de(&self, texto: &str) -> &str {
            let i = self.textos.iter().position(|t| t == texto).unwrap();
            &self.textos[i + 1]
        }
    }

    fn registro(proc: &str) -> Option<Vec<Registro>> {
        let fontes = fontes_ou_pula()?;
        Some(gerar_com_registro(proc, &fontes, false).unwrap().1)
    }

    /// Spec 0018, CA10: o `infAdProd` sai abaixo da descrição, na mesma fonte e tamanho, desenhado
    /// em cinza; o código, a descrição e o resto da célula continuam em preto. O item sem a tag não
    /// ganha linha a mais, e o texto longo quebra na coluna.
    #[test]
    fn ca10_inf_ad_prod_em_cinza_abaixo_da_descricao() {
        let it = &ler(&proc_regime_normal()).unwrap().itens[0];
        assert_eq!(
            descricao_do_item(it),
            [
                Linha::Texto("001 - Produto de teste".into(), Alinhamento::Esquerda),
                Linha::Info("Lote 42".into()),
                Linha::Grupos(vec!["[NCM 61091000]".into(), "[cClassTrib 000001]".into()]),
            ]
        );
        assert!(
            !descricao_do_item(&ler(PROC).unwrap().itens[0])
                .iter()
                .any(|l| matches!(l, Linha::Info(_)))
        );
        let medir = |s: &str| s.chars().count() as f32 * 0.1;
        let longa = arrumar(vec![Linha::Info("VEICULO PLACA CNR 2E38 ".repeat(3))], 2.5, &medir);
        assert!(
            longa.len() > 1 && longa.iter().all(|l| matches!(l, Linha::Info(_))),
            "{longa:?}"
        );

        let Some(folhas) = registro(&proc_regime_normal()) else {
            return;
        };
        // `cinzas` vem da cor ativa no desenho: sem o cinza o `infAdProd` sai daqui, e sem a volta
        // ao preto a linha do NCM entra.
        assert_eq!(folhas[0].cinzas, ["Lote 42"]);
        assert!(folhas[0].tem("Lote 42") && folhas[0].tem("001 - Produto de teste"));
        let Some(sem) = registro(PROC) else {
            return;
        };
        assert!(sem[0].cinzas.is_empty());
    }

    /// Spec 0007, CA1: o canhoto só na 1ª folha.
    #[test]
    fn canhoto_so_na_primeira() {
        let Some(folhas) = registro(&proc_com(150, 50)) else {
            return;
        };
        assert!(folhas.len() >= 3, "{}", folhas.len());
        let recebemos = "RECEBEMOS DE Empresa de Teste Ltda OS PRODUTOS/SERVIÇOS CONSTANTES DA NOTA FISCAL ELETRÔNICA INDICADA AO LADO";
        let primeira = &folhas[0];
        let canhoto: String = primeira
            .textos
            .iter()
            .take_while(|t| *t != "DATA DE RECEBIMENTO")
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(canhoto.ends_with(recebemos), "{canhoto}");
        for esperado in ["DATA DE RECEBIMENTO", "IDENTIFICAÇÃO E ASSINATURA DO RECEBEDOR", "NF-e"] {
            assert!(primeira.tem(esperado), "falta {esperado}");
        }
        assert_eq!(primeira.textos.iter().filter(|t| *t == "Nº 000.000.123").count(), 2);
        for (i, folha) in folhas.iter().enumerate().skip(1) {
            assert!(!folha.tem("DATA DE RECEBIMENTO"), "folha {}", i + 1);
            assert!(!folha.tem("NF-e"), "folha {}", i + 1);
        }
    }

    /// Spec 0007, CA2: tipo da nota do `tpNF`, emitente completo, CRT, IE do substituto e o campo
    /// reservado do regime do IBS/CBS vazios.
    #[test]
    fn tipo_da_nota_e_emitente() {
        let Some(folhas) = registro(PROC) else { return };
        let f = &folhas[0];
        assert_eq!(f.depois_de("1 - SAÍDA"), "1");
        for esperado in [
            "Empresa de Teste Ltda",
            "Rua de Teste, 100 – Centro",
            "Sao Paulo/SP – CEP 01001-000",
            "Fone: (11) 3000-0000",
            "DANFE",
            "DOCUMENTO AUXILIAR DA NOTA",
            "Nº 000.000.123",
            "SÉRIE 001",
            "FOLHA 1/1",
            "Consulte a autenticidade no portal nacional da NF-e",
        ] {
            assert!(f.tem(esperado), "falta {esperado}: {:?}", f.textos);
        }
        assert_eq!(f.valor("INSCRIÇÃO ESTADUAL DO SUBSTITUTO TRIBUTÁRIO"), "");
        assert_eq!(f.valor("CÓDIGO DO REGIME TRIBUTÁRIO"), "1 - SIMPLES NACIONAL");
        assert_eq!(f.valor("TIPO DE REGIME DE APURAÇÃO DO IBS E DA CBS"), "");
        assert_eq!(f.valores("INSCRIÇÃO ESTADUAL")[0], "111111111119");
        assert_eq!(f.valores("CNPJ / CPF")[0], "11.222.333/0001-81");
        assert_eq!(f.valor("NATUREZA DA OPERAÇÃO"), "Venda de mercadoria");
        assert_eq!(
            f.valor("PROTOCOLO DE AUTORIZAÇÃO DE USO"),
            "135260000000001 – 01/12/2026 10:00:02"
        );
        let entrada = PROC.replace("<tpNF>1</tpNF>", "<tpNF>0</tpNF>");
        let folhas = registro(&entrada).unwrap();
        assert_eq!(folhas[0].depois_de("1 - SAÍDA"), "0");
    }

    /// Spec 0007, CA3: destinatário com CNPJ, IE, telefone e endereço completo; e com CPF, sem IE
    /// nem telefone.
    #[test]
    fn destinatario_cnpj_e_cpf() {
        let Some(folhas) = registro(PROC) else { return };
        let f = &folhas[0];
        assert!(f.tem("DESTINATÁRIO / REMETENTE"));
        assert_eq!(
            f.valor("NOME / RAZÃO SOCIAL"),
            "NF-E EMITIDA EM AMBIENTE DE HOMOLOGACAO - SEM VALOR FISCAL"
        );
        assert_eq!(f.valores("CNPJ / CPF")[1], "12.ABC.345/01DE-35");
        assert_eq!(f.valor("DATA DE EMISSÃO"), "01/12/2026");
        assert_eq!(f.valores("ENDEREÇO")[0], "Rua do Cliente, 200 Sala 3");
        assert_eq!(f.valor("BAIRRO / DISTRITO"), "Se");
        assert_eq!(f.valor("CEP"), "01002-000");
        assert_eq!(f.valores("MUNICÍPIO")[0], "Sao Paulo");
        assert_eq!(f.valor("FONE / FAX"), "(11) 4000-0000");
        assert_eq!(f.valores("UF")[0], "SP");
        assert_eq!(f.valores("INSCRIÇÃO ESTADUAL")[1], "222222222220");
        assert_eq!(f.valor("DATA DE ENTRADA / SAÍDA"), "");
        assert_eq!(f.valor("HORA DE SAÍDA"), "");
        let cpf = PROC
            .replace("<CNPJ>12ABC34501DE35</CNPJ>", "<CPF>12345678909</CPF>")
            .replace("<IE>222222222220</IE>", "")
            .replace("<fone>1140000000</fone>", "")
            .replace("<dhEmi>", "<dhSaiEnt>2026-12-02T08:30:00-03:00</dhSaiEnt><dhEmi>");
        let folhas = registro(&cpf).unwrap();
        let f = &folhas[0];
        assert_eq!(f.valores("CNPJ / CPF")[1], "123.456.789-09");
        assert_eq!(f.valores("INSCRIÇÃO ESTADUAL")[1], "");
        assert_eq!(f.valor("FONE / FAX"), "");
        assert_eq!(f.valor("DATA DE ENTRADA / SAÍDA"), "02/12/2026");
        assert_eq!(f.valor("HORA DE SAÍDA"), "08:30:00");
    }

    /// Spec 0007, CA4 e CA8: os três blocos de totais da NT com os valores do XML; sem `ISTot`, o
    /// Imposto Seletivo fica vazio, e os condicionados ausentes não aparecem.
    #[test]
    fn totais_da_nt() {
        let proc = PROC.replace("<vNF>100.00</vNF>", "<vNF>1234.56</vNF>");
        let Some(folhas) = registro(&proc) else {
            return;
        };
        let f = &folhas[0];
        for titulo in [
            "TOTAL DOS PRODUTOS E TOTAL DA NOTA",
            "TOTAL DO ICMS / IPI",
            "TOTAL DO IBS / CBS / IS",
        ] {
            assert!(f.tem(titulo), "falta {titulo}");
        }
        for (rotulo, valor) in [
            ("VALOR TOTAL DOS PRODUTOS", "100,00"),
            ("VALOR DO FRETE", "0,00"),
            ("VALOR DO SEGURO", "0,00"),
            ("DESCONTO", "0,00"),
            ("OUTRAS DESPESAS", "0,00"),
            ("VALOR TOTAL DA NOTA", "1.234,56"),
            ("BASE DE CÁLCULO DO ICMS", "0,00"),
            ("VALOR DO ICMS", "0,00"),
            ("BASE DE CÁLCULO DO ICMS ST", "0,00"),
            ("VALOR DO ICMS ST", "0,00"),
            ("VALOR DO IPI", "0,00"),
            ("VALOR DO FCP", "0,00"),
            ("VALOR DO FCP RETIDO POR ST", "0,00"),
            ("VALOR DA CBS", "0,90"),
            ("VALOR DO IBS UF", "0,10"),
            ("VALOR DO IBS MUNICÍPIO", "0,00"),
            ("VALOR DO IMPOSTO SELETIVO", ""),
        ] {
            assert_eq!(f.valor(rotulo), valor, "{rotulo}");
        }
        for ausente in [
            "VALOR DO DIFAL NA UF DE DESTINO",
            "VALOR DO FCP NA UF DE DESTINO",
            "BC DO ICMS MONOFÁSICO",
            "VALOR DO ICMS MONOFÁSICO",
            "VALOR DO IBS MONOFÁSICO",
            "VALOR DA CBS MONOFÁSICA POR RETENÇÃO",
        ] {
            assert!(f.valores(ausente).is_empty(), "{ausente} não devia aparecer");
        }
        let com = PROC
            .replace("<vNF>100.00</vNF>", "<vNF>100.00</vNF><vICMSUFDest>1.00</vICMSUFDest>")
            .replace(
                "</IBSCBSTot>",
                "<gMono><vIBSMono>2.00</vIBSMono><vCBSMono>3.00</vCBSMono><vIBSMonoReten>0.00</vIBSMonoReten><vCBSMonoReten>0.00</vCBSMonoReten><vIBSMonoRet>0.00</vIBSMonoRet><vCBSMonoRet>0.00</vCBSMonoRet></gMono></IBSCBSTot><ISTot><vIS>4.00</vIS></ISTot>",
            );
        let folhas = registro(&com).unwrap();
        let f = &folhas[0];
        assert_eq!(f.valor("VALOR DO DIFAL NA UF DE DESTINO"), "1,00");
        assert!(f.valores("VALOR DO FCP NA UF DE DESTINO").is_empty());
        assert_eq!(f.valor("VALOR DO IBS MONOFÁSICO"), "2,00");
        assert_eq!(f.valor("VALOR DA CBS MONOFÁSICA POR RETENÇÃO"), "0,00");
        assert_eq!(f.valor("VALOR DO IMPOSTO SELETIVO"), "4,00");
    }

    /// [`PROC`] como sai no Regime Normal (spec 0013, CA12): `ICMS00` com origem 0 e alíquota de
    /// 18% sobre R$ 100,00, e o `ICMSTot` com a base e o ICMS.
    fn proc_icms00() -> String {
        PROC.replace(
            "<ICMSSN102><orig>0</orig><CSOSN>102</CSOSN></ICMSSN102>",
            "<ICMS00><orig>0</orig><CST>00</CST><modBC>3</modBC><vBC>100.00</vBC><pICMS>18.0000</pICMS><vICMS>18.00</vICMS></ICMS00>",
        )
        .replace(
            "<ICMSTot><vBC>0.00</vBC><vICMS>0.00</vICMS>",
            "<ICMSTot><vBC>100.00</vBC><vICMS>18.00</vICMS>",
        )
    }

    /// Spec 0013, CA22: o item do Regime Normal mostra CST 000, CFOP 5102 e o ICMS (base, alíquota
    /// e valor); o quadro, a base e o ICMS do `ICMSTot`.
    #[test]
    fn ca22_regime_normal() {
        let proc = proc_icms00();
        let c = celulas(&proc);
        assert_eq!(c[1], ["CST 000", "CFOP 5102"]);
        assert_eq!(c[5][0], "ICMS 100,00");
        assert!(c[6][0].starts_with("ICMS 18,00%"), "{:?}", c[6]);
        assert!(c[7][0].starts_with("ICMS 18,00"), "{:?}", c[7]);
        let Some(folhas) = registro(&proc) else {
            return;
        };
        assert_eq!(folhas[0].valor("BASE DE CÁLCULO DO ICMS"), "100,00");
        assert_eq!(folhas[0].valor("VALOR DO ICMS"), "18,00");
    }

    /// Spec 0013, CA22: o item 101 do Simples mostra o CSOSN com a origem (0101) e o CFOP do XML;
    /// o da nota de antes da spec 0013 continua CSOSN 0102 ([`colunas_fiscais_do_item`]).
    #[test]
    fn ca22_simples_101() {
        let proc = PROC.replace(
            "<ICMSSN102><orig>0</orig><CSOSN>102</CSOSN></ICMSSN102>",
            "<ICMSSN101><orig>0</orig><CSOSN>101</CSOSN><pCredSN>1.2500</pCredSN><vCredICMSSN>1.25</vCredICMSSN></ICMSSN101>",
        );
        assert_ne!(proc, PROC, "o exemplo tem o ICMSSN102");
        assert_eq!(celulas(&proc)[1], ["CSOSN 0101", "CFOP 5102"]);
        let fora = proc.replace("<CFOP>5102</CFOP>", "<CFOP>6102</CFOP>");
        assert_eq!(celulas(&fora)[1], ["CSOSN 0101", "CFOP 6102"]);
    }

    /// Spec 0007, CA5: o quadro de transporte aparece sempre; com `transporta` e `vol`, cada campo
    /// no seu rótulo.
    #[test]
    fn transporte_sem_e_com_transportador() {
        let Some(folhas) = registro(PROC) else { return };
        let f = &folhas[0];
        assert!(f.tem("TRANSPORTADOR / VOLUMES TRANSPORTADOS"));
        assert_eq!(f.valor("FRETE POR CONTA"), "9 - Sem Ocorrência de Transporte");
        for rotulo in [
            "RAZÃO SOCIAL",
            "CÓDIGO ANTT",
            "PLACA DO VEÍCULO",
            "QUANTIDADE",
            "ESPÉCIE",
            "PESO BRUTO",
        ] {
            assert_eq!(f.valor(rotulo), "", "{rotulo}");
        }
        let com = PROC.replace(
            "<transp><modFrete>9</modFrete></transp>",
            concat!(
                "<transp><modFrete>0</modFrete><transporta><CNPJ>33444555000172</CNPJ><xNome>Transportadora de Teste</xNome>",
                "<IE>444444444442</IE><xEnder>Rod. de Teste, km 10</xEnder><xMun>Campinas</xMun><UF>SP</UF></transporta>",
                "<veicTransp><placa>ABC1D23</placa><UF>SP</UF><RNTC>12345678</RNTC></veicTransp>",
                "<vol><qVol>2</qVol><esp>Caixa</esp><marca>ACME</marca><nVol>1-2</nVol><pesoL>10.500</pesoL><pesoB>11.250</pesoB></vol></transp>"
            ),
        );
        let folhas = registro(&com).unwrap();
        let f = &folhas[0];
        assert_eq!(f.valor("FRETE POR CONTA"), "0 - Remetente");
        assert_eq!(f.valor("RAZÃO SOCIAL"), "Transportadora de Teste");
        assert_eq!(f.valores("CNPJ / CPF")[2], "33.444.555/0001-72");
        assert_eq!(f.valor("CÓDIGO ANTT"), "12345678");
        assert_eq!(f.valor("PLACA DO VEÍCULO"), "ABC1D23");
        assert_eq!(f.valores("ENDEREÇO")[1], "Rod. de Teste, km 10");
        assert_eq!(f.valores("MUNICÍPIO")[1], "Campinas");
        assert_eq!(f.valores("INSCRIÇÃO ESTADUAL")[2], "444444444442");
        assert_eq!(f.valor("QUANTIDADE"), "2");
        assert_eq!(f.valor("ESPÉCIE"), "Caixa");
        assert_eq!(f.valor("MARCA"), "ACME");
        assert_eq!(f.valor("NUMERAÇÃO"), "1-2");
        assert_eq!(f.valor("PESO BRUTO"), "11,250 kg");
        assert_eq!(f.valor("PESO LÍQUIDO"), "10,500 kg");
    }

    const MENCAO: &str =
        "DOCUMENTO EMITIDO POR ME OU EPP OPTANTE PELO SIMPLES NACIONAL; NÃO GERA DIREITO A CRÉDITO FISCAL DE IPI";

    /// Spec 0007, CA7 e CA10: `infCpl` curto inteiro em "INFORMAÇÕES COMPLEMENTARES" na 1ª folha,
    /// e 1 item numa folha só; sem `infAdic`, o quadro sai vazio e sem erro.
    #[test]
    fn infcpl_curto_na_primeira() {
        let Some(folhas) = registro(PROC) else { return };
        assert_eq!(folhas.len(), 1);
        let f = &folhas[0];
        for rotulo in ["DADOS ADICIONAIS", "INFORMAÇÕES COMPLEMENTARES", "RESERVADO AO FISCO"] {
            assert!(f.tem(rotulo), "falta {rotulo}");
        }
        assert_eq!(f.complementares.join(" "), MENCAO);
        assert!(f.fisco.is_empty());
        let inicio = PROC.find("<infAdic>").unwrap();
        let fim = PROC.find("</infAdic>").unwrap() + "</infAdic>".len();
        let antiga = format!("{}{}", &PROC[..inicio], &PROC[fim..]);
        let folhas = registro(&antiga).unwrap();
        assert_eq!(folhas.len(), 1);
        assert!(folhas[0].tem("INFORMAÇÕES COMPLEMENTARES"));
        assert!(folhas[0].complementares.is_empty());
        assert!(folhas[0].textos.iter().all(|t| !t.contains("DOCUMENTO EMITIDO")));
    }

    /// Texto de exatamente `n` caracteres, com palavras numeradas.
    fn texto_longo(n: usize) -> String {
        let mut t = String::new();
        let mut i = 0;
        while t.len() < n {
            t.push_str(&format!("palavra{i} "));
            i += 1;
        }
        t.truncate(n - 1);
        t.push('x');
        t
    }

    /// Spec 0007, CA7: `infCpl` de 5.000 caracteres sai inteiro, continuando em "DADOS ADICIONAIS
    /// (CONTINUAÇÃO)" na folha seguinte, antes dos itens que sobraram, e a contagem de folhas inclui
    /// a continuação. O mesmo vale para `infAdFisco`.
    #[test]
    fn infcpl_longo_continua() {
        let longo = texto_longo(5000);
        assert_eq!(longo.chars().count(), 5000);
        let proc = PROC.replace(MENCAO, &longo);
        let Some(folhas) = registro(&proc) else { return };
        assert_eq!(folhas.len(), 2);
        assert!(folhas[1].tem("FOLHA 2/2"));
        assert_eq!(folhas[0].complementares.len(), LINHAS_DADOS);
        assert!(!folhas[0].tem(TITULO_DADOS_CONTINUACAO));
        assert!(folhas[1].tem(TITULO_DADOS_CONTINUACAO));
        assert!(!folhas[1].tem(TITULO_ITENS_CONTINUACAO), "o item coube na 1ª");
        let tudo: Vec<&String> = folhas.iter().flat_map(|f| &f.complementares).collect();
        assert_eq!(tudo.iter().map(|l| l.as_str()).collect::<Vec<_>>().join(" "), longo);

        // Com muitos itens: na 2ª folha, a continuação dos dados vem antes dos itens.
        let proc = proc_com(150, 50).replace(MENCAO, &longo);
        let folhas = registro(&proc).unwrap();
        let segunda = &folhas[1];
        let dados = segunda
            .textos
            .iter()
            .position(|t| t == TITULO_DADOS_CONTINUACAO)
            .unwrap();
        let itens = segunda
            .textos
            .iter()
            .position(|t| t == TITULO_ITENS_CONTINUACAO)
            .unwrap();
        assert!(dados < itens);
        let codigos: Vec<&str> = folhas
            .iter()
            .flat_map(|f| &f.textos)
            .filter_map(|t| codigo(t))
            .collect();
        assert_eq!(codigos, (1..=150).map(|i| format!("C{i}")).collect::<Vec<_>>());

        // infAdFisco longo também continua, ao lado das informações complementares.
        let fisco = texto_longo(2000);
        let proc = PROC.replace("</infCpl>", &format!("</infCpl><infAdFisco>{fisco}</infAdFisco>"));
        let folhas = registro(&proc).unwrap();
        assert_eq!(folhas.len(), 2);
        let tudo: Vec<&str> = folhas.iter().flat_map(|f| &f.fisco).map(String::as_str).collect();
        assert_eq!(tudo.join(" "), fisco);
        assert_eq!(
            folhas
                .iter()
                .flat_map(|f| &f.complementares)
                .cloned()
                .collect::<Vec<_>>()
                .join(" "),
            MENCAO
        );
    }

    #[test]
    fn gera_pdf_de_varias_folhas() {
        let Some(fontes) = fontes_ou_pula() else {
            return;
        };
        let (pdf, folhas) = gerar_com_registro(&proc_com(150, 50), &fontes, false).unwrap();
        confere_folhas(&pdf, &folhas, 150);
        let todos: Vec<&str> = folhas.iter().flat_map(|f| &f.textos).map(String::as_str).collect();
        let longa = format!("C50 - {}", descricao_longa());
        let inicio = todos.iter().position(|t| t.starts_with("C50 - ")).unwrap();
        let mut juntas = String::new();
        for t in &todos[inicio..] {
            if juntas.len() >= longa.len() {
                break;
            }
            if !juntas.is_empty() {
                juntas.push(' ');
            }
            juntas.push_str(t);
        }
        assert_eq!(juntas, longa);
        // 990 itens (limite do leiaute): as mesmas garantias em todas as folhas.
        let (pdf, folhas) = gerar_com_registro(&proc_com(990, 1), &fontes, false).unwrap();
        assert!(folhas.len() > 3);
        confere_folhas(&pdf, &folhas, 990);
    }

    /// Spec 0004, CA13, e spec 0007, CA6: uma página por folha; toda folha com o cabeçalho
    /// completo e "FOLHA X/Y"; só a 1ª com os quadros da nota; os `n` itens uma vez cada, na ordem.
    fn confere_folhas(pdf: &[u8], folhas: &[Registro], n: usize) {
        assert!(pdf.starts_with(b"%PDF-"));
        let total = folhas.len();
        assert!(total >= 3, "{total}");
        assert_eq!(paginas(pdf), total);
        let chave = chave_formatada("35261211222333000181550010000001231123456780");
        for (i, folha) in folhas.iter().enumerate() {
            for esperado in [
                format!("FOLHA {}/{total}", i + 1),
                "DANFE".to_owned(),
                "Empresa de Teste Ltda".to_owned(),
                "Nº 000.000.123".to_owned(),
                "SÉRIE 001".to_owned(),
                "CHAVE DE ACESSO".to_owned(),
                chave.clone(),
                "SEM VALOR FISCAL".to_owned(),
            ] {
                assert!(folha.tem(&esperado), "folha {}: falta {esperado}", i + 1);
            }
            assert_eq!(folha.tem("DESTINATÁRIO / REMETENTE"), i == 0, "folha {}", i + 1);
            assert_eq!(folha.tem(TITULO_ITENS_CONTINUACAO), i > 0, "folha {}", i + 1);
        }
        let codigos: Vec<&str> = folhas
            .iter()
            .flat_map(|f| &f.textos)
            .filter_map(|t| codigo(t))
            .collect();
        let esperados: Vec<String> = (1..=n).map(|i| format!("C{i}")).collect();
        assert_eq!(codigos, esperados);
    }

    /// Spec 0005, R9, e spec 0007, CA12: a cancelada tem "CANCELADA" em todas as folhas, além de "SEM VALOR FISCAL".
    #[test]
    fn cancelada_tem_a_marca_em_todas_as_folhas() {
        let Some(fontes) = fontes_ou_pula() else {
            return;
        };
        let (pdf, folhas) = gerar_com_registro(&proc_com(150, 50), &fontes, true).unwrap();
        assert!(folhas.len() >= 3);
        assert_eq!(paginas(&pdf), folhas.len());
        for (i, folha) in folhas.iter().enumerate() {
            assert!(folha.tem("CANCELADA"), "folha {}", i + 1);
            assert!(folha.tem("SEM VALOR FISCAL"), "folha {}", i + 1);
            // Spec 0007, CA12: o canhoto continua só na 1ª.
            assert_eq!(folha.tem("DATA DE RECEBIMENTO"), i == 0, "folha {}", i + 1);
        }
        assert!(gerar_danfe_cancelada(PROC, &fontes).unwrap().starts_with(b"%PDF-"));
    }

    /// Spec 0008: o procNFe de Produção (`tpAmb` 1, destinatário com o nome cadastrado).
    fn em_producao(proc: &str) -> String {
        assert!(proc.contains("<tpAmb>2</tpAmb>"));
        proc.replace("<tpAmb>2</tpAmb>", "<tpAmb>1</tpAmb>").replace(
            "NF-E EMITIDA EM AMBIENTE DE HOMOLOGACAO - SEM VALOR FISCAL",
            "Cliente Real Ltda",
        )
    }

    /// Algum texto da folha tem a marca ou o nome de homologação (busca dentro de cada texto).
    fn cita_homologacao(folha: &Registro) -> bool {
        folha
            .textos
            .iter()
            .any(|t| t.contains("SEM VALOR FISCAL") || t.to_uppercase().contains("HOMOLOGA"))
    }

    /// Spec 0008, CA12: nenhuma folha de nota de Produção tem a marca nem o texto de homologação.
    #[test]
    fn producao_sem_marca_de_homologacao() {
        let Some(fontes) = fontes_ou_pula() else {
            return;
        };
        assert!(!ler(&em_producao(PROC)).unwrap().homologacao);
        // A busca acha as marcas na nota de homologação: o teste não passa por acaso.
        let (_, homologacao) = gerar_com_registro(PROC, &fontes, false).unwrap();
        assert!(cita_homologacao(&homologacao[0]));
        let (pdf, folhas) = gerar_com_registro(&em_producao(&proc_com(150, 50)), &fontes, false).unwrap();
        assert!(folhas.len() >= 3);
        assert_eq!(paginas(&pdf), folhas.len());
        for (i, folha) in folhas.iter().enumerate() {
            assert!(!cita_homologacao(folha), "folha {}", i + 1);
            assert!(!folha.tem("CANCELADA"), "folha {}", i + 1);
        }
        assert_eq!(folhas[0].valor("NOME / RAZÃO SOCIAL"), "Cliente Real Ltda");
    }

    /// Spec 0008, CA12: cancelada em Produção, "CANCELADA" em todas as folhas e nada de homologação.
    #[test]
    fn producao_cancelada_tem_a_marca_em_todas_as_folhas() {
        let Some(fontes) = fontes_ou_pula() else {
            return;
        };
        let (pdf, folhas) = gerar_com_registro(&em_producao(&proc_com(150, 50)), &fontes, true).unwrap();
        assert!(folhas.len() >= 3);
        assert_eq!(paginas(&pdf), folhas.len());
        for (i, folha) in folhas.iter().enumerate() {
            assert!(folha.tem("CANCELADA"), "folha {}", i + 1);
            assert!(!cita_homologacao(folha), "folha {}", i + 1);
        }
        assert!(
            gerar_danfe_cancelada(&em_producao(PROC), &fontes)
                .unwrap()
                .starts_with(b"%PDF-")
        );
    }

    #[test]
    fn autorizada_nao_tem_marca_de_cancelada() {
        let Some(folhas) = registro(&proc_com(150, 50)) else {
            return;
        };
        assert!(folhas.iter().all(|f| !f.tem("CANCELADA")));
        assert!(!ler(PROC).unwrap().cancelada);
    }

    #[test]
    fn gera_pdf() {
        let Some(fontes) = fontes_ou_pula() else {
            return;
        };
        let (pdf, folhas) = gerar_com_registro(PROC, &fontes, false).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 1000);
        assert_eq!(paginas(&pdf), 1);
        // Rótulos das colunas quebrados dentro da largura de cada uma, sem invadir a vizinha.
        let (rotulos, altura) = rotulos_das_colunas(&fontes);
        for (c, linhas) in COLUNAS.iter().zip(&rotulos) {
            for l in linhas {
                let w = fontes.titulo_negrito.largura(l, TAMANHO_ROTULO) / CM;
                assert!(w <= c.largura - 2.0 * MARGEM_CELULA, "{l}: {w} cm");
            }
        }
        let n = rotulos.iter().map(Vec::len).max().unwrap();
        assert!((altura - ALTURA_ROTULOS - ROTULO_PASSO * (n - 1) as f32).abs() < 1e-4);
        let f = &folhas[0];
        assert!(f.tem("FOLHA 1/1"));
        for esperado in [
            "DADOS DOS PRODUTOS / SERVIÇOS",
            "VALOR DOS TRIBUTOS",
            "001 - Produto de teste",
            "CSOSN 0102",
            "CBS 0,90%",
            "IBS / CBS 100,00",
        ] {
            assert!(f.tem(esperado), "falta {esperado}");
        }
    }
}
