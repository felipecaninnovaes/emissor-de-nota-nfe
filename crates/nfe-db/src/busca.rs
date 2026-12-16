//! Busca e paginação de destinatários e produtos (spec 0010, R1, R2 e R8) e busca das notas por
//! termo e mês (spec 0016, R7 e R8).
//!
//! O filtro roda em Rust, sobre os cadastros do emitente: o `LIKE … COLLATE NOCASE` do SQLite não
//! ignora acento. Com 5.000 cadastros, filtrar e paginar em memória custa poucos milissegundos.

use std::collections::HashSet;

use chrono::{DateTime, Datelike, FixedOffset};
use serde::Serialize;
use serde::ser::{SerializeStruct, Serializer};

use nfe_core::sem_acento_minusculo;

use crate::destinatarios::Destinatario;
use crate::produtos::Produto;

/// Quantos resultados a busca da emissão devolve (R3, R5).
pub const LIMITE_BUSCA: usize = 20;

/// Termo digitado, já nas duas formas em que é comparado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Termo {
    /// Sem acento e em minúsculas, para nome, descrição e código.
    texto: String,
    /// Só letras e números ASCII, em maiúsculas, para CPF/CNPJ (inclusive o alfanumérico).
    documento: String,
}

impl Termo {
    pub fn novo(termo: &str) -> Self {
        let termo = termo.trim();
        Self {
            texto: sem_acento_minusculo(termo),
            documento: termo
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .map(|c| c.to_ascii_uppercase())
                .collect(),
        }
    }

    fn vazio(&self) -> bool {
        self.texto.is_empty()
    }

    /// R1: o nome contém o termo (sem acento e sem diferenciar maiúsculas) ou o documento começa
    /// com ele. Termo sem letras nem números ("./-") não casa por documento.
    pub fn casa_destinatario(&self, d: &Destinatario) -> bool {
        self.vazio()
            || sem_acento_minusculo(&d.nome).contains(&self.texto)
            || (!self.documento.is_empty() && d.documento.starts_with(&self.documento))
    }

    /// R2: o código começa com o termo ou a descrição o contém, sem diferenciar maiúsculas.
    pub fn casa_produto(&self, p: &Produto) -> bool {
        self.vazio()
            || sem_acento_minusculo(&p.codigo).starts_with(&self.texto)
            || sem_acento_minusculo(&p.descricao).contains(&self.texto)
    }
}

/// Termo da busca das notas (spec 0016, R7), já nas três formas em que é comparado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermoNota {
    /// Sem acento e em minúsculas, para o nome do destinatário guardado na nota.
    texto: String,
    /// O termo só com dígitos, de 1 a 9 deles: o número da nota (zeros à esquerda somem).
    numero: Option<u32>,
    /// O termo sem espaços, pontos e traços, quando sobram 44 dígitos: uma chave de acesso.
    chave: Option<String>,
}

impl TermoNota {
    pub fn novo(termo: &str) -> Self {
        let termo = termo.trim();
        let so_digitos = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
        let numero = (so_digitos(termo) && termo.len() <= 9)
            .then(|| termo.parse().ok())
            .flatten();
        let compacto: String = termo
            .chars()
            .filter(|c| !(c.is_whitespace() || *c == '.' || *c == '-'))
            .collect();
        let chave = (compacto.len() == 44 && so_digitos(&compacto)).then_some(compacto);
        Self {
            texto: sem_acento_minusculo(termo),
            numero,
            chave,
        }
    }

    /// A chave de acesso do termo, se ele é uma.
    pub fn chave(&self) -> Option<&str> {
        self.chave.as_deref()
    }

    /// Termo vazio (ou só de espaços) casa com todas as notas.
    pub fn vazio(&self) -> bool {
        self.texto.is_empty()
    }

    /// R7: termo vazio casa com todas; senão o nome do destinatário guardado na nota contém o termo,
    /// o número é igual ou a nota está entre as que têm a chave do termo em alguma tentativa
    /// (`com_a_chave`, ids de nota).
    pub fn casa(&self, nota_id: i64, numero: u32, destinatario_nome: &str, com_a_chave: &HashSet<i64>) -> bool {
        self.vazio()
            || sem_acento_minusculo(destinatario_nome).contains(&self.texto)
            || self.numero == Some(numero)
            || com_a_chave.contains(&nota_id)
    }
}

const NOMES_DOS_MESES: [&str; 12] = [
    "janeiro",
    "fevereiro",
    "março",
    "abril",
    "maio",
    "junho",
    "julho",
    "agosto",
    "setembro",
    "outubro",
    "novembro",
    "dezembro",
];

/// Mês de emissão de uma nota, no horário de Brasília (spec 0016, R8). Ordena do mais antigo para o
/// mais recente; na tela vai como `{ valor: "2026-12", rotulo: "dezembro de 2026" }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Mes {
    ano: i32,
    mes: u32,
}

impl Mes {
    /// O mês da tela, "AAAA-MM".
    pub fn parse(texto: &str) -> Option<Self> {
        let (ano, mes) = texto.split_once('-')?;
        if ano.len() != 4 || mes.len() != 2 || !(ano.bytes().chain(mes.bytes())).all(|b| b.is_ascii_digit()) {
            return None;
        }
        let mes: u32 = mes.parse().ok()?;
        (1..=12).contains(&mes).then_some(Self {
            ano: ano.parse().ok()?,
            mes,
        })
    }

    /// O mês de um `emitida_em` (RFC 3339, no fuso da máquina que emitiu), em Brasília (−03:00, sem
    /// horário de verão desde 2019).
    pub fn de_emitida_em(emitida_em: &str) -> Option<Self> {
        let brasilia = FixedOffset::west_opt(3 * 3600)?;
        let d = DateTime::parse_from_rfc3339(emitida_em).ok()?.with_timezone(&brasilia);
        Some(Self {
            ano: d.year(),
            mes: d.month(),
        })
    }

    pub fn valor(&self) -> String {
        format!("{:04}-{:02}", self.ano, self.mes)
    }

    /// "dezembro de 2026".
    pub fn rotulo(&self) -> String {
        format!("{} de {}", NOMES_DOS_MESES[self.mes as usize - 1], self.ano)
    }
}

impl Serialize for Mes {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_struct("Mes", 2)?;
        m.serialize_field("valor", &self.valor())?;
        m.serialize_field("rotulo", &self.rotulo())?;
        m.end()
    }
}

/// R1: em ordem de nome, sem acento e sem diferenciar maiúsculas ("Ávila" antes de "Bruno").
pub fn ordenar_destinatarios(lista: &mut [Destinatario]) {
    lista.sort_by_cached_key(|d| (sem_acento_minusculo(&d.nome), d.id));
}

/// R2: em ordem de código, sem diferenciar maiúsculas.
pub fn ordenar_produtos(lista: &mut [Produto]) {
    lista.sort_by_cached_key(|p| (sem_acento_minusculo(&p.codigo), p.id));
}

/// Uma página da lista e o total de itens que casam com o filtro (R8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pagina<T> {
    pub itens: Vec<T>,
    pub total: usize,
}

/// Fatia a lista; a página conta de 0. Página além da última vem vazia, com o total certo.
pub fn paginar<T>(lista: Vec<T>, pagina: usize, por_pagina: usize) -> Pagina<T> {
    let por_pagina = por_pagina.max(1);
    let total = lista.len();
    let itens = lista
        .into_iter()
        .skip(pagina.saturating_mul(por_pagina))
        .take(por_pagina)
        .collect();
    Pagina { itens, total }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paginar_conta_de_zero_e_guarda_o_total() {
        let lista: Vec<u32> = (1..=60).collect();
        assert_eq!(paginar(lista.clone(), 1, 25).itens, (26..=50).collect::<Vec<_>>());
        assert_eq!(paginar(lista.clone(), 2, 25).itens.len(), 10);
        let alem = paginar(lista.clone(), 9, 25);
        assert!(alem.itens.is_empty());
        assert_eq!(alem.total, 60);
        assert_eq!(paginar(lista, usize::MAX, 0).total, 60);
    }

    #[test]
    fn termo_guarda_texto_e_documento() {
        let t = Termo::novo("  12.abc/Ávila ");
        assert_eq!(t.texto, "12.abc/avila");
        assert_eq!(t.documento, "12ABCVILA");
        assert!(Termo::novo("   ").vazio());
        assert_eq!(Termo::novo("./-").documento, "");
    }

    const K1: &str = "35261211222333000181550010000000121000000011";

    /// Nota de teste: id, número e nome do destinatário.
    struct N(i64, u32, &'static str);

    impl TermoNota {
        fn casa_n(&self, n: &N, com_a_chave: &HashSet<i64>) -> bool {
            self.casa(n.0, n.1, n.2, com_a_chave)
        }
    }

    #[test]
    fn termo_de_nota_numero_so_com_ate_9_digitos() {
        assert_eq!(TermoNota::novo(" 012 ").numero, Some(12));
        assert_eq!(TermoNota::novo("123456789").numero, Some(123_456_789));
        assert_eq!(TermoNota::novo("1234567890").numero, None);
        assert_eq!(TermoNota::novo("12a").numero, None);
        assert_eq!(TermoNota::novo("").numero, None);
    }

    #[test]
    fn termo_de_nota_chave_sem_espacos_pontos_e_tracos() {
        let espacada: String = K1
            .as_bytes()
            .chunks(4)
            .map(|c| std::str::from_utf8(c).unwrap())
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(TermoNota::novo(&espacada).chave(), Some(K1));
        assert_eq!(
            TermoNota::novo(&format!("{}.{}-{}", &K1[..10], &K1[10..20], &K1[20..])).chave(),
            Some(K1)
        );
        assert_eq!(TermoNota::novo(&K1[..43]).chave(), None);
        assert_eq!(TermoNota::novo(&format!("{K1}1")).chave(), None);
    }

    #[test]
    fn termo_de_nota_casa_por_nome_numero_ou_chave() {
        let jose = N(1, 12, "José Ávila ME");
        let nenhuma = HashSet::new();
        for termo in ["avila", "ÁVILA", "josé", "12", "012", ""] {
            assert!(TermoNota::novo(termo).casa_n(&jose, &nenhuma), "{termo}");
        }
        for termo in ["souza", "120", "1", "1234567890"] {
            assert!(!TermoNota::novo(termo).casa_n(&jose, &nenhuma), "{termo}");
        }
        // A chave casa pelo conjunto que o banco devolve, não pela coluna da nota.
        assert!(!TermoNota::novo(K1).casa_n(&jose, &nenhuma));
        assert!(TermoNota::novo(K1).casa_n(&jose, &HashSet::from([1])));
        // Termo de 10 ou mais dígitos casa só por nome (CA7).
        assert!(TermoNota::novo("1234567890").casa_n(&N(2, 7, "Loja 1234567890"), &nenhuma));
    }

    #[test]
    fn mes_em_brasilia() {
        let mes = |t| Mes::de_emitida_em(t).map(|m| m.valor());
        assert_eq!(mes("2026-10-31T23:30:00-03:00").as_deref(), Some("2026-10"));
        assert_eq!(mes("2026-11-01T02:30:00+00:00").as_deref(), Some("2026-10"));
        assert_eq!(mes("2026-11-01T03:00:00+00:00").as_deref(), Some("2026-11"));
        assert_eq!(mes("ontem"), None);
    }

    #[test]
    fn mes_da_tela() {
        assert_eq!(Mes::parse("2026-12").map(|m| m.valor()).as_deref(), Some("2026-12"));
        for invalido in ["2026-13", "2026-00", "2026-1", "26-12", "2026/12", "", "2026-1a"] {
            assert_eq!(Mes::parse(invalido), None, "{invalido}");
        }
        assert!(Mes::parse("2026-12") > Mes::parse("2026-11"));
        assert!(Mes::parse("2027-01") > Mes::parse("2026-12"));
    }

    #[test]
    fn rotulo_do_mes() {
        assert_eq!(Mes::parse("2026-12").unwrap().rotulo(), "dezembro de 2026");
        assert_eq!(Mes::parse("2027-03").unwrap().rotulo(), "março de 2027");
        assert_eq!(
            serde_json::to_value(Mes::parse("2026-09").unwrap()).unwrap(),
            serde_json::json!({ "valor": "2026-09", "rotulo": "setembro de 2026" })
        );
    }
}
