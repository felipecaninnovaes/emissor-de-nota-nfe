//! Orientação em pt-BR para os `cStat` (R16). A lista cresce com o que o roteiro de homologação
//! encontrar (docs/roteiro-homologacao-sp.md).

/// Orientação para o `cStat`, quando há uma.
pub fn orientacao(c_stat: u16) -> Option<&'static str> {
    Some(match c_stat {
        108 | 109 => "serviço da SEFAZ paralisado; tente mais tarde e não reenvie a nota sem consultar pela chave.",
        204 | 539 => {
            "a SEFAZ já recebeu uma NF-e com este número; a CLI consulta pela chave antes de qualquer novo envio."
        }
        217 => "a NF-e não consta na SEFAZ; se o envio foi incerto, ela não foi autorizada e o número continua livre.",
        656 => "consumo indevido: a SEFAZ bloqueou por excesso de consultas; espere cerca de 1 hora antes de repetir.",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orienta_duplicidade_e_consumo_indevido() {
        assert!(orientacao(204).unwrap().contains("consulta pela chave"));
        assert!(orientacao(656).unwrap().contains("1 hora"));
        assert_eq!(orientacao(100), None);
    }
}
