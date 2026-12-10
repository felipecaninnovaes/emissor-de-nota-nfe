//! Chave de acesso da NF-e (44 posições) e código numérico `cNF`.
//!
//! Composição (MOC 7.0, anexo da chave): cUF (2) · AAMM (4) · CNPJ do emitente (14) · modelo (2) ·
//! série (3) · nNF (9) · tpEmis (1) · cNF (8) · cDV (1). O DV é módulo 11 com pesos de 2 a 9 da
//! direita para a esquerda; resto 0 ou 1 dá DV 0. Com CNPJ alfanumérico (NT 2026.004) cada posição
//! vale o código ASCII menos 48, como no DV do próprio CNPJ, o que não muda o resultado numérico.

use std::fmt;

use crate::{Cnpj, NumeroNf, Serie, Uf};

/// Modelo da NF-e.
pub const MODELO_NFE: u8 = 55;

/// `tpEmis` 1: emissão normal. Contingência está fora do escopo da Fase 0.
pub const TP_EMIS_NORMAL: u8 = 1;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ChaveInvalida {
    #[error("a chave de acesso tem {0} caracteres; são 44")]
    Tamanho(usize),
    #[error("caractere inválido na chave de acesso: {0:?}")]
    Caractere(char),
    #[error("dígito verificador da chave de acesso não confere")]
    DigitoVerificador,
    #[error("ano/mês de emissão inválido: {ano}-{mes:02}")]
    AnoMes { ano: i32, mes: u32 },
    #[error("cNF {0} fora de 0–99.999.999")]
    Cnf(u32),
}

/// Código numérico `cNF` (8 dígitos).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CodigoNumerico(u32);

impl CodigoNumerico {
    pub fn new(valor: u32) -> Result<Self, ChaveInvalida> {
        if valor > 99_999_999 {
            return Err(ChaveInvalida::Cnf(valor));
        }
        Ok(Self(valor))
    }

    pub fn valor(self) -> u32 {
        self.0
    }
}

impl fmt::Display for CodigoNumerico {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:08}", self.0)
    }
}

/// Sorteia um `cNF` de 8 dígitos diferente do `nNF` (rejeição da SEFAZ quando são iguais).
pub fn gerar_cnf(numero: NumeroNf) -> CodigoNumerico {
    gerar_cnf_com(numero, || {
        let mut bytes = [0u8; 4];
        getrandom::getrandom(&mut bytes).expect("gerador aleatório do sistema operacional indisponível");
        u32::from_le_bytes(bytes)
    })
}

fn gerar_cnf_com(numero: NumeroNf, mut sortear: impl FnMut() -> u32) -> CodigoNumerico {
    loop {
        let cnf = sortear() % 100_000_000;
        if cnf != numero.valor() {
            return CodigoNumerico(cnf);
        }
    }
}

fn dv_mod11(posicoes: &str) -> u32 {
    let mut peso = 2;
    let mut soma = 0;
    for c in posicoes.chars().rev() {
        soma += (c as u32 - '0' as u32) * peso;
        peso = if peso == 9 { 2 } else { peso + 1 };
    }
    let resto = soma % 11;
    if resto < 2 { 0 } else { 11 - resto }
}

/// Campos que compõem a chave.
#[derive(Debug, Clone)]
pub struct CamposChave<'a> {
    pub uf: Uf,
    pub ano: i32,
    pub mes: u32,
    pub cnpj: &'a Cnpj,
    pub serie: Serie,
    pub numero: NumeroNf,
    pub cnf: CodigoNumerico,
}

/// Chave de acesso de 44 posições, com DV conferido.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ChaveAcesso(String);

impl ChaveAcesso {
    pub fn montar(c: &CamposChave<'_>) -> Result<Self, ChaveInvalida> {
        if !(2000..=2099).contains(&c.ano) || !(1..=12).contains(&c.mes) {
            return Err(ChaveInvalida::AnoMes { ano: c.ano, mes: c.mes });
        }
        let sem_dv = format!(
            "{:02}{:02}{:02}{}{:02}{:03}{:09}{}{}",
            c.uf.codigo(),
            c.ano % 100,
            c.mes,
            c.cnpj.as_str(),
            MODELO_NFE,
            c.serie.valor(),
            c.numero.valor(),
            TP_EMIS_NORMAL,
            c.cnf,
        );
        debug_assert_eq!(sem_dv.len(), 43);
        let dv = dv_mod11(&sem_dv);
        Ok(Self(format!("{sem_dv}{dv}")))
    }

    /// Lê uma chave digitada ou vinda de um retorno; aceita espaços entre os grupos.
    pub fn parse(entrada: &str) -> Result<Self, ChaveInvalida> {
        let s: String = entrada
            .chars()
            .filter(|c| !c.is_whitespace())
            .map(|c| c.to_ascii_uppercase())
            .collect();
        if s.len() != 44 {
            return Err(ChaveInvalida::Tamanho(s.chars().count()));
        }
        for (i, c) in s.chars().enumerate() {
            // Só as posições do CNPJ (6 a 17; as 12 primeiras dele) podem ter letras.
            let letra_permitida = (6..18).contains(&i);
            if !(c.is_ascii_digit() || (letra_permitida && c.is_ascii_uppercase())) {
                return Err(ChaveInvalida::Caractere(c));
            }
        }
        let dv = s.as_bytes()[43] - b'0';
        if dv_mod11(&s[..43]) != u32::from(dv) {
            return Err(ChaveInvalida::DigitoVerificador);
        }
        Ok(Self(s))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Dígito verificador (`cDV`).
    pub fn dv(&self) -> u8 {
        self.0.as_bytes()[43] - b'0'
    }

    /// Ano e mês de emissão (`AAMM`, posições 3–6), com o ano em 20AA: `montar` só aceita
    /// 2000 a 2099.
    pub fn ano_mes(&self) -> (i32, u32) {
        let ano: i32 = self.0[2..4].parse().expect("chave validada");
        (2000 + ano, self.0[4..6].parse().expect("chave validada"))
    }

    /// Série (posições 23–25).
    pub fn serie(&self) -> u16 {
        self.0[22..25].parse().expect("chave validada")
    }

    /// Número (posições 26–34).
    pub fn numero(&self) -> u32 {
        self.0[25..34].parse().expect("chave validada")
    }

    /// Código numérico (posições 36–43).
    pub fn cnf(&self) -> CodigoNumerico {
        CodigoNumerico(self.0[35..43].parse().expect("chave validada"))
    }

    /// Em 11 grupos de 4, separados por espaço, como no DANFE.
    pub fn formatada(&self) -> String {
        self.0
            .as_bytes()
            .chunks(4)
            .map(|g| std::str::from_utf8(g).expect("ASCII"))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

impl fmt::Display for ChaveAcesso {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn campos(cnpj: &Cnpj) -> CamposChave<'_> {
        CamposChave {
            uf: Uf::Sp,
            ano: 2026,
            mes: 12,
            cnpj,
            serie: Serie::new(1).unwrap(),
            numero: NumeroNf::new(123).unwrap(),
            cnf: CodigoNumerico::new(12_345_678).unwrap(),
        }
    }

    #[test]
    fn dv_confere_exemplo_manual() {
        // 35 2612 11222333000181 55 001 000000123 1 12345678
        // Soma dos produtos (pesos 2..9 da direita para a esquerda) = 495; 495 mod 11 = 0 → DV 0.
        let cnpj = Cnpj::parse("11222333000181").unwrap();
        let chave = ChaveAcesso::montar(&campos(&cnpj)).unwrap();
        assert_eq!(chave.as_str(), "35261211222333000181550010000001231123456780");
        assert_eq!(chave.as_str().len(), 44);
        assert_eq!(chave.dv(), 0);
        assert_eq!(chave.serie(), 1);
        assert_eq!(chave.numero(), 123);
        assert_eq!(chave.cnf().valor(), 12_345_678);
        assert_eq!(ChaveAcesso::parse(chave.as_str()).unwrap(), chave);
    }

    #[test]
    fn dv_com_cnpj_alfanumerico() {
        // Mesmos campos com 12ABC34501DE35: soma 835; 835 mod 11 = 10 → DV 1.
        let cnpj = Cnpj::parse("12ABC34501DE35").unwrap();
        let chave = ChaveAcesso::montar(&campos(&cnpj)).unwrap();
        assert_eq!(
            chave.as_str(),
            "352612".to_string() + "12ABC34501DE35" + "550010000001231123456781"
        );
        assert_eq!(ChaveAcesso::parse(chave.as_str()).unwrap(), chave);
    }

    #[test]
    fn ano_mes() {
        let cnpj = Cnpj::parse("11222333000181").unwrap();
        let chave = ChaveAcesso::montar(&campos(&cnpj)).unwrap();
        assert_eq!(chave.ano_mes(), (2026, 12));
        let janeiro = CamposChave {
            ano: 2027,
            mes: 1,
            ..campos(&cnpj)
        };
        assert_eq!(ChaveAcesso::montar(&janeiro).unwrap().ano_mes(), (2027, 1));
        let alfanumerico = Cnpj::parse("12ABC34501DE35").unwrap();
        let chave = ChaveAcesso::montar(&campos(&alfanumerico)).unwrap();
        assert_eq!(chave.ano_mes(), (2026, 12));
    }

    #[test]
    fn formatada_em_grupos_de_4() {
        let chave = ChaveAcesso::parse("35261211222333000181550010000001231123456780").unwrap();
        assert_eq!(
            chave.formatada(),
            "3526 1211 2223 3300 0181 5500 1000 0001 2311 2345 6780"
        );
    }

    #[test]
    fn recusa_chave_invalida() {
        assert_eq!(
            ChaveAcesso::parse("35261211222333000181550010000001231123456781"),
            Err(ChaveInvalida::DigitoVerificador)
        );
        assert_eq!(ChaveAcesso::parse("123"), Err(ChaveInvalida::Tamanho(3)));
        assert_eq!(
            ChaveAcesso::parse("A5261211222333000181550010000001231123456780"),
            Err(ChaveInvalida::Caractere('A'))
        );
    }

    #[test]
    fn cnf_oito_digitos_diferente_de_nnf() {
        let numero = NumeroNf::new(42).unwrap();
        for _ in 0..1000 {
            let cnf = gerar_cnf(numero);
            assert_eq!(cnf.to_string().len(), 8);
            assert_ne!(cnf.to_string(), format!("{:08}", numero.valor()));
        }
    }

    #[test]
    fn cnf_sorteia_de_novo_quando_igual_ao_nnf() {
        let numero = NumeroNf::new(42).unwrap();
        let mut sorteios = [42u32, 100_000_042, 7].into_iter();
        let cnf = gerar_cnf_com(numero, || sorteios.next().unwrap());
        assert_eq!(cnf.valor(), 7);
    }
}
