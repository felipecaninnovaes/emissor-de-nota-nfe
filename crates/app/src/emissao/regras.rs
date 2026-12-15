//! Regras fiscais que valem para a nota.
//!
//! - IBS/CBS (spec 0012, R1): em Produção, as do ano-teste de 2026 até 31/12/2026 e as de 2027
//!   desde 01/01/2027 00:00 (horário de Brasília); em Homologação, sempre as de 2027, para testar
//!   antes da virada. Decide pelo ambiente e pelo `dhEmi` que vai no XML.
//! - Regime do emitente (spec 0013, R13 e R14): o app emite com CRT 1 e 3, e o Regime Normal só
//!   com as regras de 2027.
//! - Alíquota do ICMS do Regime Normal na venda interestadual (spec 0013, R16).
//! - Dispensa do IBS/CBS no Simples (spec 0015, R2 e R3): com CRT 1 e a opção do emitente, a nota
//!   sai sem o grupo enquanto o `dhEmi` for anterior ao fim da dispensa no app, nos dois ambientes.

use chrono::{DateTime, FixedOffset, TimeZone};
use nfe_core::{Ambiente, Crt, Origem, Uf};

/// As regras do IBS/CBS de uma nota.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Regras {
    /// `gIBSCBS` com CBS 0,9% e IBS estadual 0,1% (spec 0001).
    AnoTeste2026,
    /// No Simples, `gTribSN` com as alíquotas efetivas do emitente e `cAtivSN` nos itens
    /// (NT 2026.005); no Regime Normal, `gIBSCBS` do regime regular (spec 0013, R19).
    Ano2027,
}

/// Recusa de R13 (spec 0013): CRT 2 e 4 ainda não emitem.
pub const CRT_SEM_EMISSAO: &str = "o app emite só como Simples Nacional (CRT 1) ou Regime Normal (CRT 3)";

/// Recusa de R14 (spec 0013): o Regime Normal só emite com as regras de 2027.
pub const REGIME_NORMAL_SO_EM_2027: &str = "o Regime Normal só emite em Produção a partir de 01/01/2027";

/// UFs de destino com a alíquota interestadual de 7% saindo de SP (Resolução do Senado 22/1989):
/// Norte, Nordeste, Centro-Oeste (com o DF) e o ES (spec 0013, R16).
pub const UFS_COM_7_POR_CENTO: &[&str] = &[
    "AC", "AL", "AM", "AP", "BA", "CE", "DF", "ES", "GO", "MA", "MS", "MT", "PA", "PB", "PE", "PI", "RN", "RO", "RR",
    "SE", "TO",
];

/// Confere se o emitente de `crt` emite com as `regras` da nota (R13 e R14).
pub fn conferir_regime(crt: Crt, regras: Regras) -> Result<(), &'static str> {
    match crt {
        Crt::SimplesExcessoSublimite | Crt::Mei => Err(CRT_SEM_EMISSAO),
        Crt::RegimeNormal if regras == Regras::AnoTeste2026 => Err(REGIME_NORMAL_SO_EM_2027),
        Crt::SimplesNacional | Crt::RegimeNormal => Ok(()),
    }
}

/// Alíquota do ICMS do item do Regime Normal (R16): a interna do produto na venda dentro da UF; na
/// interestadual, 4% para a origem importada (1, 2, 3 e 8), senão 7% ou 12% pela UF de destino.
/// `None` quando o CST do produto não tem alíquota (40, 41, 50 e o 90 sem alíquota).
pub fn aliquota_icms(origem: Origem, interna_e4: Option<u32>, uf_emitente: Uf, uf_destino: Uf) -> Option<u32> {
    let interna = interna_e4?;
    Some(if uf_destino == uf_emitente {
        interna
    } else if origem.importada_4_por_cento() {
        40_000
    } else if UFS_COM_7_POR_CENTO.contains(&uf_destino.sigla()) {
        70_000
    } else {
        120_000
    })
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

/// Fim da dispensa do IBS/CBS no Simples no app (spec 0015, R2): a nota com `dhEmi` a partir deste
/// instante não está mais na dispensa. 01/01/2027 00:00 de Brasília (só notas de 2026) até a
/// contabilidade confirmar outra data: ver as Questões em aberto da spec 0015.
pub fn fim_da_dispensa_do_simples() -> DateTime<FixedOffset> {
    inicio_do_ano(2027)
}

/// Se a nota do emitente de `crt` com a opção da dispensa (`opcao`) e `dh_emi` sai sem o grupo
/// IBS/CBS (spec 0015, R3). Compara o instante, em qualquer fuso; o ambiente não importa.
pub fn na_dispensa_do_simples(crt: Crt, opcao: bool, dh_emi: DateTime<FixedOffset>) -> bool {
    crt == Crt::SimplesNacional && opcao && dh_emi < fim_da_dispensa_do_simples()
}

/// As regras para uma nota de `ambiente` com `dh_emi` (compara o instante, em qualquer fuso).
pub fn regras_ibs_cbs(ambiente: Ambiente, dh_emi: DateTime<FixedOffset>) -> Regras {
    match ambiente {
        Ambiente::Homologacao => Regras::Ano2027,
        Ambiente::Producao if dh_emi >= inicio_do_ano(2027) => Regras::Ano2027,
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
        assert_eq!(regras_ibs_cbs(p, em("2027-01-01T00:00:00-03:00")), Regras::Ano2027);
        assert_eq!(regras_ibs_cbs(p, em("2027-01-01T02:59:59+00:00")), Regras::AnoTeste2026);
        assert_eq!(regras_ibs_cbs(p, em("2027-01-01T03:00:00+00:00")), Regras::Ano2027);
        assert_eq!(regras_ibs_cbs(p, em("2026-01-01T00:00:00-03:00")), Regras::AnoTeste2026);
        assert_eq!(regras_ibs_cbs(p, em("2028-12-31T23:59:59-03:00")), Regras::Ano2027);
    }

    /// Spec 0012, CA2: em Homologação, as regras de 2027 valem já em 2026.
    #[test]
    fn homologacao_antecipa_2027() {
        let h = Ambiente::Homologacao;
        assert_eq!(regras_ibs_cbs(h, em("2026-12-11T10:00:00-03:00")), Regras::Ano2027);
        assert_eq!(regras_ibs_cbs(h, em("2027-06-01T10:00:00-03:00")), Regras::Ano2027);
    }

    /// Spec 0015, CA2 e CA4: a dispensa vale com CRT 1 e a opção ligada até o último segundo de
    /// 2026 em Brasília, em qualquer fuso; com outro CRT ou a opção desligada, nunca.
    #[test]
    fn dispensa_ate_a_meia_noite_de_brasilia() {
        let sn = Crt::SimplesNacional;
        assert_eq!(fim_da_dispensa_do_simples(), em("2027-01-01T00:00:00-03:00"));
        assert!(na_dispensa_do_simples(sn, true, em("2026-12-15T10:00:00-03:00")));
        assert!(na_dispensa_do_simples(sn, true, em("2026-12-31T23:59:59-03:00")));
        assert!(!na_dispensa_do_simples(sn, true, em("2027-01-01T00:00:00-03:00")));
        assert!(na_dispensa_do_simples(sn, true, em("2027-01-01T02:59:59+00:00")));
        assert!(!na_dispensa_do_simples(sn, true, em("2027-01-01T03:00:00+00:00")));
        assert!(!na_dispensa_do_simples(sn, false, em("2026-12-15T10:00:00-03:00")));
        for crt in [Crt::RegimeNormal, Crt::SimplesExcessoSublimite, Crt::Mei] {
            assert!(
                !na_dispensa_do_simples(crt, true, em("2026-12-15T10:00:00-03:00")),
                "{crt:?}"
            );
        }
    }

    /// Spec 0013, CA13: 18% dentro de SP; para MG, 12%; para a BA, 7%; importada, 4% em qualquer
    /// UF de fora; CST sem alíquota continua sem.
    #[test]
    fn aliquota_interestadual() {
        let uf = |s| Uf::parse(s).unwrap();
        let sp = Uf::Sp;
        let interna = Some(180_000);
        assert_eq!(aliquota_icms(Origem::Nacional, interna, sp, sp), Some(180_000));
        assert_eq!(aliquota_icms(Origem::Nacional, interna, sp, uf("MG")), Some(120_000));
        assert_eq!(aliquota_icms(Origem::Nacional, interna, sp, uf("BA")), Some(70_000));
        assert_eq!(aliquota_icms(Origem::Nacional, interna, sp, uf("DF")), Some(70_000));
        assert_eq!(aliquota_icms(Origem::Nacional, interna, sp, uf("ES")), Some(70_000));
        assert_eq!(aliquota_icms(Origem::Nacional, interna, sp, uf("RJ")), Some(120_000));
        for importada in [
            Origem::EstrangeiraImportacaoDireta,
            Origem::EstrangeiraMercadoInterno,
            Origem::NacionalImportacaoAte70,
            Origem::NacionalImportacaoAcima70,
        ] {
            assert_eq!(aliquota_icms(importada, interna, sp, uf("BA")), Some(40_000));
            assert_eq!(aliquota_icms(importada, interna, sp, sp), Some(180_000));
        }
        // As origens 4, 5, 6 e 7 seguem a regra da UF.
        assert_eq!(
            aliquota_icms(Origem::EstrangeiraDiretaSemSimilar, interna, sp, uf("MG")),
            Some(120_000)
        );
        assert_eq!(aliquota_icms(Origem::Nacional, None, sp, uf("MG")), None);
        // A lista de 7% tem as 20 UFs da spec mais o DF, sem SP e sem o Sul e o Sudeste.
        assert_eq!(UFS_COM_7_POR_CENTO.len(), 21);
        for fora in ["SP", "RJ", "MG", "PR", "SC", "RS"] {
            assert!(!UFS_COM_7_POR_CENTO.contains(&fora), "{fora}");
        }
    }

    /// Spec 0013, R13, R14 e CA19: CRT 2 e 4 não emitem; o Regime Normal só com as regras de
    /// 2027 (em Produção, a partir de 01/01/2027 de Brasília; em Homologação, sempre).
    #[test]
    fn regime_normal_so_em_2027_na_producao() {
        let p = Ambiente::Producao;
        let regime = |crt, dh| conferir_regime(crt, regras_ibs_cbs(p, em(dh)));
        assert_eq!(
            regime(Crt::RegimeNormal, "2026-12-31T23:59:59-03:00"),
            Err(REGIME_NORMAL_SO_EM_2027)
        );
        assert_eq!(regime(Crt::RegimeNormal, "2027-01-01T00:00:00-03:00"), Ok(()));
        assert_eq!(regime(Crt::SimplesNacional, "2026-12-31T23:59:59-03:00"), Ok(()));
        let h = regras_ibs_cbs(Ambiente::Homologacao, em("2026-12-13T10:00:00-03:00"));
        assert_eq!(conferir_regime(Crt::RegimeNormal, h), Ok(()));
        for crt in [Crt::SimplesExcessoSublimite, Crt::Mei] {
            assert_eq!(conferir_regime(crt, h), Err(CRT_SEM_EMISSAO));
            assert_eq!(regime(crt, "2026-06-01T10:00:00-03:00"), Err(CRT_SEM_EMISSAO));
        }
    }
}
