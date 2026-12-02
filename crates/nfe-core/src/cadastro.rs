//! Campos do cadastro do emitente validados na fronteira: IE, código do município, CEP, CRT e UF.
//!
//! Cada erro diz o campo, para a interface mostrar a mensagem ao lado dele. Nesta fase o emitente
//! só pode ser de SP (spec 0002, R5).

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::Uf;

/// Campo do cadastro recusado e o motivo, já no texto que vai para o usuário.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{campo}: {motivo}")]
pub struct ErroCadastro {
    pub campo: &'static str,
    pub motivo: String,
}

fn erro(campo: &'static str, motivo: impl Into<String>) -> ErroCadastro {
    ErroCadastro {
        campo,
        motivo: motivo.into(),
    }
}

/// Só os dígitos, sem `.`, `-`, `/` e espaços; `None` se sobrar outro caractere.
fn so_digitos(entrada: &str) -> Option<String> {
    let limpo: String = entrada
        .chars()
        .filter(|c| !matches!(c, '.' | '-' | '/' | ' '))
        .collect();
    limpo.chars().all(|c| c.is_ascii_digit()).then_some(limpo)
}

fn digitos(s: &str) -> Vec<u32> {
    s.chars().filter_map(|c| c.to_digit(10)).collect()
}

/// UF do emitente: nesta fase, só SP.
pub fn uf_do_emitente(sigla: &str) -> Result<Uf, ErroCadastro> {
    let uf = Uf::parse(sigla).map_err(|_| erro("UF", format!("{sigla:?} não é uma UF")))?;
    if uf != Uf::Sp {
        return Err(erro("UF", "por enquanto só emitentes de SP são aceitos"));
    }
    Ok(uf)
}

/// Inscrição estadual do emitente de SP: 12 dígitos com dois verificadores (algoritmo da SEFAZ-SP),
/// ou `ISENTO`. O formato de produtor rural (`P...`) não vale para pessoa jurídica.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct InscricaoEstadual(String);

impl InscricaoEstadual {
    pub const ISENTO: &'static str = "ISENTO";

    pub fn parse_sp(entrada: &str) -> Result<Self, ErroCadastro> {
        if entrada.trim().eq_ignore_ascii_case(Self::ISENTO) {
            return Ok(Self(Self::ISENTO.into()));
        }
        let ie = so_digitos(entrada).ok_or_else(|| erro("IE", "use só números (ou ISENTO)"))?;
        if ie.len() != 12 {
            return Err(erro("IE", format!("a IE de SP tem 12 dígitos; vieram {}", ie.len())));
        }
        let d = digitos(&ie);
        let dv = |valores: &[u32], pesos: &[u32]| -> u32 {
            let soma: u32 = valores.iter().zip(pesos).map(|(v, p)| v * p).sum();
            (soma % 11) % 10
        };
        let dv1 = dv(&d[..8], &[1, 3, 4, 5, 6, 7, 8, 10]);
        let dv2 = dv(&d[..11], &[3, 2, 10, 9, 8, 7, 6, 5, 4, 3, 2]);
        if d[8] != dv1 || d[11] != dv2 {
            return Err(erro("IE", "dígito verificador não confere"));
        }
        Ok(Self(ie))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for InscricaoEstadual {
    type Error = ErroCadastro;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Self::parse_sp(&s)
    }
}

impl From<InscricaoEstadual> for String {
    fn from(ie: InscricaoEstadual) -> String {
        ie.0
    }
}

/// Código IBGE do município (`cMun`): 7 dígitos, os 2 primeiros são o `cUF` e o último é o
/// verificador do IBGE (pesos 1-2 alternados, somando os algarismos de cada produto). Os poucos
/// municípios com DV fora da regra são de outras UFs e entram quando a UF entrar.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CodigoMunicipio(String);

impl CodigoMunicipio {
    pub fn parse(entrada: &str, uf: Uf) -> Result<Self, ErroCadastro> {
        const CAMPO: &str = "código do município (IBGE)";
        let codigo = so_digitos(entrada)
            .filter(|c| c.len() == 7)
            .ok_or_else(|| erro(CAMPO, "são 7 dígitos"))?;
        let d = digitos(&codigo);
        if d[0] * 10 + d[1] != u32::from(uf.codigo()) {
            return Err(erro(CAMPO, format!("não é um município de {uf}")));
        }
        let soma: u32 = d[..6]
            .iter()
            .zip([1, 2, 1, 2, 1, 2])
            .map(|(v, p)| {
                let produto = v * p;
                produto / 10 + produto % 10
            })
            .sum();
        if (10 - soma % 10) % 10 != d[6] {
            return Err(erro(CAMPO, "dígito verificador não confere"));
        }
        Ok(Self(codigo))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// CEP com 8 dígitos (aceita `01310-100`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Cep(String);

impl Cep {
    pub fn parse(entrada: &str) -> Result<Self, ErroCadastro> {
        so_digitos(entrada)
            .filter(|c| c.len() == 8)
            .map(Self)
            .ok_or_else(|| erro("CEP", "são 8 dígitos"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Código de regime tributário do emitente (`CRT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub enum Crt {
    SimplesNacional = 1,
    SimplesExcessoSublimite = 2,
    RegimeNormal = 3,
    Mei = 4,
}

impl Crt {
    pub fn parse(codigo: u8) -> Result<Self, ErroCadastro> {
        match codigo {
            1 => Ok(Self::SimplesNacional),
            2 => Ok(Self::SimplesExcessoSublimite),
            3 => Ok(Self::RegimeNormal),
            4 => Ok(Self::Mei),
            _ => Err(erro("CRT", format!("{codigo} não existe; use de 1 a 4"))),
        }
    }

    pub fn codigo(self) -> u8 {
        self as u8
    }

    pub fn descricao(self) -> &'static str {
        match self {
            Self::SimplesNacional => "Simples Nacional",
            Self::SimplesExcessoSublimite => "Simples Nacional, excesso de sublimite de receita bruta",
            Self::RegimeNormal => "Regime Normal",
            Self::Mei => "Simples Nacional, Microempreendedor Individual (MEI)",
        }
    }
}

impl TryFrom<u8> for Crt {
    type Error = ErroCadastro;
    fn try_from(codigo: u8) -> Result<Self, Self::Error> {
        Self::parse(codigo)
    }
}

impl From<Crt> for u8 {
    fn from(crt: Crt) -> u8 {
        crt.codigo()
    }
}

impl fmt::Display for Crt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} — {}", self.codigo(), self.descricao())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ie_sp_valida_com_e_sem_mascara() {
        assert_eq!(
            InscricaoEstadual::parse_sp("110.042.490.114").unwrap().as_str(),
            "110042490114"
        );
        assert_eq!(
            InscricaoEstadual::parse_sp("110042490114").unwrap().as_str(),
            "110042490114"
        );
        assert_eq!(InscricaoEstadual::parse_sp("isento").unwrap().as_str(), "ISENTO");
    }

    #[test]
    fn ie_sp_invalida_diz_o_campo() {
        for (ie, trecho) in [
            ("110042490115", "verificador"),
            ("110042491114", "verificador"),
            ("11004249011", "12 dígitos"),
            ("P-01100424.3/002", "só números"),
            ("ABC", "só números"),
        ] {
            let e = InscricaoEstadual::parse_sp(ie).unwrap_err();
            assert_eq!(e.campo, "IE");
            assert!(e.motivo.contains(trecho), "{ie}: {e}");
        }
    }

    #[test]
    fn codigo_do_municipio() {
        assert_eq!(CodigoMunicipio::parse("3550308", Uf::Sp).unwrap().as_str(), "3550308");
        assert!(CodigoMunicipio::parse("3509502", Uf::Sp).is_ok()); // Campinas
        for (codigo, trecho) in [
            ("3550307", "verificador"),
            ("355030", "7 dígitos"),
            ("35503080", "7 dígitos"),
            ("3304557", "SP"), // Rio de Janeiro
            ("35a0308", "7 dígitos"),
        ] {
            let e = CodigoMunicipio::parse(codigo, Uf::Sp).unwrap_err();
            assert!(e.to_string().starts_with("código do município"), "{e}");
            assert!(e.motivo.contains(trecho), "{codigo}: {e}");
        }
    }

    #[test]
    fn cep() {
        assert_eq!(Cep::parse("01310-100").unwrap().as_str(), "01310100");
        assert_eq!(Cep::parse("0131010").unwrap_err().campo, "CEP");
        assert_eq!(Cep::parse("01310-10a").unwrap_err().campo, "CEP");
    }

    #[test]
    fn crt_de_1_a_4() {
        assert_eq!(Crt::parse(1).unwrap(), Crt::SimplesNacional);
        assert_eq!(Crt::parse(4).unwrap(), Crt::Mei);
        for c in [0, 5] {
            assert_eq!(Crt::parse(c).unwrap_err().campo, "CRT");
        }
    }

    #[test]
    fn uf_do_emitente_so_sp() {
        assert_eq!(uf_do_emitente("sp").unwrap(), Uf::Sp);
        assert_eq!(uf_do_emitente("RJ").unwrap_err().campo, "UF");
        assert_eq!(uf_do_emitente("XX").unwrap_err().campo, "UF");
    }
}
