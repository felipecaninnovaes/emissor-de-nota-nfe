//! Barreira de 2027 (spec 0008, R9): o app só tem as regras de IBS/CBS de 2026, então recusa a
//! emissão em Produção com `dhEmi` em 01/01/2027 ou depois, no horário de Brasília. Homologação,
//! cancelamento e CC-e não passam por aqui.

use chrono::{DateTime, FixedOffset, TimeZone};
use nfe_core::Ambiente;

/// A mensagem da recusa.
pub const MENSAGEM_2027: &str = "a partir de 01/01/2027 valem as regras do IBS/CBS de 2027, que ainda não estão no \
     app; a emissão em Produção fica recusada até a atualização";

/// 01/01/2027 00:00 em Brasília (-03:00).
fn inicio_de_2027() -> DateTime<FixedOffset> {
    FixedOffset::west_opt(3 * 3600)
        .and_then(|fuso| fuso.with_ymd_and_hms(2027, 1, 1, 0, 0, 0).single())
        .expect("data fixa válida")
}

/// Recusa a emissão em Produção com `dh_emi` em 2027 ou depois (compara o instante, em qualquer
/// fuso).
pub fn exigir_regras_vigentes(ambiente: Ambiente, dh_emi: DateTime<FixedOffset>) -> Result<(), String> {
    if ambiente == Ambiente::Producao && dh_emi >= inicio_de_2027() {
        return Err(MENSAGEM_2027.into());
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn em(texto: &str) -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339(texto).unwrap()
    }

    #[test]
    fn producao_recusa_a_partir_de_2027_em_brasilia() {
        let p = Ambiente::Producao;
        assert!(exigir_regras_vigentes(p, em("2026-12-31T23:59:59-03:00")).is_ok());
        assert_eq!(
            exigir_regras_vigentes(p, em("2027-01-01T00:00:00-03:00")),
            Err(MENSAGEM_2027.into())
        );
        // O mesmo instante em outro fuso.
        assert!(exigir_regras_vigentes(p, em("2027-01-01T02:59:59+00:00")).is_ok());
        assert!(exigir_regras_vigentes(p, em("2027-01-01T03:00:00+00:00")).is_err());
        assert!(exigir_regras_vigentes(p, em("2031-06-01T12:00:00-03:00")).is_err());
    }

    #[test]
    fn homologacao_nunca_recusa() {
        assert!(exigir_regras_vigentes(Ambiente::Homologacao, em("2027-01-01T00:00:00-03:00")).is_ok());
        assert!(exigir_regras_vigentes(Ambiente::Homologacao, em("2031-06-01T12:00:00-03:00")).is_ok());
    }
}
