//! Do formulário da emissão e dos cadastros até o `DadosNfe` do `nfe-xml` e a revisão que o usuário
//! confere antes do envio (spec 0003, R5 e R6; spec 0004, R3 e R4). Nada aqui grava: o número é só
//! lido.

use chrono::{DateTime, Datelike, FixedOffset};
use serde::{Deserialize, Serialize};

use nfe_core::{
    Ambiente, Cfop, CodigoNumerico, Crt, Csosn, CstIbsCbs, DocumentoPessoa, MAX_INF_AD_PROD, NumeroNf, Serie,
    TextoLivreRecusado, Uf, decimal_e4, texto_livre, texto_tstring_valido,
};
use nfe_db::destinatarios::Destinatario;
use nfe_db::empresas::{Empresa, Endereco as EnderecoDb};
use nfe_db::produtos::Produto;
use nfe_db::responsavel::ResponsavelTecnico as ResponsavelDb;
use nfe_xml::nfe::valor_do_item;
use nfe_xml::{
    AliquotasIbsCbs, ClassificacaoIbsCbs, Csrt, DadosNfe, Destinatario as DestinatarioXml, DocumentoDestinatario,
    Emitente, Endereco, IbsCbsSimples, IcmsItem, Item, MAX_INFORMACOES_COMPLEMENTARES, MAX_ITENS, ResponsavelTecnico,
    TributacaoIbsCbs, Valores, ValoresItem, calcular_valores, texto_inf_cpl,
};

use crate::emissao::regras::{self, Regras};

/// Formas de pagamento oferecidas (`tPag`) e o texto da tela.
pub const FORMAS_DE_PAGAMENTO: &[(&str, &str)] = &[
    ("01", "Dinheiro"),
    ("03", "Cartão de crédito"),
    ("04", "Cartão de débito"),
    ("15", "Boleto bancário"),
    ("17", "PIX"),
    ("90", "Sem pagamento"),
];

pub const NATUREZA_PADRAO: &str = "Venda de mercadoria";

/// Recusa da nota com as regras de 2027 quando o emitente não tem as alíquotas (spec 0012, R6).
pub const SEM_ALIQUOTAS_DO_SIMPLES: &str =
    "informe as alíquotas efetivas do IBS e da CBS no Simples no cadastro do emitente";

/// Recusa da nota com item de CSOSN 101 quando o emitente não tem o `pCredSN` (spec 0013, R15).
pub const SEM_CREDITO_DO_SIMPLES: &str = "informe o percentual de crédito do ICMS no Simples no cadastro do emitente";

/// Recusa de R20 (spec 0013): CRT 3 para consumidor final não contribuinte de outra UF.
pub const SEM_DIFAL: &str =
    "venda para consumidor final não contribuinte de outra UF exige DIFAL, que o app ainda não tem";

/// Linha da revisão da nota sem o grupo IBS/CBS (spec 0015, R6).
pub const IBS_CBS_NAO_INFORMADO: &str = "IBS/CBS: não informado (dispensa do Simples Nacional)";

pub use crate::emissao::regras::{CRT_SEM_EMISSAO, REGIME_NORMAL_SO_EM_2027};

/// Uma linha de item da emissão (spec 0004, R3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinhaEmissao {
    pub produto_id: i64,
    /// Com vírgula ou ponto, até 4 casas.
    pub quantidade: String,
    /// Sugerido pelo produto; com vírgula ou ponto, até 4 casas.
    pub preco_unitario: String,
    /// CFOP da linha (spec 0013, R11): a tela começa com o do produto para o destino e a pessoa
    /// pode trocar. Sem ele (formulário guardado antes da spec 0013), vale o do produto.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cfop: Option<String>,
    /// Texto do `infAdProd` (spec 0018, R2), como a pessoa digitou: a tela começa com o do produto
    /// e a montagem normaliza. Vazio no formulário guardado antes da spec 0018; sem texto, o JSON
    /// gravado continua o mesmo de antes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub informacoes_adicionais: String,
}

/// O que a tela de emissão manda. Também fica guardado na nota (JSON) para corrigir e reenviar; a
/// migração 0007 do `nfe-db` converteu os formulários de um item para este formato.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormularioEmissao {
    pub destinatario_id: i64,
    /// De 1 a 990 linhas, na ordem de inclusão; cada produto aparece uma vez só.
    pub itens: Vec<LinhaEmissao>,
    pub natureza_operacao: String,
    /// `tPag`, um de [`FORMAS_DE_PAGAMENTO`].
    pub forma_pagamento: String,
    pub consumidor_final: bool,
    /// Texto livre que vai no fim do `infCpl` (spec 0014, R1), como a pessoa digitou: a montagem
    /// normaliza. Vazio no formulário guardado antes da spec 0014.
    #[serde(default)]
    pub informacoes_complementares: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemRevisao {
    pub codigo: String,
    pub descricao: String,
    pub ncm: String,
    pub unidade: String,
    pub quantidade_e4: u64,
    pub preco_unitario_e4: u64,
    /// `vProd` da linha.
    pub valor_centavos: u64,
    /// CFOP do item (spec 0013, R21).
    pub cfop: String,
    /// `"CST 00"` no Regime Normal, `"CSOSN 101"` no Simples.
    pub situacao: String,
    /// No Regime Normal com alíquota, a base e o ICMS do item, já em texto; vazio nos outros casos.
    pub icms: Vec<String>,
    /// O `infAdProd` como vai no XML (spec 0018, R7); `None` sem texto.
    pub informacoes_adicionais: Option<String>,
}

/// Tudo o que vai na nota, para o usuário conferir antes do envio (R6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Revisao {
    /// Ambiente para onde a nota vai (spec 0008, R10).
    pub ambiente: Ambiente,
    pub emitente: String,
    pub emitente_cnpj: String,
    pub destinatario: String,
    pub destinatario_documento: String,
    pub itens: Vec<ItemRevisao>,
    pub valor_total_centavos: u64,
    /// Soma do IBS (estadual e municipal) dos itens.
    pub ibs_centavos: u64,
    /// Soma da CBS dos itens.
    pub cbs_centavos: u64,
    /// `vBC` do `ICMSTot` (spec 0013, R21): zero no Simples.
    pub icms_base_centavos: u64,
    /// `vICMS` do `ICMSTot`.
    pub icms_centavos: u64,
    /// Soma do `vCredICMSSN` dos itens 101.
    pub credito_sn_centavos: u64,
    pub serie: u16,
    pub numero: u32,
    pub natureza_operacao: String,
    pub forma_pagamento: String,
    pub consumidor_final: bool,
    /// Tributos fixos desta fatia, já em texto.
    pub tributos: Vec<String>,
    /// Avisos que não impedem a emissão (spec 0012, R7).
    pub avisos: Vec<String>,
    /// O `infCpl` como vai no XML: a parte automática mais o texto (spec 0014, R5). `None` sem `infAdic`.
    pub informacoes_complementares: Option<String>,
    /// Falso na nota sem o grupo IBS/CBS (spec 0015, R6): a tela não mostra os totais de IBS e CBS.
    pub ibs_cbs_informado: bool,
}

/// O que a revisão mostrou e a confirmação confere: revisada num ambiente, numa série ou com um
/// número e confirmada com outro, a emissão é recusada (spec 0008).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Esperado {
    pub ambiente: Ambiente,
    pub serie: u16,
    pub numero: u32,
}

/// A nota montada: os dados do gerador e a revisão.
#[derive(Debug, Clone)]
pub struct Montada {
    pub dados: DadosNfe,
    pub revisao: Revisao,
}

fn endereco(e: &EnderecoDb, fone: Option<&String>) -> Endereco {
    Endereco {
        logradouro: e.logradouro.clone(),
        numero: e.numero.clone(),
        complemento: e.complemento.clone(),
        bairro: e.bairro.clone(),
        codigo_municipio: e.codigo_municipio.as_str().to_owned(),
        municipio: e.municipio.clone(),
        uf: e.uf,
        cep: e.cep.as_str().to_owned(),
        fone: fone.cloned(),
    }
}

/// Reais com vírgula: `12345` → `"123,45"`.
pub fn reais(centavos: u64) -> String {
    format!("{},{:02}", centavos / 100, centavos % 100)
}

fn percentual(aliquota_e4: u32) -> String {
    let s = format!("{},{:04}", aliquota_e4 / 10_000, aliquota_e4 % 10_000);
    let s = s.trim_end_matches('0');
    format!("{}%", s.trim_end_matches(','))
}

fn natureza(texto: &str) -> Result<String, String> {
    let t = texto.trim();
    let n = t.chars().count();
    if n == 0 || n > 60 {
        return Err("natureza da operação: de 1 a 60 caracteres".into());
    }
    if !texto_tstring_valido(t) {
        return Err("natureza da operação: tem caractere não aceito pela NF-e".into());
    }
    Ok(t.to_owned())
}

/// Prefixo dos erros do campo, que a tela usa para mostrá-los junto dele (spec 0014, R3).
const CAMPO_INFORMACOES: &str = "informacoesComplementares";

/// O texto das informações complementares normalizado e validado (spec 0014, R2 e R3); `None` sem
/// texto. Erro é a mensagem com o prefixo do campo.
fn informacoes_complementares(texto: &str) -> Result<Option<String>, String> {
    texto_livre(texto, MAX_INFORMACOES_COMPLEMENTARES).map_err(|e| recusa(CAMPO_INFORMACOES, e))
}

/// A mensagem do texto livre recusado, com o `prefixo` do campo; o caractere pede a troca.
fn recusa(prefixo: &str, e: TextoLivreRecusado) -> String {
    match e {
        TextoLivreRecusado::Longo { .. } => format!("{prefixo}: {e}"),
        TextoLivreRecusado::Caractere(_) => format!("{prefixo}: {e}; troque-o e revise de novo"),
    }
}

/// O ICMS do item pelo CRT do emitente (spec 0013, R8): CSOSN no Simples, CST no Regime Normal,
/// com a alíquota da operação para `uf_destino` (R16). `None` quando o produto não tem o grupo do
/// regime, ou sem o `cBenef` que o CST pede (R5): o cadastro só o exige com o CRT 3, e o produto
/// pode ter sido editado com outro CRT.
fn icms_do_produto(empresa: &Empresa, produto: &Produto, uf_destino: Uf) -> Option<IcmsItem> {
    let t = &produto.tributacao;
    if empresa.crt == Crt::RegimeNormal {
        let n = t.icms_normal.as_ref()?;
        if n.cst.exige_cbenef() && t.c_benef.is_none() {
            return None;
        }
        Some(IcmsItem::Normal {
            cst: n.cst,
            p_icms_e4: regras::aliquota_icms(t.origem, n.p_icms_e4, empresa.endereco.uf, uf_destino),
            p_red_bc_e4: n.p_red_bc_e4,
            p_dif_e4: n.p_dif_e4,
        })
    } else {
        t.csosn.map(IcmsItem::Simples)
    }
}

/// Confere as linhas do formulário contra os produtos (na mesma ordem) e devolve os itens do
/// gerador, com a tributação do produto e o CFOP do destino (`uf_destino`). Na `dispensa` do
/// Simples (spec 0015, R5), o IBS/CBS do produto não vai na nota e não recusa. Erro é o texto para
/// o usuário, com o número da linha.
fn itens(
    empresa: &Empresa,
    linhas: &[LinhaEmissao],
    produtos: &[Produto],
    uf_destino: Uf,
    dispensa: bool,
) -> Result<Vec<Item>, String> {
    let interestadual = uf_destino != empresa.endereco.uf;
    if linhas.is_empty() {
        return Err("adicione pelo menos um item".into());
    }
    if linhas.len() > MAX_ITENS {
        return Err(format!("a nota aceita no máximo {MAX_ITENS} itens"));
    }
    if linhas.len() != produtos.len() {
        return Err("os produtos das linhas não foram carregados".into());
    }
    let mut itens = Vec::with_capacity(linhas.len());
    for (i, (linha, produto)) in linhas.iter().zip(produtos).enumerate() {
        let n = i + 1;
        if produto.id != linha.produto_id || produto.empresa_id != empresa.id || !produto.ativo {
            return Err(format!(
                "linha {n}: o produto está desativado ou é de outro emitente; troque o produto ou remova a linha"
            ));
        }
        if let Some(anterior) = linhas[..i].iter().position(|l| l.produto_id == linha.produto_id) {
            return Err(format!(
                "linha {n}: o produto {} já está na linha {}; ajuste a quantidade lá",
                produto.codigo,
                anterior + 1
            ));
        }
        let linha_erro = |e: nfe_core::ErroCadastro| format!("linha {n}: {e}");
        let quantidade_e4 = decimal_e4("quantidade", &linha.quantidade, 4).map_err(linha_erro)?;
        let preco_e4 = decimal_e4("preço unitário", &linha.preco_unitario, 4).map_err(linha_erro)?;
        let valor = valor_do_item(quantidade_e4, preco_e4).map_err(|e| format!("linha {n}: {e}"))?;
        // Spec 0018, R4 e R5: só o texto vem da linha; o resto do item vem do cadastro.
        let informacoes_adicionais = texto_livre(&linha.informacoes_adicionais, MAX_INF_AD_PROD)
            .map_err(|e| recusa(&format!("linha {n}: informações adicionais"), e))?;
        if valor == 0 {
            return Err(format!(
                "linha {n}: o valor da linha dá R$ 0,00; confira a quantidade e o preço"
            ));
        }
        itens.push(Item {
            codigo: produto.codigo.clone(),
            descricao: produto.descricao.clone(),
            ncm: produto.ncm.as_str().to_owned(),
            unidade: produto.unidade.clone(),
            quantidade_e4,
            valor_unitario_e4: preco_e4,
            atividade_simples: produto.atividade_simples,
            cfop: match &linha.cfop {
                // R11: o da linha começa com 5 dentro da UF e com 6 fora.
                Some(cfop) => Cfop::parse("CFOP", cfop, if interestadual { '6' } else { '5' }).map_err(linha_erro)?,
                None if interestadual => produto.tributacao.cfop_interestadual.clone(),
                None => produto.tributacao.cfop_interno.clone(),
            },
            origem: produto.tributacao.origem,
            c_benef: produto.tributacao.c_benef.clone(),
            icms: icms_do_produto(empresa, produto, uf_destino).ok_or_else(|| {
                format!(
                    "linha {n}: complete a tributação do produto {} no cadastro",
                    produto.codigo
                )
            })?,
            ibs_cbs: ClassificacaoIbsCbs {
                cst: produto.tributacao.cst_ibs_cbs,
                c_class_trib: produto.tributacao.c_class_trib.clone(),
                p_red_aliq_e4: produto.tributacao.p_red_aliq_e4,
            },
            informacoes_adicionais,
        });
        // R18: não está claro como a redução entra no grupo do Simples (questões em aberto).
        if !dispensa
            && empresa.crt == Crt::SimplesNacional
            && produto.tributacao.cst_ibs_cbs == CstIbsCbs::AliquotaReduzida
        {
            return Err(format!(
                "linha {n}: o produto {} tem IBS/CBS com CST 200 (alíquota reduzida), que o app ainda não emite no \
                 Simples Nacional",
                produto.codigo
            ));
        }
    }
    Ok(itens)
}

/// IBS e CBS da nota pelas `regras` do ambiente e do `dhEmi` (spec 0012, R1). Na `dispensa` do
/// Simples, a nota sai sem o grupo e sem exigir as alíquotas (spec 0015, R3 e R5). Com as de 2027,
/// o emitente do Simples precisa das duas alíquotas efetivas (R6), e o do Regime Normal usa o grupo
/// do regime regular (spec 0013, R19); [`regras::conferir_regime`] já recusou o resto.
fn tributacao(empresa: &Empresa, regras: Regras, dispensa: bool) -> Result<TributacaoIbsCbs, String> {
    if dispensa {
        return Ok(TributacaoIbsCbs::DispensaSimples);
    }
    match regras {
        Regras::AnoTeste2026 => Ok(TributacaoIbsCbs::AnoTeste2026(AliquotasIbsCbs::ano_teste_2026())),
        Regras::Ano2027 if empresa.crt == Crt::RegimeNormal => {
            Ok(TributacaoIbsCbs::Regular2027(AliquotasIbsCbs::regular_2027()))
        }
        Regras::Ano2027 => match (empresa.p_ibs_sn_e4, empresa.p_cbs_sn_e4) {
            (Some(ibs), Some(cbs)) => Ok(TributacaoIbsCbs::Simples(IbsCbsSimples::efetivas(ibs, cbs))),
            _ => Err(SEM_ALIQUOTAS_DO_SIMPLES.into()),
        },
    }
}

/// As linhas de tributos da revisão, com os mesmos valores do XML (R8 da spec 0012).
fn tributos(
    crt: Crt,
    credito_e4: Option<u32>,
    imunes: usize,
    tributacao: &TributacaoIbsCbs,
    valores: &Valores,
) -> Vec<String> {
    let mut linhas = vec![if crt == Crt::RegimeNormal {
        format!(
            "ICMS: base R$ {}; valor R$ {}",
            reais(valores.v_bc_icms),
            reais(valores.v_icms)
        )
    } else {
        "ICMS: Simples Nacional, com o CSOSN de cada item".to_owned()
    }];
    if let Some(p) = credito_e4 {
        linhas.push(format!(
            "Crédito do ICMS no Simples ({}): R$ {}",
            percentual(p),
            reais(valores.v_cred_sn)
        ));
    }
    match tributacao {
        TributacaoIbsCbs::AnoTeste2026(ib) | TributacaoIbsCbs::Regular2027(ib) => linhas.extend([
            format!(
                "IBS estadual {}: R$ {}",
                percentual(ib.p_ibs_uf_e4),
                reais(valores.v_ibs_uf)
            ),
            format!(
                "IBS municipal {}: R$ {}",
                percentual(ib.p_ibs_mun_e4),
                reais(valores.v_ibs_mun)
            ),
            format!("CBS {}: R$ {}", percentual(ib.p_cbs_e4), reais(valores.v_cbs)),
        ]),
        TributacaoIbsCbs::Simples(sn) => linhas.extend([
            format!(
                "IBS no Simples ({}): R$ {}",
                percentual(sn.p_ibs_sn_e4),
                reais(valores.v_ibs)
            ),
            format!(
                "CBS no Simples ({}): R$ {}",
                percentual(sn.p_cbs_sn_e4),
                reais(valores.v_cbs)
            ),
        ]),
        TributacaoIbsCbs::DispensaSimples => linhas.push(IBS_CBS_NAO_INFORMADO.to_owned()),
    }
    // O item imune (CST 410) não tem base nem valor de IBS/CBS (spec 0013, R18); sem o grupo, não
    // há o que separar.
    let sem_grupo = matches!(tributacao, TributacaoIbsCbs::DispensaSimples);
    if imunes > 0 && !sem_grupo {
        let itens = if imunes == 1 {
            "1 item".to_owned()
        } else {
            format!("{imunes} itens")
        };
        linhas.push(format!("IBS e CBS: {itens} com CST 410 (imune), fora da soma"));
    }
    linhas.push("PIS e COFINS: CST 49".to_owned());
    linhas
}

/// Situação tributária do item na revisão (spec 0013, R21).
fn situacao(icms: &IcmsItem) -> String {
    match icms {
        IcmsItem::Simples(csosn) => format!("CSOSN {}", csosn.codigo()),
        IcmsItem::Normal { cst, .. } => format!("CST {}", cst.codigo()),
    }
}

/// Base e ICMS do item do Regime Normal na revisão; vazio sem alíquota ou no Simples (R21).
fn icms_do_item(icms: &IcmsItem, v: &ValoresItem) -> Vec<String> {
    let IcmsItem::Normal { p_icms_e4: Some(p), .. } = icms else {
        return Vec::new();
    };
    let mut linhas = vec![
        format!("base R$ {}", reais(v.v_bc_icms)),
        format!("ICMS {}: R$ {}", percentual(*p), reais(v.v_icms)),
    ];
    if v.v_icms_dif > 0 {
        linhas.push(format!("diferido R$ {}", reais(v.v_icms_dif)));
    }
    linhas
}

/// Data da última mudança (`dd/mm/aaaa`) e mês do `dhEmi` (`mm/aaaa`) quando a mudança foi num mês
/// anterior ao do `dhEmi`, os dois no horário de Brasília. Sem data gravada, `None`.
fn mudanca_de_mes_anterior(alterado_em: Option<&str>, emissao: DateTime<FixedOffset>) -> Option<(String, String)> {
    // A data é gravada pelo próprio app (`data_gravada`); se não ler, não há o que comparar.
    let alterado = DateTime::parse_from_rfc3339(alterado_em?)
        .ok()?
        .with_timezone(&regras::brasilia());
    let emissao = emissao.with_timezone(&regras::brasilia());
    let mes = |d: DateTime<FixedOffset>| (d.year(), d.month());
    (mes(alterado) < mes(emissao)).then(|| {
        (
            alterado.format("%d/%m/%Y").to_string(),
            format!("{:02}/{}", emissao.month(), emissao.year()),
        )
    })
}

/// Aviso de R7 (spec 0012): as alíquotas mudaram pela última vez num mês anterior ao do `dhEmi`.
/// Sem data gravada não há aviso (sem alíquotas, R6 já recusa).
fn aviso_de_aliquota_antiga(alteradas_em: Option<&str>, emissao: DateTime<FixedOffset>) -> Option<String> {
    mudanca_de_mes_anterior(alteradas_em, emissao).map(|(data, mes)| {
        format!(
            "as alíquotas efetivas do IBS e da CBS no Simples foram alteradas pela última vez em {data}; confira com \
             a contabilidade se ainda valem para {mes}"
        )
    })
}

/// Aviso de R15 (spec 0013): o `pCredSN` mudou pela última vez num mês anterior ao do `dhEmi`.
fn aviso_de_pcredsn_antigo(alterado_em: Option<&str>, emissao: DateTime<FixedOffset>) -> Option<String> {
    mudanca_de_mes_anterior(alterado_em, emissao).map(|(data, mes)| {
        format!(
            "o percentual de crédito do ICMS no Simples foi alterado pela última vez em {data}; confira com a \
             contabilidade se ainda vale para {mes}"
        )
    })
}

/// Monta a NF-e de `ambiente` com `serie`, `numero` e `cnf`. `produtos` vem na ordem das linhas do formulário.
/// Erro é o texto para o usuário, com o campo e, nos itens, a linha.
#[allow(clippy::too_many_arguments)]
pub fn montar(
    empresa: &Empresa,
    destinatario: &Destinatario,
    produtos: &[Produto],
    responsavel: &ResponsavelDb,
    formulario: &FormularioEmissao,
    ambiente: Ambiente,
    serie: u16,
    numero: u32,
    cnf: CodigoNumerico,
    emissao: DateTime<FixedOffset>,
) -> Result<Montada, String> {
    if destinatario.empresa_id != empresa.id || !destinatario.ativo {
        return Err("escolha um destinatário ativo deste emitente".into());
    }
    // R13 e R14 (spec 0013) antes de tudo: nada mais vale com o regime recusado.
    let regras = regras::regras_ibs_cbs(ambiente, emissao);
    regras::conferir_regime(empresa.crt, regras)?;
    let dispensa = regras::na_dispensa_do_simples(empresa.crt, empresa.dispensa_ibs_cbs_sn, emissao);
    let uf_destino = destinatario.endereco.uf;
    let interestadual = uf_destino != empresa.endereco.uf;
    let itens = itens(empresa, &formulario.itens, produtos, uf_destino, dispensa)?;
    let com_credito = itens.iter().any(|it| it.icms == IcmsItem::Simples(Csosn::ComCredito));
    if com_credito && empresa.p_cred_sn_e4.is_none() {
        return Err(SEM_CREDITO_DO_SIMPLES.into());
    }
    // R20: sem o `ICMSUFDest`, a SEFAZ rejeita (cStat 694). O CRT 1 segue (questões em aberto).
    if empresa.crt == Crt::RegimeNormal && interestadual && destinatario.ind_ie_dest == 9 && formulario.consumidor_final
    {
        return Err(SEM_DIFAL.into());
    }
    let natureza_operacao = natureza(&formulario.natureza_operacao)?;
    let informacoes = informacoes_complementares(&formulario.informacoes_complementares)?;
    let (_, forma) = FORMAS_DE_PAGAMENTO
        .iter()
        .find(|(codigo, _)| *codigo == formulario.forma_pagamento)
        .ok_or("forma de pagamento: escolha uma da lista")?;
    if destinatario.ind_ie_dest == 9 && !formulario.consumidor_final {
        return Err("consumidor final: a venda a não contribuinte (indIEDest 9) é sempre a consumidor final".into());
    }
    let documento = DocumentoPessoa::parse(&destinatario.documento).map_err(|e| e.to_string())?;
    let documento_xml = match &documento {
        DocumentoPessoa::Cnpj(c) => DocumentoDestinatario::Cnpj(c.clone()),
        DocumentoPessoa::Cpf(c) => DocumentoDestinatario::Cpf(c.clone()),
    };
    let tributacao = tributacao(empresa, regras, dispensa)?;
    let dados = DadosNfe {
        ambiente,
        emitente: Emitente {
            cnpj: empresa.cnpj.clone(),
            razao_social: empresa.razao_social.clone(),
            nome_fantasia: empresa.nome_fantasia.clone(),
            endereco: endereco(&empresa.endereco, empresa.telefone.as_ref()),
            ie: empresa.ie.as_str().to_owned(),
            crt: empresa.crt,
        },
        destinatario: DestinatarioXml {
            documento: documento_xml,
            nome: destinatario.nome.clone(),
            endereco: endereco(&destinatario.endereco, destinatario.telefone.as_ref()),
            ind_ie_dest: destinatario.ind_ie_dest,
            ie: destinatario.ie.as_ref().map(|ie| ie.as_str().to_owned()),
            email: destinatario.email.clone(),
        },
        itens,
        tributacao,
        responsavel_tecnico: ResponsavelTecnico {
            cnpj: responsavel.cnpj.clone(),
            contato: responsavel.contato.clone(),
            email: responsavel.email.clone(),
            fone: responsavel.fone.clone(),
            csrt: responsavel.csrt.as_ref().map(|c| Csrt {
                id: c.id.clone(),
                csrt: c.codigo.clone(),
            }),
        },
        natureza_operacao: natureza_operacao.clone(),
        serie: Serie::new(u32::from(serie)).map_err(|e| e.to_string())?,
        numero: NumeroNf::new(u64::from(numero)).map_err(|e| e.to_string())?,
        cnf,
        emissao,
        forma_pagamento: formulario.forma_pagamento.clone(),
        consumidor_final: formulario.consumidor_final,
        versao_aplicativo: format!("emissor-nfe {}", env!("CARGO_PKG_VERSION")),
        p_cred_sn_e4: empresa.p_cred_sn_e4,
        informacoes_complementares: informacoes,
    };
    // O gerador confere o resto do leiaute; erro aqui não reserva número.
    nfe_xml::gerar_nfe(&dados).map_err(|e| format!("NF-e inválida: {e}"))?;
    // Os mesmos valores do XML: a revisão nunca diverge do que vai para a SEFAZ (spec 0004, CA8).
    let valores = calcular_valores(&dados).map_err(|e| format!("NF-e inválida: {e}"))?;
    let credito = if com_credito { empresa.p_cred_sn_e4 } else { None };
    let imunes = dados
        .itens
        .iter()
        .filter(|it| it.ibs_cbs.cst == CstIbsCbs::Imunidade)
        .count();
    let tributos = tributos(empresa.crt, credito, imunes, &dados.tributacao, &valores);
    let inf_cpl = texto_inf_cpl(&dados, &valores);
    let mut avisos: Vec<String> = match dados.tributacao {
        TributacaoIbsCbs::Simples(_) => aviso_de_aliquota_antiga(empresa.aliquotas_sn_alteradas_em.as_deref(), emissao)
            .into_iter()
            .collect(),
        TributacaoIbsCbs::AnoTeste2026(_) | TributacaoIbsCbs::Regular2027(_) | TributacaoIbsCbs::DispensaSimples => {
            Vec::new()
        }
    };
    if com_credito {
        avisos.extend(aviso_de_pcredsn_antigo(
            empresa.p_cred_sn_alterado_em.as_deref(),
            emissao,
        ));
    }
    let itens_revisao = dados
        .itens
        .iter()
        .zip(&valores.itens)
        .map(|(it, v)| ItemRevisao {
            codigo: it.codigo.clone(),
            descricao: it.descricao.clone(),
            ncm: it.ncm.clone(),
            unidade: it.unidade.clone(),
            quantidade_e4: it.quantidade_e4,
            preco_unitario_e4: it.valor_unitario_e4,
            valor_centavos: v.v_prod,
            cfop: it.cfop.as_str().to_owned(),
            situacao: situacao(&it.icms),
            icms: icms_do_item(&it.icms, v),
            informacoes_adicionais: it.informacoes_adicionais.clone(),
        })
        .collect();
    Ok(Montada {
        revisao: Revisao {
            ambiente,
            emitente: empresa.razao_social.clone(),
            emitente_cnpj: empresa.cnpj.to_string(),
            destinatario: destinatario.nome.clone(),
            destinatario_documento: documento.as_str().to_owned(),
            itens: itens_revisao,
            valor_total_centavos: valores.v_prod,
            ibs_centavos: valores.v_ibs,
            cbs_centavos: valores.v_cbs,
            icms_base_centavos: valores.v_bc_icms,
            icms_centavos: valores.v_icms,
            credito_sn_centavos: valores.v_cred_sn,
            serie,
            numero,
            natureza_operacao,
            forma_pagamento: format!("{} — {forma}", formulario.forma_pagamento),
            consumidor_final: formulario.consumidor_final,
            tributos,
            avisos,
            informacoes_complementares: inf_cpl,
            ibs_cbs_informado: !matches!(dados.tributacao, TributacaoIbsCbs::DispensaSimples),
        },
        dados,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec 0011, CA6: o `xMun` é o nome gravado no cadastro, mesmo que difira do oficial da tabela.
    #[test]
    fn municipio_do_xml_e_o_gravado() {
        let gravado = EnderecoDb {
            logradouro: "Rua A".into(),
            numero: "1".into(),
            complemento: None,
            bairro: "Centro".into(),
            codigo_municipio: nfe_core::CodigoMunicipio::parse("3550308", nfe_core::Uf::Sp).unwrap(),
            municipio: "S. Paulo".into(),
            uf: nfe_core::Uf::Sp,
            cep: nfe_core::Cep::parse("01310100").unwrap(),
        };
        let e = endereco(&gravado, None);
        assert_eq!(
            (e.codigo_municipio.as_str(), e.municipio.as_str()),
            ("3550308", "S. Paulo")
        );
    }

    #[test]
    fn percentuais_e_reais() {
        assert_eq!(percentual(9_000), "0,9%");
        assert_eq!(percentual(1_000), "0,1%");
        assert_eq!(percentual(0), "0%");
        assert_eq!(percentual(100_000), "10%");
        assert_eq!(reais(10_000), "100,00");
        assert_eq!(reais(5), "0,05");
    }

    /// Spec 0004, CA12: o JSON que a migração 0007 do `nfe-db` produz a partir de um formulário de
    /// um item é lido como lista de 1 linha. O arquivo é o mesmo que o teste
    /// `nfe-db/tests/migracao_formulario.rs` confere como saída da migração.
    #[test]
    fn formulario_migrado_le_como_lista() {
        let migrado = include_str!("../../../nfe-db/tests/fixtures/formulario-migrado.json");
        let f: FormularioEmissao = serde_json::from_str(migrado).unwrap();
        assert_eq!(
            f,
            FormularioEmissao {
                destinatario_id: 3,
                itens: vec![LinhaEmissao {
                    produto_id: 7,
                    quantidade: "2,5".into(),
                    preco_unitario: "50,00".into(),
                    cfop: None,
                    informacoes_adicionais: String::new(),
                }],
                natureza_operacao: "Venda de mercadoria".into(),
                forma_pagamento: "17".into(),
                consumidor_final: true,
                informacoes_complementares: String::new(),
            }
        );
        // O formato antigo, sem `itens`, não é mais aceito: só a migração o converte.
        let antigo = include_str!("../../../nfe-db/tests/fixtures/formulario-1-item.json");
        assert!(serde_json::from_str::<FormularioEmissao>(antigo).is_err());
    }

    /// Spec 0014, CA5: quebras de linha e tabulações viram espaço, espaços seguidos viram um e os das
    /// pontas saem; só espaços e quebras contam como sem texto.
    #[test]
    fn ca5_normaliza_quebras_e_espacos() {
        assert_eq!(
            informacoes_complementares("  Linha 1\r\nLinha 2\n\n\tLinha 3  "),
            Ok(Some("Linha 1 Linha 2 Linha 3".into()))
        );
        assert_eq!(informacoes_complementares(" \n \t "), Ok(None));
        assert_eq!(informacoes_complementares(""), Ok(None));
        assert_eq!(informacoes_complementares("a\rb"), Ok(Some("a b".into())));
    }

    /// Spec 0014, R3: o limite vale sobre o texto normalizado, e o erro traz o prefixo do campo com o
    /// tamanho ou o caractere.
    #[test]
    fn informacoes_recusadas_com_o_prefixo_do_campo() {
        let limite = "é".repeat(4_500);
        assert_eq!(informacoes_complementares(&limite), Ok(Some(limite.clone())));
        // As quebras das pontas saem antes de contar.
        assert!(informacoes_complementares(&format!("\n{limite}\n")).is_ok());
        assert_eq!(
            informacoes_complementares(&format!("{limite}x")),
            Err("informacoesComplementares: o texto tem 4.501 caracteres; o limite é 4.500".into())
        );
        assert_eq!(
            informacoes_complementares("preço 10 € à vista"),
            Err(
                "informacoesComplementares: o caractere \"€\" não é aceito pela NF-e; troque-o e revise de novo".into()
            )
        );
        assert_eq!(
            informacoes_complementares("a\u{A0}b"),
            Err(
                "informacoesComplementares: o caractere U+00A0 não é aceito pela NF-e; troque-o e revise de novo"
                    .into()
            )
        );
        assert_eq!(
            informacoes_complementares("a\u{200B}b"),
            Err(
                "informacoesComplementares: o caractere U+200B não é aceito pela NF-e; troque-o e revise de novo"
                    .into()
            )
        );
    }

    /// Spec 0014, CA9: o formulário guardado antes da spec 0014 (sem o campo) é lido com o texto vazio.
    #[test]
    fn ca9_formulario_sem_o_campo_le_vazio() {
        let antigo = r#"{"destinatarioId":3,"itens":[{"produtoId":7,"quantidade":"1","precoUnitario":"10,00"}],
            "naturezaOperacao":"Venda de mercadoria","formaPagamento":"17","consumidorFinal":true}"#;
        let f: FormularioEmissao = serde_json::from_str(antigo).unwrap();
        assert_eq!(f.informacoes_complementares, "");
    }

    /// Spec 0018, CA8 e R2: o formulário guardado antes da spec 0018 (linhas sem o campo) é lido com
    /// as linhas sem texto; com texto, o campo vai no JSON guardado e volta igual.
    #[test]
    fn ca8_formulario_sem_o_texto_nas_linhas() {
        let antigo = r#"{"destinatarioId":3,"itens":[{"produtoId":7,"quantidade":"1","precoUnitario":"10,00"},
            {"produtoId":8,"quantidade":"2","precoUnitario":"5,00","cfop":"5102"}],
            "naturezaOperacao":"Venda de mercadoria","formaPagamento":"17","consumidorFinal":true}"#;
        let f: FormularioEmissao = serde_json::from_str(antigo).unwrap();
        assert!(f.itens.iter().all(|l| l.informacoes_adicionais.is_empty()));
        let com = LinhaEmissao {
            informacoes_adicionais: "VEICULO PLACA CNR 2E38".into(),
            ..f.itens[0].clone()
        };
        let json = serde_json::to_string(&com).unwrap();
        assert!(
            json.contains(r#""informacoesAdicionais":"VEICULO PLACA CNR 2E38""#),
            "{json}"
        );
        assert_eq!(serde_json::from_str::<LinhaEmissao>(&json).unwrap(), com);
    }

    /// Spec 0013, R11: o formulário guardado antes da spec 0013 (sem `cfop`) é lido com `None`, que
    /// a montagem troca pelo CFOP do produto; sem CFOP, o JSON gravado continua o mesmo de antes.
    #[test]
    fn formulario_sem_cfop_usa_o_do_produto() {
        let antigo = r#"{"produtoId":7,"quantidade":"1","precoUnitario":"10,00"}"#;
        let linha: LinhaEmissao = serde_json::from_str(antigo).unwrap();
        assert_eq!(linha.cfop, None);
        assert_eq!(serde_json::to_string(&linha).unwrap(), antigo);
        let com = LinhaEmissao {
            cfop: Some("6108".into()),
            ..linha
        };
        assert_eq!(
            serde_json::to_string(&com).unwrap(),
            r#"{"produtoId":7,"quantidade":"1","precoUnitario":"10,00","cfop":"6108"}"#
        );
    }

    fn em(texto: &str) -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339(texto).unwrap()
    }

    /// Spec 0012, CA11: alíquotas mudadas em 20/12/2026 avisam numa nota de 05/01/2027, e não numa
    /// de 25/12/2026; o mês é o de Brasília.
    #[test]
    fn aviso_de_aliquota_antiga_pelo_mes() {
        let dezembro = Some("2026-12-20T15:00:00Z");
        let aviso = aviso_de_aliquota_antiga(dezembro, em("2027-01-05T10:00:00-03:00")).unwrap();
        assert!(
            aviso.contains("20/12/2026") && aviso.contains("contabilidade") && aviso.contains("01/2027"),
            "{aviso}"
        );
        assert_eq!(
            aviso_de_aliquota_antiga(dezembro, em("2026-12-25T10:00:00-03:00")),
            None
        );
        assert_eq!(
            aviso_de_aliquota_antiga(dezembro, em("2026-12-31T23:59:59-03:00")),
            None
        );
        // 01/01 às 02:00 UTC ainda é 31/12 em Brasília: avisa em janeiro. Às 03:30 UTC já é janeiro.
        assert!(aviso_de_aliquota_antiga(Some("2027-01-01T02:00:00Z"), em("2027-01-01T00:00:00-03:00")).is_some());
        assert_eq!(
            aviso_de_aliquota_antiga(Some("2027-01-01T03:30:00Z"), em("2027-01-31T10:00:00-03:00")),
            None
        );
        assert_eq!(aviso_de_aliquota_antiga(None, em("2027-01-05T10:00:00-03:00")), None);
    }

    /// Spec 0013, R15: o aviso do `pCredSN` mudado num mês anterior ao do `dhEmi` (Brasília).
    #[test]
    fn aviso_de_pcredsn_antigo() {
        let em = |t: &str| DateTime::parse_from_rfc3339(t).unwrap();
        assert_eq!(
            super::aviso_de_pcredsn_antigo(Some("2026-12-20T12:00:00Z"), em("2027-01-05T10:00:00-03:00")).as_deref(),
            Some(
                "o percentual de crédito do ICMS no Simples foi alterado pela última vez em 20/12/2026; confira com a \
                 contabilidade se ainda vale para 01/2027"
            )
        );
        assert_eq!(
            super::aviso_de_pcredsn_antigo(Some("2027-01-01T03:30:00Z"), em("2027-01-31T10:00:00-03:00")),
            None
        );
        assert_eq!(
            super::aviso_de_pcredsn_antigo(None, em("2027-01-05T10:00:00-03:00")),
            None
        );
    }

    /// Spec 0012, R8: as linhas da revisão no Simples e no ano-teste.
    #[test]
    fn linhas_de_tributos_por_regra() {
        let valores = Valores {
            itens: Vec::new(),
            v_prod: 10_000,
            v_bc_icms: 0,
            v_icms: 0,
            v_cred_sn: 0,
            v_bc_ibs_cbs: 10_000,
            v_ibs_uf: 0,
            v_ibs_mun: 0,
            v_ibs: 50,
            v_cbs: 325,
        };
        let simples = TributacaoIbsCbs::Simples(IbsCbsSimples::efetivas(5_000, 32_500));
        assert_eq!(
            tributos(Crt::SimplesNacional, None, 0, &simples, &valores),
            [
                "ICMS: Simples Nacional, com o CSOSN de cada item",
                "IBS no Simples (0,5%): R$ 0,50",
                "CBS no Simples (3,25%): R$ 3,25",
                "PIS e COFINS: CST 49",
            ]
        );
        let ano_teste = TributacaoIbsCbs::AnoTeste2026(AliquotasIbsCbs::ano_teste_2026());
        let linhas = tributos(Crt::SimplesNacional, None, 0, &ano_teste, &valores);
        assert_eq!(linhas.len(), 5);
        assert!(linhas[1].starts_with("IBS estadual 0,1%") && linhas[3].starts_with("CBS 0,9%"));

        // Spec 0013, R21: o crédito do Simples com item 101; no Regime Normal, a base e o ICMS
        // totais; o item imune (410) fora da soma.
        let com_credito = Valores {
            v_cred_sn: 125,
            ..valores.clone()
        };
        let linhas = tributos(Crt::SimplesNacional, Some(12_500), 0, &simples, &com_credito);
        assert_eq!(linhas[1], "Crédito do ICMS no Simples (1,25%): R$ 1,25");
        let item = |v_bc_ibs_cbs| ValoresItem {
            v_prod: 5_000,
            v_bc_icms: 5_000,
            v_icms: 900,
            v_icms_op: 0,
            v_icms_dif: 0,
            v_cred_sn: 0,
            v_bc_ibs_cbs,
            v_ibs_uf: 0,
            v_ibs_mun: 0,
            v_ibs: 0,
            v_cbs: 0,
        };
        let normal = Valores {
            itens: vec![item(4_100), item(0)],
            v_bc_icms: 10_000,
            v_icms: 1_800,
            ..valores
        };
        let regular = TributacaoIbsCbs::Regular2027(AliquotasIbsCbs::regular_2027());
        let linhas = tributos(Crt::RegimeNormal, None, 1, &regular, &normal);
        assert_eq!(linhas[0], "ICMS: base R$ 100,00; valor R$ 18,00");
        assert!(linhas.contains(&"IBS e CBS: 1 item com CST 410 (imune), fora da soma".to_owned()));
        assert!(
            !linhas.iter().any(|l| l.contains("CSOSN") || l.contains("CFOP")),
            "{linhas:?}"
        );
    }

    /// Spec 0015, CA7: sem o grupo, a linha da dispensa no lugar das de IBS e CBS, sem a dos
    /// imunes; ICMS, crédito e PIS/COFINS como hoje.
    #[test]
    fn linhas_de_tributos_na_dispensa() {
        let valores = Valores {
            itens: Vec::new(),
            v_prod: 10_000,
            v_bc_icms: 0,
            v_icms: 0,
            v_cred_sn: 125,
            v_bc_ibs_cbs: 0,
            v_ibs_uf: 0,
            v_ibs_mun: 0,
            v_ibs: 0,
            v_cbs: 0,
        };
        let dispensa = TributacaoIbsCbs::DispensaSimples;
        assert_eq!(
            tributos(Crt::SimplesNacional, Some(12_500), 1, &dispensa, &valores),
            [
                "ICMS: Simples Nacional, com o CSOSN de cada item",
                "Crédito do ICMS no Simples (1,25%): R$ 1,25",
                "IBS/CBS: não informado (dispensa do Simples Nacional)",
                "PIS e COFINS: CST 49",
            ]
        );
    }

    #[test]
    fn natureza_de_1_a_60() {
        assert_eq!(natureza("  Venda  ").unwrap(), "Venda");
        assert!(natureza("").is_err());
        assert!(natureza(&"x".repeat(61)).is_err());
        assert!(natureza("Venda\ncom quebra").is_err());
    }
}
