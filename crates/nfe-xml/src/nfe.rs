//! Montagem da NF-e mínima da Fase 0 (spec 0001, R5): leiaute 4.00 com o grupo IBS/CBS,
//! emitente do Simples Nacional (CRT 1), um item com CSOSN 102, venda interna (`idDest` 1,
//! CFOP 5102), sem transporte (`modFrete` 9), um pagamento e `infRespTec`. Sempre homologação.
//!
//! A ordem dos elementos segue `xsd/nfe-v4.00/leiauteNFe_v4.00.xsd`; o teste
//! `valida_no_xsd_oficial` confere com o `xmllint`.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use chrono::{DateTime, Datelike, FixedOffset};
use nfe_core::{
    CamposChave, ChaveAcesso, ChaveInvalida, Cnpj, CodigoNumerico, Cpf, MODELO_NFE, NumeroNf, Serie, TP_EMIS_NORMAL,
    Uf, texto_tstring_valido,
};
use sha1::{Digest, Sha1};

use crate::assinatura::{Assinante, ErroAssinatura, assinar};
use crate::escrita::Xml;

pub const NS_NFE: &str = "http://www.portalfiscal.inf.br/nfe";
pub const VERSAO_NFE: &str = "4.00";

/// `tpAmb` 2: homologação. A Fase 0 não conhece Produção.
pub const TP_AMB_HOMOLOGACAO: &str = "2";

/// Nome exigido no destinatário em homologação (rejeição 598 sem ele).
pub const XNOME_HOMOLOGACAO: &str = "NF-E EMITIDA EM AMBIENTE DE HOMOLOGACAO - SEM VALOR FISCAL";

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
    /// Ignorado em homologação: o `xNome` é sempre [`XNOME_HOMOLOGACAO`].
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
    pub emitente: Emitente,
    pub destinatario: Destinatario,
    pub item: Item,
    pub ibs_cbs: IbsCbs,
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
    texto("cProd", &d.item.codigo)?;
    texto("xProd", &d.item.descricao)?;
    digitos("NCM", &d.item.ncm, &[8], "8 dígitos")?;
    texto("uCom", &d.item.unidade)?;
    digitos("CST do IBS/CBS", &d.ibs_cbs.cst, &[3], "3 dígitos")?;
    digitos("cClassTrib", &d.ibs_cbs.c_class_trib, &[6], "6 dígitos")?;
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

    for (campo, aliquota) in [
        ("pIBSUF", d.ibs_cbs.p_ibs_uf_e4),
        ("pIBSMun", d.ibs_cbs.p_ibs_mun_e4),
        ("pCBS", d.ibs_cbs.p_cbs_e4),
    ] {
        if aliquota > MAX_ALIQUOTA_E4 {
            return Err(NfeInvalida::ValorGrandeDemais(campo));
        }
    }
    let v_prod = valor_do_item(d.item.quantidade_e4, d.item.valor_unitario_e4)?;
    if v_prod == 0 {
        return Err(NfeInvalida::ValorZero);
    }
    let v_ibs_uf = aplicar_aliquota(v_prod, d.ibs_cbs.p_ibs_uf_e4);
    let v_ibs_mun = aplicar_aliquota(v_prod, d.ibs_cbs.p_ibs_mun_e4);
    let v_ibs = v_ibs_uf + v_ibs_mun;
    let v_cbs = aplicar_aliquota(v_prod, d.ibs_cbs.p_cbs_e4);
    let zero = centavos(0);

    let mut x = Xml::com_declaracao(8 * 1024);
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
    x.campo("tpAmb", TP_AMB_HOMOLOGACAO);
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
    x.campo("xNome", XNOME_HOMOLOGACAO);
    escrever_endereco(&mut x, "enderDest", &de.endereco);
    x.campo("indIEDest", de.ind_ie_dest.to_string());
    x.opcional("IE", de.ie.as_deref());
    x.opcional("email", de.email.as_deref());
    x.fechar("dest");

    let it = &d.item;
    x.abrir_com("det", &[("nItem", "1")]);
    x.abrir("prod");
    x.campo("cProd", &it.codigo);
    x.campo("cEAN", "SEM GTIN");
    x.campo("xProd", &it.descricao);
    x.campo("NCM", &it.ncm);
    x.campo("CFOP", "5102");
    x.campo("uCom", &it.unidade);
    x.campo("qCom", decimal_e4(it.quantidade_e4));
    x.campo("vUnCom", decimal_2_a_4_casas(it.valor_unitario_e4));
    x.campo("vProd", centavos(v_prod));
    x.campo("cEANTrib", "SEM GTIN");
    x.campo("uTrib", &it.unidade);
    x.campo("qTrib", decimal_e4(it.quantidade_e4));
    x.campo("vUnTrib", decimal_2_a_4_casas(it.valor_unitario_e4));
    x.campo("indTot", "1");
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
    let ib = &d.ibs_cbs;
    x.abrir("IBSCBS");
    x.campo("CST", &ib.cst);
    x.campo("cClassTrib", &ib.c_class_trib);
    x.abrir("gIBSCBS");
    x.campo("vBC", centavos(v_prod));
    x.abrir("gIBSUF");
    x.campo("pIBSUF", decimal_e4(ib.p_ibs_uf_e4.into()));
    x.campo("vIBSUF", centavos(v_ibs_uf));
    x.fechar("gIBSUF");
    x.abrir("gIBSMun");
    x.campo("pIBSMun", decimal_e4(ib.p_ibs_mun_e4.into()));
    x.campo("vIBSMun", centavos(v_ibs_mun));
    x.fechar("gIBSMun");
    x.campo("vIBS", centavos(v_ibs));
    x.abrir("gCBS");
    x.campo("pCBS", decimal_e4(ib.p_cbs_e4.into()));
    x.campo("vCBS", centavos(v_cbs));
    x.fechar("gCBS");
    x.fechar("gIBSCBS");
    x.fechar("IBSCBS");
    x.fechar("imposto");
    x.fechar("det");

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
    x.campo("vProd", centavos(v_prod));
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
    x.campo("vNF", centavos(v_prod));
    x.fechar("ICMSTot");
    x.abrir("IBSCBSTot");
    x.campo("vBCIBSCBS", centavos(v_prod));
    x.abrir("gIBS");
    x.abrir("gIBSUF");
    x.campo("vDif", &zero);
    x.campo("vDevTrib", &zero);
    x.campo("vIBSUF", centavos(v_ibs_uf));
    x.fechar("gIBSUF");
    x.abrir("gIBSMun");
    x.campo("vDif", &zero);
    x.campo("vDevTrib", &zero);
    x.campo("vIBSMun", centavos(v_ibs_mun));
    x.fechar("gIBSMun");
    x.campo("vIBS", centavos(v_ibs));
    x.campo("vCredPres", &zero);
    x.campo("vCredPresCondSus", &zero);
    x.fechar("gIBS");
    x.abrir("gCBS");
    x.campo("vDif", &zero);
    x.campo("vDevTrib", &zero);
    x.campo("vCBS", centavos(v_cbs));
    x.campo("vCredPres", &zero);
    x.campo("vCredPresCondSus", &zero);
    x.fechar("gCBS");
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
    x.campo("vPag", centavos(if sem_pagamento { 0 } else { v_prod }));
    // Cartão de crédito, de débito e PIX exigem o grupo `card` (rejeição 391). Sem integração com
    // a automação da empresa (POS avulso, PIX recebido fora do sistema), basta `tpIntegra` 2.
    if TPAG_COM_CARTAO.contains(&d.forma_pagamento.as_str()) {
        x.abrir("card");
        x.campo("tpIntegra", "2");
        x.fechar("card");
    }
    x.fechar("detPag");
    x.fechar("pag");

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
        item: Item {
            codigo: "001".into(),
            descricao: "Produto de teste".into(),
            ncm: "61091000".into(),
            unidade: "UN".into(),
            quantidade_e4: 20_000,
            valor_unitario_e4: 500_000,
        },
        ibs_cbs: IbsCbs::ano_teste_2026(),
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
        d.item.quantidade_e4 = u64::MAX;
        assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::ValorGrandeDemais("qCom"))));
        let mut d = dados_de_exemplo();
        d.item.valor_unitario_e4 = u64::MAX;
        assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::ValorGrandeDemais("vUnCom"))));
        // Os dois no limite: o produto passa de 13 dígitos inteiros.
        let mut d = dados_de_exemplo();
        d.item.quantidade_e4 = MAX_QUANTIDADE_E4;
        d.item.valor_unitario_e4 = MAX_VALOR_UNITARIO_E4;
        assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::ValorGrandeDemais("vProd"))));
        let mut d = dados_de_exemplo();
        d.ibs_cbs.p_cbs_e4 = u32::MAX;
        assert!(matches!(gerar_nfe(&d), Err(NfeInvalida::ValorGrandeDemais("pCBS"))));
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

    #[test]
    fn xml_da_fase_0_nao_muda() {
        // Gerado antes do preço com 4 casas: o XML de um mesmo `DadosNfe` não muda (spec 0003).
        // O arquivo termina com uma quebra de linha (hook `end-of-file-fixer`), que o XML não tem.
        let esperado = include_str!("../tests/fixtures/nfe-fase0.xml");
        let esperado = esperado.strip_suffix('\n').unwrap_or(esperado);
        assert_eq!(gerar_nfe(&dados_de_exemplo()).unwrap().xml, esperado);
    }

    #[test]
    fn preco_unitario_com_ate_4_casas() {
        let mut d = dados_de_exemplo();
        // 3 × 12,3456 = 37,0368 → 37,04.
        d.item.quantidade_e4 = 30_000;
        d.item.valor_unitario_e4 = 123_456;
        let xml = gerar_nfe(&d).unwrap().xml;
        assert!(xml.contains("<vUnCom>12.3456</vUnCom>"));
        assert!(xml.contains("<vUnTrib>12.3456</vUnTrib>"));
        assert!(xml.contains("<vProd>37.04</vProd>"));
        // 1 × 0,125 = 0,125 → 0,13 (meio para cima); 3ª casa sem zero à direita.
        d.item.quantidade_e4 = 10_000;
        d.item.valor_unitario_e4 = 1_250;
        let xml = gerar_nfe(&d).unwrap().xml;
        assert!(xml.contains("<vUnCom>0.125</vUnCom>"));
        assert!(xml.contains("<vProd>0.13</vProd>"));
        // Zeros depois da 2ª casa são cortados.
        d.item.valor_unitario_e4 = 105_000;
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
        d.item.descricao = "Parafuso <M8> & porca".into();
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
        quatro_casas.item.valor_unitario_e4 = 123_456;
        let mut sem_pagamento = dados_de_exemplo();
        sem_pagamento.forma_pagamento = TPAG_SEM_PAGAMENTO.into();
        let mut pix = dados_de_exemplo();
        pix.forma_pagamento = "17".into();
        for dados in [dados_de_exemplo(), d, quatro_casas, sem_pagamento, pix] {
            let assinado = gerar_nfe(&dados).unwrap().assinar(&certificado()).unwrap();
            Xmllint::padrao().validar(&assinado, Esquema::NFe).unwrap();
        }
    }
}
