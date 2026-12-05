//! Do formulário da emissão e dos cadastros até o `DadosNfe` do `nfe-xml` e a revisão que o usuário
//! confere antes do envio (spec 0003, R5 e R6). Nada aqui grava: o número é só lido.

use chrono::{DateTime, FixedOffset};
use serde::{Deserialize, Serialize};

use nfe_core::{CodigoNumerico, DocumentoPessoa, NumeroNf, Serie, decimal_e4, texto_tstring_valido};
use nfe_db::destinatarios::Destinatario;
use nfe_db::empresas::{Empresa, Endereco as EnderecoDb};
use nfe_db::produtos::Produto;
use nfe_db::responsavel::ResponsavelTecnico as ResponsavelDb;
use nfe_xml::nfe::valor_do_item;
use nfe_xml::{
    Csrt, DadosNfe, Destinatario as DestinatarioXml, DocumentoDestinatario, Emitente, Endereco, IbsCbs, Item,
    ResponsavelTecnico,
};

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

/// O que a tela de emissão manda. Também fica guardado na nota (JSON) para corrigir e reenviar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormularioEmissao {
    pub destinatario_id: i64,
    pub produto_id: i64,
    /// Com vírgula ou ponto, até 4 casas.
    pub quantidade: String,
    /// Sugerido pelo produto; com vírgula ou ponto, até 4 casas.
    pub preco_unitario: String,
    pub natureza_operacao: String,
    /// `tPag`, um de [`FORMAS_DE_PAGAMENTO`].
    pub forma_pagamento: String,
    pub consumidor_final: bool,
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
}

/// Tudo o que vai na nota, para o usuário conferir antes do envio (R6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Revisao {
    pub emitente: String,
    pub emitente_cnpj: String,
    pub destinatario: String,
    pub destinatario_documento: String,
    pub item: ItemRevisao,
    pub valor_total_centavos: u64,
    pub serie: u16,
    pub numero: u32,
    pub natureza_operacao: String,
    pub forma_pagamento: String,
    pub consumidor_final: bool,
    /// Tributos fixos desta fatia, já em texto.
    pub tributos: Vec<String>,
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

/// `base × alíquota` com a alíquota em décimos de milésimo de ponto percentual, meio para cima
/// (mesma conta do `nfe-xml`).
fn tributo(base_centavos: u64, aliquota_e4: u32) -> u64 {
    ((u128::from(base_centavos) * u128::from(aliquota_e4) + 500_000) / 1_000_000) as u64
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

/// Monta a NF-e com `serie`, `numero` e `cnf`. Erro é o texto para o usuário, com o campo.
#[allow(clippy::too_many_arguments)]
pub fn montar(
    empresa: &Empresa,
    destinatario: &Destinatario,
    produto: &Produto,
    responsavel: &ResponsavelDb,
    formulario: &FormularioEmissao,
    serie: u16,
    numero: u32,
    cnf: CodigoNumerico,
    emissao: DateTime<FixedOffset>,
) -> Result<Montada, String> {
    if destinatario.empresa_id != empresa.id || !destinatario.ativo {
        return Err("escolha um destinatário ativo deste emitente".into());
    }
    if produto.empresa_id != empresa.id || !produto.ativo {
        return Err("escolha um produto ativo deste emitente".into());
    }
    let quantidade_e4 = decimal_e4("quantidade", &formulario.quantidade, 4).map_err(|e| e.to_string())?;
    let preco_e4 = decimal_e4("preço unitário", &formulario.preco_unitario, 4).map_err(|e| e.to_string())?;
    let natureza_operacao = natureza(&formulario.natureza_operacao)?;
    let (_, forma) = FORMAS_DE_PAGAMENTO
        .iter()
        .find(|(codigo, _)| *codigo == formulario.forma_pagamento)
        .ok_or("forma de pagamento: escolha uma da lista")?;
    if destinatario.ind_ie_dest == 9 && !formulario.consumidor_final {
        return Err("consumidor final: a venda a não contribuinte (indIEDest 9) é sempre a consumidor final".into());
    }
    let valor_total = valor_do_item(quantidade_e4, preco_e4).map_err(|e| e.to_string())?;
    if valor_total == 0 {
        return Err("o valor total da nota dá zero; confira a quantidade e o preço".into());
    }
    let documento = DocumentoPessoa::parse(&destinatario.documento).map_err(|e| e.to_string())?;
    let documento_xml = match &documento {
        DocumentoPessoa::Cnpj(c) => DocumentoDestinatario::Cnpj(c.clone()),
        DocumentoPessoa::Cpf(c) => DocumentoDestinatario::Cpf(c.clone()),
    };
    let ibs_cbs = IbsCbs::ano_teste_2026();
    let tributos = vec![
        "ICMS: Simples Nacional, CSOSN 102 (sem permissão de crédito)".to_owned(),
        format!(
            "IBS estadual {}: R$ {}",
            percentual(ibs_cbs.p_ibs_uf_e4),
            reais(tributo(valor_total, ibs_cbs.p_ibs_uf_e4))
        ),
        format!(
            "IBS municipal {}: R$ {}",
            percentual(ibs_cbs.p_ibs_mun_e4),
            reais(tributo(valor_total, ibs_cbs.p_ibs_mun_e4))
        ),
        format!(
            "CBS {}: R$ {}",
            percentual(ibs_cbs.p_cbs_e4),
            reais(tributo(valor_total, ibs_cbs.p_cbs_e4))
        ),
        "PIS e COFINS: CST 49; CFOP 5102".to_owned(),
    ];
    let dados = DadosNfe {
        emitente: Emitente {
            cnpj: empresa.cnpj.clone(),
            razao_social: empresa.razao_social.clone(),
            nome_fantasia: empresa.nome_fantasia.clone(),
            endereco: endereco(&empresa.endereco, empresa.telefone.as_ref()),
            ie: empresa.ie.as_str().to_owned(),
        },
        destinatario: DestinatarioXml {
            documento: documento_xml,
            nome: destinatario.nome.clone(),
            endereco: endereco(&destinatario.endereco, destinatario.telefone.as_ref()),
            ind_ie_dest: destinatario.ind_ie_dest,
            ie: destinatario.ie.as_ref().map(|ie| ie.as_str().to_owned()),
            email: destinatario.email.clone(),
        },
        itens: vec![Item {
            codigo: produto.codigo.clone(),
            descricao: produto.descricao.clone(),
            ncm: produto.ncm.as_str().to_owned(),
            unidade: produto.unidade.clone(),
            quantidade_e4,
            valor_unitario_e4: preco_e4,
        }],
        ibs_cbs,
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
    };
    // O gerador confere o resto do leiaute; erro aqui não reserva número.
    nfe_xml::gerar_nfe(&dados).map_err(|e| format!("NF-e inválida: {e}"))?;
    Ok(Montada {
        revisao: Revisao {
            emitente: empresa.razao_social.clone(),
            emitente_cnpj: empresa.cnpj.to_string(),
            destinatario: destinatario.nome.clone(),
            destinatario_documento: documento.as_str().to_owned(),
            item: ItemRevisao {
                codigo: produto.codigo.clone(),
                descricao: produto.descricao.clone(),
                ncm: produto.ncm.as_str().to_owned(),
                unidade: produto.unidade.clone(),
                quantidade_e4,
                preco_unitario_e4: preco_e4,
            },
            valor_total_centavos: valor_total,
            serie,
            numero,
            natureza_operacao,
            forma_pagamento: format!("{} — {forma}", formulario.forma_pagamento),
            consumidor_final: formulario.consumidor_final,
            tributos,
        },
        dados,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentuais_e_reais() {
        assert_eq!(percentual(9_000), "0,9%");
        assert_eq!(percentual(1_000), "0,1%");
        assert_eq!(percentual(0), "0%");
        assert_eq!(percentual(100_000), "10%");
        assert_eq!(reais(10_000), "100,00");
        assert_eq!(reais(5), "0,05");
        assert_eq!(tributo(10_000, 9_000), 90);
    }

    #[test]
    fn natureza_de_1_a_60() {
        assert_eq!(natureza("  Venda  ").unwrap(), "Venda");
        assert!(natureza("").is_err());
        assert!(natureza(&"x".repeat(61)).is_err());
        assert!(natureza("Venda\ncom quebra").is_err());
    }
}
