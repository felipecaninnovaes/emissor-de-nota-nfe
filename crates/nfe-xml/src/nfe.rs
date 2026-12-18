//! Montagem da NF-e (spec 0001, R5): leiaute 4.00 com o grupo IBS/CBS, de 1 a 990 itens (spec 0004),
//! sem transporte (`modFrete` 9), um pagamento e `infRespTec`. O emitente é do Simples Nacional
//! (CRT 1) ou do Regime Normal (CRT 3), e cada item leva a tributação do produto: origem, CFOP,
//! `cBenef` e o grupo do ICMS do regime (spec 0013). O `idDest` vem das UFs do emitente e do
//! destinatário. Com CRT 1, `infCpl` leva a menção do Simples Nacional (spec 0007) e, com item de
//! CSOSN 101, a frase do crédito. O `tpAmb` e o `xNome` do destinatário seguem o ambiente da nota
//! (spec 0008): em homologação, o nome do destinatário é o exigido pela SEFAZ.
//!
//! A ordem dos elementos segue `xsd/nfe-v4.00/leiauteNFe_v4.00.xsd`; o teste
//! `valida_no_xsd_oficial` confere com o `xmllint`.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use chrono::{DateTime, Datelike, FixedOffset};
use nfe_core::{
    Ambiente, AtividadeSimples, CamposChave, Cfop, ChaveAcesso, ChaveInvalida, ClassTrib, Cnpj, CodigoBeneficio,
    CodigoNumerico, Cpf, Crt, Csosn, CstIbsCbs, CstIcms, Exigencia, MAX_INF_AD_PROD, MODELO_NFE, NumeroNf, Origem,
    Serie, TP_EMIS_NORMAL, Uf, texto_tstring_valido,
};
use sha1::{Digest, Sha1};

use crate::assinatura::{Assinante, ErroAssinatura, assinar};
use crate::escrita::Xml;

pub const NS_NFE: &str = "http://www.portalfiscal.inf.br/nfe";
pub const VERSAO_NFE: &str = "4.00";

/// Nome exigido no destinatário em homologação (rejeição 598 sem ele).
pub const XNOME_HOMOLOGACAO: &str = "NF-E EMITIDA EM AMBIENTE DE HOMOLOGACAO - SEM VALOR FISCAL";

/// Menção obrigatória da ME ou EPP optante pelo Simples Nacional nas informações complementares
/// (Resolução CGSN 140/2018, art. 59, § 4º, II, "a" e "b"). Só com CRT 1 (spec 0013, R13).
pub const MENCAO_SIMPLES_NACIONAL: &str =
    "DOCUMENTO EMITIDO POR ME OU EPP OPTANTE PELO SIMPLES NACIONAL; NÃO GERA DIREITO A CRÉDITO FISCAL DE IPI";

/// Frase do crédito do ICMS do Simples (Resolução CGSN 140/2018, art. 60), com o crédito somado dos
/// itens de CSOSN 101 e o `pCredSN`. Vai em `infCpl` depois da menção do Simples (spec 0013, R12).
pub fn frase_do_credito_simples(credito_centavos: u64, p_cred_sn_e4: u32) -> String {
    format!(
        "PERMITE O APROVEITAMENTO DO CRÉDITO DE ICMS NO VALOR DE R$ {}; CORRESPONDENTE À ALÍQUOTA DE {}%, NOS \
         TERMOS DO ART. 23 DA LEI COMPLEMENTAR Nº 123, DE 2006",
        reais_br(credito_centavos),
        decimal_2_a_4_casas(p_cred_sn_e4.into()).replace('.', ",")
    )
}

/// Tamanho máximo, em caracteres, do texto digitado em `infCpl` (spec 0014, R3). A parte automática
/// (menção e frase do crédito) não passa de 300, então o `infCpl` cabe nos 5.000 do XSD.
pub const MAX_INFORMACOES_COMPLEMENTARES: usize = 4_500;

/// O `infCpl` da nota (spec 0014, R4): as partes que existirem, nesta ordem e separadas por `"; "`.
/// São a menção do Simples (só com CRT 1; spec 0007, R10; spec 0013, R13), a frase do crédito (com
/// item de CSOSN 101 e o `pCredSN`; spec 0013, R12) e o texto digitado. `None` sem nenhuma parte.
/// A revisão do app usa esta função, então mostra o mesmo texto do XML.
pub fn texto_inf_cpl(d: &DadosNfe, valores: &Valores) -> Option<String> {
    let mut partes: Vec<String> = Vec::new();
    if d.emitente.crt == Crt::SimplesNacional {
        partes.push(MENCAO_SIMPLES_NACIONAL.to_owned());
        if let Some(p) = d.p_cred_sn_e4
            && d.itens.iter().any(|it| it.icms == IcmsItem::Simples(Csosn::ComCredito))
        {
            partes.push(frase_do_credito_simples(valores.v_cred_sn, p));
        }
    }
    partes.extend(d.informacoes_complementares.clone());
    (!partes.is_empty()).then(|| partes.join("; "))
}

/// Centavos em reais com separador de milhar e vírgula (123456 → "1.234,56").
fn reais_br(v: u64) -> String {
    let inteiro = (v / 100).to_string();
    let mut com_pontos = String::with_capacity(inteiro.len() + inteiro.len() / 3);
    for (i, c) in inteiro.chars().enumerate() {
        if i > 0 && (inteiro.len() - i).is_multiple_of(3) {
            com_pontos.push('.');
        }
        com_pontos.push(c);
    }
    format!("{com_pontos},{:02}", v % 100)
}

#[derive(Debug, thiserror::Error)]
pub enum NfeInvalida {
    #[error("campo {0}: texto vazio, com espaço no início ou no fim, ou com caractere não aceito pelo leiaute")]
    Texto(&'static str),
    #[error("campo {campo}: esperado {esperado}")]
    Formato {
        campo: &'static str,
        esperado: &'static str,
    },
    #[error("o app emite só como Simples Nacional (CRT 1) ou Regime Normal (CRT 3)")]
    CrtSemEmissao,
    #[error("item {item}: o grupo do ICMS do produto não é o do CRT {crt} do emitente")]
    IcmsDoRegime { item: usize, crt: u8 },
    #[error("item {item}: o CFOP {cfop} não casa com o destino (idDest {id_dest}: o CFOP começa com {prefixo})")]
    CfopDoDestino {
        item: usize,
        cfop: String,
        id_dest: u8,
        prefixo: char,
    },
    #[error("item {item}: o CST {cst} do ICMS exige {campo}")]
    CampoDoCst {
        item: usize,
        cst: &'static str,
        campo: &'static str,
    },
    #[error("informe o percentual de crédito do ICMS no Simples (pCredSN): a nota tem item com CSOSN 101")]
    SemCreditoSimples,
    #[error("as regras do IBS/CBS da nota não são as do CRT {0} do emitente")]
    TributacaoDoRegime(u8),
    #[error("item {0}: o CST 200 do IBS/CBS exige pRedAliq maior que 0 e menor que 100%")]
    ReducaoIbsCbs(usize),
    #[error("item {0}: o CST 200 do IBS/CBS não é aceito no grupo do Simples (gTribSN)")]
    ReducaoNoSimples(usize),
    #[error("item {0}: o cClassTrib tem de ter 6 dígitos e começar pelo CST do IBS/CBS")]
    ClassTribDoCst(usize),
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
    /// `CRT`: o app emite com 1 e 3; 2 e 4 são recusados (spec 0013, R13).
    pub crt: Crt,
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
    /// CFOP do item: começa com 5 na venda interna (`idDest` 1) e com 6 na interestadual (2).
    pub cfop: Cfop,
    /// `orig` do grupo do ICMS.
    pub origem: Origem,
    /// `cBenef` do `prod`, quando o produto tem.
    pub c_benef: Option<CodigoBeneficio>,
    /// Grupo do ICMS do item, do regime do emitente.
    pub icms: IcmsItem,
    /// CST e `cClassTrib` do IBS/CBS do item.
    pub ibs_cbs: ClassificacaoIbsCbs,
    /// `infAdProd`, já normalizado (spec 0018, R6): no máximo 500 caracteres do `TString`. Sem
    /// texto, o item sai sem a tag.
    pub informacoes_adicionais: Option<String>,
}

/// Classificação do IBS/CBS do item (spec 0013, R6 e R18).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassificacaoIbsCbs {
    pub cst: CstIbsCbs,
    /// 6 dígitos que começam pelos 3 do CST.
    pub c_class_trib: ClassTrib,
    /// `pRedAliq`, só com o CST 200: maior que 0 e menor que 100%.
    pub p_red_aliq_e4: Option<u32>,
}

impl ClassificacaoIbsCbs {
    /// Tributação integral: CST 000 e `cClassTrib` 000001, o padrão dos produtos (spec 0013, R9).
    pub fn integral() -> Self {
        Self {
            cst: CstIbsCbs::Integral,
            c_class_trib: ClassTrib::parse("000001", CstIbsCbs::Integral).expect("cClassTrib 000001"),
            p_red_aliq_e4: None,
        }
    }
}

/// ICMS do item (spec 0013, R12 e R17).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IcmsItem {
    /// Emitente do Simples (CRT 1): 101 sai em `ICMSSN101`, os outros em `ICMSSN102`.
    Simples(Csosn),
    /// Emitente do Regime Normal (CRT 3). A alíquota já vem a efetiva da operação (interna ou
    /// interestadual); campo que o CST não usa é ignorado, e o obrigatório que falta é recusado.
    Normal {
        cst: CstIcms,
        p_icms_e4: Option<u32>,
        p_red_bc_e4: Option<u32>,
        p_dif_e4: Option<u32>,
    },
}

/// Percentuais do ICMS do Regime Normal que o CST usa, já conferidos.
#[derive(Debug, Clone, Copy)]
struct IcmsNormal {
    cst: CstIcms,
    p_icms_e4: Option<u32>,
    p_red_bc_e4: Option<u32>,
    p_dif_e4: Option<u32>,
}

/// Fica com o percentual que o CST usa; recusa o obrigatório que falta e o acima de 100%.
fn percentual_do_cst(
    item: usize,
    cst: CstIcms,
    exigencia: Exigencia,
    campo: &'static str,
    valor: Option<u32>,
) -> Result<Option<u32>, NfeInvalida> {
    let valor = match exigencia {
        Exigencia::NaoUsa => None,
        Exigencia::Opcional => valor,
        Exigencia::Obrigatorio => Some(valor.ok_or(NfeInvalida::CampoDoCst {
            item,
            cst: cst.codigo(),
            campo,
        })?),
    };
    if valor.is_some_and(|v| v > MAX_ALIQUOTA_E4) {
        return Err(NfeInvalida::ValorGrandeDemais(campo));
    }
    Ok(valor)
}

impl IcmsItem {
    /// O ICMS do Regime Normal do item `item` (1, 2, …) com os percentuais que o CST usa.
    fn normal(&self, item: usize) -> Result<Option<IcmsNormal>, NfeInvalida> {
        let Self::Normal {
            cst,
            p_icms_e4,
            p_red_bc_e4,
            p_dif_e4,
        } = *self
        else {
            return Ok(None);
        };
        Ok(Some(IcmsNormal {
            cst,
            p_icms_e4: percentual_do_cst(item, cst, cst.aliquota(), "pICMS", p_icms_e4)?,
            p_red_bc_e4: percentual_do_cst(item, cst, cst.reducao(), "pRedBC", p_red_bc_e4)?,
            p_dif_e4: percentual_do_cst(item, cst, cst.diferimento(), "pDif", p_dif_e4)?,
        }))
    }
}

/// Alíquotas do IBS e da CBS do grupo `gIBSCBS`, em décimos de milésimo de ponto percentual
/// (0,9% = 9000). O CST e o `cClassTrib` são de cada item ([`ClassificacaoIbsCbs`]).
#[derive(Debug, Clone)]
pub struct AliquotasIbsCbs {
    pub p_ibs_uf_e4: u32,
    pub p_ibs_mun_e4: u32,
    pub p_cbs_e4: u32,
}

impl AliquotasIbsCbs {
    /// Ano-teste de 2026 (LC 214/2025): CBS 0,9%, IBS estadual 0,1%, IBS municipal 0%. Confirmar com
    /// a contabilidade antes do roteiro.
    pub fn ano_teste_2026() -> Self {
        Self {
            p_ibs_uf_e4: 1_000,
            p_ibs_mun_e4: 0,
            p_cbs_e4: 9_000,
        }
    }

    /// Regime regular em 2027 e 2028 (LC 214/2025, transição): CBS 10,4%, IBS estadual 0,05% e IBS
    /// municipal 0,05%, como cita a spec 0012. São provisórias: a spec 0013 (questões em aberto)
    /// pede confirmar os números na fonte oficial (Resolução do Senado, LC 214/2025) antes da
    /// Produção, e o roteiro de homologação os confere.
    pub fn regular_2027() -> Self {
        Self {
            p_ibs_uf_e4: 500,
            p_ibs_mun_e4: 500,
            p_cbs_e4: 104_000,
        }
    }
}

/// IBS e CBS do optante do Simples Nacional que recolhe pelo DAS (NT 2026.005, grupo `gTribSN`;
/// spec 0012): alíquotas efetivas em décimos de milésimo de ponto percentual (3,25% = 32500).
#[derive(Debug, Clone)]
pub struct IbsCbsSimples {
    pub p_ibs_sn_e4: u32,
    pub p_cbs_sn_e4: u32,
}

impl IbsCbsSimples {
    /// As alíquotas efetivas do emitente.
    pub fn efetivas(p_ibs_sn_e4: u32, p_cbs_sn_e4: u32) -> Self {
        Self {
            p_ibs_sn_e4,
            p_cbs_sn_e4,
        }
    }
}

/// Como o IBS e a CBS vão na nota; o CST e o `cClassTrib` são de cada item.
#[derive(Debug, Clone)]
pub enum TributacaoIbsCbs {
    /// Grupo `gIBSCBS` com as alíquotas do ano-teste (o XML da spec 0001).
    AnoTeste2026(AliquotasIbsCbs),
    /// Grupo `gTribSN` com as alíquotas efetivas do Simples, e `cAtivSN` em cada item (spec 0012).
    /// Só com CRT 1.
    Simples(IbsCbsSimples),
    /// Grupo `gIBSCBS` do regime regular de 2027, com a base sem o ICMS (spec 0013, R19). Só com
    /// CRT 3.
    Regular2027(AliquotasIbsCbs),
    /// Sem o grupo: nem `IBSCBS` nos itens, nem `IBSCBSTot`, nem `cAtivSN`, durante a dispensa do
    /// Simples (spec 0015). Só com CRT 1; a classificação do IBS/CBS dos itens é ignorada.
    DispensaSimples,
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
    /// `pCredSN` do emitente do Simples, exigido quando algum item tem CSOSN 101 (spec 0013, R15).
    pub p_cred_sn_e4: Option<u32>,
    /// Texto digitado pela pessoa, já normalizado (spec 0014, R2): vai no fim do `infCpl`.
    pub informacoes_complementares: Option<String>,
}

impl DadosNfe {
    /// `idDest`: 1 com o destinatário na UF do emitente (venda interna), 2 fora dela.
    pub fn id_dest(&self) -> u8 {
        if self.destinatario.endereco.uf == self.emitente.endereco.uf {
            1
        } else {
            2
        }
    }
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
    /// `vBC` do ICMS (Regime Normal); zero sem base.
    pub v_bc_icms: u64,
    /// `vICMS`: no CST 51, o `vICMSOp` menos o `vICMSDif`.
    pub v_icms: u64,
    /// `vICMSOp` (CST 51).
    pub v_icms_op: u64,
    /// `vICMSDif` (CST 51).
    pub v_icms_dif: u64,
    /// `vCredICMSSN` (CSOSN 101).
    pub v_cred_sn: u64,
    /// `vBC` do IBS/CBS: `vProd` − `vICMS`; zero no item imune (CST 410), que fica fora dos totais.
    pub v_bc_ibs_cbs: u64,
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
    /// `vBC` e `vICMS` do `ICMSTot`.
    pub v_bc_icms: u64,
    pub v_icms: u64,
    /// Crédito do Simples somado dos itens de CSOSN 101 (a frase de `infCpl`).
    pub v_cred_sn: u64,
    /// `vBCIBSCBS`: soma das bases do IBS/CBS dos itens.
    pub v_bc_ibs_cbs: u64,
    pub v_ibs_uf: u64,
    pub v_ibs_mun: u64,
    pub v_ibs: u64,
    pub v_cbs: u64,
}

/// Calcula os valores de cada item e os totais da nota, como saem no XML. Recusa alíquota acima
/// de 100%, item de valor zero e soma acima do teto do leiaute (`TDec_1302`).
pub fn calcular_valores(d: &DadosNfe) -> Result<Valores, NfeInvalida> {
    let aliquotas: &[(&'static str, u32)] = match &d.tributacao {
        TributacaoIbsCbs::AnoTeste2026(ib) | TributacaoIbsCbs::Regular2027(ib) => &[
            ("pIBSUF", ib.p_ibs_uf_e4),
            ("pIBSMun", ib.p_ibs_mun_e4),
            ("pCBS", ib.p_cbs_e4),
        ],
        TributacaoIbsCbs::Simples(sn) => &[("pIBSSN", sn.p_ibs_sn_e4), ("pCBSSN", sn.p_cbs_sn_e4)],
        TributacaoIbsCbs::DispensaSimples => &[],
    };
    for &(campo, aliquota) in aliquotas {
        if aliquota > MAX_ALIQUOTA_E4 {
            return Err(NfeInvalida::ValorGrandeDemais(campo));
        }
    }
    if d.p_cred_sn_e4.is_some_and(|p| p > MAX_ALIQUOTA_E4) {
        return Err(NfeInvalida::ValorGrandeDemais("pCredSN"));
    }
    let mut itens = Vec::with_capacity(d.itens.len());
    for (n, it) in d.itens.iter().enumerate() {
        let v_prod = valor_do_item(it.quantidade_e4, it.valor_unitario_e4)?;
        if v_prod == 0 {
            return Err(NfeInvalida::ValorZero);
        }
        let icms = calcular_icms(n + 1, it, v_prod, d.p_cred_sn_e4)?;
        // Sem o grupo (spec 0015), o item não tem base nem valores de IBS/CBS.
        if matches!(d.tributacao, TributacaoIbsCbs::DispensaSimples) {
            itens.push(icms);
            continue;
        }
        let reducao = reducao_ibs_cbs(n + 1, &it.ibs_cbs)?;
        // O item imune (410) não tem base nem valores, e fica fora dos totais (R18).
        if it.ibs_cbs.cst == CstIbsCbs::Imunidade {
            itens.push(icms);
            continue;
        }
        // A base exclui o ICMS do item (R19); no Simples o `vICMS` é zero e a base é o `vProd`.
        let base = v_prod.saturating_sub(icms.v_icms);
        let efetiva = |p: u32| aliquota_efetiva(p, reducao);
        let item = match &d.tributacao {
            TributacaoIbsCbs::AnoTeste2026(ib) | TributacaoIbsCbs::Regular2027(ib) => {
                let v_ibs_uf = aplicar_aliquota(base, efetiva(ib.p_ibs_uf_e4));
                let v_ibs_mun = aplicar_aliquota(base, efetiva(ib.p_ibs_mun_e4));
                ValoresItem {
                    v_bc_ibs_cbs: base,
                    v_ibs_uf,
                    v_ibs_mun,
                    v_ibs: v_ibs_uf + v_ibs_mun,
                    v_cbs: aplicar_aliquota(base, efetiva(ib.p_cbs_e4)),
                    ..icms
                }
            }
            TributacaoIbsCbs::Simples(sn) => ValoresItem {
                v_bc_ibs_cbs: base,
                v_ibs: aplicar_aliquota(base, sn.p_ibs_sn_e4),
                v_cbs: aplicar_aliquota(base, sn.p_cbs_sn_e4),
                ..icms
            },
            TributacaoIbsCbs::DispensaSimples => icms,
        };
        itens.push(item);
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
        v_bc_icms: soma(|v| v.v_bc_icms),
        v_icms: soma(|v| v.v_icms),
        v_cred_sn: soma(|v| v.v_cred_sn),
        v_bc_ibs_cbs: soma(|v| v.v_bc_ibs_cbs),
        v_ibs_uf: soma(|v| v.v_ibs_uf),
        v_ibs_mun: soma(|v| v.v_ibs_mun),
        v_ibs: soma(|v| v.v_ibs),
        v_cbs: soma(|v| v.v_cbs),
        itens,
    })
}

/// ICMS do item `n` de valor `v_prod` (spec 0013, R12 e R17), cada valor arredondado meio para cima:
/// `vBC` = `vProd` × (1 − `pRedBC`), `vICMS` = `vBC` × `pICMS`; no CST 51, `vICMSOp` = `vBC` ×
/// `pICMS`, `vICMSDif` = `vICMSOp` × `pDif` e `vICMS` a diferença; no CSOSN 101, `vCredICMSSN` =
/// `vProd` × `pCredSN`. Os valores do IBS/CBS ficam zerados, para quem chama.
fn calcular_icms(n: usize, it: &Item, v_prod: u64, p_cred_sn_e4: Option<u32>) -> Result<ValoresItem, NfeInvalida> {
    let mut v = ValoresItem {
        v_prod,
        v_bc_icms: 0,
        v_icms: 0,
        v_icms_op: 0,
        v_icms_dif: 0,
        v_cred_sn: 0,
        v_bc_ibs_cbs: 0,
        v_ibs_uf: 0,
        v_ibs_mun: 0,
        v_ibs: 0,
        v_cbs: 0,
    };
    if it.icms == IcmsItem::Simples(Csosn::ComCredito) {
        let p = p_cred_sn_e4.ok_or(NfeInvalida::SemCreditoSimples)?;
        v.v_cred_sn = aplicar_aliquota(v_prod, p);
    }
    if let Some(normal) = it.icms.normal(n)?
        && let Some(p_icms) = normal.p_icms_e4
    {
        // A alíquota só vem quando o CST tem base (00, 20, 51 e o 90 com alíquota).
        let reducao = normal.p_red_bc_e4.unwrap_or(0);
        v.v_bc_icms = aplicar_aliquota(v_prod, MAX_ALIQUOTA_E4 - reducao);
        let imposto = aplicar_aliquota(v.v_bc_icms, p_icms);
        if normal.cst == CstIcms::Diferimento {
            v.v_icms_op = imposto;
            v.v_icms_dif = aplicar_aliquota(imposto, normal.p_dif_e4.unwrap_or(0));
            v.v_icms = imposto - v.v_icms_dif;
        } else {
            v.v_icms = imposto;
        }
    }
    Ok(v)
}

/// `pRedAliq` do item `n`: exigido com o CST 200 (maior que 0 e menor que 100%), ignorado nos
/// outros (spec 0013, R6).
fn reducao_ibs_cbs(n: usize, c: &ClassificacaoIbsCbs) -> Result<Option<u32>, NfeInvalida> {
    if !c.cst.exige_reducao() {
        return Ok(None);
    }
    match c.p_red_aliq_e4 {
        Some(p) if p > 0 && p < MAX_ALIQUOTA_E4 => Ok(Some(p)),
        _ => Err(NfeInvalida::ReducaoIbsCbs(n)),
    }
}

/// `pAliqEfet` = alíquota × (1 − `pRedAliq`), em décimos de milésimo, arredondado meio para cima;
/// sem redução, a própria alíquota.
fn aliquota_efetiva(aliquota_e4: u32, reducao_e4: Option<u32>) -> u32 {
    let Some(reducao) = reducao_e4 else {
        return aliquota_e4;
    };
    let v = (u64::from(aliquota_e4) * u64::from(MAX_ALIQUOTA_E4 - reducao) + 500_000) / 1_000_000;
    // Nunca passa da alíquota, que é no máximo 100%.
    u32::try_from(v).unwrap_or(aliquota_e4)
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
    // O app já normalizou e validou (spec 0014, R3); aqui é a defesa do leiaute.
    if let Some(t) = &d.informacoes_complementares {
        texto("infCpl", t)?;
        if t.chars().count() > MAX_INFORMACOES_COMPLEMENTARES {
            return Err(NfeInvalida::Formato {
                campo: "infCpl",
                esperado: "texto digitado com até 4.500 caracteres",
            });
        }
    }
    // O app já normalizou e validou o texto de cada linha (spec 0018, R5); aqui é a defesa do leiaute.
    for it in &d.itens {
        if let Some(t) = &it.informacoes_adicionais {
            texto("infAdProd", t)?;
            if t.chars().count() > MAX_INF_AD_PROD {
                return Err(NfeInvalida::Formato {
                    campo: "infAdProd",
                    esperado: "até 500 caracteres",
                });
            }
        }
    }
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
    if !d.emitente.crt.emite() {
        return Err(NfeInvalida::CrtSemEmissao);
    }
    let regime_ok = match d.tributacao {
        TributacaoIbsCbs::AnoTeste2026(_) => true,
        TributacaoIbsCbs::Simples(_) | TributacaoIbsCbs::DispensaSimples => d.emitente.crt == Crt::SimplesNacional,
        TributacaoIbsCbs::Regular2027(_) => d.emitente.crt == Crt::RegimeNormal,
    };
    if !regime_ok {
        return Err(NfeInvalida::TributacaoDoRegime(d.emitente.crt.codigo()));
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
    let id_dest = d.id_dest();
    let prefixo = if id_dest == 1 { '5' } else { '6' };
    for (n, item) in d.itens.iter().enumerate() {
        let n = n + 1;
        texto("cProd", &item.codigo)?;
        texto("xProd", &item.descricao)?;
        digitos("NCM", &item.ncm, &[8], "8 dígitos")?;
        texto("uCom", &item.unidade)?;
        digitos("CFOP", item.cfop.as_str(), &[4], "4 dígitos")?;
        if !item.cfop.as_str().starts_with(prefixo) {
            return Err(NfeInvalida::CfopDoDestino {
                item: n,
                cfop: item.cfop.as_str().to_owned(),
                id_dest,
                prefixo,
            });
        }
        let simples = matches!(item.icms, IcmsItem::Simples(_));
        if simples != (d.emitente.crt == Crt::SimplesNacional) {
            return Err(NfeInvalida::IcmsDoRegime {
                item: n,
                crt: d.emitente.crt.codigo(),
            });
        }
        // Sem o grupo (spec 0015, R5), a classificação do item não vai no XML.
        if matches!(d.tributacao, TributacaoIbsCbs::DispensaSimples) {
            continue;
        }
        let c = &item.ibs_cbs;
        let class_trib = c.c_class_trib.as_str();
        if !(class_trib.len() == 6
            && class_trib.bytes().all(|b| b.is_ascii_digit())
            && class_trib.starts_with(c.cst.codigo()))
        {
            return Err(NfeInvalida::ClassTribDoCst(n));
        }
        // Não está claro como a redução entra no `gTribSN` (spec 0013, questões em aberto).
        if c.cst == CstIbsCbs::AliquotaReduzida && matches!(d.tributacao, TributacaoIbsCbs::Simples(_)) {
            return Err(NfeInvalida::ReducaoNoSimples(n));
        }
    }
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

/// Grupo do ICMS do item (spec 0013, R12 e R17), na ordem do XSD; `modBC` 3 é o valor da operação.
fn escrever_icms(
    x: &mut Xml,
    n: usize,
    it: &Item,
    v: &ValoresItem,
    p_cred_sn_e4: Option<u32>,
) -> Result<(), NfeInvalida> {
    let orig = it.origem.codigo();
    x.abrir("ICMS");
    match &it.icms {
        IcmsItem::Simples(Csosn::ComCredito) => {
            x.abrir("ICMSSN101");
            x.campo("orig", orig);
            x.campo("CSOSN", Csosn::ComCredito.codigo());
            x.campo(
                "pCredSN",
                decimal_e4(p_cred_sn_e4.ok_or(NfeInvalida::SemCreditoSimples)?.into()),
            );
            x.campo("vCredICMSSN", centavos(v.v_cred_sn));
            x.fechar("ICMSSN101");
        }
        IcmsItem::Simples(csosn) => {
            x.abrir("ICMSSN102");
            x.campo("orig", orig);
            x.campo("CSOSN", csosn.codigo());
            x.fechar("ICMSSN102");
        }
        IcmsItem::Normal { .. } => {
            let Some(normal) = it.icms.normal(n)? else {
                unreachable!("o item é do Regime Normal");
            };
            let grupo = match normal.cst {
                CstIcms::Integral => "ICMS00",
                CstIcms::ReducaoBase => "ICMS20",
                CstIcms::Isenta | CstIcms::NaoTributada | CstIcms::Suspensao => "ICMS40",
                CstIcms::Diferimento => "ICMS51",
                CstIcms::Outras => "ICMS90",
            };
            x.abrir(grupo);
            x.campo("orig", orig);
            x.campo("CST", normal.cst.codigo());
            if let Some(p_icms) = normal.p_icms_e4 {
                let p_icms = decimal_e4(p_icms.into());
                let p_red_bc = normal.p_red_bc_e4.map(|p| decimal_e4(p.into()));
                x.campo("modBC", "3");
                // No ICMS20 e no ICMS51, `pRedBC` vem antes de `vBC`; no ICMS90, depois.
                if normal.cst != CstIcms::Outras {
                    x.opcional("pRedBC", p_red_bc.as_deref());
                }
                x.campo("vBC", centavos(v.v_bc_icms));
                if normal.cst == CstIcms::Outras {
                    x.opcional("pRedBC", p_red_bc.as_deref());
                }
                x.campo("pICMS", p_icms);
                if normal.cst == CstIcms::Diferimento {
                    x.campo("vICMSOp", centavos(v.v_icms_op));
                    x.campo("pDif", decimal_e4(normal.p_dif_e4.unwrap_or(0).into()));
                    x.campo("vICMSDif", centavos(v.v_icms_dif));
                }
                x.campo("vICMS", centavos(v.v_icms));
            }
            x.fechar(grupo);
        }
    }
    x.fechar("ICMS");
    Ok(())
}

/// Um grupo de alíquota do `gIBSCBS` (`gIBSUF`, `gIBSMun` ou `gCBS`): a alíquota, o `gRed` com o
/// CST 200 (depois do `gDevTrib`, na ordem do XSD) e o valor.
fn escrever_aliquota_ibs_cbs(
    x: &mut Xml,
    grupo: &str,
    (campo_aliquota, aliquota_e4): (&str, u32),
    reducao_e4: Option<u32>,
    (campo_valor, valor): (&str, u64),
) {
    x.abrir(grupo);
    x.campo(campo_aliquota, decimal_e4(aliquota_e4.into()));
    if let Some(reducao) = reducao_e4 {
        x.abrir("gRed");
        x.campo("pRedAliq", decimal_e4(reducao.into()));
        x.campo(
            "pAliqEfet",
            decimal_e4(aliquota_efetiva(aliquota_e4, Some(reducao)).into()),
        );
        x.fechar("gRed");
    }
    x.campo(campo_valor, centavos(valor));
    x.fechar(grupo);
}

/// `gIBSCBS` do item, com as alíquotas do ano-teste ou do regime regular de 2027.
fn escrever_gibscbs(x: &mut Xml, ib: &AliquotasIbsCbs, reducao_e4: Option<u32>, v: &ValoresItem) {
    x.abrir("gIBSCBS");
    x.campo("vBC", centavos(v.v_bc_ibs_cbs));
    escrever_aliquota_ibs_cbs(
        x,
        "gIBSUF",
        ("pIBSUF", ib.p_ibs_uf_e4),
        reducao_e4,
        ("vIBSUF", v.v_ibs_uf),
    );
    escrever_aliquota_ibs_cbs(
        x,
        "gIBSMun",
        ("pIBSMun", ib.p_ibs_mun_e4),
        reducao_e4,
        ("vIBSMun", v.v_ibs_mun),
    );
    x.campo("vIBS", centavos(v.v_ibs));
    escrever_aliquota_ibs_cbs(x, "gCBS", ("pCBS", ib.p_cbs_e4), reducao_e4, ("vCBS", v.v_cbs));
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

/// `gIBS` e `gCBS` do `IBSCBSTot` (ano-teste e regime regular), somas dos itens.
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
    x.campo("idDest", d.id_dest().to_string());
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
    x.campo("CRT", em.crt.codigo().to_string());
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
        x.opcional("cBenef", it.c_benef.as_ref().map(CodigoBeneficio::as_str));
        x.campo("CFOP", it.cfop.as_str());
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
        escrever_icms(&mut x, n + 1, it, v, d.p_cred_sn_e4)?;
        // PIS e COFINS com CST 49 para os dois regimes: no Simples, recolhidos no DAS; o Regime
        // Normal só emite com as regras de 2027, sem PIS nem COFINS (spec 0013).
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
        // Sem o grupo na dispensa do Simples (spec 0015, R4).
        if !matches!(d.tributacao, TributacaoIbsCbs::DispensaSimples) {
            let c = &it.ibs_cbs;
            x.abrir("IBSCBS");
            x.campo("CST", c.cst.codigo());
            x.campo("cClassTrib", c.c_class_trib.as_str());
            // O item imune (410) sai só com o CST e o `cClassTrib` (o choice do XSD é opcional).
            if c.cst != CstIbsCbs::Imunidade {
                match &d.tributacao {
                    TributacaoIbsCbs::AnoTeste2026(ib) | TributacaoIbsCbs::Regular2027(ib) => {
                        escrever_gibscbs(&mut x, ib, reducao_ibs_cbs(n + 1, c)?, v);
                    }
                    TributacaoIbsCbs::Simples(sn) => escrever_gtribsn(&mut x, sn, v),
                    TributacaoIbsCbs::DispensaSimples => unreachable!("a dispensa não tem o IBSCBS"),
                }
            }
            x.fechar("IBSCBS");
        }
        x.fechar("imposto");
        // Depois do `imposto` (sem `impostoDevol`) e antes do fim do `det` (spec 0018, R6).
        x.opcional("infAdProd", it.informacoes_adicionais.as_deref());
        x.fechar("det");
    }

    x.abrir("total");
    x.abrir("ICMSTot");
    x.campo("vBC", centavos(valores.v_bc_icms));
    x.campo("vICMS", centavos(valores.v_icms));
    for campo in ["vICMSDeson", "vFCP", "vBCST", "vST", "vFCPST", "vFCPSTRet"] {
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
    // Sem o grupo na dispensa do Simples (spec 0015, R4); o `IBSCBSTot` é opcional no XSD.
    if !matches!(d.tributacao, TributacaoIbsCbs::DispensaSimples) {
        x.abrir("IBSCBSTot");
        x.campo("vBCIBSCBS", centavos(valores.v_bc_ibs_cbs));
        match &d.tributacao {
            TributacaoIbsCbs::AnoTeste2026(_) | TributacaoIbsCbs::Regular2027(_) => {
                escrever_totais_ibs_cbs(&mut x, &valores)
            }
            // Só o total do Simples, soma dos itens (rejeições 1275, 1276, 1277 e 1284).
            TributacaoIbsCbs::Simples(_) => {
                x.abrir("gTribSN");
                x.campo("vIBSSN", centavos(valores.v_ibs));
                x.campo("vCBSSN", centavos(valores.v_cbs));
                x.fechar("gTribSN");
            }
            TributacaoIbsCbs::DispensaSimples => {}
        }
        x.fechar("IBSCBSTot");
    }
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

    // Menção do Simples, frase do crédito e texto digitado (spec 0014, R4); sem nenhum, sem `infAdic`.
    if let Some(info) = texto_inf_cpl(d, &valores) {
        x.abrir("infAdic");
        x.campo("infCpl", info);
        x.fechar("infAdic");
    }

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
            crt: Crt::SimplesNacional,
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
            cfop: Cfop::parse("CFOP", "5102", '5').expect("CFOP de exemplo"),
            origem: Origem::Nacional,
            c_benef: None,
            icms: IcmsItem::Simples(Csosn::SemCredito),
            ibs_cbs: ClassificacaoIbsCbs::integral(),
            informacoes_adicionais: None,
        }],
        tributacao: TributacaoIbsCbs::AnoTeste2026(AliquotasIbsCbs::ano_teste_2026()),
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
        p_cred_sn_e4: None,
        informacoes_complementares: None,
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
        d.tributacao = TributacaoIbsCbs::Simples(IbsCbsSimples::efetivas(0, MAX_ALIQUOTA_E4 + 1));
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
            ..dados_de_exemplo().itens.remove(0)
        }
    }

    /// As alíquotas do ano-teste de `d` (que tem de estar nele).
    fn ano_teste(d: &mut DadosNfe) -> &mut AliquotasIbsCbs {
        match &mut d.tributacao {
            TributacaoIbsCbs::AnoTeste2026(ib) => ib,
            _ => panic!("nota sem o ano-teste"),
        }
    }

    /// Nota de exemplo com o grupo do Simples, em 2027.
    fn simples(p_ibs_sn_e4: u32, p_cbs_sn_e4: u32) -> DadosNfe {
        let mut d = dados_de_exemplo();
        d.emissao = DateTime::parse_from_rfc3339("2027-01-05T10:00:00-03:00").expect("data");
        d.tributacao = TributacaoIbsCbs::Simples(IbsCbsSimples::efetivas(p_ibs_sn_e4, p_cbs_sn_e4));
        d
    }

    /// Nota de exemplo sem o grupo IBS/CBS, na dispensa do Simples (spec 0015).
    fn dispensa() -> DadosNfe {
        let mut d = dados_de_exemplo();
        d.tributacao = TributacaoIbsCbs::DispensaSimples;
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

    /// Spec 0015, CA5: dois itens sem `IBSCBS`, `IBSCBSTot` e `cAtivSN`; o resto como hoje.
    #[test]
    fn dispensa_simples_sem_o_grupo() {
        let mut d = dispensa();
        d.itens = vec![item("1", 20_000, 500_000), item("2", 10_000, 123_456)];
        let xml = gerar_nfe(&d).unwrap().xml;
        assert!(!xml.contains("IBSCBS"), "{xml}");
        assert!(!xml.contains("cAtivSN"));
        assert!(!xml.contains("gTribSN"));
        assert!(xml.contains("<IE>111111111119</IE><CRT>1</CRT></emit>"));
        assert!(!xml.contains("tpRegimeIBSCBS"));
        assert_eq!(xml.matches("<CSOSN>102</CSOSN>").count(), 2);
        assert_eq!(xml.matches("<PISOutr><CST>49</CST>").count(), 2);
        assert_eq!(xml.matches("<COFINSOutr><CST>49</CST>").count(), 2);
        assert!(xml.contains("<indTot>1</indTot></prod><imposto>"));
        assert!(xml.contains("<vCOFINS>0.00</vCOFINS></COFINSOutr></COFINS></imposto></det>"));
        // 2 × 50,00 + 1 × 12,3456 → 100,00 + 12,35.
        assert!(xml.contains("<vNF>112.35</vNF></ICMSTot></total>"), "{xml}");
        assert!(xml.contains(&format!("<infCpl>{MENCAO_SIMPLES_NACIONAL}</infCpl>")));
        let valores = calcular_valores(&d).unwrap();
        assert_eq!(valores.v_prod, 11_235);
        assert_eq!((valores.v_bc_ibs_cbs, valores.v_ibs, valores.v_cbs), (0, 0, 0));
    }

    /// Spec 0015, R4: a nota sem o grupo é só do CRT 1.
    #[test]
    fn dispensa_simples_so_com_crt_1() {
        let mut d = regular_2027();
        d.tributacao = TributacaoIbsCbs::DispensaSimples;
        assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::TributacaoDoRegime(3))));
    }

    /// Spec 0015, R5: sem o grupo, a classificação do produto não entra nem recusa a nota.
    #[test]
    fn dispensa_simples_ignora_a_classificacao() {
        let mut d = dispensa();
        // CST 200 sem a redução e com o `cClassTrib` de outro CST: com o grupo, seria recusado.
        d.itens[0].ibs_cbs = ClassificacaoIbsCbs {
            cst: CstIbsCbs::AliquotaReduzida,
            ..classificacao(CstIbsCbs::Integral, "000001", None)
        };
        let xml = gerar_nfe(&d).unwrap().xml;
        assert!(!xml.contains("IBSCBS") && !xml.contains("cClassTrib"));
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

    fn cfop(codigo: &str) -> Cfop {
        Cfop::parse("CFOP", codigo, codigo.chars().next().unwrap()).unwrap()
    }

    /// Nota de exemplo (1 item de R$ 100,00) de emitente do Regime Normal com o ICMS do item.
    fn normal(cst: CstIcms, p_icms_e4: Option<u32>, p_red_bc_e4: Option<u32>, p_dif_e4: Option<u32>) -> DadosNfe {
        let mut d = dados_de_exemplo();
        d.emitente.crt = Crt::RegimeNormal;
        d.itens[0].icms = IcmsItem::Normal {
            cst,
            p_icms_e4,
            p_red_bc_e4,
            p_dif_e4,
        };
        d
    }

    /// O grupo do ICMS do primeiro item.
    fn grupo_icms(xml: &str) -> &str {
        let inicio = xml.find("<ICMS>").unwrap();
        let fim = xml.find("</ICMS>").unwrap();
        &xml[inicio..fim + "</ICMS>".len()]
    }

    /// Destinatário de Belo Horizonte (MG): venda interestadual.
    fn para_mg(d: &mut DadosNfe) {
        d.destinatario.endereco.uf = Uf::parse("MG").unwrap();
        d.destinatario.endereco.codigo_municipio = "3106200".into();
        d.destinatario.endereco.municipio = "Belo Horizonte".into();
        for it in &mut d.itens {
            it.cfop = cfop("6102");
        }
    }

    /// Spec 0013, CA9: item 101 com `pCredSN` 1,25% e a frase do crédito em `infCpl`.
    #[test]
    fn simples_101_com_credito() {
        let mut d = dados_de_exemplo();
        d.itens[0].icms = IcmsItem::Simples(Csosn::ComCredito);
        assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::SemCreditoSimples)));
        d.p_cred_sn_e4 = Some(12_500);
        let xml = gerar_nfe(&d).unwrap().xml;
        assert_eq!(
            grupo_icms(&xml),
            concat!(
                "<ICMS><ICMSSN101><orig>0</orig><CSOSN>101</CSOSN><pCredSN>1.2500</pCredSN>",
                "<vCredICMSSN>1.25</vCredICMSSN></ICMSSN101></ICMS>"
            )
        );
        let frase = frase_do_credito_simples(125, 12_500);
        assert_eq!(
            frase,
            "PERMITE O APROVEITAMENTO DO CRÉDITO DE ICMS NO VALOR DE R$ 1,25; CORRESPONDENTE À ALÍQUOTA DE 1,25%, \
             NOS TERMOS DO ART. 23 DA LEI COMPLEMENTAR Nº 123, DE 2006"
        );
        assert!(
            xml.contains(&format!("<infCpl>{MENCAO_SIMPLES_NACIONAL}; {frase}</infCpl>")),
            "{xml}"
        );
        // O crédito é a soma dos itens 101, cada um arredondado; o item 102 não entra.
        d.itens = vec![
            item("1", 10_000, 3_300),
            item("2", 10_000, 3_300),
            item("3", 10_000, 10_000),
        ];
        d.itens[0].icms = IcmsItem::Simples(Csosn::ComCredito);
        d.itens[1].icms = IcmsItem::Simples(Csosn::ComCredito);
        let v = calcular_valores(&d).unwrap();
        // 0,33 × 1,25% = 0,004125 → 0,00 em cada; o 102 fica sem crédito.
        assert_eq!(v.itens.iter().map(|i| i.v_cred_sn).collect::<Vec<_>>(), [0, 0, 0]);
        d.p_cred_sn_e4 = Some(1_000_000);
        let v = calcular_valores(&d).unwrap();
        assert_eq!(v.v_cred_sn, 66);
        assert!(
            gerar_nfe(&d)
                .unwrap()
                .xml
                .contains("R$ 0,66; CORRESPONDENTE À ALÍQUOTA DE 100,00%")
        );
        // Sem item 101, nem o `pCredSN` informado muda o XML.
        let mut sem = dados_de_exemplo();
        sem.p_cred_sn_e4 = Some(12_500);
        assert_eq!(
            gerar_nfe(&sem).unwrap().xml,
            gerar_nfe(&dados_de_exemplo()).unwrap().xml
        );
        assert_eq!(reais_br(123_456_789), "1.234.567,89");
        assert_eq!(reais_br(5), "0,05");
    }

    /// Spec 0013, CA10: CSOSN 103, 300 e 400 saem em `ICMSSN102` com a origem do produto.
    #[test]
    fn simples_csosn_103_300_400_com_origem() {
        for csosn in [Csosn::IsencaoFaixa, Csosn::Imune, Csosn::NaoTributada] {
            let mut d = dados_de_exemplo();
            d.itens[0].icms = IcmsItem::Simples(csosn);
            d.itens[0].origem = Origem::EstrangeiraMercadoInterno;
            let xml = gerar_nfe(&d).unwrap().xml;
            assert_eq!(
                grupo_icms(&xml),
                format!(
                    "<ICMS><ICMSSN102><orig>{}</orig><CSOSN>{}</CSOSN></ICMSSN102></ICMS>",
                    Origem::EstrangeiraMercadoInterno.codigo(),
                    csosn.codigo()
                )
            );
            assert!(!xml.contains("PERMITE O APROVEITAMENTO"));
        }
    }

    /// Spec 0013, CA12: CST 00 com 18% de R$ 100,00, CRT 3 sem a menção do Simples.
    #[test]
    fn regime_normal_icms00() {
        let xml = gerar_nfe(&normal(CstIcms::Integral, Some(180_000), None, None))
            .unwrap()
            .xml;
        assert_eq!(
            grupo_icms(&xml),
            concat!(
                "<ICMS><ICMS00><orig>0</orig><CST>00</CST><modBC>3</modBC><vBC>100.00</vBC>",
                "<pICMS>18.0000</pICMS><vICMS>18.00</vICMS></ICMS00></ICMS>"
            )
        );
        assert!(
            xml.contains("<ICMSTot><vBC>100.00</vBC><vICMS>18.00</vICMS><vICMSDeson>"),
            "{xml}"
        );
        assert!(xml.contains("<vNF>100.00</vNF>"));
        assert!(xml.contains("<IE>111111111119</IE><CRT>3</CRT></emit>"));
        assert!(!xml.contains("<infAdic>") && !xml.contains(MENCAO_SIMPLES_NACIONAL));
        // Alíquota 0 é aceita e sai com ICMS zero; sem alíquota, recusa.
        let xml = gerar_nfe(&normal(CstIcms::Integral, Some(0), None, None)).unwrap().xml;
        assert!(xml.contains("<pICMS>0.0000</pICMS><vICMS>0.00</vICMS>"));
        assert!(matches!(
            gerar_nfe(&normal(CstIcms::Integral, None, None, None)),
            Err(NfeInvalida::CampoDoCst {
                item: 1,
                cst: "00",
                campo: "pICMS"
            })
        ));
        assert!(matches!(
            gerar_nfe(&normal(CstIcms::Integral, Some(1_000_001), None, None)),
            Err(NfeInvalida::ValorGrandeDemais("pICMS"))
        ));
    }

    /// Spec 0013, CA14: CST 20, 51, 40 e 90, com os valores arredondados no item.
    #[test]
    fn regime_normal_20_51_40_90() {
        let xml = gerar_nfe(&normal(CstIcms::ReducaoBase, Some(180_000), Some(333_300), None))
            .unwrap()
            .xml;
        assert_eq!(
            grupo_icms(&xml),
            concat!(
                "<ICMS><ICMS20><orig>0</orig><CST>20</CST><modBC>3</modBC><pRedBC>33.3300</pRedBC>",
                "<vBC>66.67</vBC><pICMS>18.0000</pICMS><vICMS>12.00</vICMS></ICMS20></ICMS>"
            )
        );
        assert!(xml.contains("<ICMSTot><vBC>66.67</vBC><vICMS>12.00</vICMS>"));
        // Redução de 100%: base e imposto zerados.
        let xml = gerar_nfe(&normal(CstIcms::ReducaoBase, Some(180_000), Some(1_000_000), None))
            .unwrap()
            .xml;
        assert!(xml.contains("<vBC>0.00</vBC><pICMS>18.0000</pICMS><vICMS>0.00</vICMS></ICMS20>"));
        assert!(matches!(
            gerar_nfe(&normal(CstIcms::ReducaoBase, Some(180_000), None, None)),
            Err(NfeInvalida::CampoDoCst { campo: "pRedBC", .. })
        ));

        let xml = gerar_nfe(&normal(CstIcms::Diferimento, Some(180_000), None, Some(333_333)))
            .unwrap()
            .xml;
        assert_eq!(
            grupo_icms(&xml),
            concat!(
                "<ICMS><ICMS51><orig>0</orig><CST>51</CST><modBC>3</modBC><vBC>100.00</vBC>",
                "<pICMS>18.0000</pICMS><vICMSOp>18.00</vICMSOp><pDif>33.3333</pDif>",
                "<vICMSDif>6.00</vICMSDif><vICMS>12.00</vICMS></ICMS51></ICMS>"
            )
        );
        assert!(xml.contains("<ICMSTot><vBC>100.00</vBC><vICMS>12.00</vICMS>"));
        let xml = gerar_nfe(&normal(
            CstIcms::Diferimento,
            Some(180_000),
            Some(500_000),
            Some(1_000_000),
        ))
        .unwrap()
        .xml;
        assert!(xml.contains("<pRedBC>50.0000</pRedBC><vBC>50.00</vBC>"), "{xml}");
        assert!(xml.contains("<pDif>100.0000</pDif><vICMSDif>9.00</vICMSDif><vICMS>0.00</vICMS>"));
        assert!(matches!(
            gerar_nfe(&normal(CstIcms::Diferimento, Some(180_000), None, None)),
            Err(NfeInvalida::CampoDoCst { campo: "pDif", .. })
        ));

        for cst in [CstIcms::Isenta, CstIcms::NaoTributada, CstIcms::Suspensao] {
            // A alíquota que o CST não usa é ignorada.
            let xml = gerar_nfe(&normal(cst, Some(180_000), Some(100_000), Some(100_000)))
                .unwrap()
                .xml;
            assert_eq!(
                grupo_icms(&xml),
                format!(
                    "<ICMS><ICMS40><orig>0</orig><CST>{}</CST></ICMS40></ICMS>",
                    cst.codigo()
                )
            );
            assert!(xml.contains("<ICMSTot><vBC>0.00</vBC><vICMS>0.00</vICMS>"));
        }

        let xml = gerar_nfe(&normal(CstIcms::Outras, None, None, None)).unwrap().xml;
        assert_eq!(
            grupo_icms(&xml),
            "<ICMS><ICMS90><orig>0</orig><CST>90</CST></ICMS90></ICMS>"
        );
        let xml = gerar_nfe(&normal(CstIcms::Outras, Some(120_000), Some(100_000), None))
            .unwrap()
            .xml;
        assert_eq!(
            grupo_icms(&xml),
            concat!(
                "<ICMS><ICMS90><orig>0</orig><CST>90</CST><modBC>3</modBC><vBC>90.00</vBC>",
                "<pRedBC>10.0000</pRedBC><pICMS>12.0000</pICMS><vICMS>10.80</vICMS></ICMS90></ICMS>"
            )
        );
        // Totais: soma dos itens, cada um arredondado (00 de 18% + 40).
        let mut d = normal(CstIcms::Integral, Some(180_000), None, None);
        d.itens = vec![
            item("1", 10_000, 3_300),
            item("2", 10_000, 3_300),
            item("3", 10_000, 3_300),
        ];
        for (i, it) in d.itens.iter_mut().enumerate() {
            it.icms = IcmsItem::Normal {
                cst: if i == 2 { CstIcms::Isenta } else { CstIcms::Integral },
                p_icms_e4: Some(180_000),
                p_red_bc_e4: None,
                p_dif_e4: None,
            };
        }
        // 0,33 × 18% = 0,0594 → 0,06 por item: 0,12, e não 0,66 × 18% = 0,1188.
        let v = calcular_valores(&d).unwrap();
        assert_eq!((v.v_bc_icms, v.v_icms), (66, 12));
    }

    /// Spec 0013, CA15: `cBenef` no `prod`, entre o `NCM` e o `CFOP`; sem ele, a tag não aparece.
    #[test]
    fn cbenef_no_prod() {
        let mut d = normal(CstIcms::Isenta, None, None, None);
        d.itens[0].c_benef = Some(CodigoBeneficio::parse("sem cbenef").unwrap());
        let xml = gerar_nfe(&d).unwrap().xml;
        assert!(
            xml.contains("<NCM>61091000</NCM><cBenef>SEM CBENEF</cBenef><CFOP>5102</CFOP>"),
            "{xml}"
        );
        d.itens[0].c_benef = Some(CodigoBeneficio::parse("SP123456").unwrap());
        assert!(gerar_nfe(&d).unwrap().xml.contains("<cBenef>SP123456</cBenef>"));
        assert!(!gerar_nfe(&dados_de_exemplo()).unwrap().xml.contains("cBenef"));
    }

    /// Spec 0013, R13: CRT 2 e 4 não emitem; o grupo do ICMS tem de ser o do CRT.
    #[test]
    fn crt_2_e_4_recusados() {
        for crt in [Crt::SimplesExcessoSublimite, Crt::Mei] {
            let mut d = dados_de_exemplo();
            d.emitente.crt = crt;
            assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::CrtSemEmissao)));
        }
        let mut d = dados_de_exemplo();
        d.emitente.crt = Crt::RegimeNormal;
        assert!(matches!(
            gerar_nfe(&d),
            Err(NfeInvalida::IcmsDoRegime { item: 1, crt: 3 })
        ));
        let mut d = normal(CstIcms::Isenta, None, None, None);
        d.emitente.crt = Crt::SimplesNacional;
        assert!(matches!(
            gerar_nfe(&d),
            Err(NfeInvalida::IcmsDoRegime { item: 1, crt: 1 })
        ));
    }

    /// Spec 0013, R11: `idDest` 1 com o destinatário em SP e 2 fora; o CFOP de cada item casa.
    #[test]
    fn cfop_casa_com_id_dest() {
        let xml = gerar_nfe(&dados_de_exemplo()).unwrap().xml;
        assert!(xml.contains("<idDest>1</idDest>") && xml.contains("<CFOP>5102</CFOP>"));
        let mut d = com_itens(2);
        para_mg(&mut d);
        d.itens[1].cfop = cfop("6108");
        let xml = gerar_nfe(&d).unwrap().xml;
        assert!(xml.contains("<idDest>2</idDest>"));
        assert!(xml.contains("<CFOP>6102</CFOP>") && xml.contains("<CFOP>6108</CFOP>"));
        assert!(xml.contains("<enderDest><xLgr>Rua de Teste</xLgr>"));
        assert!(xml.contains("<UF>MG</UF>"));
        d.itens[1].cfop = cfop("5102");
        assert!(matches!(
            gerar_nfe(&d),
            Err(NfeInvalida::CfopDoDestino {
                item: 2,
                id_dest: 2,
                prefixo: '6',
                ..
            })
        ));
        let mut d = dados_de_exemplo();
        d.itens[0].cfop = cfop("6102");
        assert!(matches!(
            gerar_nfe(&d),
            Err(NfeInvalida::CfopDoDestino {
                item: 1,
                id_dest: 1,
                prefixo: '5',
                ..
            })
        ));
    }

    fn classificacao(cst: CstIbsCbs, c_class_trib: &str, p_red_aliq_e4: Option<u32>) -> ClassificacaoIbsCbs {
        ClassificacaoIbsCbs {
            cst,
            c_class_trib: ClassTrib::parse(c_class_trib, cst).unwrap(),
            p_red_aliq_e4,
        }
    }

    /// O item de CA12 (CST 00, 18%, R$ 100,00) com as regras de 2027 do regime regular.
    fn regular_2027() -> DadosNfe {
        let mut d = normal(CstIcms::Integral, Some(180_000), None, None);
        d.emissao = DateTime::parse_from_rfc3339("2027-01-05T10:00:00-03:00").expect("data");
        d.tributacao = TributacaoIbsCbs::Regular2027(AliquotasIbsCbs::regular_2027());
        d
    }

    /// O `IBSCBS` do primeiro item.
    fn grupo_ibscbs(xml: &str) -> &str {
        let inicio = xml.find("<IBSCBS>").unwrap();
        let fim = xml.find("</IBSCBS>").unwrap();
        &xml[inicio..fim + "</IBSCBS>".len()]
    }

    /// Spec 0013, CA16: CRT 3 com as regras de 2027, base sem o ICMS e as alíquotas fixas.
    #[test]
    fn regular_2027_base_sem_icms() {
        let xml = gerar_nfe(&regular_2027()).unwrap().xml;
        // Base 100,00 − 18,00 = 82,00; IBS UF e Mun 0,05% = 0,041 → 0,04; CBS 10,4% = 8,528 → 8,53.
        assert_eq!(
            grupo_ibscbs(&xml),
            concat!(
                "<IBSCBS><CST>000</CST><cClassTrib>000001</cClassTrib><gIBSCBS><vBC>82.00</vBC>",
                "<gIBSUF><pIBSUF>0.0500</pIBSUF><vIBSUF>0.04</vIBSUF></gIBSUF>",
                "<gIBSMun><pIBSMun>0.0500</pIBSMun><vIBSMun>0.04</vIBSMun></gIBSMun><vIBS>0.08</vIBS>",
                "<gCBS><pCBS>10.4000</pCBS><vCBS>8.53</vCBS></gCBS></gIBSCBS></IBSCBS>"
            )
        );
        assert!(
            xml.contains(concat!(
                "<IBSCBSTot><vBCIBSCBS>82.00</vBCIBSCBS><gIBS><gIBSUF><vDif>0.00</vDif>",
                "<vDevTrib>0.00</vDevTrib><vIBSUF>0.04</vIBSUF></gIBSUF>"
            )),
            "{xml}"
        );
        assert!(xml.contains("<vIBS>0.08</vIBS><vCredPres>0.00</vCredPres>"));
        assert!(xml.contains("<vCBS>8.53</vCBS><vCredPres>0.00</vCredPres>"));
        // O vNF continua a soma dos vProd; não há `cAtivSN` nem `gTribSN`.
        assert!(xml.contains("<vNF>100.00</vNF>"));
        assert!(!xml.contains("cAtivSN") && !xml.contains("gTribSN"));
        // O regime regular é só do CRT 3, e o grupo do Simples só do CRT 1.
        let mut d = regular_2027();
        d.emitente.crt = Crt::SimplesNacional;
        d.itens[0].icms = IcmsItem::Simples(Csosn::SemCredito);
        assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::TributacaoDoRegime(1))));
        let mut d = regular_2027();
        d.tributacao = TributacaoIbsCbs::Simples(IbsCbsSimples::efetivas(5_000, 32_500));
        assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::TributacaoDoRegime(3))));
    }

    /// Spec 0013, CA16: CST 200 com `pRedAliq` 60% leva o `gRed` nos três grupos.
    #[test]
    fn cst_200_com_gred() {
        let mut d = regular_2027();
        d.itens[0].ibs_cbs = classificacao(CstIbsCbs::AliquotaReduzida, "200003", Some(600_000));
        let xml = gerar_nfe(&d).unwrap().xml;
        // pAliqEfet = alíquota × 0,4: 0,02% e 4,16%; 82,00 × 0,02% = 0,0164 → 0,02 e × 4,16% = 3,4112 → 3,41.
        assert_eq!(
            grupo_ibscbs(&xml),
            concat!(
                "<IBSCBS><CST>200</CST><cClassTrib>200003</cClassTrib><gIBSCBS><vBC>82.00</vBC>",
                "<gIBSUF><pIBSUF>0.0500</pIBSUF><gRed><pRedAliq>60.0000</pRedAliq><pAliqEfet>0.0200</pAliqEfet>",
                "</gRed><vIBSUF>0.02</vIBSUF></gIBSUF>",
                "<gIBSMun><pIBSMun>0.0500</pIBSMun><gRed><pRedAliq>60.0000</pRedAliq><pAliqEfet>0.0200</pAliqEfet>",
                "</gRed><vIBSMun>0.02</vIBSMun></gIBSMun><vIBS>0.04</vIBS>",
                "<gCBS><pCBS>10.4000</pCBS><gRed><pRedAliq>60.0000</pRedAliq><pAliqEfet>4.1600</pAliqEfet>",
                "</gRed><vCBS>3.41</vCBS></gCBS></gIBSCBS></IBSCBS>"
            )
        );
        // A alíquota efetiva é arredondada meio para cima nas 4 casas.
        assert_eq!(aliquota_efetiva(500, Some(333_333)), 333);
        assert_eq!(aliquota_efetiva(104_000, None), 104_000);
        for ruim in [None, Some(0), Some(1_000_000)] {
            d.itens[0].ibs_cbs = classificacao(CstIbsCbs::AliquotaReduzida, "200003", ruim);
            assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::ReducaoIbsCbs(1))), "{ruim:?}");
        }
        // No Simples, o CST 200 é recusado com o número do item.
        let mut d = com_itens(2);
        d.tributacao = simples(5_000, 32_500).tributacao;
        d.itens[1].ibs_cbs = classificacao(CstIbsCbs::AliquotaReduzida, "200003", Some(600_000));
        assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::ReducaoNoSimples(2))));
        // O cClassTrib tem de começar pelo CST do item, mesmo montado à mão.
        let mut d = regular_2027();
        d.itens[0].ibs_cbs = ClassificacaoIbsCbs {
            cst: CstIbsCbs::AliquotaReduzida,
            ..classificacao(CstIbsCbs::Integral, "000001", Some(600_000))
        };
        assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::ClassTribDoCst(1))));
    }

    /// Spec 0013, CA16 e CA17: o item imune (410) sai só com o CST e o `cClassTrib`, e fica fora
    /// da base e dos totais do IBS/CBS, no regime regular e no Simples.
    #[test]
    fn cst_410_fora_dos_totais() {
        let mut d = regular_2027();
        d.itens.push(Item {
            ibs_cbs: classificacao(CstIbsCbs::Imunidade, "410001", None),
            ..d.itens[0].clone()
        });
        d.itens[1].codigo = "002".into();
        let xml = gerar_nfe(&d).unwrap().xml;
        assert!(
            xml.contains("<IBSCBS><CST>410</CST><cClassTrib>410001</cClassTrib></IBSCBS>"),
            "{xml}"
        );
        assert!(xml.contains("<IBSCBSTot><vBCIBSCBS>82.00</vBCIBSCBS>"));
        assert!(xml.contains("<vCBS>8.53</vCBS><vCredPres>"));
        // O ICMS do item imune continua no ICMSTot, e o vNF soma os dois.
        assert!(xml.contains("<ICMSTot><vBC>200.00</vBC><vICMS>36.00</vICMS>"));
        assert!(xml.contains("<vNF>200.00</vNF>"));

        let mut d = simples(5_000, 32_500);
        d.itens = vec![item("1", 10_000, 100_000), item("2", 10_000, 200_000)];
        d.itens[1].ibs_cbs = classificacao(CstIbsCbs::Imunidade, "410001", None);
        let xml = gerar_nfe(&d).unwrap().xml;
        assert_eq!(xml.matches("<gTribSN><gIBSSN>").count(), 1, "{xml}");
        assert!(xml.contains("<IBSCBS><CST>410</CST><cClassTrib>410001</cClassTrib></IBSCBS>"));
        assert!(
            xml.contains(concat!(
                "<IBSCBSTot><vBCIBSCBS>10.00</vBCIBSCBS>",
                "<gTribSN><vIBSSN>0.05</vIBSSN><vCBSSN>0.33</vCBSSN></gTribSN></IBSCBSTot>"
            )),
            "{xml}"
        );
        assert!(xml.contains("<vNF>30.00</vNF>"));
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

    /// Spec 0013, CA9, CA10, CA12, CA14 e CA15: os grupos do ICMS por item, o `cBenef` e a venda
    /// interestadual validam no XSD do PL_010h.
    #[test]
    #[ignore = "requer xmllint no PATH"]
    fn valida_no_xsd_oficial_icms_por_item() {
        let mut casos = Vec::new();
        let mut credito = dados_de_exemplo();
        credito.itens[0].icms = IcmsItem::Simples(Csosn::ComCredito);
        credito.p_cred_sn_e4 = Some(12_500);
        casos.push(credito);
        for csosn in [Csosn::IsencaoFaixa, Csosn::Imune, Csosn::NaoTributada] {
            let mut d = dados_de_exemplo();
            d.itens[0].icms = IcmsItem::Simples(csosn);
            d.itens[0].origem = Origem::EstrangeiraMercadoInterno;
            casos.push(d);
        }
        casos.extend([
            normal(CstIcms::Integral, Some(180_000), None, None),
            normal(CstIcms::ReducaoBase, Some(180_000), Some(333_300), None),
            normal(CstIcms::ReducaoBase, Some(180_000), Some(1_000_000), None),
            normal(CstIcms::Isenta, None, None, None),
            normal(CstIcms::NaoTributada, None, None, None),
            normal(CstIcms::Suspensao, None, None, None),
            normal(CstIcms::Diferimento, Some(180_000), None, Some(333_333)),
            normal(CstIcms::Diferimento, Some(180_000), Some(500_000), Some(1_000_000)),
            normal(CstIcms::Outras, None, None, None),
            normal(CstIcms::Outras, Some(120_000), Some(100_000), None),
            normal(CstIcms::Outras, Some(120_000), None, None),
        ]);
        for c_benef in ["SEM CBENEF", "SP123456", "SP12345678"] {
            let mut d = normal(CstIcms::Isenta, None, None, None);
            d.itens[0].c_benef = Some(CodigoBeneficio::parse(c_benef).unwrap());
            casos.push(d);
        }
        let mut interestadual = normal(CstIcms::Integral, Some(120_000), None, None);
        para_mg(&mut interestadual);
        interestadual.destinatario.ind_ie_dest = 1;
        interestadual.destinatario.ie = Some("0623079040081".into());
        interestadual.consumidor_final = false;
        casos.push(interestadual);
        let mut simples_mg = com_itens(3);
        para_mg(&mut simples_mg);
        casos.push(simples_mg);
        for dados in casos {
            let assinado = gerar_nfe(&dados).unwrap().assinar(&certificado()).unwrap();
            Xmllint::padrao()
                .validar(&assinado, Esquema::NFe)
                .unwrap_or_else(|e| panic!("{e}: {assinado}"));
        }
    }

    /// Spec 0013, CA16 e CA17: o regime regular de 2027, o `gRed` e o item imune validam no XSD.
    #[test]
    #[ignore = "requer xmllint no PATH"]
    fn valida_no_xsd_oficial_ibs_cbs_por_item() {
        let mut reduzida = regular_2027();
        reduzida.itens[0].ibs_cbs = classificacao(CstIbsCbs::AliquotaReduzida, "200003", Some(600_000));
        let mut imune = regular_2027();
        imune.itens[0].ibs_cbs = classificacao(CstIbsCbs::Imunidade, "410001", None);
        let mut misturada = regular_2027();
        misturada.itens = vec![
            item("1", 10_000, 100_000),
            item("2", 10_000, 200_000),
            item("3", 10_000, 300_000),
        ];
        for (i, it) in misturada.itens.iter_mut().enumerate() {
            it.icms = regular_2027().itens[0].icms.clone();
            it.ibs_cbs = match i {
                0 => ClassificacaoIbsCbs::integral(),
                1 => classificacao(CstIbsCbs::AliquotaReduzida, "200003", Some(333_333)),
                _ => classificacao(CstIbsCbs::Imunidade, "410001", None),
            };
        }
        let mut simples_imune = simples(5_000, 32_500);
        simples_imune.itens = vec![item("1", 10_000, 100_000), item("2", 10_000, 200_000)];
        simples_imune.itens[1].ibs_cbs = classificacao(CstIbsCbs::Imunidade, "410001", None);
        let mut ano_teste_reduzida = dados_de_exemplo();
        ano_teste_reduzida.itens[0].ibs_cbs = classificacao(CstIbsCbs::AliquotaReduzida, "200003", Some(600_000));
        for dados in [
            regular_2027(),
            reduzida,
            imune,
            misturada,
            simples_imune,
            ano_teste_reduzida,
        ] {
            let assinado = gerar_nfe(&dados).unwrap().assinar(&certificado()).unwrap();
            Xmllint::padrao()
                .validar(&assinado, Esquema::NFe)
                .unwrap_or_else(|e| panic!("{e}: {assinado}"));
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

    /// O `infCpl` do XML, sem as tags.
    fn inf_cpl(xml: &str) -> Option<&str> {
        let inicio = xml.find("<infCpl>")? + "<infCpl>".len();
        let fim = xml.find("</infCpl>")?;
        Some(&xml[inicio..fim])
    }

    fn com_texto(mut d: DadosNfe, texto: &str) -> DadosNfe {
        d.informacoes_complementares = Some(texto.into());
        d
    }

    /// CRT 1 com item 101, `pCredSN` 1,25% e o texto.
    fn credito_com_texto(texto: &str) -> DadosNfe {
        let mut d = com_texto(dados_de_exemplo(), texto);
        d.itens[0].icms = IcmsItem::Simples(Csosn::ComCredito);
        d.p_cred_sn_e4 = Some(12_500);
        d
    }

    /// Texto de 4.500 caracteres com acentos (spec 0014, CA6).
    fn texto_no_limite() -> String {
        let t = format!("{}Ação5", "Ação ".repeat(899));
        assert_eq!(t.chars().count(), MAX_INFORMACOES_COMPLEMENTARES);
        t
    }

    /// Spec 0014, CA1: CRT 1, sem item 101: a menção e o texto.
    #[test]
    fn ca1_inf_cpl_mencao_e_texto() {
        let d = com_texto(dados_de_exemplo(), "Pedido 123");
        let xml = gerar_nfe(&d).unwrap().xml;
        assert_eq!(
            inf_cpl(&xml),
            Some(format!("{MENCAO_SIMPLES_NACIONAL}; Pedido 123").as_str())
        );
        let valores = calcular_valores(&d).unwrap();
        assert_eq!(texto_inf_cpl(&d, &valores).as_deref(), inf_cpl(&xml));
    }

    /// Spec 0014, CA2: CRT 1 com item 101: menção, frase do crédito e texto.
    #[test]
    fn ca2_inf_cpl_mencao_credito_e_texto() {
        let xml = gerar_nfe(&credito_com_texto("Entrega em 10 dias")).unwrap().xml;
        let frase = frase_do_credito_simples(125, 12_500);
        assert_eq!(
            inf_cpl(&xml),
            Some(format!("{MENCAO_SIMPLES_NACIONAL}; {frase}; Entrega em 10 dias").as_str())
        );
    }

    /// Spec 0014, CA3: CRT 3 com texto: `infAdic` só com ele, entre `pag` e `infRespTec`; sem
    /// texto, sem `infAdic`.
    #[test]
    fn ca3_inf_cpl_regime_normal_so_com_texto() {
        let d = com_texto(normal(CstIcms::Integral, Some(180_000), None, None), "Contrato 7/2026");
        let xml = gerar_nfe(&d).unwrap().xml;
        assert_eq!(
            xml.matches("</pag><infAdic><infCpl>Contrato 7/2026</infCpl></infAdic><infRespTec>")
                .count(),
            1,
            "{xml}"
        );
        assert!(!xml.contains(MENCAO_SIMPLES_NACIONAL));
        let sem = normal(CstIcms::Integral, Some(180_000), None, None);
        let valores = calcular_valores(&sem).unwrap();
        assert_eq!(texto_inf_cpl(&sem, &valores), None);
        assert!(!gerar_nfe(&sem).unwrap().xml.contains("<infAdic>"));
    }

    /// Spec 0014, CA8: o texto sai pelo escape do gerador.
    #[test]
    fn ca8_inf_cpl_com_escape() {
        let xml = gerar_nfe(&com_texto(dados_de_exemplo(), "A & B <C>")).unwrap().xml;
        assert_eq!(
            inf_cpl(&xml),
            Some(format!("{MENCAO_SIMPLES_NACIONAL}; A &amp; B &lt;C&gt;").as_str())
        );
    }

    /// Spec 0014, R3: o gerador também recusa texto fora do `TString` ou longo demais.
    #[test]
    fn inf_cpl_fora_do_leiaute_recusado() {
        for ruim in ["", " A", "preço 10 €", "linha 1\nlinha 2"] {
            assert!(
                matches!(
                    gerar_nfe(&com_texto(dados_de_exemplo(), ruim)),
                    Err(NfeInvalida::Texto("infCpl"))
                ),
                "{ruim:?}"
            );
        }
        let longo = format!("{}x", texto_no_limite());
        assert!(matches!(
            gerar_nfe(&com_texto(dados_de_exemplo(), &longo)),
            Err(NfeInvalida::Formato { campo: "infCpl", .. })
        ));
        assert!(gerar_nfe(&credito_com_texto(&texto_no_limite())).is_ok());
    }

    /// Spec 0014, CA1, CA2, CA3, CA6 e CA8: o `infCpl` com o texto valida no XSD do PL_010h.
    #[test]
    #[ignore = "requer xmllint no PATH"]
    fn valida_no_xsd_oficial_inf_cpl() {
        for dados in [
            com_texto(dados_de_exemplo(), "Pedido 123"),
            credito_com_texto("Entrega em 10 dias"),
            com_texto(normal(CstIcms::Integral, Some(180_000), None, None), "Contrato 7/2026"),
            credito_com_texto(&texto_no_limite()),
            com_texto(dados_de_exemplo(), "A & B <C>"),
        ] {
            let assinado = gerar_nfe(&dados).unwrap().assinar(&certificado()).unwrap();
            Xmllint::padrao().validar(&assinado, Esquema::NFe).unwrap();
        }
    }

    /// Spec 0014, CA8: a NF-e com `&`, `<` e `>` no `infCpl` tem a assinatura conferida por uma
    /// implementação independente (xmlsec1).
    #[test]
    #[ignore = "requer xmlsec1 no PATH"]
    fn assinatura_do_inf_cpl_confere_com_xmlsec1() {
        let dir = std::env::temp_dir().join("nfe-xml-xmlsec1-infcpl");
        std::fs::create_dir_all(&dir).unwrap();
        let arquivo = dir.join("nfe-assinada.xml");
        let assinado = gerar_nfe(&com_texto(dados_de_exemplo(), "A & B <C>"))
            .unwrap()
            .assinar(&certificado())
            .unwrap();
        std::fs::write(&arquivo, assinado).unwrap();
        let saida = std::process::Command::new("xmlsec1")
            .args([
                "--verify",
                "--insecure",
                "--id-attr:Id",
                "http://www.portalfiscal.inf.br/nfe:infNFe",
            ])
            .arg(&arquivo)
            .output()
            .unwrap();
        assert!(saida.status.success(), "{}", String::from_utf8_lossy(&saida.stderr));
    }

    /// Spec 0015, R4, com a spec 0014: a nota sem o grupo continua com o `infCpl` completo, com a
    /// menção do Simples, a frase do crédito e o texto digitado.
    #[test]
    fn dispensa_simples_com_informacoes_complementares() {
        let mut d = credito_com_texto("Pedido 123");
        d.tributacao = TributacaoIbsCbs::DispensaSimples;
        let xml = gerar_nfe(&d).unwrap().xml;
        assert!(!xml.contains("IBSCBS"));
        let frase = frase_do_credito_simples(125, 12_500);
        assert_eq!(
            inf_cpl(&xml),
            Some(format!("{MENCAO_SIMPLES_NACIONAL}; {frase}; Pedido 123").as_str())
        );
    }

    /// Os `infAdProd` do XML, um por `det`, sem as tags (`None` no item sem a tag).
    fn inf_ad_prod(xml: &str) -> Vec<Option<&str>> {
        xml.split("<det nItem=")
            .skip(1)
            .map(|det| {
                let det = &det[..det.find("</det>").unwrap()];
                let inicio = det.find("<infAdProd>")? + "<infAdProd>".len();
                Some(&det[inicio..det.find("</infAdProd>").unwrap()])
            })
            .collect()
    }

    /// Dois itens: o 1º com `texto`, o 2º sem.
    fn com_inf_ad_prod(mut d: DadosNfe, texto: &str) -> DadosNfe {
        let mut segundo = item("2", 10_000, 123_456);
        segundo.icms = d.itens[0].icms.clone();
        d.itens[0].informacoes_adicionais = Some(texto.into());
        d.itens.push(segundo);
        d
    }

    /// As quatro variantes do IBS/CBS (spec 0018, CA1): ano-teste 2026, Simples 2027, Regular 2027
    /// e dispensa do Simples.
    fn quatro_variantes(texto: &str) -> [DadosNfe; 4] {
        [
            com_inf_ad_prod(dados_de_exemplo(), texto),
            com_inf_ad_prod(simples(5_000, 32_500), texto),
            com_inf_ad_prod(regular_2027(), texto),
            com_inf_ad_prod(dispensa(), texto),
        ]
    }

    /// Texto de 500 caracteres com acentos (spec 0018, CA5).
    fn inf_ad_prod_no_limite() -> String {
        let t = format!("{}Placa", "Ação ".repeat(99));
        assert_eq!(t.chars().count(), MAX_INF_AD_PROD);
        t
    }

    /// Spec 0018, CA1: o item com texto tem o `infAdProd` logo depois do `imposto`; o item sem
    /// texto não tem a tag. Vale nas quatro variantes do IBS/CBS.
    #[test]
    fn ca1_inf_ad_prod_so_no_item_com_texto() {
        for d in quatro_variantes("VEICULO PLACA CNR 2E38") {
            let xml = gerar_nfe(&d).unwrap().xml;
            assert_eq!(inf_ad_prod(&xml), [Some("VEICULO PLACA CNR 2E38"), None], "{xml}");
            assert_eq!(
                xml.matches("</imposto><infAdProd>VEICULO PLACA CNR 2E38</infAdProd></det>")
                    .count(),
                1,
                "{xml}"
            );
            assert_eq!(xml.matches("</imposto></det>").count(), 1, "{xml}");
        }
    }

    /// Spec 0018, CA3: o texto sai pelo escape do gerador.
    #[test]
    fn ca3_inf_ad_prod_com_escape() {
        let xml = gerar_nfe(&com_inf_ad_prod(dados_de_exemplo(), "A & B <C>"))
            .unwrap()
            .xml;
        assert_eq!(inf_ad_prod(&xml), [Some("A &amp; B &lt;C&gt;"), None]);
    }

    /// Spec 0018, R5: o gerador também recusa texto fora do `TString` ou longo demais.
    #[test]
    fn inf_ad_prod_fora_do_leiaute_recusado() {
        for ruim in ["", " A", "Frete 10 €", "linha 1\nlinha 2"] {
            assert!(
                matches!(
                    gerar_nfe(&com_inf_ad_prod(dados_de_exemplo(), ruim)),
                    Err(NfeInvalida::Texto("infAdProd"))
                ),
                "{ruim:?}"
            );
        }
        let longo = format!("{}x", inf_ad_prod_no_limite());
        assert!(matches!(
            gerar_nfe(&com_inf_ad_prod(dados_de_exemplo(), &longo)),
            Err(NfeInvalida::Formato { campo: "infAdProd", .. })
        ));
        assert!(gerar_nfe(&com_inf_ad_prod(dados_de_exemplo(), &inf_ad_prod_no_limite())).is_ok());
    }

    /// Spec 0018, CA1, CA3 e CA5: o `infAdProd` valida no XSD do PL_010h nas quatro variantes, com
    /// escape e no limite de 500 caracteres com acentos.
    #[test]
    #[ignore = "requer xmllint no PATH"]
    fn valida_no_xsd_oficial_inf_ad_prod() {
        let variantes = [
            quatro_variantes("VEICULO PLACA CNR 2E38"),
            quatro_variantes(&inf_ad_prod_no_limite()),
        ];
        for dados in variantes
            .into_iter()
            .flatten()
            .chain([com_inf_ad_prod(dados_de_exemplo(), "A & B <C>")])
        {
            let assinado = gerar_nfe(&dados).unwrap().assinar(&certificado()).unwrap();
            Xmllint::padrao()
                .validar(&assinado, Esquema::NFe)
                .unwrap_or_else(|e| panic!("{e}: {assinado}"));
        }
    }

    /// Spec 0018, CA3: a NF-e com `&`, `<` e `>` no `infAdProd` tem a assinatura conferida por uma
    /// implementação independente (xmlsec1).
    #[test]
    #[ignore = "requer xmlsec1 no PATH"]
    fn assinatura_do_inf_ad_prod_confere_com_xmlsec1() {
        let dir = std::env::temp_dir().join("nfe-xml-xmlsec1-infadprod");
        std::fs::create_dir_all(&dir).unwrap();
        let arquivo = dir.join("nfe-assinada.xml");
        let assinado = gerar_nfe(&com_inf_ad_prod(dados_de_exemplo(), "A & B <C>"))
            .unwrap()
            .assinar(&certificado())
            .unwrap();
        std::fs::write(&arquivo, assinado).unwrap();
        let saida = std::process::Command::new("xmlsec1")
            .args([
                "--verify",
                "--insecure",
                "--id-attr:Id",
                "http://www.portalfiscal.inf.br/nfe:infNFe",
            ])
            .arg(&arquivo)
            .output()
            .unwrap();
        assert!(saida.status.success(), "{}", String::from_utf8_lossy(&saida.stderr));
    }

    /// Spec 0015, CA5: a nota sem o grupo IBS/CBS valida no XSD do PL_010h.
    #[test]
    #[ignore = "requer xmllint no PATH"]
    fn valida_no_xsd_oficial_dispensa_simples() {
        let mut dois = dispensa();
        dois.itens = vec![item("1", 20_000, 500_000), item("2", 10_000, 123_456)];
        let mut producao = dispensa();
        producao.ambiente = Ambiente::Producao;
        let mut credito = dispensa();
        credito.itens[0].icms = IcmsItem::Simples(Csosn::ComCredito);
        credito.p_cred_sn_e4 = Some(12_500);
        let mut muitos = com_itens(MAX_ITENS);
        muitos.tributacao = TributacaoIbsCbs::DispensaSimples;
        let mut com_texto = credito_com_texto(&texto_no_limite());
        com_texto.tributacao = TributacaoIbsCbs::DispensaSimples;
        for dados in [dispensa(), dois, producao, credito, muitos, com_texto] {
            let assinado = gerar_nfe(&dados).unwrap().assinar(&certificado()).unwrap();
            Xmllint::padrao()
                .validar(&assinado, Esquema::NFe)
                .unwrap_or_else(|e| panic!("{e}: {assinado}"));
        }
    }
}
