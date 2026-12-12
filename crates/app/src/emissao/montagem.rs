//! Do formulário da emissão e dos cadastros até o `DadosNfe` do `nfe-xml` e a revisão que o usuário
//! confere antes do envio (spec 0003, R5 e R6; spec 0004, R3 e R4). Nada aqui grava: o número é só
//! lido.

use chrono::{DateTime, FixedOffset};
use serde::{Deserialize, Serialize};

use nfe_core::{Ambiente, CodigoNumerico, DocumentoPessoa, NumeroNf, Serie, decimal_e4, texto_tstring_valido};
use nfe_db::destinatarios::Destinatario;
use nfe_db::empresas::{Empresa, Endereco as EnderecoDb};
use nfe_db::produtos::Produto;
use nfe_db::responsavel::ResponsavelTecnico as ResponsavelDb;
use nfe_xml::nfe::valor_do_item;
use nfe_xml::{
    Csrt, DadosNfe, Destinatario as DestinatarioXml, DocumentoDestinatario, Emitente, Endereco, IbsCbs, Item,
    MAX_ITENS, ResponsavelTecnico, TributacaoIbsCbs, calcular_valores,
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

/// Uma linha de item da emissão (spec 0004, R3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinhaEmissao {
    pub produto_id: i64,
    /// Com vírgula ou ponto, até 4 casas.
    pub quantidade: String,
    /// Sugerido pelo produto; com vírgula ou ponto, até 4 casas.
    pub preco_unitario: String,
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
    pub serie: u16,
    pub numero: u32,
    pub natureza_operacao: String,
    pub forma_pagamento: String,
    pub consumidor_final: bool,
    /// Tributos fixos desta fatia, já em texto.
    pub tributos: Vec<String>,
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

/// Confere as linhas do formulário contra os produtos (na mesma ordem) e devolve os itens do
/// gerador. Erro é o texto para o usuário, com o número da linha.
fn itens(empresa: &Empresa, linhas: &[LinhaEmissao], produtos: &[Produto]) -> Result<Vec<Item>, String> {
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
            atividade_simples: nfe_core::AtividadeSimples::Revenda,
        });
    }
    Ok(itens)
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
    let itens = itens(empresa, &formulario.itens, produtos)?;
    let natureza_operacao = natureza(&formulario.natureza_operacao)?;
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
    let ibs_cbs = IbsCbs::ano_teste_2026();
    let dados = DadosNfe {
        ambiente,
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
        itens,
        tributacao: TributacaoIbsCbs::AnoTeste2026(ibs_cbs.clone()),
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
    // Os mesmos valores do XML: a revisão nunca diverge do que vai para a SEFAZ (spec 0004, CA8).
    let valores = calcular_valores(&dados).map_err(|e| format!("NF-e inválida: {e}"))?;
    let ib = &ibs_cbs;
    let tributos = vec![
        "ICMS: Simples Nacional, CSOSN 102 (sem permissão de crédito)".to_owned(),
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
        "PIS e COFINS: CST 49; CFOP 5102".to_owned(),
    ];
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
                }],
                natureza_operacao: "Venda de mercadoria".into(),
                forma_pagamento: "17".into(),
                consumidor_final: true,
            }
        );
        // O formato antigo, sem `itens`, não é mais aceito: só a migração o converte.
        let antigo = include_str!("../../../nfe-db/tests/fixtures/formulario-1-item.json");
        assert!(serde_json::from_str::<FormularioEmissao>(antigo).is_err());
    }

    #[test]
    fn natureza_de_1_a_60() {
        assert_eq!(natureza("  Venda  ").unwrap(), "Venda");
        assert!(natureza("").is_err());
        assert!(natureza(&"x".repeat(61)).is_err());
        assert!(natureza("Venda\ncom quebra").is_err());
    }
}
