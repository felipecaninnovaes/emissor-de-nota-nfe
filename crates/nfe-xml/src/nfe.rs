//! Montagem da NF-e mínima da Fase 0 (spec 0001, R5): leiaute 4.00 com o grupo IBS/CBS,
//! emitente do Simples Nacional (CRT 1), de 1 a 990 itens com CSOSN 102 (spec 0004), venda interna (`idDest` 1,
//! CFOP 5102), sem transporte (`modFrete` 9), um pagamento, a menção do Simples Nacional em `infCpl`
//! (spec 0007) e `infRespTec`. O `tpAmb` e o `xNome` do destinatário seguem o ambiente da nota
//! (spec 0008): em homologação, o nome do destinatário é o exigido pela SEFAZ.
//!
//! A ordem dos elementos segue `xsd/nfe-v4.00/leiauteNFe_v4.00.xsd`; o teste
//! `valida_no_xsd_oficial` confere com o `xmllint`.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use chrono::{DateTime, Datelike, FixedOffset};
use nfe_core::{
    Ambiente, AtividadeSimples, CamposChave, ChaveAcesso, ChaveInvalida, Cnpj, CodigoNumerico, Cpf, MODELO_NFE,
    NumeroNf, Serie, TP_EMIS_NORMAL, Uf, texto_tstring_valido,
};
use sha1::{Digest, Sha1};

use crate::assinatura::{Assinante, ErroAssinatura, assinar};
use crate::escrita::Xml;

pub const NS_NFE: &str = "http://www.portalfiscal.inf.br/nfe";
pub const VERSAO_NFE: &str = "4.00";

/// Nome exigido no destinatário em homologação (rejeição 598 sem ele).
pub const XNOME_HOMOLOGACAO: &str = "NF-E EMITIDA EM AMBIENTE DE HOMOLOGACAO - SEM VALOR FISCAL";

/// Menção obrigatória da ME ou EPP optante pelo Simples Nacional nas informações complementares
/// (Resolução CGSN 140/2018, art. 59, § 4º, II, "a" e "b"). A frase de crédito de ICMS (art. 60) não
/// entra: o CSOSN 102 não permite crédito.
pub const MENCAO_SIMPLES_NACIONAL: &str =
    "DOCUMENTO EMITIDO POR ME OU EPP OPTANTE PELO SIMPLES NACIONAL; NÃO GERA DIREITO A CRÉDITO FISCAL DE IPI";

#[derive(Debug, thiserror::Error)]
pub enum NfeInvalida {
    #[error("campo {0}: texto vazio, com espaço no início ou no fim, ou com caractere não aceito pelo leiaute")]
    Texto(&'static str),
    #[error("campo {campo}: esperado {esperado}")]
    Formato {
        campo: &'static str,
        esperado: &'static str,
    },
    #[error("o emitente precisa estar na UF da nota; a Fase 0 só emite venda interna")]
    UfDiferente,
    #[error("valor do item resulta em zero")]
    ValorZero,
    #[error("a nota precisa ter de 1 a {MAX_ITENS} itens; tem {0}")]
    QuantidadeDeItens(usize),
    #[error("{0} passa do máximo do leiaute")]
    ValorGrandeDemais(&'static str),
    #[error(transparent)]
    Chave(#[from] ChaveInvalida),
}

#[derive(Debug, Clone)]
pub struct Endereco {
    pub logradouro: String,
    pub numero: String,
    pub complemento: Option<String>,
    pub bairro: String,
    /// Código IBGE do município (7 dígitos).
    pub codigo_municipio: String,
    pub municipio: String,
    pub uf: Uf,
    /// 8 dígitos, sem traço.
    pub cep: String,
    /// Só dígitos (6 a 14).
    pub fone: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Emitente {
    pub cnpj: Cnpj,
    pub razao_social: String,
    pub nome_fantasia: Option<String>,
    pub endereco: Endereco,
    /// Inscrição estadual, só dígitos.
    pub ie: String,
}

#[derive(Debug, Clone)]
pub enum DocumentoDestinatario {
    Cnpj(Cnpj),
    Cpf(Cpf),
}

#[derive(Debug, Clone)]
pub struct Destinatario {
    pub documento: DocumentoDestinatario,
    /// Vai no `xNome` em Produção; em homologação o `xNome` é sempre [`XNOME_HOMOLOGACAO`].
    pub nome: String,
    pub endereco: Endereco,
    /// `indIEDest`: 1 contribuinte, 2 isento, 9 não contribuinte.
    pub ind_ie_dest: u8,
    pub ie: Option<String>,
    pub email: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub codigo: String,
    pub descricao: String,
    /// 8 dígitos.
    pub ncm: String,
    pub unidade: String,
    /// Quantidade em décimos de milésimo (1,5 = 15000).
    pub quantidade_e4: u64,
    /// Valor unitário em décimos de milésimo (12,3456 = 123456). Sai no XML com 2 a 4 casas.
    pub valor_unitario_e4: u64,
    /// `cAtivSN`: só vai no XML com a tributação do Simples ([`TributacaoIbsCbs::Simples`]).
    pub atividade_simples: AtividadeSimples,
}

/// Alíquotas do IBS e da CBS em décimos de milésimo de ponto percentual (0,9% = 9000).
#[derive(Debug, Clone)]
pub struct IbsCbs {
    /// CST do IBS/CBS (3 dígitos).
    pub cst: String,
    /// `cClassTrib` (6 dígitos).
    pub c_class_trib: String,
    pub p_ibs_uf_e4: u32,
    pub p_ibs_mun_e4: u32,
    pub p_cbs_e4: u32,
}

impl IbsCbs {
    /// Ano-teste de 2026 (LC 214/2025): CBS 0,9%, IBS estadual 0,1%, IBS municipal 0%, tributação
    /// integral (CST 000, `cClassTrib` 000001). Confirmar com a contabilidade antes do roteiro.
    pub fn ano_teste_2026() -> Self {
        Self {
            cst: "000".into(),
            c_class_trib: "000001".into(),
            p_ibs_uf_e4: 1_000,
            p_ibs_mun_e4: 0,
            p_cbs_e4: 9_000,
        }
    }
}

/// IBS e CBS do optante do Simples Nacional que recolhe pelo DAS (NT 2026.005, grupo `gTribSN`;
/// spec 0012): alíquotas efetivas em décimos de milésimo de ponto percentual (3,25% = 32500).
#[derive(Debug, Clone)]
pub struct IbsCbsSimples {
    /// CST do IBS/CBS (3 dígitos).
    pub cst: String,
    /// `cClassTrib` (6 dígitos).
    pub c_class_trib: String,
    pub p_ibs_sn_e4: u32,
    pub p_cbs_sn_e4: u32,
}

impl IbsCbsSimples {
    /// Tributação integral (CST 000, `cClassTrib` 000001) com as alíquotas efetivas do emitente.
    pub fn tributacao_integral(p_ibs_sn_e4: u32, p_cbs_sn_e4: u32) -> Self {
        Self {
            cst: "000".into(),
            c_class_trib: "000001".into(),
            p_ibs_sn_e4,
            p_cbs_sn_e4,
        }
    }
}

/// Como o IBS e a CBS vão na nota.
#[derive(Debug, Clone)]
pub enum TributacaoIbsCbs {
    /// Grupo `gIBSCBS` com as alíquotas do ano-teste (o XML da spec 0001).
    AnoTeste2026(IbsCbs),
    /// Grupo `gTribSN` com as alíquotas efetivas do Simples, e `cAtivSN` em cada item (spec 0012).
    Simples(IbsCbsSimples),
}

impl TributacaoIbsCbs {
    fn cst(&self) -> &str {
        match self {
            Self::AnoTeste2026(ib) => &ib.cst,
            Self::Simples(sn) => &sn.cst,
        }
    }

    fn c_class_trib(&self) -> &str {
        match self {
            Self::AnoTeste2026(ib) => &ib.c_class_trib,
            Self::Simples(sn) => &sn.c_class_trib,
        }
    }
}

/// Código de Segurança do Responsável Técnico, para as UFs que exigem.
#[derive(Debug, Clone)]
pub struct Csrt {
    /// `idCSRT` (2 dígitos).
    pub id: String,
    pub csrt: String,
}

#[derive(Debug, Clone)]
pub struct ResponsavelTecnico {
    pub cnpj: Cnpj,
    pub contato: String,
    pub email: String,
    pub fone: String,
    pub csrt: Option<Csrt>,
}

#[derive(Debug, Clone)]
pub struct DadosNfe {
    /// `tpAmb`; também decide o `xNome` do destinatário.
    pub ambiente: Ambiente,
    pub emitente: Emitente,
    pub destinatario: Destinatario,
    /// De 1 a [`MAX_ITENS`], na ordem do `nItem`.
    pub itens: Vec<Item>,
    pub tributacao: TributacaoIbsCbs,
    pub responsavel_tecnico: ResponsavelTecnico,
    pub natureza_operacao: String,
    pub serie: Serie,
    pub numero: NumeroNf,
    pub cnf: CodigoNumerico,
    pub emissao: DateTime<FixedOffset>,
    /// `tPag` (ex.: "01" dinheiro, "17" PIX).
    pub forma_pagamento: String,
    /// `indFinal`: true para consumidor final.
    pub consumidor_final: bool,
    /// `verProc`.
    pub versao_aplicativo: String,
}

/// NF-e montada, ainda sem assinatura.
#[derive(Debug, Clone)]
pub struct NfeGerada {
    pub chave: ChaveAcesso,
    pub xml: String,
}

impl NfeGerada {
    /// `Id` do `infNFe`.
    pub fn id(&self) -> String {
        format!("NFe{}", self.chave)
    }

    /// Assina o `infNFe` (a `Signature` entra no fim de `NFe`).
    pub fn assinar(&self, assinante: &impl Assinante) -> Result<String, ErroAssinatura> {
        assinar(&self.xml, &self.id(), assinante)
    }
}

fn centavos(v: u64) -> String {
    format!("{}.{:02}", v / 100, v % 100)
}

fn decimal_e4(v: u64) -> String {
    format!("{}.{:04}", v / 10_000, v % 10_000)
}

/// Valor com 4 casas escrito com 2 a 4: corta os zeros à direita depois da 2ª casa.
fn decimal_2_a_4_casas(v: u64) -> String {
    let mut s = decimal_e4(v);
    while s.len() - s.find('.').unwrap_or(0) > 3 && s.ends_with('0') {
        s.pop();
    }
    s
}

/// Teto de `vProd` e dos totais (`TDec_1302`: 13 dígitos inteiros e 2 decimais), em centavos.
const MAX_VALOR_CENTAVOS: u64 = 10u64.pow(15) - 1;
/// Teto de `qCom` (`TDec_1104v`: 11 dígitos inteiros), em décimos de milésimo.
const MAX_QUANTIDADE_E4: u64 = 10u64.pow(15) - 1;
/// Teto de `vUnCom` com 4 casas (`TDec_1110v`: 11 dígitos inteiros), em décimos de milésimo.
const MAX_VALOR_UNITARIO_E4: u64 = 10u64.pow(15) - 1;
/// `tPag` 90: sem pagamento.
pub const TPAG_SEM_PAGAMENTO: &str = "90";

/// `tPag` que exigem o grupo `card`: 03 cartão de crédito, 04 cartão de débito, 17 PIX dinâmico.
pub const TPAG_COM_CARTAO: &[&str] = &["03", "04", "17"];
/// Alíquota de no máximo 100% (`TDec_0302_04`), com 4 casas.
const MAX_ALIQUOTA_E4: u32 = 100 * 10_000;
/// Máximo de `det` numa NF-e (`nItem` de 1 a 990).
pub const MAX_ITENS: usize = 990;

/// Valores de um `det`, todos em centavos e arredondados no próprio item. Na tributação do
/// Simples, `v_ibs` é o `vIBSSN` e `v_cbs` o `vCBSSN`, e não há IBS estadual nem municipal (zero).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValoresItem {
    /// `vProd`, que também é o `vBC` do IBS/CBS.
    pub v_prod: u64,
    pub v_ibs_uf: u64,
    pub v_ibs_mun: u64,
    /// `vIBSUF` + `vIBSMun`, ou o `vIBSSN`.
    pub v_ibs: u64,
    /// `vCBS`, ou o `vCBSSN`.
    pub v_cbs: u64,
}

/// Valores da nota: os de cada item e os totais, que são a soma exata dos itens (spec 0004, R2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Valores {
    pub itens: Vec<ValoresItem>,
    /// Soma dos `vProd`: o `vProd` e o `vNF` do `ICMSTot` e o `vBCIBSCBS`.
    pub v_prod: u64,
    pub v_ibs_uf: u64,
    pub v_ibs_mun: u64,
    pub v_ibs: u64,
    pub v_cbs: u64,
}

/// Calcula os valores de cada item e os totais da nota, como saem no XML. Recusa alíquota acima
/// de 100%, item de valor zero e soma acima do teto do leiaute (`TDec_1302`).
pub fn calcular_valores(d: &DadosNfe) -> Result<Valores, NfeInvalida> {
    let aliquotas: &[(&'static str, u32)] = match &d.tributacao {
        TributacaoIbsCbs::AnoTeste2026(ib) => &[
            ("pIBSUF", ib.p_ibs_uf_e4),
            ("pIBSMun", ib.p_ibs_mun_e4),
            ("pCBS", ib.p_cbs_e4),
        ],
        TributacaoIbsCbs::Simples(sn) => &[("pIBSSN", sn.p_ibs_sn_e4), ("pCBSSN", sn.p_cbs_sn_e4)],
    };
    for &(campo, aliquota) in aliquotas {
        if aliquota > MAX_ALIQUOTA_E4 {
            return Err(NfeInvalida::ValorGrandeDemais(campo));
        }
    }
    let mut itens = Vec::with_capacity(d.itens.len());
    for it in &d.itens {
        let v_prod = valor_do_item(it.quantidade_e4, it.valor_unitario_e4)?;
        if v_prod == 0 {
            return Err(NfeInvalida::ValorZero);
        }
        itens.push(match &d.tributacao {
            TributacaoIbsCbs::AnoTeste2026(ib) => {
                let v_ibs_uf = aplicar_aliquota(v_prod, ib.p_ibs_uf_e4);
                let v_ibs_mun = aplicar_aliquota(v_prod, ib.p_ibs_mun_e4);
                ValoresItem {
                    v_prod,
                    v_ibs_uf,
                    v_ibs_mun,
                    v_ibs: v_ibs_uf + v_ibs_mun,
                    v_cbs: aplicar_aliquota(v_prod, ib.p_cbs_e4),
                }
            }
            TributacaoIbsCbs::Simples(sn) => ValoresItem {
                v_prod,
                v_ibs_uf: 0,
                v_ibs_mun: 0,
                v_ibs: aplicar_aliquota(v_prod, sn.p_ibs_sn_e4),
                v_cbs: aplicar_aliquota(v_prod, sn.p_cbs_sn_e4),
            },
        });
    }
    // Cada parcela é no máximo `MAX_VALOR_CENTAVOS` (< 10^15) e são no máximo 990: a soma em `u64`
    // não estoura. Os tributos não passam do `vProd`, então basta conferir o teto da soma dele.
    let soma = |f: fn(&ValoresItem) -> u64| itens.iter().map(f).sum::<u64>();
    let v_prod = soma(|v| v.v_prod);
    if v_prod > MAX_VALOR_CENTAVOS {
        return Err(NfeInvalida::ValorGrandeDemais("vNF"));
    }
    Ok(Valores {
        v_prod,
        v_ibs_uf: soma(|v| v.v_ibs_uf),
        v_ibs_mun: soma(|v| v.v_ibs_mun),
        v_ibs: soma(|v| v.v_ibs),
        v_cbs: soma(|v| v.v_cbs),
        itens,
    })
}

/// Quantidade × valor unitário, arredondado meio para cima ao centavo; em `u128`, sem estouro.
pub fn valor_do_item(quantidade_e4: u64, valor_unitario_e4: u64) -> Result<u64, NfeInvalida> {
    if quantidade_e4 > MAX_QUANTIDADE_E4 {
        return Err(NfeInvalida::ValorGrandeDemais("qCom"));
    }
    if valor_unitario_e4 > MAX_VALOR_UNITARIO_E4 {
        return Err(NfeInvalida::ValorGrandeDemais("vUnCom"));
    }
    // e4 × e4 = e8; para centavos, divide por 10^6 arredondando meio para cima.
    let v = (u128::from(quantidade_e4) * u128::from(valor_unitario_e4) + 500_000) / 1_000_000;
    match u64::try_from(v) {
        Ok(v) if v <= MAX_VALOR_CENTAVOS => Ok(v),
        _ => Err(NfeInvalida::ValorGrandeDemais("vProd")),
    }
}

/// `base * aliquota_e4 / 1_000_000`, arredondado meio para cima (centavos × % com 4 casas). Com
/// base até [`MAX_VALOR_CENTAVOS`] e alíquota até 100%, o resultado nunca passa da base.
fn aplicar_aliquota(base_centavos: u64, aliquota_e4: u32) -> u64 {
    let v = (u128::from(base_centavos) * u128::from(aliquota_e4) + 500_000) / 1_000_000;
    u64::try_from(v).unwrap_or(u64::MAX)
}

/// `hashCSRT`: Base64 do SHA-1 do CSRT concatenado com a chave de acesso.
pub fn hash_csrt(csrt: &str, chave: &ChaveAcesso) -> String {
    B64.encode(Sha1::digest(format!("{csrt}{chave}").as_bytes()))
}

fn texto(campo: &'static str, valor: &str) -> Result<(), NfeInvalida> {
    if texto_tstring_valido(valor) {
        Ok(())
    } else {
        Err(NfeInvalida::Texto(campo))
    }
}

fn digitos(campo: &'static str, valor: &str, tamanhos: &[usize], esperado: &'static str) -> Result<(), NfeInvalida> {
    if valor.chars().all(|c| c.is_ascii_digit()) && tamanhos.contains(&valor.len()) {
        Ok(())
    } else {
        Err(NfeInvalida::Formato { campo, esperado })
    }
}

fn validar_endereco(e: &Endereco) -> Result<(), NfeInvalida> {
    texto("xLgr", &e.logradouro)?;
    texto("nro", &e.numero)?;
    if let Some(c) = &e.complemento {
        texto("xCpl", c)?;
    }
    texto("xBairro", &e.bairro)?;
    digitos("cMun", &e.codigo_municipio, &[7], "7 dígitos")?;
    texto("xMun", &e.municipio)?;
    digitos("CEP", &e.cep, &[8], "8 dígitos")?;
    if let Some(f) = &e.fone {
        digitos("fone", f, &[6, 7, 8, 9, 10, 11, 12, 13, 14], "6 a 14 dígitos")?;
    }
    Ok(())
}

fn validar(d: &DadosNfe) -> Result<(), NfeInvalida> {
    texto("natOp", &d.natureza_operacao)?;
    if d.ambiente == Ambiente::Producao {
        // Em homologação o nome não vai na nota; em Produção é o `xNome` (TString de 2 a 60).
        texto("xNome do destinatário", &d.destinatario.nome)?;
        if !(2..=60).contains(&d.destinatario.nome.chars().count()) {
            return Err(NfeInvalida::Formato {
                campo: "xNome do destinatário",
                esperado: "2 a 60 caracteres",
            });
        }
    }
    texto("xNome do emitente", &d.emitente.razao_social)?;
    if let Some(f) = &d.emitente.nome_fantasia {
        texto("xFant", f)?;
    }
    validar_endereco(&d.emitente.endereco)?;
    digitos(
        "IE do emitente",
        &d.emitente.ie,
        &(2..=14).collect::<Vec<_>>(),
        "2 a 14 dígitos",
    )?;
    validar_endereco(&d.destinatario.endereco)?;
    if d.destinatario.endereco.uf != d.emitente.endereco.uf {
        return Err(NfeInvalida::UfDiferente);
    }
    if ![1, 2, 9].contains(&d.destinatario.ind_ie_dest) {
        return Err(NfeInvalida::Formato {
            campo: "indIEDest",
            esperado: "1, 2 ou 9",
        });
    }
    // Regra 696 do MOC: venda a não contribuinte (indIEDest 9) é sempre a consumidor final.
    if d.destinatario.ind_ie_dest == 9 && !d.consumidor_final {
        return Err(NfeInvalida::Formato {
            campo: "indFinal",
            esperado: "consumidor final (consumidor_final = true) quando o destinatário é não contribuinte                        (ind_ie_dest = 9); a SEFAZ rejeita com cStat 696",
        });
    }
    if let Some(ie) = &d.destinatario.ie {
        digitos(
            "IE do destinatário",
            ie,
            &(2..=14).collect::<Vec<_>>(),
            "2 a 14 dígitos",
        )?;
    }
    if let Some(email) = &d.destinatario.email {
        texto("email", email)?;
    }
    if d.itens.is_empty() || d.itens.len() > MAX_ITENS {
        return Err(NfeInvalida::QuantidadeDeItens(d.itens.len()));
    }
    for item in &d.itens {
        texto("cProd", &item.codigo)?;
        texto("xProd", &item.descricao)?;
        digitos("NCM", &item.ncm, &[8], "8 dígitos")?;
        texto("uCom", &item.unidade)?;
    }
    digitos("CST do IBS/CBS", d.tributacao.cst(), &[3], "3 dígitos")?;
    digitos("cClassTrib", d.tributacao.c_class_trib(), &[6], "6 dígitos")?;
    let rt = &d.responsavel_tecnico;
    texto("xContato", &rt.contato)?;
    texto("email do responsável técnico", &rt.email)?;
    digitos(
        "fone do responsável técnico",
        &rt.fone,
        &(6..=14).collect::<Vec<_>>(),
        "6 a 14 dígitos",
    )?;
    if let Some(c) = &rt.csrt {
        digitos("idCSRT", &c.id, &[2], "2 dígitos")?;
    }
    digitos("tPag", &d.forma_pagamento, &[2], "2 dígitos")?;
    texto("verProc", &d.versao_aplicativo)?;
    Ok(())
}

fn escrever_endereco(x: &mut Xml, grupo: &str, e: &Endereco) {
    x.abrir(grupo);
    x.campo("xLgr", &e.logradouro);
    x.campo("nro", &e.numero);
    x.opcional("xCpl", e.complemento.as_deref());
    x.campo("xBairro", &e.bairro);
    x.campo("cMun", &e.codigo_municipio);
    x.campo("xMun", &e.municipio);
    x.campo("UF", e.uf.sigla());
    x.campo("CEP", &e.cep);
    x.campo("cPais", "1058");
    x.campo("xPais", "Brasil");
    x.opcional("fone", e.fone.as_deref());
    x.fechar(grupo);
}

fn nome_do_destinatario(d: &DadosNfe) -> &str {
    match d.ambiente {
        Ambiente::Homologacao => XNOME_HOMOLOGACAO,
        Ambiente::Producao => &d.destinatario.nome,
    }
}

/// `gIBSCBS` do item, com as alíquotas do ano-teste.
fn escrever_gibscbs(x: &mut Xml, ib: &IbsCbs, v: &ValoresItem) {
    x.abrir("gIBSCBS");
    x.campo("vBC", centavos(v.v_prod));
    x.abrir("gIBSUF");
    x.campo("pIBSUF", decimal_e4(ib.p_ibs_uf_e4.into()));
    x.campo("vIBSUF", centavos(v.v_ibs_uf));
    x.fechar("gIBSUF");
    x.abrir("gIBSMun");
    x.campo("pIBSMun", decimal_e4(ib.p_ibs_mun_e4.into()));
    x.campo("vIBSMun", centavos(v.v_ibs_mun));
    x.fechar("gIBSMun");
    x.campo("vIBS", centavos(v.v_ibs));
    x.abrir("gCBS");
    x.campo("pCBS", decimal_e4(ib.p_cbs_e4.into()));
    x.campo("vCBS", centavos(v.v_cbs));
    x.fechar("gCBS");
    x.fechar("gIBSCBS");
}

/// `gTribSN` do item, com as alíquotas efetivas do Simples (sem `gIBSCBS`).
fn escrever_gtribsn(x: &mut Xml, sn: &IbsCbsSimples, v: &ValoresItem) {
    x.abrir("gTribSN");
    x.abrir("gIBSSN");
    x.campo("pIBSSN", decimal_e4(sn.p_ibs_sn_e4.into()));
    x.campo("vIBSSN", centavos(v.v_ibs));
    x.fechar("gIBSSN");
    x.abrir("gCBSSN");
    x.campo("pCBSSN", decimal_e4(sn.p_cbs_sn_e4.into()));
    x.campo("vCBSSN", centavos(v.v_cbs));
    x.fechar("gCBSSN");
    x.fechar("gTribSN");
}

/// `gIBS` e `gCBS` do `IBSCBSTot` (ano-teste).
fn escrever_totais_ibs_cbs(x: &mut Xml, valores: &Valores) {
    let zero = centavos(0);
    x.abrir("gIBS");
    x.abrir("gIBSUF");
    x.campo("vDif", &zero);
    x.campo("vDevTrib", &zero);
    x.campo("vIBSUF", centavos(valores.v_ibs_uf));
    x.fechar("gIBSUF");
    x.abrir("gIBSMun");
    x.campo("vDif", &zero);
    x.campo("vDevTrib", &zero);
    x.campo("vIBSMun", centavos(valores.v_ibs_mun));
    x.fechar("gIBSMun");
    x.campo("vIBS", centavos(valores.v_ibs));
    x.campo("vCredPres", &zero);
    x.campo("vCredPresCondSus", &zero);
    x.fechar("gIBS");
    x.abrir("gCBS");
    x.campo("vDif", &zero);
    x.campo("vDevTrib", &zero);
    x.campo("vCBS", centavos(valores.v_cbs));
    x.campo("vCredPres", &zero);
    x.campo("vCredPresCondSus", &zero);
    x.fechar("gCBS");
}

/// Monta a NF-e (sem assinatura) e calcula a chave de acesso.
pub fn gerar_nfe(d: &DadosNfe) -> Result<NfeGerada, NfeInvalida> {
    validar(d)?;
    let uf = d.emitente.endereco.uf;
    let chave = ChaveAcesso::montar(&CamposChave {
        uf,
        ano: d.emissao.year(),
        mes: d.emissao.month(),
        cnpj: &d.emitente.cnpj,
        serie: d.serie,
        numero: d.numero,
        cnf: d.cnf,
    })?;

    let valores = calcular_valores(d)?;
    let zero = centavos(0);

    let mut x = Xml::com_declaracao(8 * 1024 + 2 * 1024 * d.itens.len());
    x.abrir_com("NFe", &[("xmlns", NS_NFE)]);
    x.abrir_com("infNFe", &[("versao", VERSAO_NFE), ("Id", &format!("NFe{chave}"))]);

    x.abrir("ide");
    x.campo("cUF", uf.codigo().to_string());
    x.campo("cNF", d.cnf.to_string());
    x.campo("natOp", &d.natureza_operacao);
    x.campo("mod", MODELO_NFE.to_string());
    x.campo("serie", d.serie.to_string());
    x.campo("nNF", d.numero.to_string());
    x.campo("dhEmi", d.emissao.format("%Y-%m-%dT%H:%M:%S%:z").to_string());
    x.campo("tpNF", "1");
    x.campo("idDest", "1");
    x.campo("cMunFG", &d.emitente.endereco.codigo_municipio);
    x.campo("tpImp", "1");
    x.campo("tpEmis", TP_EMIS_NORMAL.to_string());
    x.campo("cDV", chave.dv().to_string());
    x.campo("tpAmb", d.ambiente.tp_amb());
    x.campo("finNFe", "1");
    x.campo("indFinal", if d.consumidor_final { "1" } else { "0" });
    x.campo("indPres", "1");
    x.campo("procEmi", "0");
    x.campo("verProc", &d.versao_aplicativo);
    x.fechar("ide");

    let em = &d.emitente;
    x.abrir("emit");
    x.campo("CNPJ", em.cnpj.as_str());
    x.campo("xNome", &em.razao_social);
    x.opcional("xFant", em.nome_fantasia.as_deref());
    escrever_endereco(&mut x, "enderEmit", &em.endereco);
    x.campo("IE", &em.ie);
    x.campo("CRT", "1");
    x.fechar("emit");

    let de = &d.destinatario;
    x.abrir("dest");
    match &de.documento {
        DocumentoDestinatario::Cnpj(c) => x.campo("CNPJ", c.as_str()),
        DocumentoDestinatario::Cpf(c) => x.campo("CPF", c.as_str()),
    }
    // Em homologação o nome real nunca vai para a SEFAZ.
    x.campo("xNome", nome_do_destinatario(d));
    escrever_endereco(&mut x, "enderDest", &de.endereco);
    x.campo("indIEDest", de.ind_ie_dest.to_string());
    x.opcional("IE", de.ie.as_deref());
    x.opcional("email", de.email.as_deref());
    x.fechar("dest");

    for (n, (it, v)) in d.itens.iter().zip(&valores.itens).enumerate() {
        x.abrir_com("det", &[("nItem", &(n + 1).to_string())]);
        x.abrir("prod");
        x.campo("cProd", &it.codigo);
        x.campo("cEAN", "SEM GTIN");
        x.campo("xProd", &it.descricao);
        x.campo("NCM", &it.ncm);
        x.campo("CFOP", "5102");
        x.campo("uCom", &it.unidade);
        x.campo("qCom", decimal_e4(it.quantidade_e4));
        x.campo("vUnCom", decimal_2_a_4_casas(it.valor_unitario_e4));
        x.campo("vProd", centavos(v.v_prod));
        x.campo("cEANTrib", "SEM GTIN");
        x.campo("uTrib", &it.unidade);
        x.campo("qTrib", decimal_e4(it.quantidade_e4));
        x.campo("vUnTrib", decimal_2_a_4_casas(it.valor_unitario_e4));
        x.campo("indTot", "1");
        // Só com o grupo do Simples: as notas de 2026 continuam sem a tag (spec 0012, invariantes).
        if matches!(d.tributacao, TributacaoIbsCbs::Simples(_)) {
            x.campo("cAtivSN", it.atividade_simples.codigo());
        }
        x.fechar("prod");

        x.abrir("imposto");
        x.abrir("ICMS");
        x.abrir("ICMSSN102");
        x.campo("orig", "0");
        x.campo("CSOSN", "102");
        x.fechar("ICMSSN102");
        x.fechar("ICMS");
        // Simples Nacional: PIS e COFINS recolhidos no DAS, sem incidência própria na nota (CST 49).
        x.abrir("PIS");
        x.abrir("PISOutr");
        x.campo("CST", "49");
        x.campo("vBC", &zero);
        x.campo("pPIS", &zero);
        x.campo("vPIS", &zero);
        x.fechar("PISOutr");
        x.fechar("PIS");
        x.abrir("COFINS");
        x.abrir("COFINSOutr");
        x.campo("CST", "49");
        x.campo("vBC", &zero);
        x.campo("pCOFINS", &zero);
        x.campo("vCOFINS", &zero);
        x.fechar("COFINSOutr");
        x.fechar("COFINS");
        x.abrir("IBSCBS");
        x.campo("CST", d.tributacao.cst());
        x.campo("cClassTrib", d.tributacao.c_class_trib());
        match &d.tributacao {
            TributacaoIbsCbs::AnoTeste2026(ib) => escrever_gibscbs(&mut x, ib, v),
            TributacaoIbsCbs::Simples(sn) => escrever_gtribsn(&mut x, sn, v),
        }
        x.fechar("IBSCBS");
        x.fechar("imposto");
        x.fechar("det");
    }

    x.abrir("total");
    x.abrir("ICMSTot");
    for campo in [
        "vBC",
        "vICMS",
        "vICMSDeson",
        "vFCP",
        "vBCST",
        "vST",
        "vFCPST",
        "vFCPSTRet",
    ] {
        x.campo(campo, &zero);
    }
    x.campo("vProd", centavos(valores.v_prod));
    for campo in [
        "vFrete",
        "vSeg",
        "vDesc",
        "vII",
        "vIPI",
        "vIPIDevol",
        "vPIS",
        "vCOFINS",
        "vOutro",
    ] {
        x.campo(campo, &zero);
    }
    // Em 2026 o IBS e a CBS são informativos e não somam ao vNF.
    x.campo("vNF", centavos(valores.v_prod));
    x.fechar("ICMSTot");
    x.abrir("IBSCBSTot");
    x.campo("vBCIBSCBS", centavos(valores.v_prod));
    match &d.tributacao {
        TributacaoIbsCbs::AnoTeste2026(_) => escrever_totais_ibs_cbs(&mut x, &valores),
        // Só o total do Simples, soma dos itens (rejeições 1275, 1276, 1277 e 1284).
        TributacaoIbsCbs::Simples(_) => {
            x.abrir("gTribSN");
            x.campo("vIBSSN", centavos(valores.v_ibs));
            x.campo("vCBSSN", centavos(valores.v_cbs));
            x.fechar("gTribSN");
        }
    }
    x.fechar("IBSCBSTot");
    x.fechar("total");

    x.abrir("transp");
    x.campo("modFrete", "9");
    x.fechar("transp");

    x.abrir("pag");
    x.abrir("detPag");
    // "Sem pagamento" (90) não tem forma nem valor: a SEFAZ exige `vPag` zero e não há `indPag`.
    let sem_pagamento = d.forma_pagamento == TPAG_SEM_PAGAMENTO;
    if !sem_pagamento {
        x.campo("indPag", "0");
    }
    x.campo("tPag", &d.forma_pagamento);
    x.campo("vPag", centavos(if sem_pagamento { 0 } else { valores.v_prod }));
    // Cartão de crédito, de débito e PIX exigem o grupo `card` (rejeição 391). Sem integração com
    // a automação da empresa (POS avulso, PIX recebido fora do sistema), basta `tpIntegra` 2.
    if TPAG_COM_CARTAO.contains(&d.forma_pagamento.as_str()) {
        x.abrir("card");
        x.campo("tpIntegra", "2");
        x.fechar("card");
    }
    x.fechar("detPag");
    x.fechar("pag");

    // Só CRT 1 nesta fase: toda nota leva a menção do Simples Nacional (spec 0007, R10).
    x.abrir("infAdic");
    x.campo("infCpl", MENCAO_SIMPLES_NACIONAL);
    x.fechar("infAdic");

    let rt = &d.responsavel_tecnico;
    x.abrir("infRespTec");
    x.campo("CNPJ", rt.cnpj.as_str());
    x.campo("xContato", &rt.contato);
    x.campo("email", &rt.email);
    x.campo("fone", &rt.fone);
    if let Some(c) = &rt.csrt {
        x.campo("idCSRT", &c.id);
        x.campo("hashCSRT", hash_csrt(&c.csrt, &chave));
    }
    x.fechar("infRespTec");

    x.fechar("infNFe");
    x.fechar("NFe");
    Ok(NfeGerada { chave, xml: x.0 })
}

/// Dados de exemplo, sem nenhum dado real, para testes e para a CLI simulada.
#[doc(hidden)]
pub fn dados_de_exemplo() -> DadosNfe {
    let endereco = |bairro: &str| Endereco {
        logradouro: "Rua de Teste".into(),
        numero: "100".into(),
        complemento: None,
        bairro: bairro.into(),
        codigo_municipio: "3550308".into(),
        municipio: "Sao Paulo".into(),
        uf: Uf::Sp,
        cep: "01001000".into(),
        fone: Some("1130000000".into()),
    };
    DadosNfe {
        ambiente: nfe_core::Ambiente::Homologacao,
        emitente: Emitente {
            cnpj: Cnpj::parse("11222333000181").expect("CNPJ de exemplo"),
            razao_social: "Empresa de Teste Ltda".into(),
            nome_fantasia: None,
            endereco: endereco("Centro"),
            ie: "111111111119".into(),
        },
        destinatario: Destinatario {
            documento: DocumentoDestinatario::Cnpj(Cnpj::parse("12ABC34501DE35").expect("CNPJ de exemplo")),
            nome: "Cliente de Teste".into(),
            endereco: endereco("Se"),
            ind_ie_dest: 9,
            ie: None,
            email: None,
        },
        itens: vec![Item {
            codigo: "001".into(),
            descricao: "Produto de teste".into(),
            ncm: "61091000".into(),
            unidade: "UN".into(),
            quantidade_e4: 20_000,
            valor_unitario_e4: 500_000,
            atividade_simples: AtividadeSimples::Revenda,
        }],
        tributacao: TributacaoIbsCbs::AnoTeste2026(IbsCbs::ano_teste_2026()),
        responsavel_tecnico: ResponsavelTecnico {
            cnpj: Cnpj::parse("11222333000181").expect("CNPJ de exemplo"),
            contato: "Responsavel de Teste".into(),
            email: "teste@example.com".into(),
            fone: "1130000000".into(),
            csrt: None,
        },
        natureza_operacao: "Venda de mercadoria".into(),
        serie: Serie::new(1).expect("série"),
        numero: NumeroNf::new(123).expect("número"),
        cnf: CodigoNumerico::new(12_345_678).expect("cNF"),
        emissao: DateTime::parse_from_rfc3339("2026-12-01T10:00:00-03:00").expect("data"),
        forma_pagamento: "01".into(),
        consumidor_final: true,
        versao_aplicativo: "nfe-poc 0.1.0".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xsd::{Esquema, ValidadorXsd, Xmllint};
    use nfe_cert::CertificadoA1;

    const PFX: &[u8] = include_bytes!("../../nfe-cert/tests/fixtures/teste-ecnpj-aes.pfx");

    fn certificado() -> CertificadoA1 {
        CertificadoA1::carregar(PFX, "1234").unwrap()
    }

    #[test]
    fn nao_contribuinte_exige_consumidor_final() {
        let mut d = dados_de_exemplo();
        assert!(gerar_nfe(&d).unwrap().xml.contains("<indFinal>1</indFinal>"));
        d.consumidor_final = false;
        assert!(matches!(
            gerar_nfe(&d),
            Err(NfeInvalida::Formato { campo: "indFinal", .. })
        ));
        d.destinatario.ind_ie_dest = 1;
        d.destinatario.ie = Some("111111111119".into());
        assert!(gerar_nfe(&d).unwrap().xml.contains("<indFinal>0</indFinal>"));
    }

    #[test]
    fn valores_extremos_viram_erro_e_nao_estouro() {
        let mut d = dados_de_exemplo();
        d.itens[0].quantidade_e4 = u64::MAX;
        assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::ValorGrandeDemais("qCom"))));
        let mut d = dados_de_exemplo();
        d.itens[0].valor_unitario_e4 = u64::MAX;
        assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::ValorGrandeDemais("vUnCom"))));
        // Os dois no limite: o produto passa de 13 dígitos inteiros.
        let mut d = dados_de_exemplo();
        d.itens[0].quantidade_e4 = MAX_QUANTIDADE_E4;
        d.itens[0].valor_unitario_e4 = MAX_VALOR_UNITARIO_E4;
        assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::ValorGrandeDemais("vProd"))));
        let mut d = dados_de_exemplo();
        ano_teste(&mut d).p_cbs_e4 = u32::MAX;
        assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::ValorGrandeDemais("pCBS"))));
        let mut d = simples(MAX_ALIQUOTA_E4 + 1, 0);
        assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::ValorGrandeDemais("pIBSSN"))));
        d.tributacao = TributacaoIbsCbs::Simples(IbsCbsSimples::tributacao_integral(0, MAX_ALIQUOTA_E4 + 1));
        assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::ValorGrandeDemais("pCBSSN"))));
        // Maior valor aceito: 9.999.999.999.999,99 com alíquota de 100%.
        assert_eq!(
            valor_do_item(10_000, MAX_VALOR_CENTAVOS / 100 * 100).unwrap(),
            MAX_VALOR_CENTAVOS / 100
        );
        assert_eq!(
            aplicar_aliquota(MAX_VALOR_CENTAVOS, MAX_ALIQUOTA_E4),
            MAX_VALOR_CENTAVOS
        );
    }

    /// Grupo `infAdic` que a spec 0007 (R10) acrescentou depois de `pag`.
    fn info_adicional() -> String {
        format!("<infAdic><infCpl>{MENCAO_SIMPLES_NACIONAL}</infCpl></infAdic>")
    }

    #[test]
    fn xml_da_fase_0_nao_muda() {
        // Gerado antes do preço com 4 casas: o XML de um mesmo `DadosNfe` não muda (spec 0003), a
        // não ser pelo `infAdic` da spec 0007, que entra entre `pag` e `infRespTec`.
        // O arquivo termina com uma quebra de linha (hook `end-of-file-fixer`), que o XML não tem.
        let esperado = include_str!("../tests/fixtures/nfe-fase0.xml");
        let esperado = esperado.strip_suffix('\n').unwrap_or(esperado);
        let xml = gerar_nfe(&dados_de_exemplo()).unwrap().xml;
        let grupo = format!("</pag>{}<infRespTec>", info_adicional());
        assert_eq!(xml.matches(&grupo).count(), 1, "{xml}");
        assert_eq!(xml.replacen(&info_adicional(), "", 1), esperado);
    }

    /// Spec 0007, CA9: emitente do Simples Nacional sai com a menção legal em `infCpl`.
    #[test]
    fn mencao_do_simples_em_infcpl() {
        assert_eq!(
            MENCAO_SIMPLES_NACIONAL,
            "DOCUMENTO EMITIDO POR ME OU EPP OPTANTE PELO SIMPLES NACIONAL; NÃO GERA DIREITO A CRÉDITO FISCAL DE IPI"
        );
        let xml = gerar_nfe(&dados_de_exemplo()).unwrap().xml;
        assert!(xml.contains("<CRT>1</CRT>"));
        assert!(xml.contains(&info_adicional()), "{xml}");
        // Vale para qualquer quantidade de itens e forma de pagamento.
        let mut d = com_itens(3);
        d.forma_pagamento = TPAG_SEM_PAGAMENTO.into();
        assert!(gerar_nfe(&d).unwrap().xml.contains(&info_adicional()));
    }

    #[test]
    fn preco_unitario_com_ate_4_casas() {
        let mut d = dados_de_exemplo();
        // 3 × 12,3456 = 37,0368 → 37,04.
        d.itens[0].quantidade_e4 = 30_000;
        d.itens[0].valor_unitario_e4 = 123_456;
        let xml = gerar_nfe(&d).unwrap().xml;
        assert!(xml.contains("<vUnCom>12.3456</vUnCom>"));
        assert!(xml.contains("<vUnTrib>12.3456</vUnTrib>"));
        assert!(xml.contains("<vProd>37.04</vProd>"));
        // 1 × 0,125 = 0,125 → 0,13 (meio para cima); 3ª casa sem zero à direita.
        d.itens[0].quantidade_e4 = 10_000;
        d.itens[0].valor_unitario_e4 = 1_250;
        let xml = gerar_nfe(&d).unwrap().xml;
        assert!(xml.contains("<vUnCom>0.125</vUnCom>"));
        assert!(xml.contains("<vProd>0.13</vProd>"));
        // Zeros depois da 2ª casa são cortados.
        d.itens[0].valor_unitario_e4 = 105_000;
        assert!(gerar_nfe(&d).unwrap().xml.contains("<vUnCom>10.50</vUnCom>"));
    }

    #[test]
    fn sem_pagamento_tem_vpag_zero() {
        let mut d = dados_de_exemplo();
        d.forma_pagamento = TPAG_SEM_PAGAMENTO.into();
        let xml = gerar_nfe(&d).unwrap().xml;
        assert!(
            xml.contains("<detPag><tPag>90</tPag><vPag>0.00</vPag></detPag>"),
            "{xml}"
        );
        assert!(xml.contains("<vNF>100.00</vNF>"));
        // As outras formas seguem com o valor da nota.
        d.forma_pagamento = "01".into();
        assert!(
            gerar_nfe(&d)
                .unwrap()
                .xml
                .contains("<detPag><indPag>0</indPag><tPag>01</tPag><vPag>100.00</vPag></detPag>")
        );
    }

    /// Cartão de crédito (03), de débito (04) e PIX (17) exigem o grupo `card` (rejeição 391); sem
    /// integração com a automação da empresa, `tpIntegra` 2 basta. Dinheiro e boleto não têm.
    #[test]
    fn cartao_e_pix_tem_o_grupo_card() {
        let mut d = dados_de_exemplo();
        for tpag in ["03", "04", "17"] {
            d.forma_pagamento = tpag.into();
            let xml = gerar_nfe(&d).unwrap().xml;
            assert!(
                xml.contains(&format!(
                    "<detPag><indPag>0</indPag><tPag>{tpag}</tPag><vPag>100.00</vPag><card><tpIntegra>2</tpIntegra></card></detPag>"
                )),
                "{tpag}: {xml}"
            );
        }
        for tpag in ["01", "15", "90"] {
            d.forma_pagamento = tpag.into();
            assert!(!gerar_nfe(&d).unwrap().xml.contains("<card>"), "{tpag}");
        }
    }

    fn item(codigo: &str, quantidade_e4: u64, valor_unitario_e4: u64) -> Item {
        Item {
            codigo: codigo.into(),
            descricao: format!("Produto {codigo}"),
            ncm: "61091000".into(),
            unidade: "UN".into(),
            quantidade_e4,
            valor_unitario_e4,
            atividade_simples: AtividadeSimples::Revenda,
        }
    }

    /// As alíquotas do ano-teste de `d` (que tem de estar nele).
    fn ano_teste(d: &mut DadosNfe) -> &mut IbsCbs {
        match &mut d.tributacao {
            TributacaoIbsCbs::AnoTeste2026(ib) => ib,
            TributacaoIbsCbs::Simples(_) => panic!("nota com o Simples"),
        }
    }

    /// Nota de exemplo com o grupo do Simples, em 2027.
    fn simples(p_ibs_sn_e4: u32, p_cbs_sn_e4: u32) -> DadosNfe {
        let mut d = dados_de_exemplo();
        d.emissao = DateTime::parse_from_rfc3339("2027-01-05T10:00:00-03:00").expect("data");
        d.tributacao = TributacaoIbsCbs::Simples(IbsCbsSimples::tributacao_integral(p_ibs_sn_e4, p_cbs_sn_e4));
        d
    }

    /// Nota com `n` itens de 1 × R$ 1,00 (códigos 1 a n).
    fn com_itens(n: usize) -> DadosNfe {
        let mut d = dados_de_exemplo();
        d.itens = (1..=n).map(|i| item(&i.to_string(), 10_000, 10_000)).collect();
        d
    }

    #[test]
    fn recusa_zero_ou_991_itens() {
        for n in [0, MAX_ITENS + 1] {
            assert!(
                matches!(gerar_nfe(&com_itens(n)), Err(NfeInvalida::QuantidadeDeItens(q)) if q == n),
                "{n}"
            );
        }
        let nfe = gerar_nfe(&com_itens(MAX_ITENS)).unwrap();
        assert_eq!(nfe.xml.matches("<det nItem=").count(), MAX_ITENS);
        assert!(nfe.xml.contains(r#"<det nItem="990">"#));
        assert!(nfe.xml.contains("<vNF>990.00</vNF>"));
    }

    #[test]
    fn um_det_por_item_na_ordem() {
        let mut d = dados_de_exemplo();
        d.itens = vec![
            item("C", 10_000, 10_000),
            item("A", 20_000, 10_000),
            item("B", 30_000, 10_000),
        ];
        let xml = gerar_nfe(&d).unwrap().xml;
        let posicoes: Vec<usize> = [
            r#"<det nItem="1"><prod><cProd>C</cProd>"#,
            r#"<det nItem="2"><prod><cProd>A</cProd>"#,
            r#"<det nItem="3"><prod><cProd>B</cProd>"#,
        ]
        .iter()
        .map(|t| xml.find(t).unwrap_or_else(|| panic!("{t} ausente: {xml}")))
        .collect();
        assert!(posicoes.windows(2).all(|p| p[0] < p[1]));
        assert!(!xml.contains(r#"<det nItem="4">"#));
        assert!(xml.contains("<vNF>6.00</vNF>"));
    }

    /// Três itens de R$ 0,33: a CBS (0,9%) de cada um arredonda para R$ 0,00, e sobre o total de
    /// R$ 0,99 daria R$ 0,01. O total é a soma dos itens (spec 0004, CA5).
    #[test]
    fn totais_sao_soma_dos_itens() {
        let mut d = dados_de_exemplo();
        ano_teste(&mut d).p_ibs_mun_e4 = 5_000;
        d.itens = vec![
            item("1", 10_000, 3_300),
            item("2", 10_000, 3_300),
            item("3", 10_000, 3_300),
        ];
        let v = calcular_valores(&d).unwrap();
        assert_eq!(v.itens.len(), 3);
        assert!(v.itens.iter().all(|i| i.v_prod == 33 && i.v_cbs == 0));
        assert_eq!(aplicar_aliquota(99, ano_teste(&mut d).p_cbs_e4), 1);
        assert_eq!(v.v_prod, 99);
        assert_eq!(v.v_cbs, 0);
        assert_eq!(v.v_ibs_uf, v.itens.iter().map(|i| i.v_ibs_uf).sum::<u64>());
        assert_eq!(v.v_ibs_mun, v.itens.iter().map(|i| i.v_ibs_mun).sum::<u64>());
        assert_eq!(v.v_ibs, v.v_ibs_uf + v.v_ibs_mun);

        let xml = gerar_nfe(&d).unwrap().xml;
        let total = &xml[xml.find("<total>").unwrap()..];
        assert!(total.contains("<vProd>0.99</vProd>"));
        assert!(total.contains("<vNF>0.99</vNF>"));
        assert!(total.contains("<vBCIBSCBS>0.99</vBCIBSCBS>"));
        assert!(total.contains("<vCBS>0.00</vCBS>"));
        assert!(total.contains(&format!("<vIBSUF>{}</vIBSUF>", centavos(v.v_ibs_uf))));
        assert!(total.contains(&format!("<vIBSMun>{}</vIBSMun>", centavos(v.v_ibs_mun))));
        assert!(total.contains(&format!("<vIBS>{}</vIBS>", centavos(v.v_ibs))));
        assert!(xml.contains("<vPag>0.99</vPag>"));
    }

    #[test]
    fn soma_acima_do_teto_recusada() {
        // 100 × 99.999.999.999,99 = 9.999.999.999.999,00 num item só: cabe no teto.
        let mut d = dados_de_exemplo();
        d.itens = vec![item("1", 1_000_000, 999_999_999_999_900)];
        assert_eq!(calcular_valores(&d).unwrap().v_prod, 999_999_999_999_900);
        // Mais R$ 1,00 passa de 13 dígitos inteiros.
        d.itens.push(item("2", 10_000, 10_000));
        assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::ValorGrandeDemais("vNF"))));
    }

    #[test]
    fn item_de_valor_zero_recusado() {
        let mut d = com_itens(2);
        d.itens[1].quantidade_e4 = 1;
        d.itens[1].valor_unitario_e4 = 1;
        assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::ValorZero)));
    }

    #[test]
    fn decimal_de_2_a_4_casas() {
        assert_eq!(decimal_2_a_4_casas(0), "0.00");
        assert_eq!(decimal_2_a_4_casas(10_000), "1.00");
        assert_eq!(decimal_2_a_4_casas(10_100), "1.01");
        assert_eq!(decimal_2_a_4_casas(10_010), "1.001");
        assert_eq!(decimal_2_a_4_casas(10_001), "1.0001");
    }

    #[test]
    fn xnome_homologacao() {
        let nfe = gerar_nfe(&dados_de_exemplo()).unwrap();
        assert!(nfe.xml.contains(&format!("<xNome>{XNOME_HOMOLOGACAO}</xNome>")));
        assert!(!nfe.xml.contains("Cliente de Teste"));
        assert!(nfe.xml.contains("<tpAmb>2</tpAmb>"));
    }

    /// Spec 0008, R7: em Produção, `tpAmb` 1 e o nome cadastrado do destinatário; a chave não
    /// depende do ambiente.
    #[test]
    fn producao_tpamb_1_e_xnome_real() {
        let mut d = dados_de_exemplo();
        let homologacao = gerar_nfe(&d).unwrap();
        d.ambiente = Ambiente::Producao;
        let nfe = gerar_nfe(&d).unwrap();
        assert!(nfe.xml.contains("<tpAmb>1</tpAmb>"));
        assert!(!nfe.xml.contains("<tpAmb>2</tpAmb>"));
        assert!(nfe.xml.contains("<xNome>Cliente de Teste</xNome>"));
        assert!(!nfe.xml.contains(XNOME_HOMOLOGACAO));
        assert_eq!(nfe.chave, homologacao.chave);
        // Fora o `tpAmb` e o `xNome` do destinatário, o XML é o mesmo.
        let normalizado = nfe.xml.replace("<tpAmb>1</tpAmb>", "<tpAmb>2</tpAmb>").replace(
            "<xNome>Cliente de Teste</xNome>",
            &format!("<xNome>{XNOME_HOMOLOGACAO}</xNome>"),
        );
        assert_eq!(normalizado, homologacao.xml);
    }

    #[test]
    fn destinatario_sem_nome_recusado_em_producao() {
        for nome in ["", " Cliente", "X", &"N".repeat(61)] {
            let mut d = dados_de_exemplo();
            d.destinatario.nome = nome.to_owned();
            assert!(gerar_nfe(&d).is_ok(), "homologação ignora o nome {nome:?}");
            d.ambiente = Ambiente::Producao;
            assert!(
                matches!(
                    gerar_nfe(&d),
                    Err(NfeInvalida::Texto("xNome do destinatário"))
                        | Err(NfeInvalida::Formato {
                            campo: "xNome do destinatário",
                            ..
                        })
                ),
                "{nome:?}"
            );
        }
        let mut d = dados_de_exemplo();
        d.ambiente = Ambiente::Producao;
        d.destinatario.nome = "N".repeat(60);
        assert!(gerar_nfe(&d).is_ok());
    }

    #[test]
    fn contem_ibscbs() {
        let nfe = gerar_nfe(&dados_de_exemplo()).unwrap();
        // 2 × 50,00 = 100,00; IBS UF 0,1% = 0,10; IBS municipal 0; CBS 0,9% = 0,90.
        assert!(nfe.xml.contains(concat!(
            "<IBSCBS><CST>000</CST><cClassTrib>000001</cClassTrib><gIBSCBS><vBC>100.00</vBC>",
            "<gIBSUF><pIBSUF>0.1000</pIBSUF><vIBSUF>0.10</vIBSUF></gIBSUF>",
            "<gIBSMun><pIBSMun>0.0000</pIBSMun><vIBSMun>0.00</vIBSMun></gIBSMun><vIBS>0.10</vIBS>",
            "<gCBS><pCBS>0.9000</pCBS><vCBS>0.90</vCBS></gCBS></gIBSCBS></IBSCBS>"
        )));
        assert!(nfe.xml.contains("<IBSCBSTot><vBCIBSCBS>100.00</vBCIBSCBS>"));
        assert!(nfe.xml.contains("<vNF>100.00</vNF>"));
    }

    /// Spec 0012, CA4: item de R$ 100,00 com IBS 0,5% e CBS 3,25% no Simples.
    #[test]
    fn simples_2027_item() {
        let xml = gerar_nfe(&simples(5_000, 32_500)).unwrap().xml;
        assert!(
            xml.contains("<vUnTrib>50.00</vUnTrib><indTot>1</indTot><cAtivSN>01</cAtivSN></prod>"),
            "{xml}"
        );
        assert!(
            xml.contains(concat!(
                "<IBSCBS><CST>000</CST><cClassTrib>000001</cClassTrib><gTribSN>",
                "<gIBSSN><pIBSSN>0.5000</pIBSSN><vIBSSN>0.50</vIBSSN></gIBSSN>",
                "<gCBSSN><pCBSSN>3.2500</pCBSSN><vCBSSN>3.25</vCBSSN></gCBSSN></gTribSN></IBSCBS>"
            )),
            "{xml}"
        );
        assert!(!xml.contains("<gIBSCBS>"));
        assert!(xml.contains("<IE>111111111119</IE><CRT>1</CRT></emit>"));
        assert!(!xml.contains("tpRegimeIBSCBS"));
        // ICMS, PIS e COFINS como em 2026.
        assert!(xml.contains("<CSOSN>102</CSOSN>"));
        assert!(xml.contains("<PISOutr><CST>49</CST>"));
        assert!(xml.contains("<COFINSOutr><CST>49</CST>"));
        // O código do produto vai como está.
        let mut d = simples(5_000, 32_500);
        d.itens[0].atividade_simples = AtividadeSimples::NaoTributavel;
        assert!(gerar_nfe(&d).unwrap().xml.contains("<cAtivSN>90</cAtivSN>"));
        // Sem o Simples, não há `cAtivSN`.
        assert!(!gerar_nfe(&dados_de_exemplo()).unwrap().xml.contains("cAtivSN"));
    }

    /// Spec 0012, CA5: o valor é arredondado no item e o total é a soma dos itens.
    #[test]
    fn simples_2027_arredonda_por_item() {
        let mut d = simples(0, 10_000);
        d.itens = vec![
            item("1", 10_000, 3_300),
            item("2", 10_000, 3_300),
            item("3", 10_000, 3_300),
        ];
        let v = calcular_valores(&d).unwrap();
        assert!(
            v.itens
                .iter()
                .all(|i| i.v_cbs == 0 && i.v_ibs_uf == 0 && i.v_ibs_mun == 0)
        );
        assert_eq!(v.v_cbs, 0);
        let xml = gerar_nfe(&d).unwrap().xml;
        assert_eq!(xml.matches("<vCBSSN>0.00</vCBSSN>").count(), 4, "{xml}");

        let mut d = simples(5_000, 32_500);
        d.itens = vec![
            item("1", 10_000, 100_000),
            item("2", 10_000, 200_000),
            item("3", 10_000, 305_500),
        ];
        let v = calcular_valores(&d).unwrap();
        // 0,05 + 0,10 + 0,15 (0,15275) e 0,33 (0,325) + 0,65 + 0,99 (0,992875).
        assert_eq!(v.itens.iter().map(|i| i.v_ibs).collect::<Vec<_>>(), [5, 10, 15]);
        assert_eq!(v.itens.iter().map(|i| i.v_cbs).collect::<Vec<_>>(), [33, 65, 99]);
        let xml = gerar_nfe(&d).unwrap().xml;
        let total = &xml[xml.find("<total>").unwrap()..];
        assert!(total.contains("<vNF>60.55</vNF>"));
        assert!(
            total.contains("<gTribSN><vIBSSN>0.30</vIBSSN><vCBSSN>1.97</vCBSSN></gTribSN>"),
            "{total}"
        );
    }

    /// Spec 0012, CA6: `IBSCBSTot` só com a base e o total do Simples.
    #[test]
    fn simples_2027_totais() {
        let xml = gerar_nfe(&simples(5_000, 32_500)).unwrap().xml;
        assert!(
            xml.contains(concat!(
                "<IBSCBSTot><vBCIBSCBS>100.00</vBCIBSCBS>",
                "<gTribSN><vIBSSN>0.50</vIBSSN><vCBSSN>3.25</vCBSSN></gTribSN></IBSCBSTot>"
            )),
            "{xml}"
        );
        assert!(!xml.contains("<gIBS>") && !xml.contains("<gCBS>"));
        assert!(xml.contains("<vNF>100.00</vNF>"));
    }

    #[test]
    fn chave_e_ids_conferem() {
        let nfe = gerar_nfe(&dados_de_exemplo()).unwrap();
        assert_eq!(nfe.chave.as_str(), "35261211222333000181550010000001231123456780");
        assert!(
            nfe.xml
                .contains(r#"<infNFe versao="4.00" Id="NFe35261211222333000181550010000001231123456780">"#)
        );
        assert!(nfe.xml.contains("<cNF>12345678</cNF>"));
        assert!(nfe.xml.contains("<cDV>0</cDV>"));
    }

    #[test]
    fn escapa_texto_do_usuario() {
        let mut d = dados_de_exemplo();
        d.itens[0].descricao = "Parafuso <M8> & porca".into();
        let nfe = gerar_nfe(&d).unwrap();
        assert!(nfe.xml.contains("<xProd>Parafuso &lt;M8&gt; &amp; porca</xProd>"));
    }

    #[test]
    fn recusa_texto_fora_do_leiaute() {
        let mut d = dados_de_exemplo();
        d.natureza_operacao = "Venda\ncom quebra".into();
        assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::Texto("natOp"))));
    }

    #[test]
    fn hash_csrt_e_base64_do_sha1_de_csrt_mais_chave() {
        let chave = ChaveAcesso::parse("35261211222333000181550010000001231123456780").unwrap();
        // Calculado à parte: base64(sha1("G8063VRTNDMO886SFNK5LDUDEI24XJ22YIPO" + chave)).
        assert_eq!(
            hash_csrt("G8063VRTNDMO886SFNK5LDUDEI24XJ22YIPO", &chave),
            "8Q1IWzhIBWTsc8rceaRYGn8HoSk="
        );
    }

    #[test]
    fn assinatura_da_nfe_confere() {
        let nfe = gerar_nfe(&dados_de_exemplo()).unwrap();
        let assinado = nfe.assinar(&certificado()).unwrap();
        assert!(assinado.contains("</infNFe><Signature xmlns=\"http://www.w3.org/2000/09/xmldsig#\">"));
        assert!(assinado.ends_with("</Signature></NFe>"));
        crate::verificar(&assinado).unwrap();
    }

    #[test]
    #[ignore = "requer xmllint no PATH"]
    fn valida_no_xsd_oficial() {
        let mut d = dados_de_exemplo();
        d.responsavel_tecnico.csrt = Some(Csrt {
            id: "01".into(),
            csrt: "G8063VRTNDMO886SFNK5LDUDEI24XJ22YIPO".into(),
        });
        let mut quatro_casas = dados_de_exemplo();
        quatro_casas.itens[0].valor_unitario_e4 = 123_456;
        let mut sem_pagamento = dados_de_exemplo();
        sem_pagamento.forma_pagamento = TPAG_SEM_PAGAMENTO.into();
        let mut pix = dados_de_exemplo();
        pix.forma_pagamento = "17".into();
        let mut tres = dados_de_exemplo();
        tres.itens = vec![
            item("1", 10_000, 3_300),
            item("2", 25_000, 123_456),
            item("3", 1, 990_000),
        ];
        for dados in [
            dados_de_exemplo(),
            d,
            quatro_casas,
            sem_pagamento,
            pix,
            tres,
            com_itens(MAX_ITENS),
        ] {
            let assinado = gerar_nfe(&dados).unwrap().assinar(&certificado()).unwrap();
            Xmllint::padrao().validar(&assinado, Esquema::NFe).unwrap();
        }
    }

    /// Spec 0012, CA4 e CA6: o grupo do Simples valida no XSD do PL_010h.
    #[test]
    #[ignore = "requer xmllint no PATH"]
    fn valida_no_xsd_oficial_simples_2027() {
        let mut producao = simples(5_000, 32_500);
        producao.ambiente = Ambiente::Producao;
        let mut atividades = simples(0, 0);
        atividades.itens = AtividadeSimples::TODAS
            .iter()
            .enumerate()
            .map(|(i, a)| Item {
                atividade_simples: *a,
                ..item(&i.to_string(), 10_000, 10_000)
            })
            .collect();
        let mut tres = simples(5_000, 32_500);
        tres.itens = vec![
            item("1", 10_000, 100_000),
            item("2", 10_000, 200_000),
            item("3", 10_000, 305_500),
        ];
        let mut muitos = com_itens(MAX_ITENS);
        muitos.tributacao = simples(1_000_000, 1_000_000).tributacao;
        for dados in [simples(5_000, 32_500), producao, atividades, tres, muitos] {
            let assinado = gerar_nfe(&dados).unwrap().assinar(&certificado()).unwrap();
            Xmllint::padrao().validar(&assinado, Esquema::NFe).unwrap();
        }
    }
}
