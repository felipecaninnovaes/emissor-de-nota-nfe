//! Barreira de 2029 (spec 0008, R9; spec 0012, R10): o app tem as regras de IBS/CBS de 2026 e de
//! 2027 a 2028, então recusa a emissão em Produção com `dhEmi` em 01/01/2029 ou depois, no horário
//! de Brasília, quando começa a transição do ICMS para o IBS. Homologação, cancelamento e CC-e não
//! passam por aqui.

use chrono::{DateTime, FixedOffset};
use nfe_core::Ambiente;

use crate::emissao::regras::inicio_do_ano;

/// A mensagem da recusa.
pub const MENSAGEM_2029: &str = "a partir de 01/01/2029 valem as regras do IBS/CBS de 2029, que ainda não estão no \
     app; a emissão em Produção fica recusada até a atualização";

/// Recusa a emissão em Produção com `dh_emi` em 2029 ou depois (compara o instante, em qualquer
/// fuso).
pub fn exigir_regras_vigentes(ambiente: Ambiente, dh_emi: DateTime<FixedOffset>) -> Result<(), String> {
    if ambiente == Ambiente::Producao && dh_emi >= inicio_do_ano(2029) {
        return Err(MENSAGEM_2029.into());
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn em(texto: &str) -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339(texto).unwrap()
    }

    /// Spec 0012, CA14.
    #[test]
    fn producao_recusa_a_partir_de_2029_em_brasilia() {
        let p = Ambiente::Producao;
        assert!(exigir_regras_vigentes(p, em("2027-01-01T00:00:00-03:00")).is_ok());
        assert!(exigir_regras_vigentes(p, em("2028-12-31T23:59:59-03:00")).is_ok());
        assert_eq!(
            exigir_regras_vigentes(p, em("2029-01-01T00:00:00-03:00")),
            Err(MENSAGEM_2029.into())
        );
        // O mesmo instante em outro fuso.
        assert!(exigir_regras_vigentes(p, em("2029-01-01T02:59:59+00:00")).is_ok());
        assert!(exigir_regras_vigentes(p, em("2029-01-01T03:00:00+00:00")).is_err());
        assert!(exigir_regras_vigentes(p, em("2031-06-01T12:00:00-03:00")).is_err());
    }

    #[test]
    fn homologacao_nunca_recusa() {
        assert!(exigir_regras_vigentes(Ambiente::Homologacao, em("2029-01-01T00:00:00-03:00")).is_ok());
        assert!(exigir_regras_vigentes(Ambiente::Homologacao, em("2031-06-01T12:00:00-03:00")).is_ok());
    }
}
