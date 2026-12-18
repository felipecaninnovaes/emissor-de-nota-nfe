//! Texto para comparar o que a pessoa digita com os cadastros (spec 0010, R1 e R2) e texto livre que
//! vai na nota (spec 0014, R2 e R3; spec 0018, R4 e R5).
//!
//! `sem_acento_minusculo` é adaptado de `nfse-core/src/texto.rs` do Emissor de NFS-e, com o descarte
//! dos acentos combinantes.

use std::fmt;

use crate::primeiro_fora_do_tstring;

/// Tamanho máximo do `infAdProd` (`maxLength` 500 do XSD; spec 0018, R5).
pub const MAX_INF_AD_PROD: usize = 500;

/// Minúsculas e sem acento: "Serviço Médico" → "servico medico". Espaços e pontuação ficam.
///
/// Os acentos combinantes (U+0300 a U+036F) são descartados, para que um nome colado em NFD
/// ("a" seguido do acento) case com o mesmo nome em NFC.
pub fn sem_acento_minusculo(texto: &str) -> String {
    texto
        .chars()
        .filter(|c| !('\u{0300}'..='\u{036F}').contains(c))
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// Normaliza o texto livre digitado (spec 0014, R2; spec 0018, R4): quebras de linha e tabulações
/// viram espaço, espaços seguidos viram um e os das pontas saem. Outros espaços (como o NBSP) ficam,
/// para a validação recusá-los; por isso não usa `split_whitespace`.
pub fn normalizar_texto_livre(texto: &str) -> String {
    texto
        .replace("\r\n", " ")
        .replace(['\r', '\n', '\t'], " ")
        .split(' ')
        .filter(|parte| !parte.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// O caractere como a mensagem o nomeia: entre aspas, ou pelo código quando é invisível (controle,
/// espaço especial, largura zero).
pub fn nome_do_caractere(c: char) -> String {
    if c.is_control() || c.is_whitespace() || matches!(c, '\u{200B}'..='\u{200F}' | '\u{FEFF}') {
        format!("U+{:04X}", u32::from(c))
    } else {
        format!("\"{c}\"")
    }
}

/// Por que o texto livre normalizado foi recusado. O texto da mensagem não tem o prefixo do campo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextoLivreRecusado {
    /// Mais caracteres que o `limite`.
    Longo { tamanho: usize, limite: usize },
    /// O primeiro caractere fora do `TString`.
    Caractere(char),
}

impl fmt::Display for TextoLivreRecusado {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Longo { tamanho, limite } => write!(
                f,
                "o texto tem {} caracteres; o limite é {}",
                milhar(tamanho),
                milhar(limite)
            ),
            Self::Caractere(c) => write!(f, "o caractere {} não é aceito pela NF-e", nome_do_caractere(c)),
        }
    }
}

/// O texto livre normalizado e conferido: até `limite` caracteres, todos do `TString`. `None` sem
/// texto depois da normalização.
pub fn texto_livre(texto: &str, limite: usize) -> Result<Option<String>, TextoLivreRecusado> {
    let t = normalizar_texto_livre(texto);
    if t.is_empty() {
        return Ok(None);
    }
    let tamanho = t.chars().count();
    if tamanho > limite {
        return Err(TextoLivreRecusado::Longo { tamanho, limite });
    }
    if let Some(c) = primeiro_fora_do_tstring(&t) {
        return Err(TextoLivreRecusado::Caractere(c));
    }
    Ok(Some(t))
}

/// `4501` → `"4.501"`.
fn milhar(n: usize) -> String {
    let s = n.to_string();
    let mut saida = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            saida.push('.');
        }
        saida.push(c);
    }
    saida
}

/// Texto para a busca nas tabelas embutidas: sem acento, minúsculo e com hífen, apóstrofo e outra
/// pontuação como espaço, em espaços simples: "Embu-Guaçu" → "embu guacu",
/// "Santa Bárbara d'Oeste" → "santa barbara d oeste".
pub(crate) fn normalizar_busca(texto: &str) -> String {
    let texto: String = sem_acento_minusculo(texto)
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    texto.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec 0018, CA4 (e spec 0014, CA5): quebras e tabulações viram espaço, os espaços seguidos
    /// viram um e os das pontas saem; só espaços e quebras dão texto vazio.
    #[test]
    fn normaliza_quebras_tabulacoes_e_espacos() {
        assert_eq!(normalizar_texto_livre("  Placa\r\nABC\t1234  "), "Placa ABC 1234");
        assert_eq!(normalizar_texto_livre("a\rb\n\nc"), "a b c");
        assert_eq!(normalizar_texto_livre(" \n \t "), "");
        // O NBSP não é espaço comum: fica para a validação recusar.
        assert_eq!(normalizar_texto_livre("a\u{A0}b"), "a\u{A0}b");
        assert_eq!(texto_livre(" \n \t ", MAX_INF_AD_PROD), Ok(None));
        assert_eq!(texto_livre("  Lote\n42 ", MAX_INF_AD_PROD), Ok(Some("Lote 42".into())));
    }

    /// Spec 0018, R5: o limite vale sobre o texto normalizado, e o primeiro caractere fora do
    /// `TString` é nomeado.
    #[test]
    fn texto_livre_recusa_longo_e_caractere() {
        let limite = "é".repeat(MAX_INF_AD_PROD);
        assert_eq!(
            texto_livre(&format!("\n{limite} "), MAX_INF_AD_PROD),
            Ok(Some(limite.clone()))
        );
        let longo = texto_livre(&format!("{limite}x"), MAX_INF_AD_PROD).unwrap_err();
        assert_eq!(longo.to_string(), "o texto tem 501 caracteres; o limite é 500");
        assert_eq!(
            TextoLivreRecusado::Longo {
                tamanho: 4_501,
                limite: 4_500
            }
            .to_string(),
            "o texto tem 4.501 caracteres; o limite é 4.500"
        );
        assert_eq!(
            texto_livre("Frete \u{201C}10\u{201D} €", 500).unwrap_err().to_string(),
            "o caractere \"\u{201C}\" não é aceito pela NF-e"
        );
    }

    #[test]
    fn nomeia_caractere_invisivel_pelo_codigo() {
        assert_eq!(nome_do_caractere('€'), "\"€\"");
        assert_eq!(nome_do_caractere('\u{A0}'), "U+00A0");
        assert_eq!(nome_do_caractere('\u{200B}'), "U+200B");
        assert_eq!(nome_do_caractere('\u{1}'), "U+0001");
    }

    #[test]
    fn tira_acentos_e_caixa_alta() {
        assert_eq!(sem_acento_minusculo("SERVIÇO Médico Ótico"), "servico medico otico");
        assert_eq!(sem_acento_minusculo("Àèìòü Ñ ÂÊÔ Ãõ"), "aeiou n aeo ao");
    }

    #[test]
    fn nfd_casa_com_nfc() {
        // "José Ávila" com os acentos como caracteres combinantes.
        assert_eq!(sem_acento_minusculo("Jose\u{0301} A\u{0301}vila"), "jose avila");
        assert_eq!(sem_acento_minusculo("Ac\u{0327}u\u{0301}car"), "acucar");
    }

    #[test]
    fn normalizar_busca_troca_pontuacao_por_espaco() {
        assert_eq!(normalizar_busca("Embu-Guaçu"), "embu guacu");
        assert_eq!(normalizar_busca("  Santa Bárbara d'Oeste "), "santa barbara d oeste");
        assert_eq!(
            normalizar_busca("Camisetas (T-shirts), de malha"),
            "camisetas t shirts de malha"
        );
        assert_eq!(normalizar_busca(" - . "), "");
    }

    #[test]
    fn pontuacao_e_digitos_ficam() {
        assert_eq!(sem_acento_minusculo("P-001 ./- 12,5%"), "p-001 ./- 12,5%");
        assert_eq!(sem_acento_minusculo(""), "");
    }
}
