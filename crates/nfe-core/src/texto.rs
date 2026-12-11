//! Texto para comparar o que a pessoa digita com os cadastros (spec 0010, R1 e R2).
//!
//! Adaptado de `nfse-core/src/texto.rs` do Emissor de NFS-e, com o descarte dos acentos combinantes.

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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn pontuacao_e_digitos_ficam() {
        assert_eq!(sem_acento_minusculo("P-001 ./- 12,5%"), "p-001 ./- 12,5%");
        assert_eq!(sem_acento_minusculo(""), "");
    }
}
