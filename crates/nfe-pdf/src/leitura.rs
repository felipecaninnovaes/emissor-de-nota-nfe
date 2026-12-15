//! Leitura do `nfeProc` para o DANFE (spec 0007, R11): só o que está no XML, como está no XML.
//!
//! Os valores ficam crus (`"1234.56"`, data ISO, CNPJ sem máscara); o desenho os formata com
//! [`crate::formato`]. Elemento ausente vira texto vazio, e os campos que a NT 2026.010 só exibe
//! quando existem no XML (condicionados) são `Option`, para separar "ausente" de "0.00".

use roxmltree::{Document as Xml, Node};

use crate::danfe::ErroPdf;

const NS_NFE: &str = "http://www.portalfiscal.inf.br/nfe";

/// Campos do `nfeProc` que vão para o DANFE.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DadosDanfe {
    pub chave: String,
    pub numero: String,
    pub serie: String,
    /// `dhEmi`, ISO.
    pub emissao: String,
    /// `dhSaiEnt`, ISO; vazio quando o XML não tem.
    pub saida_entrada: String,
    /// `tpNF`: "0" entrada, "1" saída.
    pub tipo_nf: String,
    pub natureza_operacao: String,
    pub homologacao: bool,
    pub emitente: Participante,
    pub destinatario: Participante,
    /// Um por `det`, na ordem do XML.
    pub itens: Vec<ItemDanfe>,
    pub totais: Totais,
    pub transporte: Transporte,
    /// `infAdic/infCpl`.
    pub info_complementar: String,
    /// `infAdic/infAdFisco`.
    pub info_fisco: String,
    pub protocolo: String,
    /// `dhRecbto` do protocolo, ISO.
    pub data_autorizacao: String,
    /// Nota com cancelamento registrado: o DANFE leva a marca "CANCELADA" (spec 0005, R9). Não vem
    /// do `nfeProc`; quem gera decide.
    pub cancelada: bool,
}

/// Emitente ou destinatário.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Participante {
    pub nome: String,
    /// CNPJ ou CPF, sem máscara.
    pub documento: String,
    pub ie: String,
    /// IE do substituto tributário (só emitente).
    pub iest: String,
    /// Código do regime tributário (só emitente).
    pub crt: String,
    pub endereco: Endereco,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Endereco {
    pub logradouro: String,
    pub numero: String,
    pub complemento: String,
    pub bairro: String,
    pub municipio: String,
    pub uf: String,
    pub cep: String,
    pub fone: String,
}

/// Totais de `ICMSTot`, `IBSCBSTot` e `ISTot`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Totais {
    pub v_bc: String,
    pub v_icms: String,
    pub v_bc_st: String,
    pub v_st: String,
    pub v_prod: String,
    pub v_frete: String,
    pub v_seg: String,
    pub v_desc: String,
    pub v_outro: String,
    pub v_ipi: String,
    pub v_fcp: String,
    pub v_fcp_st: String,
    pub v_nf: String,
    pub v_icms_uf_dest: Option<String>,
    pub v_fcp_uf_dest: Option<String>,
    pub q_bc_mono: Option<String>,
    pub v_icms_mono: Option<String>,
    pub q_bc_mono_reten: Option<String>,
    pub v_icms_mono_reten: Option<String>,
    /// `gCBS/vCBS` ou, no Simples de 2027, `gTribSN/vCBSSN` (spec 0012, R9).
    pub v_cbs: String,
    pub v_ibs_uf: String,
    pub v_ibs_mun: String,
    /// `gTribSN/vIBSSN` do `IBSCBSTot`: só na nota do Simples de 2027.
    pub v_ibs_sn: Option<String>,
    pub v_is: String,
    pub v_ibs_mono: Option<String>,
    pub v_cbs_mono: Option<String>,
    pub v_ibs_mono_reten: Option<String>,
    pub v_cbs_mono_reten: Option<String>,
}

/// Grupo `transp`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Transporte {
    pub modalidade: String,
    pub nome: String,
    /// CNPJ ou CPF do transportador, sem máscara.
    pub documento: String,
    pub ie: String,
    pub endereco: String,
    pub municipio: String,
    pub uf: String,
    pub antt: String,
    pub placa: String,
    pub uf_veiculo: String,
    /// Um por `vol`, na ordem do XML.
    pub volumes: Vec<Volume>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Volume {
    pub quantidade: String,
    pub especie: String,
    pub marca: String,
    pub numeracao: String,
    pub peso_bruto: String,
    pub peso_liquido: String,
}

/// Campos de um `det` que vão para o quadro de produtos. Vazio = elemento ausente no XML.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemDanfe {
    pub codigo: String,
    pub descricao: String,
    /// `infAdProd`.
    pub info_adicional: String,
    pub ncm: String,
    pub cfop: String,
    pub unidade: String,
    pub quantidade: String,
    pub valor_unitario: String,
    pub valor: String,
    /// `orig` + `CST` do grupo de ICMS (regime normal).
    pub cst: String,
    /// `orig` + `CSOSN` do grupo de ICMS (Simples Nacional).
    pub csosn: String,
    pub icms_bc: String,
    pub icms_aliquota: String,
    pub icms_valor: String,
    pub ipi_bc: String,
    pub ipi_aliquota: String,
    pub ipi_valor: String,
    pub c_class_trib: String,
    pub ibs_cbs_bc: String,
    /// `pIBSUF`, ou o `pAliqEfet` do `gRed` quando houver (NT 2026.010, 4.3).
    pub ibs_uf_aliquota: String,
    pub ibs_uf_valor: String,
    pub ibs_mun_aliquota: String,
    pub ibs_mun_valor: String,
    /// `pCBS` (ou `pAliqEfet`) ou, no Simples de 2027, `pCBSSN`.
    pub cbs_aliquota: String,
    pub cbs_valor: String,
    /// `gTribSN/gIBSSN` (`pIBSSN`, `vIBSSN`): só no item do Simples de 2027 (spec 0012, R9).
    pub ibs_sn: Option<(String, String)>,
    pub is_bc: String,
    pub is_aliquota: String,
    pub is_valor: String,
}

fn e(no: &Node<'_, '_>, nome: &str) -> bool {
    no.is_element() && no.tag_name().name() == nome && no.tag_name().namespace() == Some(NS_NFE)
}

fn achar<'a, 'i>(no: Node<'a, 'i>, caminho: &[&str]) -> Option<Node<'a, 'i>> {
    caminho
        .iter()
        .try_fold(no, |atual, nome| atual.children().find(|n| e(n, nome)))
}

/// Texto do elemento em `caminho`, se ele existir.
fn opcional(no: Node<'_, '_>, caminho: &[&str]) -> Option<String> {
    achar(no, caminho).map(|n| n.text().unwrap_or_default().trim().to_string())
}

fn texto(no: Node<'_, '_>, caminho: &[&str]) -> String {
    opcional(no, caminho).unwrap_or_default()
}

/// Igual a [`texto`], partindo de um nó que pode não existir.
fn texto_em(no: Option<Node<'_, '_>>, caminho: &[&str]) -> String {
    no.map(|n| texto(n, caminho)).unwrap_or_default()
}

/// CNPJ ou CPF de um grupo que tem um dos dois.
fn documento(no: Option<Node<'_, '_>>) -> String {
    let cnpj = texto_em(no, &["CNPJ"]);
    if cnpj.is_empty() { texto_em(no, &["CPF"]) } else { cnpj }
}

fn endereco(no: Option<Node<'_, '_>>) -> Endereco {
    let t = |c: &str| texto_em(no, &[c]);
    Endereco {
        logradouro: t("xLgr"),
        numero: t("nro"),
        complemento: t("xCpl"),
        bairro: t("xBairro"),
        municipio: t("xMun"),
        uf: t("UF"),
        cep: t("CEP"),
        fone: t("fone"),
    }
}

/// Alíquota do grupo `g` (`gIBSUF`, `gIBSMun` ou `gCBS`): a efetiva do `gRed`, quando houver.
fn aliquota_ibs_cbs(g: Option<Node<'_, '_>>, campo: &str) -> String {
    match g.and_then(|g| achar(g, &["gRed", "pAliqEfet"])) {
        Some(efetiva) => efetiva.text().unwrap_or_default().trim().to_string(),
        None => texto_em(g, &[campo]),
    }
}

fn item(det: Node<'_, '_>) -> ItemDanfe {
    let p = |c: &str| texto(det, &["prod", c]);
    let imposto = achar(det, &["imposto"]);
    // O grupo de ICMS tem um filho por situação (ICMS00, ICMSSN102, ...).
    let icms = imposto
        .and_then(|i| achar(i, &["ICMS"]))
        .and_then(|g| g.children().find(Node::is_element));
    let i = |c: &str| texto_em(icms, &[c]);
    let origem_mais = |c: &str| {
        let v = i(c);
        if v.is_empty() { v } else { format!("{}{v}", i("orig")) }
    };
    let ipi = imposto.and_then(|i| achar(i, &["IPI", "IPITrib"]));
    let ibscbs = imposto.and_then(|i| achar(i, &["IBSCBS"]));
    let g = ibscbs.and_then(|n| achar(n, &["gIBSCBS"]));
    let uf = g.and_then(|n| achar(n, &["gIBSUF"]));
    let mun = g.and_then(|n| achar(n, &["gIBSMun"]));
    let cbs = g.and_then(|n| achar(n, &["gCBS"]));
    // Simples de 2027 (spec 0012): `gTribSN` no lugar do `gIBSCBS`.
    let sn = ibscbs.and_then(|n| achar(n, &["gTribSN"]));
    let cbs_sn = sn.and_then(|n| achar(n, &["gCBSSN"]));
    let is = imposto.and_then(|i| achar(i, &["IS"]));
    ItemDanfe {
        codigo: p("cProd"),
        descricao: p("xProd"),
        info_adicional: texto(det, &["infAdProd"]),
        ncm: p("NCM"),
        cfop: p("CFOP"),
        unidade: p("uCom"),
        quantidade: p("qCom"),
        valor_unitario: p("vUnCom"),
        valor: p("vProd"),
        cst: origem_mais("CST"),
        csosn: origem_mais("CSOSN"),
        icms_bc: i("vBC"),
        icms_aliquota: i("pICMS"),
        icms_valor: i("vICMS"),
        ipi_bc: texto_em(ipi, &["vBC"]),
        ipi_aliquota: texto_em(ipi, &["pIPI"]),
        ipi_valor: texto_em(ipi, &["vIPI"]),
        c_class_trib: texto_em(ibscbs, &["cClassTrib"]),
        ibs_cbs_bc: texto_em(g, &["vBC"]),
        ibs_uf_aliquota: aliquota_ibs_cbs(uf, "pIBSUF"),
        ibs_uf_valor: texto_em(uf, &["vIBSUF"]),
        ibs_mun_aliquota: aliquota_ibs_cbs(mun, "pIBSMun"),
        ibs_mun_valor: texto_em(mun, &["vIBSMun"]),
        cbs_aliquota: match cbs_sn {
            Some(_) => texto_em(cbs_sn, &["pCBSSN"]),
            None => aliquota_ibs_cbs(cbs, "pCBS"),
        },
        cbs_valor: match cbs_sn {
            Some(_) => texto_em(cbs_sn, &["vCBSSN"]),
            None => texto_em(cbs, &["vCBS"]),
        },
        ibs_sn: sn.map(|n| (texto(n, &["gIBSSN", "pIBSSN"]), texto(n, &["gIBSSN", "vIBSSN"]))),
        is_bc: texto_em(is, &["vBCIS"]),
        is_aliquota: texto_em(is, &["pIS"]),
        is_valor: texto_em(is, &["vIS"]),
    }
}

fn totais(total: Option<Node<'_, '_>>) -> Totais {
    let icms = total.and_then(|t| achar(t, &["ICMSTot"]));
    let ibscbs = total.and_then(|t| achar(t, &["IBSCBSTot"]));
    let mono = ibscbs.and_then(|t| achar(t, &["gMono"]));
    let sn = ibscbs.and_then(|t| achar(t, &["gTribSN"]));
    let i = |c: &str| texto_em(icms, &[c]);
    let io = |c: &str| icms.and_then(|n| opcional(n, &[c]));
    let mo = |c: &str| mono.and_then(|n| opcional(n, &[c]));
    Totais {
        v_bc: i("vBC"),
        v_icms: i("vICMS"),
        v_bc_st: i("vBCST"),
        v_st: i("vST"),
        v_prod: i("vProd"),
        v_frete: i("vFrete"),
        v_seg: i("vSeg"),
        v_desc: i("vDesc"),
        v_outro: i("vOutro"),
        v_ipi: i("vIPI"),
        v_fcp: i("vFCP"),
        v_fcp_st: i("vFCPST"),
        v_nf: i("vNF"),
        v_icms_uf_dest: io("vICMSUFDest"),
        v_fcp_uf_dest: io("vFCPUFDest"),
        q_bc_mono: io("qBCMono"),
        v_icms_mono: io("vICMSMono"),
        q_bc_mono_reten: io("qBCMonoReten"),
        v_icms_mono_reten: io("vICMSMonoReten"),
        v_cbs: match sn {
            Some(_) => texto_em(sn, &["vCBSSN"]),
            None => texto_em(ibscbs, &["gCBS", "vCBS"]),
        },
        v_ibs_uf: texto_em(ibscbs, &["gIBS", "gIBSUF", "vIBSUF"]),
        v_ibs_mun: texto_em(ibscbs, &["gIBS", "gIBSMun", "vIBSMun"]),
        v_ibs_sn: sn.map(|n| texto(n, &["vIBSSN"])),
        v_is: texto_em(total, &["ISTot", "vIS"]),
        v_ibs_mono: mo("vIBSMono"),
        v_cbs_mono: mo("vCBSMono"),
        v_ibs_mono_reten: mo("vIBSMonoReten"),
        v_cbs_mono_reten: mo("vCBSMonoReten"),
    }
}

fn transporte(transp: Option<Node<'_, '_>>) -> Transporte {
    let tr = transp.and_then(|t| achar(t, &["transporta"]));
    let veic = transp.and_then(|t| achar(t, &["veicTransp"]));
    let volumes = transp
        .into_iter()
        .flat_map(|t| t.children().filter(|n| e(n, "vol")))
        .map(|v| {
            let t = |c: &str| texto(v, &[c]);
            Volume {
                quantidade: t("qVol"),
                especie: t("esp"),
                marca: t("marca"),
                numeracao: t("nVol"),
                peso_bruto: t("pesoB"),
                peso_liquido: t("pesoL"),
            }
        })
        .collect();
    Transporte {
        modalidade: texto_em(transp, &["modFrete"]),
        nome: texto_em(tr, &["xNome"]),
        documento: documento(tr),
        ie: texto_em(tr, &["IE"]),
        endereco: texto_em(tr, &["xEnder"]),
        municipio: texto_em(tr, &["xMun"]),
        uf: texto_em(tr, &["UF"]),
        antt: texto_em(veic, &["RNTC"]),
        placa: texto_em(veic, &["placa"]),
        uf_veiculo: texto_em(veic, &["UF"]),
        volumes,
    }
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
    let itens: Vec<ItemDanfe> = inf.children().filter(|n| e(n, "det")).map(item).collect();
    if itens.is_empty() {
        return Err(ErroPdf::Campo("det"));
    }
    let emit = achar(inf, &["emit"]);
    let dest = achar(inf, &["dest"]);
    let ide = |c: &str| texto(inf, &["ide", c]);
    Ok(DadosDanfe {
        chave,
        numero: ide("nNF"),
        serie: ide("serie"),
        emissao: ide("dhEmi"),
        saida_entrada: ide("dhSaiEnt"),
        tipo_nf: ide("tpNF"),
        natureza_operacao: ide("natOp"),
        homologacao: ide("tpAmb") == "2",
        emitente: Participante {
            nome: texto_em(emit, &["xNome"]),
            documento: documento(emit),
            ie: texto_em(emit, &["IE"]),
            iest: texto_em(emit, &["IEST"]),
            crt: texto_em(emit, &["CRT"]),
            endereco: endereco(emit.and_then(|n| achar(n, &["enderEmit"]))),
        },
        destinatario: Participante {
            nome: texto_em(dest, &["xNome"]),
            documento: documento(dest),
            ie: texto_em(dest, &["IE"]),
            endereco: endereco(dest.and_then(|n| achar(n, &["enderDest"]))),
            ..Participante::default()
        },
        itens,
        totais: totais(achar(inf, &["total"])),
        transporte: transporte(achar(inf, &["transp"])),
        info_complementar: texto(inf, &["infAdic", "infCpl"]),
        info_fisco: texto(inf, &["infAdic", "infAdFisco"]),
        protocolo: texto(prot, &["nProt"]),
        data_autorizacao: texto(prot, &["dhRecbto"]),
        cancelada: false,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// `procNFe` como o app gera (spec 0007, depois do T1): 1 item CSOSN 102, sem transporte, com a
    /// menção do Simples em `infCpl`.
    pub(crate) const PROC: &str = concat!(
        r#"<?xml version="1.0" encoding="UTF-8"?><nfeProc xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00">"#,
        r#"<NFe><infNFe versao="4.00" Id="NFe35261211222333000181550010000001231123456780">"#,
        r#"<ide><natOp>Venda de mercadoria</natOp><serie>1</serie><nNF>123</nNF><dhEmi>2026-12-01T10:00:00-03:00</dhEmi><tpNF>1</tpNF><tpAmb>2</tpAmb></ide>"#,
        r#"<emit><CNPJ>11222333000181</CNPJ><xNome>Empresa de Teste Ltda</xNome><enderEmit><xLgr>Rua de Teste</xLgr><nro>100</nro>"#,
        r#"<xBairro>Centro</xBairro><cMun>3550308</cMun><xMun>Sao Paulo</xMun><UF>SP</UF><CEP>01001000</CEP><cPais>1058</cPais><xPais>Brasil</xPais><fone>1130000000</fone></enderEmit><IE>111111111119</IE><CRT>1</CRT></emit>"#,
        r#"<dest><CNPJ>12ABC34501DE35</CNPJ><xNome>NF-E EMITIDA EM AMBIENTE DE HOMOLOGACAO - SEM VALOR FISCAL</xNome><enderDest><xLgr>Rua do Cliente</xLgr><nro>200</nro><xCpl>Sala 3</xCpl>"#,
        r#"<xBairro>Se</xBairro><cMun>3550308</cMun><xMun>Sao Paulo</xMun><UF>SP</UF><CEP>01002000</CEP><cPais>1058</cPais><xPais>Brasil</xPais><fone>1140000000</fone></enderDest><indIEDest>1</indIEDest><IE>222222222220</IE></dest>"#,
        r#"<det nItem="1"><prod><cProd>001</cProd><cEAN>SEM GTIN</cEAN><xProd>Produto de teste</xProd><NCM>61091000</NCM><CFOP>5102</CFOP>"#,
        r#"<uCom>UN</uCom><qCom>2.0000</qCom><vUnCom>50.00</vUnCom><vProd>100.00</vProd></prod>"#,
        r#"<imposto><ICMS><ICMSSN102><orig>0</orig><CSOSN>102</CSOSN></ICMSSN102></ICMS>"#,
        r#"<IBSCBS><CST>000</CST><cClassTrib>000001</cClassTrib><gIBSCBS><vBC>100.00</vBC><gIBSUF><pIBSUF>0.1000</pIBSUF><vIBSUF>0.10</vIBSUF></gIBSUF>"#,
        r#"<gIBSMun><pIBSMun>0.0000</pIBSMun><vIBSMun>0.00</vIBSMun></gIBSMun><vIBS>0.10</vIBS><gCBS><pCBS>0.9000</pCBS><vCBS>0.90</vCBS></gCBS></gIBSCBS></IBSCBS></imposto></det>"#,
        r#"<total><ICMSTot><vBC>0.00</vBC><vICMS>0.00</vICMS><vICMSDeson>0.00</vICMSDeson><vFCP>0.00</vFCP><vBCST>0.00</vBCST><vST>0.00</vST><vFCPST>0.00</vFCPST><vFCPSTRet>0.00</vFCPSTRet>"#,
        r#"<vProd>100.00</vProd><vFrete>0.00</vFrete><vSeg>0.00</vSeg><vDesc>0.00</vDesc><vII>0.00</vII><vIPI>0.00</vIPI><vIPIDevol>0.00</vIPIDevol><vPIS>0.00</vPIS><vCOFINS>0.00</vCOFINS><vOutro>0.00</vOutro><vNF>100.00</vNF></ICMSTot>"#,
        r#"<IBSCBSTot><vBCIBSCBS>100.00</vBCIBSCBS><gIBS><gIBSUF><vDif>0.00</vDif><vDevTrib>0.00</vDevTrib><vIBSUF>0.10</vIBSUF></gIBSUF><gIBSMun><vDif>0.00</vDif><vDevTrib>0.00</vDevTrib><vIBSMun>0.00</vIBSMun></gIBSMun>"#,
        r#"<vIBS>0.10</vIBS><vCredPres>0.00</vCredPres><vCredPresCondSus>0.00</vCredPresCondSus></gIBS><gCBS><vDif>0.00</vDif><vDevTrib>0.00</vDevTrib><vCBS>0.90</vCBS><vCredPres>0.00</vCredPres><vCredPresCondSus>0.00</vCredPresCondSus></gCBS></IBSCBSTot></total>"#,
        r#"<transp><modFrete>9</modFrete></transp><pag><detPag><indPag>0</indPag><tPag>01</tPag><vPag>100.00</vPag></detPag></pag>"#,
        r#"<infAdic><infCpl>DOCUMENTO EMITIDO POR ME OU EPP OPTANTE PELO SIMPLES NACIONAL; NÃO GERA DIREITO A CRÉDITO FISCAL DE IPI</infCpl></infAdic>"#,
        r#"</infNFe></NFe><protNFe versao="4.00"><infProt><nProt>135260000000001</nProt><dhRecbto>2026-12-01T10:00:02-03:00</dhRecbto><cStat>100</cStat></infProt></protNFe></nfeProc>"#
    );

    /// O `det` de [`PROC`].
    pub(crate) fn det_do_proc() -> &'static str {
        let inicio = PROC.find("<det ").unwrap();
        let fim = PROC.find("</det>").unwrap() + "</det>".len();
        &PROC[inicio..fim]
    }

    /// [`PROC`] com o item no regime normal: ICMS 00, IPI, IS, `gRed` na CBS e `infAdProd`.
    pub(crate) fn proc_regime_normal() -> String {
        PROC
        .replace(
            "<ICMSSN102><orig>0</orig><CSOSN>102</CSOSN></ICMSSN102>",
            "<ICMS00><orig>1</orig><CST>00</CST><modBC>3</modBC><vBC>100.00</vBC><pICMS>18.0000</pICMS><vICMS>18.00</vICMS></ICMS00>",
        )
        .replace(
            "</ICMS>",
            "</ICMS><IPI><cEnq>999</cEnq><IPITrib><CST>50</CST><vBC>100.00</vBC><pIPI>5.0000</pIPI><vIPI>5.00</vIPI></IPITrib></IPI><IS><CSTIS>000</CSTIS><cClassTribIS>000001</cClassTribIS><vBCIS>100.00</vBCIS><pIS>2.0000</pIS><vIS>2.00</vIS></IS>",
        )
        .replace(
            "<pCBS>0.9000</pCBS>",
            "<pCBS>0.9000</pCBS><gRed><pRedAliq>60.0000</pRedAliq><pAliqEfet>0.3600</pAliqEfet></gRed>",
        )
        .replace("</imposto>", "</imposto><infAdProd>Lote 42</infAdProd>")
    }

    /// [`PROC`] como sai com as regras de 2027 no Simples (spec 0012, CA4 e CA6): `cAtivSN`,
    /// `gTribSN` com IBS 0,5% e CBS 3,25% no item e nos totais, sem `gIBSCBS`, `gIBS` e `gCBS`.
    pub(crate) fn proc_simples_2027() -> String {
        let item_de = PROC.find("<gIBSCBS>").unwrap();
        let item_ate = PROC.find("</gIBSCBS>").unwrap() + "</gIBSCBS>".len();
        let tot_de = PROC.find("<gIBS><gIBSUF>").unwrap();
        let tot_ate = PROC.find("</IBSCBSTot>").unwrap();
        format!(
            "{}{}{}{}{}",
            &PROC[..item_de],
            "<gTribSN><gIBSSN><pIBSSN>0.5000</pIBSSN><vIBSSN>0.50</vIBSSN></gIBSSN><gCBSSN><pCBSSN>3.2500</pCBSSN><vCBSSN>3.25</vCBSSN></gCBSSN></gTribSN>",
            &PROC[item_ate..tot_de],
            "<gTribSN><vIBSSN>0.50</vIBSSN><vCBSSN>3.25</vCBSSN></gTribSN>",
            &PROC[tot_ate..],
        )
        .replace("<vProd>100.00</vProd></prod>", "<vProd>100.00</vProd><indTot>1</indTot><cAtivSN>01</cAtivSN></prod>")
    }

    /// [`PROC`] como sai na dispensa do Simples (spec 0015, CA5): sem `IBSCBS` no item e sem
    /// `IBSCBSTot` nos totais.
    pub(crate) fn proc_sem_ibs_cbs() -> String {
        let item_de = PROC.find("<IBSCBS>").unwrap();
        let item_ate = PROC.find("</IBSCBS>").unwrap() + "</IBSCBS>".len();
        let tot_de = PROC.find("<IBSCBSTot>").unwrap();
        let tot_ate = PROC.find("</IBSCBSTot>").unwrap() + "</IBSCBSTot>".len();
        format!("{}{}{}", &PROC[..item_de], &PROC[item_ate..tot_de], &PROC[tot_ate..])
    }

    /// Spec 0015, CA8: sem o grupo, os campos de IBS, CBS e IS do item e dos totais ficam vazios,
    /// sem dedução.
    #[test]
    fn le_nota_sem_ibs_cbs() {
        let proc = proc_sem_ibs_cbs();
        assert!(!proc.contains("IBSCBS"));
        let d = ler(&proc).unwrap();
        let it = &d.itens[0];
        for v in [
            &it.c_class_trib,
            &it.ibs_cbs_bc,
            &it.ibs_uf_aliquota,
            &it.ibs_uf_valor,
            &it.ibs_mun_aliquota,
            &it.ibs_mun_valor,
            &it.cbs_aliquota,
            &it.cbs_valor,
        ] {
            assert!(v.is_empty(), "{v}");
        }
        assert_eq!(it.ibs_sn, None);
        let t = &d.totais;
        for v in [&t.v_cbs, &t.v_ibs_uf, &t.v_ibs_mun, &t.v_is] {
            assert!(v.is_empty(), "{v}");
        }
        assert_eq!(t.v_ibs_sn, None);
        assert_eq!((t.v_prod.as_str(), t.v_nf.as_str()), ("100.00", "100.00"));
    }

    /// Spec 0012, CA13: o item e os totais do Simples de 2027 vêm do `gTribSN`; IBS UF e MUN ficam
    /// vazios, sem dedução. A nota de 2026 não traz o `gTribSN`.
    #[test]
    fn le_trib_sn() {
        let d = ler(&proc_simples_2027()).unwrap();
        let it = &d.itens[0];
        assert_eq!(it.ibs_sn, Some(("0.5000".into(), "0.50".into())));
        assert_eq!((it.cbs_aliquota.as_str(), it.cbs_valor.as_str()), ("3.2500", "3.25"));
        assert_eq!(it.c_class_trib, "000001");
        for v in [
            &it.ibs_uf_aliquota,
            &it.ibs_uf_valor,
            &it.ibs_mun_aliquota,
            &it.ibs_mun_valor,
            &it.ibs_cbs_bc,
        ] {
            assert!(v.is_empty(), "{v}");
        }
        let t = &d.totais;
        assert_eq!(t.v_ibs_sn.as_deref(), Some("0.50"));
        assert_eq!(t.v_cbs, "3.25");
        assert!(t.v_ibs_uf.is_empty() && t.v_ibs_mun.is_empty());
        let d = ler(PROC).unwrap();
        assert_eq!((d.itens[0].ibs_sn.as_ref(), d.totais.v_ibs_sn.as_ref()), (None, None));
    }

    #[test]
    fn le_cabecalho_emitente_e_protocolo() {
        let d = ler(PROC).unwrap();
        assert_eq!(d.chave, "35261211222333000181550010000001231123456780");
        assert_eq!((d.numero.as_str(), d.serie.as_str()), ("123", "1"));
        assert_eq!(d.tipo_nf, "1");
        assert_eq!(d.emissao, "2026-12-01T10:00:00-03:00");
        assert!(d.saida_entrada.is_empty());
        assert!(d.homologacao);
        let em = &d.emitente;
        assert_eq!(em.nome, "Empresa de Teste Ltda");
        assert_eq!(em.documento, "11222333000181");
        assert_eq!(
            (em.ie.as_str(), em.iest.as_str(), em.crt.as_str()),
            ("111111111119", "", "1")
        );
        assert_eq!(em.endereco.fone, "1130000000");
        assert_eq!(em.endereco.cep, "01001000");
        assert_eq!(d.protocolo, "135260000000001");
        assert_eq!(d.data_autorizacao, "2026-12-01T10:00:02-03:00");
        // tpNF 0 (entrada) e IEST presente vêm do XML, sem dedução.
        let entrada = PROC.replace("<tpNF>1</tpNF>", "<tpNF>0</tpNF>").replace(
            "<IE>111111111119</IE>",
            "<IE>111111111119</IE><IEST>333333333331</IEST>",
        );
        let d = ler(&entrada).unwrap();
        assert_eq!(d.tipo_nf, "0");
        assert_eq!(d.emitente.iest, "333333333331");
    }

    #[test]
    fn le_destinatario_com_cnpj_ou_cpf() {
        let d = ler(PROC).unwrap().destinatario;
        assert_eq!(d.documento, "12ABC34501DE35");
        assert_eq!(d.ie, "222222222220");
        assert_eq!(d.endereco.complemento, "Sala 3");
        assert_eq!(d.endereco.fone, "1140000000");
        let cpf = PROC
            .replace("<CNPJ>12ABC34501DE35</CNPJ>", "<CPF>12345678909</CPF>")
            .replace("<IE>222222222220</IE>", "")
            .replace("<fone>1140000000</fone>", "")
            .replace("<dhEmi>", "<dhSaiEnt>2026-12-02T08:30:00-03:00</dhSaiEnt><dhEmi>");
        let dados = ler(&cpf).unwrap();
        let d = &dados.destinatario;
        assert_eq!(d.documento, "12345678909");
        assert!(d.ie.is_empty() && d.endereco.fone.is_empty());
        assert_eq!(dados.saida_entrada, "2026-12-02T08:30:00-03:00");
    }

    #[test]
    fn le_totais_e_condicionados() {
        let t = ler(PROC).unwrap().totais;
        assert_eq!(t.v_prod, "100.00");
        assert_eq!(t.v_nf, "100.00");
        assert_eq!(t.v_fcp, "0.00");
        assert_eq!(t.v_cbs, "0.90");
        assert_eq!(t.v_ibs_uf, "0.10");
        assert_eq!(t.v_ibs_mun, "0.00");
        // Sem ISTot nem os condicionados: vazio e ausente, nunca "0.00".
        assert!(t.v_is.is_empty());
        assert_eq!(t.v_icms_uf_dest, None);
        assert_eq!(t.q_bc_mono, None);
        assert_eq!(t.v_ibs_mono, None);
        let com = PROC
            .replace("<vNF>100.00</vNF>", "<vNF>100.00</vNF><vICMSUFDest>1.00</vICMSUFDest>")
            .replace("</IBSCBSTot>", "<gMono><vIBSMono>2.00</vIBSMono><vCBSMono>3.00</vCBSMono><vIBSMonoReten>0.00</vIBSMonoReten><vCBSMonoReten>0.00</vCBSMonoReten><vIBSMonoRet>0.00</vIBSMonoRet><vCBSMonoRet>0.00</vCBSMonoRet></gMono></IBSCBSTot><ISTot><vIS>4.00</vIS></ISTot>");
        let t = ler(&com).unwrap().totais;
        assert_eq!(t.v_icms_uf_dest.as_deref(), Some("1.00"));
        assert_eq!(t.v_ibs_mono.as_deref(), Some("2.00"));
        assert_eq!(t.v_cbs_mono_reten.as_deref(), Some("0.00"));
        assert_eq!(t.v_is, "4.00");
    }

    #[test]
    fn le_transporte() {
        let t = ler(PROC).unwrap().transporte;
        assert_eq!(t.modalidade, "9");
        assert!(t.nome.is_empty() && t.volumes.is_empty());
        let com = PROC.replace(
            "<transp><modFrete>9</modFrete></transp>",
            concat!(
                "<transp><modFrete>0</modFrete><transporta><CNPJ>33444555000172</CNPJ><xNome>Transportadora de Teste</xNome>",
                "<IE>444444444442</IE><xEnder>Rod. de Teste, km 10</xEnder><xMun>Campinas</xMun><UF>SP</UF></transporta>",
                "<veicTransp><placa>ABC1D23</placa><UF>SP</UF><RNTC>12345678</RNTC></veicTransp>",
                "<vol><qVol>2</qVol><esp>Caixa</esp><marca>ACME</marca><nVol>1-2</nVol><pesoL>10.500</pesoL><pesoB>11.250</pesoB></vol>",
                "<vol><qVol>1</qVol><esp>Pacote</esp></vol></transp>"
            ),
        );
        let t = ler(&com).unwrap().transporte;
        assert_eq!(t.modalidade, "0");
        assert_eq!(t.nome, "Transportadora de Teste");
        assert_eq!(t.documento, "33444555000172");
        assert_eq!(
            (t.ie.as_str(), t.municipio.as_str(), t.uf.as_str()),
            ("444444444442", "Campinas", "SP")
        );
        assert_eq!(
            (t.placa.as_str(), t.antt.as_str(), t.uf_veiculo.as_str()),
            ("ABC1D23", "12345678", "SP")
        );
        assert_eq!(t.volumes.len(), 2);
        assert_eq!(t.volumes[0].peso_bruto, "11.250");
        assert_eq!(t.volumes[0].peso_liquido, "10.500");
        assert_eq!(t.volumes[1].especie, "Pacote");
        assert!(t.volumes[1].marca.is_empty());
    }

    #[test]
    fn le_colunas_fiscais_do_item() {
        let it = &ler(PROC).unwrap().itens[0];
        assert_eq!(it.csosn, "0102");
        assert!(it.cst.is_empty());
        assert_eq!(it.cfop, "5102");
        assert_eq!(it.c_class_trib, "000001");
        assert_eq!(it.ibs_cbs_bc, "100.00");
        assert_eq!(
            (it.ibs_uf_aliquota.as_str(), it.ibs_uf_valor.as_str()),
            ("0.1000", "0.10")
        );
        assert_eq!(
            (it.ibs_mun_aliquota.as_str(), it.ibs_mun_valor.as_str()),
            ("0.0000", "0.00")
        );
        assert_eq!((it.cbs_aliquota.as_str(), it.cbs_valor.as_str()), ("0.9000", "0.90"));
        // Sem tag no XML: vazio (o DANFE não deduz ICMS, IPI nem IS).
        for v in [
            &it.icms_bc,
            &it.icms_valor,
            &it.ipi_valor,
            &it.is_valor,
            &it.info_adicional,
        ] {
            assert!(v.is_empty());
        }
        // Regime normal com IPI, IS, gRed e infAdProd.
        let normal = proc_regime_normal();
        let it = &ler(&normal).unwrap().itens[0];
        assert_eq!(it.cst, "100");
        assert!(it.csosn.is_empty());
        assert_eq!(
            (it.icms_bc.as_str(), it.icms_aliquota.as_str(), it.icms_valor.as_str()),
            ("100.00", "18.0000", "18.00")
        );
        assert_eq!((it.ipi_aliquota.as_str(), it.ipi_valor.as_str()), ("5.0000", "5.00"));
        assert_eq!(
            (it.is_bc.as_str(), it.is_aliquota.as_str(), it.is_valor.as_str()),
            ("100.00", "2.0000", "2.00")
        );
        assert_eq!(it.cbs_aliquota, "0.3600", "com gRed vale a alíquota efetiva");
        assert_eq!(it.ibs_uf_aliquota, "0.1000");
        assert_eq!(it.info_adicional, "Lote 42");
    }

    /// Spec 0007, CA10: nota autorizada antes da menção (sem `infAdic`) é lida sem erro.
    #[test]
    fn le_dados_adicionais_e_nota_antiga_sem_infadic() {
        let d = ler(PROC).unwrap();
        assert!(d.info_complementar.starts_with("DOCUMENTO EMITIDO POR ME OU EPP"));
        assert!(d.info_fisco.is_empty());
        let inicio = PROC.find("<infAdic>").unwrap();
        let fim = PROC.find("</infAdic>").unwrap() + "</infAdic>".len();
        let antiga = format!("{}{}", &PROC[..inicio], &PROC[fim..]);
        let d = ler(&antiga).unwrap();
        assert!(d.info_complementar.is_empty() && d.info_fisco.is_empty());
    }

    #[test]
    fn recusa_proc_sem_protocolo_ou_nao_autorizado() {
        let inicio = PROC.find("<protNFe").unwrap();
        let sem = format!("{}</nfeProc>", &PROC[..inicio]);
        assert!(matches!(ler(&sem), Err(ErroPdf::Campo("protNFe"))));
        let denegada = PROC.replace("<cStat>100</cStat>", "<cStat>302</cStat>");
        assert!(matches!(ler(&denegada), Err(ErroPdf::NaoAutorizada(c)) if c == "302"));
        let sem_det = PROC.replace(det_do_proc(), "");
        assert!(matches!(ler(&sem_det), Err(ErroPdf::Campo("det"))));
    }
}
