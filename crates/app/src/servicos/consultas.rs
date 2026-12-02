//! Consultas públicas de CNPJ (BrasilAPI) e CEP (ViaCEP) para sugerir dados no cadastro do emitente
//! (spec 0002, R6). Só o CNPJ ou o CEP saem da máquina, e só quando o usuário pede.

use nfe_core::{Cep, Cnpj};

use crate::cep::DadosCep;
use crate::cnpj::DadosCnpj;
use crate::{Estado, R, texto};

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
