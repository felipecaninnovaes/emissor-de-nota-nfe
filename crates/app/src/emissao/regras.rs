//! Regras do IBS/CBS que valem para a nota (spec 0012, R1): em Produção, as do ano-teste de 2026
//! até 31/12/2026 e as do Simples Nacional de 2027 desde 01/01/2027 00:00 (horário de Brasília);
//! em Homologação, sempre as de 2027, para testar antes da virada. Decide pelo ambiente e pelo
//! `dhEmi` que vai no XML.

use chrono::{DateTime, FixedOffset, TimeZone};
use nfe_core::Ambiente;

/// As regras do IBS/CBS de uma nota.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Regras {
    /// `gIBSCBS` com CBS 0,9% e IBS estadual 0,1% (spec 0001).
    AnoTeste2026,
    /// `gTribSN` com as alíquotas efetivas do emitente e `cAtivSN` nos itens (NT 2026.005).
    Simples2027,
}

/// Horário de Brasília (-03:00, sem horário de verão).
pub fn brasilia() -> FixedOffset {
    FixedOffset::west_opt(3 * 3600).expect("fuso fixo válido")
}

/// 01/01 de `ano`, 00:00, em Brasília.
pub fn inicio_do_ano(ano: i32) -> DateTime<FixedOffset> {
    brasilia()
        .with_ymd_and_hms(ano, 1, 1, 0, 0, 0)
        .single()
        .expect("data fixa válida")
}

/// As regras para uma nota de `ambiente` com `dh_emi` (compara o instante, em qualquer fuso).
pub fn regras_ibs_cbs(ambiente: Ambiente, dh_emi: DateTime<FixedOffset>) -> Regras {
    match ambiente {
        Ambiente::Homologacao => Regras::Simples2027,
        Ambiente::Producao if dh_emi >= inicio_do_ano(2027) => Regras::Simples2027,
        Ambiente::Producao => Regras::AnoTeste2026,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn em(texto: &str) -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339(texto).unwrap()
    }

    /// Spec 0012, CA1: em Produção, a virada é à meia-noite de Brasília.
    #[test]
    fn producao_muda_a_meia_noite_de_brasilia() {
        let p = Ambiente::Producao;
        assert_eq!(regras_ibs_cbs(p, em("2026-12-31T23:59:59-03:00")), Regras::AnoTeste2026);
        assert_eq!(regras_ibs_cbs(p, em("2027-01-01T00:00:00-03:00")), Regras::Simples2027);
        assert_eq!(regras_ibs_cbs(p, em("2027-01-01T02:59:59+00:00")), Regras::AnoTeste2026);
        assert_eq!(regras_ibs_cbs(p, em("2027-01-01T03:00:00+00:00")), Regras::Simples2027);
        assert_eq!(regras_ibs_cbs(p, em("2026-01-01T00:00:00-03:00")), Regras::AnoTeste2026);
        assert_eq!(regras_ibs_cbs(p, em("2028-12-31T23:59:59-03:00")), Regras::Simples2027);
    }

    /// Spec 0012, CA2: em Homologação, as regras de 2027 valem já em 2026.
    #[test]
    fn homologacao_antecipa_2027() {
        let h = Ambiente::Homologacao;
        assert_eq!(regras_ibs_cbs(h, em("2026-12-11T10:00:00-03:00")), Regras::Simples2027);
        assert_eq!(regras_ibs_cbs(h, em("2027-06-01T10:00:00-03:00")), Regras::Simples2027);
    }
}
