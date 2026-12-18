//! Consultas públicas de CNPJ (BrasilAPI) e CEP (ViaCEP) para sugerir dados no cadastro do emitente
//! (spec 0002, R6), busca de CEP pelo nome da rua e busca na tabela de municípios do IBGE (spec 0011)
//! e na tabela NCM do Siscomex (spec 0019).
//! Só o CNPJ, o CEP ou a UF, a cidade e a rua saem da máquina, e só quando o usuário pede.

use serde::Serialize;

use nfe_core::municipios::{self, Municipio};
use nfe_core::ncm::{self, ItemNcm};
use nfe_core::{Cep, Cnpj, Uf};

use crate::cep::DadosCep;
use crate::cnpj::DadosCnpj;
use crate::{Estado, R, texto};

/// Até quantos municípios a busca devolve (spec 0011, R2).
const LIMITE_MUNICIPIOS: usize = 30;

/// Até quantos códigos a busca de NCM devolve (spec 0019, R4).
const LIMITE_NCM: usize = 30;

pub async fn consultar_cnpj(estado: &Estado, cnpj: &str) -> R<DadosCnpj> {
    estado.sessao()?;
    let cnpj = Cnpj::parse(cnpj).map_err(|e| format!("CNPJ: {e}"))?;
    crate::cnpj::consultar(cnpj.as_str()).await
}

pub async fn consultar_cep(estado: &Estado, cep: &str) -> R<DadosCep> {
    estado.sessao()?;
    let cep = Cep::parse(cep).map_err(texto)?;
    crate::cep::consultar(cep.as_str()).await
}

/// Resposta da busca de municípios.
#[derive(Debug, Serialize)]
pub struct Municipios {
    /// Arquivo da DTB de onde a tabela veio.
    pub fonte: &'static str,
    pub itens: Vec<&'static Municipio>,
}

/// Busca na tabela de municípios embutida, por nome ou código, só na UF pedida (spec 0011, R2).
/// Não lê dado do usuário nem sai da máquina: dispensa a sessão.
pub fn buscar_municipios(termo: &str, uf: &str) -> R<Municipios> {
    let uf = Uf::parse(uf).map_err(|e| format!("UF: {e}"))?;
    Ok(Municipios {
        fonte: municipios::fonte(),
        itens: municipios::buscar(termo, uf, LIMITE_MUNICIPIOS),
    })
}

/// Resposta da busca de NCM.
#[derive(Debug, Serialize)]
pub struct NcmBusca {
    /// Data em que a tabela embutida estava vigente (`DD/MM/AAAA`), para o aviso de código fora dela.
    pub data: &'static str,
    /// Ato da última atualização da tabela.
    pub ato: &'static str,
    pub itens: Vec<&'static ItemNcm>,
}

/// Busca na tabela NCM embutida, por código ou descrição (spec 0019, R4). Não lê dado do usuário
/// nem sai da máquina: dispensa a sessão.
pub fn buscar_ncm(termo: &str) -> NcmBusca {
    NcmBusca {
        data: ncm::data(),
        ato: ncm::ato(),
        itens: ncm::buscar(termo, LIMITE_NCM),
    }
}

/// O que vai ao ViaCEP na busca por endereço: a sigla da UF, o nome oficial da cidade e a rua.
#[derive(Debug, PartialEq, Eq)]
pub struct PedidoBuscaCep<'a> {
    pub uf: &'static str,
    pub cidade: &'static str,
    pub logradouro: &'a str,
}

/// Confere o pedido da busca por endereço antes de qualquer consulta (spec 0011, R8): UF de SP
/// (como o cadastro), cidade da tabela dessa UF e ao menos 3 letras ou números da rua (limite do
/// ViaCEP). Os erros vêm no formato "campo: motivo", para a interface os pôr junto do campo.
pub fn pedido_busca_cep<'a>(uf: &str, municipio: &str, logradouro: &'a str) -> R<PedidoBuscaCep<'a>> {
    let uf = Uf::parse(uf).map_err(|_| "UF: escolha a UF".to_string())?;
    if uf != Uf::Sp {
        return Err("UF: por enquanto só endereços de SP".into());
    }
    let cidade = municipios::por_codigo(municipio.trim())
        .filter(|m| m.uf == uf.sigla())
        .ok_or_else(|| "cidade: escolha a cidade na lista".to_string())?;
    let logradouro = logradouro.trim();
    if logradouro.chars().filter(|c| c.is_alphanumeric()).count() < 3 {
        return Err("nome da rua: informe ao menos 3 letras do nome da rua".into());
    }
    Ok(PedidoBuscaCep {
        uf: uf.sigla(),
        cidade: cidade.nome,
        logradouro,
    })
}

/// Busca CEPs pelo nome da rua, para quem não sabe o CEP (spec 0011, R7). `municipio` é o código
/// IBGE escolhido na tabela; ao ViaCEP vai o nome oficial dele.
pub async fn buscar_cep_por_endereco(estado: &Estado, uf: &str, municipio: &str, logradouro: &str) -> R<Vec<DadosCep>> {
    estado.sessao()?;
    let pedido = pedido_busca_cep(uf, municipio, logradouro)?;
    crate::cep::buscar_por_endereco(pedido.uf, pedido.cidade, pedido.logradouro).await
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn busca_de_municipios_com_fonte() {
        let json = serde_json::to_value(buscar_municipios("3543402", "SP").unwrap()).unwrap();
        assert_eq!(json["fonte"], "RELATORIO_DTB_BRASIL_2025_MUNICIPIOS.xls");
        assert_eq!(
            json["itens"],
            serde_json::json!([{ "codigo": "3543402", "nome": "Ribeirão Preto", "uf": "SP" }])
        );
        assert!(buscar_municipios("", "SP").unwrap().itens.is_empty());
        assert!(buscar_municipios("5300108", "SP").unwrap().itens.is_empty());
        assert!(buscar_municipios("sao", "XX").unwrap_err().starts_with("UF:"));
    }

    /// Spec 0019, R4: a busca de NCM traz a data e o ato da tabela.
    #[test]
    fn busca_de_ncm_com_data_e_ato() {
        let json = serde_json::to_value(buscar_ncm("6109.10.00")).unwrap();
        assert_eq!(json["data"], nfe_core::ncm::data());
        assert_eq!(json["ato"], nfe_core::ncm::ato());
        assert_eq!(json["itens"].as_array().unwrap().len(), 1);
        assert_eq!(json["itens"][0]["codigo"], "61091000");
        assert_eq!(
            json["itens"][0]["descricao"],
            nfe_core::ncm::descricao("61091000").unwrap()
        );
        assert_eq!(buscar_ncm("0").itens.len(), LIMITE_NCM);
        assert!(buscar_ncm("").itens.is_empty());
        assert!(buscar_ncm("61091099").itens.is_empty());
    }

    /// Spec 0011, CA8: o pedido é recusado antes de consultar o ViaCEP.
    #[test]
    fn pedido_da_busca_de_cep() {
        assert_eq!(
            pedido_busca_cep("SP", "3550308", "  Paulista ").unwrap(),
            PedidoBuscaCep {
                uf: "SP",
                cidade: "São Paulo",
                logradouro: "Paulista"
            }
        );
        for (uf, municipio, rua, campo) in [
            ("SP", "3550308", "Pa", "nome da rua:"),
            ("SP", "3550308", " - . ", "nome da rua:"),
            ("SP", "", "Paulista", "cidade:"),
            ("SP", "3500006", "Paulista", "cidade:"),
            ("SP", "3304557", "Paulista", "cidade:"), // Rio de Janeiro
            ("SP", "Campinas", "Paulista", "cidade:"),
            ("RJ", "3304557", "Atlântica", "UF:"),
            ("", "3550308", "Paulista", "UF:"),
        ] {
            let e = pedido_busca_cep(uf, municipio, rua).unwrap_err();
            assert!(e.starts_with(campo), "{uf} {municipio} {rua}: {e}");
        }
    }
}
