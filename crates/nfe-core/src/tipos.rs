//! Valores simples da NF-e validados na fronteira: UF, série, número, justificativa e faixa de inutilização.

use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ValorInvalido {
    #[error("série {0} fora da faixa 0–999")]
    Serie(u32),
    #[error("número {0} fora da faixa 1–999.999.999")]
    Numero(u64),
    #[error("justificativa com {0} caracteres; são aceitos de 15 a 255")]
    JustificativaTamanho(usize),
    #[error("correção com {0} caracteres; são aceitos de 15 a 1000")]
    CorrecaoTamanho(usize),
    #[error("texto vazio, com espaço no início ou no fim, ou com caractere não aceito pelo leiaute")]
    Texto,
    #[error("faixa de inutilização com início {inicio} maior que o fim {fim}")]
    Faixa { inicio: u64, fim: u64 },
    #[error("UF desconhecida: {0}")]
    Uf(String),
}

/// Caractere aceito no meio de um `TString`: espaço ou imprimível de `!` a `ÿ`, fora a faixa de 0x7F a 0xA0.
fn caractere_tstring(c: char) -> bool {
    c == ' ' || (('!'..='\u{FF}').contains(&c) && !('\u{7F}'..='\u{A0}').contains(&c))
}

/// Confere o padrão `TString` do leiaute: caracteres imprimíveis até `ÿ`, espaço só no meio, nada de controle.
pub fn texto_tstring_valido(s: &str) -> bool {
    !s.is_empty() && s.chars().all(caractere_tstring) && !s.starts_with(' ') && !s.ends_with(' ')
}

/// O primeiro caractere que o `TString` não aceita em lugar nenhum do texto (spec 0014, R3), para a
/// mensagem nomeá-lo. Não confere os espaços das pontas nem o texto vazio.
pub fn primeiro_fora_do_tstring(s: &str) -> Option<char> {
    s.chars().find(|&c| !caractere_tstring(c))
}

/// Unidade federativa com o código do IBGE (`cUF`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Uf {
    Ro,
    Ac,
    Am,
    Rr,
    Pa,
    Ap,
    To,
    Ma,
    Pi,
    Ce,
    Rn,
    Pb,
    Pe,
    Al,
    Se,
    Ba,
    Mg,
    Es,
    Rj,
    Sp,
    Pr,
    Sc,
    Rs,
    Ms,
    Mt,
    Go,
    Df,
}

const UFS: [(Uf, &str, u8); 27] = [
    (Uf::Ro, "RO", 11),
    (Uf::Ac, "AC", 12),
    (Uf::Am, "AM", 13),
    (Uf::Rr, "RR", 14),
    (Uf::Pa, "PA", 15),
    (Uf::Ap, "AP", 16),
    (Uf::To, "TO", 17),
    (Uf::Ma, "MA", 21),
    (Uf::Pi, "PI", 22),
    (Uf::Ce, "CE", 23),
    (Uf::Rn, "RN", 24),
    (Uf::Pb, "PB", 25),
    (Uf::Pe, "PE", 26),
    (Uf::Al, "AL", 27),
    (Uf::Se, "SE", 28),
    (Uf::Ba, "BA", 29),
    (Uf::Mg, "MG", 31),
    (Uf::Es, "ES", 32),
    (Uf::Rj, "RJ", 33),
    (Uf::Sp, "SP", 35),
    (Uf::Pr, "PR", 41),
    (Uf::Sc, "SC", 42),
    (Uf::Rs, "RS", 43),
    (Uf::Ms, "MS", 50),
    (Uf::Mt, "MT", 51),
    (Uf::Go, "GO", 52),
    (Uf::Df, "DF", 53),
];

impl Uf {
    pub fn parse(sigla: &str) -> Result<Self, ValorInvalido> {
        let s = sigla.trim().to_ascii_uppercase();
        UFS.iter()
            .find(|(_, sg, _)| *sg == s)
            .map(|(uf, _, _)| *uf)
            .ok_or(ValorInvalido::Uf(s))
    }

    fn linha(self) -> &'static (Uf, &'static str, u8) {
        UFS.iter()
            .find(|(uf, _, _)| *uf == self)
            .expect("toda UF está na tabela")
    }

    pub fn sigla(self) -> &'static str {
        self.linha().1
    }

    /// Código IBGE de 2 dígitos (`cUF`).
    pub fn codigo(self) -> u8 {
        self.linha().2
    }
}

impl TryFrom<String> for Uf {
    type Error = ValorInvalido;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Self::parse(&s)
    }
}

impl From<Uf> for String {
    fn from(uf: Uf) -> String {
        uf.sigla().to_string()
    }
}

impl fmt::Display for Uf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.sigla())
    }
}

/// Série da NF-e (0–999).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Serie(u16);

impl Serie {
    pub fn new(valor: u32) -> Result<Self, ValorInvalido> {
        if valor > 999 {
            return Err(ValorInvalido::Serie(valor));
        }
        Ok(Self(valor as u16))
    }

    pub fn valor(self) -> u16 {
        self.0
    }
}

impl fmt::Display for Serie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Número da NF-e (`nNF`, 1–999.999.999).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NumeroNf(u32);

impl NumeroNf {
    pub fn new(valor: u64) -> Result<Self, ValorInvalido> {
        if !(1..=999_999_999).contains(&valor) {
            return Err(ValorInvalido::Numero(valor));
        }
        Ok(Self(valor as u32))
    }

    pub fn valor(self) -> u32 {
        self.0
    }
}

impl fmt::Display for NumeroNf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Justificativa de cancelamento ou inutilização (`xJust`): 15 a 255 caracteres aceitos pelo leiaute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Justificativa(String);

impl Justificativa {
    pub fn new(texto: &str) -> Result<Self, ValorInvalido> {
        let tamanho = texto.chars().count();
        if !(15..=255).contains(&tamanho) {
            return Err(ValorInvalido::JustificativaTamanho(tamanho));
        }
        if !texto_tstring_valido(texto) {
            return Err(ValorInvalido::Texto);
        }
        Ok(Self(texto.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Texto da carta de correção (`xCorrecao`, evento 110110): 15 a 1000 caracteres do padrão
/// `TString` do leiaute, sem quebra de linha nem espaço nas pontas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Correcao(String);

impl Correcao {
    pub fn new(texto: &str) -> Result<Self, ValorInvalido> {
        let tamanho = texto.chars().count();
        if !(15..=1000).contains(&tamanho) {
            return Err(ValorInvalido::CorrecaoTamanho(tamanho));
        }
        if !texto_tstring_valido(texto) {
            return Err(ValorInvalido::Texto);
        }
        Ok(Self(texto.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Faixa de números a inutilizar, na mesma série.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaixaInutilizacao {
    pub inicio: NumeroNf,
    pub fim: NumeroNf,
}

impl FaixaInutilizacao {
    pub fn new(inicio: NumeroNf, fim: NumeroNf) -> Result<Self, ValorInvalido> {
        if inicio > fim {
            return Err(ValorInvalido::Faixa {
                inicio: inicio.valor().into(),
                fim: fim.valor().into(),
            });
        }
        Ok(Self { inicio, fim })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec 0014, R3: aspas curvas, euro, tabulação e NBSP ficam fora; acentos até `ÿ` passam.
    #[test]
    fn primeiro_fora_do_tstring_nomeia_o_caractere() {
        assert_eq!(primeiro_fora_do_tstring("Pedido 123; ação é ÿ"), None);
        assert_eq!(primeiro_fora_do_tstring("A \u{201C}B\u{201D} €"), Some('\u{201C}'));
        assert_eq!(primeiro_fora_do_tstring("preço 10 €"), Some('€'));
        assert_eq!(primeiro_fora_do_tstring("a\tb"), Some('\t'));
        assert_eq!(primeiro_fora_do_tstring("a\u{A0}b"), Some('\u{A0}'));
        assert_eq!(primeiro_fora_do_tstring("a\u{7F}"), Some('\u{7F}'));
    }

    #[test]
    fn uf_sp_tem_codigo_35() {
        assert_eq!(Uf::parse("sp").unwrap().codigo(), 35);
        assert_eq!(Uf::Sp.to_string(), "SP");
    }

    #[test]
    fn recusa_uf_desconhecida() {
        assert!(Uf::parse("XX").is_err());
    }

    #[test]
    fn recusa_serie_fora_da_faixa() {
        assert!(Serie::new(0).is_ok());
        assert!(Serie::new(999).is_ok());
        assert_eq!(Serie::new(1000), Err(ValorInvalido::Serie(1000)));
    }

    #[test]
    fn recusa_numero_fora_da_faixa() {
        assert!(NumeroNf::new(0).is_err());
        assert!(NumeroNf::new(1).is_ok());
        assert!(NumeroNf::new(999_999_999).is_ok());
        assert!(NumeroNf::new(1_000_000_000).is_err());
    }

    #[test]
    fn recusa_justificativa_fora_de_15_a_255() {
        assert_eq!(
            Justificativa::new("curta demais"),
            Err(ValorInvalido::JustificativaTamanho(12))
        );
        assert!(Justificativa::new(&"a".repeat(15)).is_ok());
        assert!(Justificativa::new(&"a".repeat(255)).is_ok());
        assert!(Justificativa::new(&"a".repeat(256)).is_err());
    }

    #[test]
    fn correcao_aceita_de_15_a_1000_caracteres() {
        assert_eq!(Correcao::new(&"a".repeat(14)), Err(ValorInvalido::CorrecaoTamanho(14)));
        assert!(Correcao::new(&"a".repeat(15)).is_ok());
        assert!(Correcao::new(&"ç".repeat(1000)).is_ok());
        assert_eq!(
            Correcao::new(&"a".repeat(1001)),
            Err(ValorInvalido::CorrecaoTamanho(1001))
        );
    }

    #[test]
    fn correcao_recusa_quebra_de_linha_e_espaco_nas_pontas() {
        assert_eq!(
            Correcao::new("Endereço de entrega\nRua A, 10"),
            Err(ValorInvalido::Texto)
        );
        assert_eq!(
            Correcao::new("Endereço de entrega\tRua A, 10"),
            Err(ValorInvalido::Texto)
        );
        assert_eq!(Correcao::new(" Endereço de entrega: Rua A"), Err(ValorInvalido::Texto));
        assert_eq!(Correcao::new("Endereço de entrega: Rua A "), Err(ValorInvalido::Texto));
        assert_eq!(
            Correcao::new("Endereço de entrega: \u{201C}A\u{201D}"),
            Err(ValorInvalido::Texto)
        );
    }

    #[test]
    fn correcao_aceita_e_comercial_e_menor_que() {
        let c = Correcao::new("Inf. adicionais: Rua A & B < 10").unwrap();
        assert_eq!(c.as_str(), "Inf. adicionais: Rua A & B < 10");
    }

    #[test]
    fn recusa_justificativa_com_caractere_fora_do_leiaute() {
        assert_eq!(Justificativa::new(" começa com espaço ok"), Err(ValorInvalido::Texto));
        assert_eq!(
            Justificativa::new("tem quebra\nde linha aqui"),
            Err(ValorInvalido::Texto)
        );
        assert_eq!(
            Justificativa::new("tem emoji \u{1F600} no meio do texto"),
            Err(ValorInvalido::Texto)
        );
        assert!(Justificativa::new("Nota emitida com erro de digitação").is_ok());
    }

    #[test]
    fn recusa_faixa_com_inicio_maior_que_fim() {
        let n = |v| NumeroNf::new(v).unwrap();
        assert!(FaixaInutilizacao::new(n(5), n(5)).is_ok());
        assert_eq!(
            FaixaInutilizacao::new(n(6), n(5)),
            Err(ValorInvalido::Faixa { inicio: 6, fim: 5 })
        );
    }
}
