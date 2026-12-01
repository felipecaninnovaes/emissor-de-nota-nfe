//! Orientação em pt-BR para os `cStat` (R16). A lista cresce com o que o roteiro de homologação
//! encontrar (docs/roteiro-homologacao-sp.md).

/// Orientação para o `cStat`, quando há uma.
pub fn orientacao(c_stat: u16) -> Option<&'static str> {
    Some(match c_stat {
        108 | 109 => "serviço da SEFAZ paralisado; tente mais tarde e não reenvie a nota sem consultar pela chave.",
        204 | 539 => {
            "a SEFAZ já recebeu uma NF-e com este número; a CLI consulta pela chave antes de qualquer novo envio."
        }
        217 => {
            "esta chave de acesso não consta na SEFAZ, então ela não foi autorizada. Isso não prova que o número \
             esteja livre: outra chave com a mesma série e número pode ter sido autorizada (cStat 539)."
        }
        110 | 301..=303 => {
            "uso denegado: o número foi consumido e a NF-e não pode circular; guarde o procNFe e use o próximo número."
        }
        696 => {
            "destinatário não contribuinte (ind_ie_dest = 9) exige consumidor_final = true na configuração;              nada foi autorizado."
        }
        998 => {
            "serviço desativado. Na inutilização, é esperado em SP, AC e BA: o Ajuste SINIEF 40/2026 dispensou o              pedido nessas UFs, e a numeração pulada não precisa mais ser inutilizada."
        }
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
        assert!(!orientacao(217).unwrap().contains("continua livre"));
        assert!(orientacao(302).unwrap().contains("consumido"));
        assert!(orientacao(998).unwrap().contains("SINIEF 40/2026"));
        assert!(orientacao(696).unwrap().contains("consumidor_final = true"));
    }
}
