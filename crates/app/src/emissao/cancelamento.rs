//! O que fazer com cada retorno do cancelamento (evento 110111; spec 0005, R2, R5 e R6; ADR 0010).
//! Aqui só se decide; o serviço grava.
//!
//! No envio (`NFeRecepcaoEvento4`):
//! - 135, 136 ou 155 no `retEvento`: registrado, com o `procEventoNFe` montado sobre os bytes
//!   enviados.
//! - 573 (duplicidade de evento): incerto; a consulta resolve.
//! - Outro `cStat` no lote ou no `retEvento`: rejeitado; pode pedir de novo.
//! - Falha que garante que nada saiu: rejeitado, sem `cStat`.
//! - Falha depois de começar o envio ou retorno ilegível: incerto.
//!
//! Na consulta pela chave (`NFeConsultaProtocolo4`):
//! - 101 ou 151 com o evento casado (chave, 110111, `nSeqEvento` 1) e registrado: registrado, com o
//!   proc montado sobre o `evento` devolvido pela consulta, que é o registrado na SEFAZ e pode não
//!   ser o pedido do app (573 de um cancelamento feito por fora). Sem ele, sobre o evento guardado.
//! - 100 sem o evento: rejeitado ("não registrado na SEFAZ").
//! - Qualquer outra coisa ou falha: continua incerto.

use chrono::{DateTime, Duration, Utc};
use nfe_core::Justificativa;
use nfe_db::cancelamentos::DesfechoCancelamento;
use nfe_sefaz::ErroSefaz;
use nfe_xml::{RetEvento, montar_proc_evento};

use crate::servicos::status::tipo_da_falha;

/// `cStat` do lote de eventos processado.
const LOTE_PROCESSADO: u16 = 128;
/// Duplicidade de evento.
const DUPLICIDADE: u16 = 573;
const TP_EVENTO_CANCELAMENTO: &str = "110111";

const CONSULTE: &str = "use \"Consultar na SEFAZ\"; nada será reenviado";

fn incerto(c_stat: Option<u16>, x_motivo: impl Into<String>, falha: Option<&str>) -> DesfechoCancelamento {
    DesfechoCancelamento::Incerto {
        c_stat,
        x_motivo: Some(x_motivo.into()),
        falha: falha.map(str::to_owned),
    }
}

fn rejeitado(c_stat: u16, x_motivo: &str) -> DesfechoCancelamento {
    DesfechoCancelamento::Rejeitado {
        c_stat: Some(c_stat),
        x_motivo: Some(x_motivo.to_owned()),
        falha: None,
    }
}

fn registrado(evento_assinado: &str, ret: &RetEvento) -> DesfechoCancelamento {
    DesfechoCancelamento::Registrado {
        c_stat: ret.situacao.c_stat,
        x_motivo: ret.situacao.x_motivo.clone(),
        n_prot: ret.n_prot.clone().unwrap_or_default(),
        dh_reg_evento: ret.dh_reg_evento.clone(),
        proc_evento: montar_proc_evento(evento_assinado, ret),
    }
}

/// Retorno de `NFeRecepcaoEvento4` para o cancelamento da nota de `chave` (`evento_assinado` é o
/// evento exatamente como foi enviado).
pub fn apos_envio(chave: &str, evento_assinado: &str, retorno: &Result<String, ErroSefaz>) -> DesfechoCancelamento {
    let xml = match retorno {
        Ok(xml) => xml,
        Err(e) => {
            let tipo = tipo_da_falha(e);
            return if e.incerto() {
                incerto(
                    None,
                    format!("sem resposta confiável da SEFAZ ({tipo}); {CONSULTE}"),
                    Some(tipo),
                )
            } else {
                DesfechoCancelamento::Rejeitado {
                    c_stat: None,
                    x_motivo: Some(format!(
                        "o pedido não chegou à SEFAZ ({tipo}); pode pedir o cancelamento de novo"
                    )),
                    falha: Some(tipo.to_owned()),
                }
            };
        }
    };
    let r = match nfe_xml::ler_evento(xml) {
        Ok(r) => r,
        Err(_) => {
            return incerto(
                None,
                format!("retorno da SEFAZ ilegível depois do envio; {CONSULTE}"),
                None,
            );
        }
    };
    if r.situacao.c_stat != LOTE_PROCESSADO {
        return rejeitado(r.situacao.c_stat, &r.situacao.x_motivo);
    }
    let Some(ret) = r
        .eventos
        .iter()
        .find(|e| e.ch_nfe.as_deref() == Some(chave))
        .or(r.eventos.first())
    else {
        return incerto(
            Some(r.situacao.c_stat),
            format!("lote processado sem o retorno do evento; {CONSULTE}"),
            None,
        );
    };
    if ret.ch_nfe.as_deref().is_some_and(|c| c != chave) {
        return incerto(
            Some(ret.situacao.c_stat),
            format!("a SEFAZ devolveu o evento de outra chave; {CONSULTE}"),
            None,
        );
    }
    if ret.registrado() {
        return registrado(evento_assinado, ret);
    }
    if ret.situacao.c_stat == DUPLICIDADE {
        return incerto(
            Some(DUPLICIDADE),
            format!("{}; {CONSULTE}", ret.situacao.x_motivo),
            None,
        );
    }
    rejeitado(ret.situacao.c_stat, &ret.situacao.x_motivo)
}

/// O evento da consulta é o cancelamento desta nota, com `nSeqEvento` 1?
fn casa(chave: &str, e: &RetEvento) -> bool {
    e.ch_nfe.as_deref() == Some(chave)
        && e.tp_evento.as_deref() == Some(TP_EVENTO_CANCELAMENTO)
        && e.n_seq_evento.as_deref().and_then(|n| n.parse::<u8>().ok()) == Some(1)
}

/// Retorno de `NFeConsultaProtocolo4` pela chave, para o cancelamento incerto (R6). Uma consulta só;
/// nada é reenviado.
pub fn apos_consulta(chave: &str, evento_guardado: &str, retorno: &Result<String, ErroSefaz>) -> DesfechoCancelamento {
    const DE_NOVO: &str = "o cancelamento continua pendente: consulte de novo mais tarde";
    let xml = match retorno {
        Ok(xml) => xml,
        Err(e) => {
            return incerto(
                None,
                format!("não foi possível consultar a SEFAZ ({}); {DE_NOVO}", tipo_da_falha(e)),
                Some(tipo_da_falha(e)),
            );
        }
    };
    let (Ok(r), Ok(eventos)) = (nfe_xml::ler_consulta_protocolo(xml), nfe_xml::eventos_da_consulta(xml)) else {
        return incerto(None, format!("retorno da consulta ilegível; {DE_NOVO}"), None);
    };
    let c_stat = r.situacao.c_stat;
    if matches!(c_stat, 101 | 151)
        && let Some(e) = eventos.iter().find(|e| casa(chave, e) && e.registrado())
    {
        return registrado(e.evento.as_deref().unwrap_or(evento_guardado), e);
    }
    if c_stat == 100 && !eventos.iter().any(|e| casa(chave, e)) {
        return DesfechoCancelamento::Rejeitado {
            c_stat: Some(c_stat),
            x_motivo: Some(
                "o cancelamento não foi registrado na SEFAZ (a nota consta autorizada); pode pedir de novo".into(),
            ),
            falha: None,
        };
    }
    incerto(Some(c_stat), format!("{}; {DE_NOVO}", r.situacao.x_motivo), None)
}

/// A justificativa sem os espaços das pontas, validada como `xJust` (15 a 255 caracteres; R1).
pub fn justificativa(texto: &str) -> Result<Justificativa, String> {
    Justificativa::new(texto.trim()).map_err(|e| format!("justificativa inválida: {e}"))
}

/// A autorização (`dhRecbto`) tem mais de 24 h em `agora` (R2)? Data ilegível não avisa.
pub fn prazo_vencido(dh_recbto: &str, agora: DateTime<Utc>) -> bool {
    DateTime::parse_from_rfc3339(dh_recbto).is_ok_and(|d| agora.signed_duration_since(d) > Duration::hours(24))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfe_db::cancelamentos::SituacaoCancelamento;
    use nfe_xml::retornos::exemplos::*;

    const CHAVE: &str = "35261211222333000181550010000001231123456780";
    const OUTRA: &str = "35261211222333000181550010000001231876543214";
    const EVENTO: &str = r#"<?xml version="1.0" encoding="UTF-8"?><evento xmlns="http://www.portalfiscal.inf.br/nfe" versao="1.00"><infEvento Id="ID1101113526"/></evento>"#;

    fn envio(c_stat: &str) -> DesfechoCancelamento {
        apos_envio(
            CHAVE,
            EVENTO,
            &Ok(ret_evento(CHAVE, c_stat, "Motivo", Some("135260000000002"))),
        )
    }

    #[test]
    fn registrado_135_136_155_com_proc_sobre_os_bytes_enviados() {
        for c in ["135", "136", "155"] {
            let DesfechoCancelamento::Registrado {
                c_stat,
                n_prot,
                dh_reg_evento,
                proc_evento,
                ..
            } = envio(c)
            else {
                panic!("{c}");
            };
            assert_eq!(c_stat.to_string(), c);
            assert_eq!(n_prot, "135260000000002");
            assert!(dh_reg_evento.is_some());
            assert!(proc_evento.contains(&EVENTO[EVENTO.find("<evento").unwrap()..]));
            assert!(proc_evento.contains("<retEvento "));
        }
    }

    #[test]
    fn duplicidade_573_fica_incerto() {
        let d = envio("573");
        assert_eq!(d.situacao(), SituacaoCancelamento::Incerto);
        assert!(matches!(d, DesfechoCancelamento::Incerto { c_stat: Some(573), .. }));
    }

    #[test]
    fn rejeicao_no_retevento_e_no_lote() {
        assert!(matches!(
            envio("501"),
            DesfechoCancelamento::Rejeitado { c_stat: Some(501), .. }
        ));
        let lote = ret_evento(CHAVE, "135", "x", None).replace(
            "<cStat>128</cStat><xMotivo>Lote de Evento Processado</xMotivo>",
            "<cStat>491</cStat><xMotivo>Rejeicao: lote</xMotivo>",
        );
        let d = apos_envio(CHAVE, EVENTO, &Ok(lote));
        let DesfechoCancelamento::Rejeitado { c_stat, x_motivo, .. } = d else {
            panic!("{d:?}");
        };
        assert_eq!((c_stat, x_motivo.as_deref()), (Some(491), Some("Rejeicao: lote")));
    }

    #[test]
    fn sem_conexao_e_rejeitado_sem_cstat() {
        let d = apos_envio(CHAVE, EVENTO, &Err(ErroSefaz::SemConexao("dns".into())));
        let DesfechoCancelamento::Rejeitado {
            c_stat: None, falha, ..
        } = d
        else {
            panic!("{d:?}");
        };
        assert_eq!(falha.as_deref(), Some("sem conexão"));
    }

    #[test]
    fn falha_depois_do_envio_e_ilegivel_ficam_incertos() {
        for retorno in [
            Err(ErroSefaz::Incerto("timeout".into())),
            Err(ErroSefaz::SoapFault("<Fault/>".into())),
            Ok("<html>manutencao</html>".into()),
            Ok(ret_evento(OUTRA, "135", "x", Some("1"))),
        ] {
            let d = apos_envio(CHAVE, EVENTO, &retorno);
            assert_eq!(d.situacao(), SituacaoCancelamento::Incerto, "{retorno:?}");
        }
    }

    /// O evento que a SEFAZ registrou, com outra justificativa (pedido feito por fora do app).
    const EVENTO_DE_FORA: &str = r#"<evento xmlns="http://www.portalfiscal.inf.br/nfe" versao="1.00"><infEvento Id="ID1101113526"><xJust>registrado pela CLI</xJust></infEvento></evento>"#;

    /// `procEventoNFe` com o `retEvento` do exemplo, como a SEFAZ devolve na consulta.
    fn proc_da_consulta(chave: &str, n_seq: &str) -> String {
        proc_da_consulta_com(chave, n_seq, r#"<evento versao="1.00"/>"#)
    }

    fn proc_da_consulta_com(chave: &str, n_seq: &str, evento: &str) -> String {
        let ret = ret_evento(chave, "135", "Evento registrado", Some("135260000000002")).replace(
            "<nSeqEvento>1</nSeqEvento>",
            &format!("<nSeqEvento>{n_seq}</nSeqEvento>"),
        );
        let ret = &ret[ret.find("<retEvento ").unwrap()..ret.find("</retEnvEvento>").unwrap()];
        format!(
            r#"<procEventoNFe xmlns="http://www.portalfiscal.inf.br/nfe" versao="1.00">{evento}{ret}</procEventoNFe>"#
        )
    }

    /// O proc da consulta é o documento que a SEFAZ registrou, mesmo que o evento seja outro (573).
    #[test]
    fn consulta_101_registra_sobre_o_evento_devolvido() {
        let proc = proc_da_consulta_com(CHAVE, "1", EVENTO_DE_FORA);
        let xml = em_soap(&ret_cons_sit_com_evento(CHAVE, "101", &proc));
        let d = apos_consulta(CHAVE, EVENTO, &Ok(xml));
        let DesfechoCancelamento::Registrado { proc_evento, .. } = d else {
            panic!("{d:?}");
        };
        assert!(proc_evento.contains(EVENTO_DE_FORA), "{proc_evento}");
        assert!(
            !proc_evento.contains(r#"<infEvento Id="ID1101113526"/>"#),
            "{proc_evento}"
        );
        assert!(proc_evento.contains("<retEvento "));
        let xml = ret_cons_sit_com_evento(CHAVE, "151", &proc_da_consulta(CHAVE, "1"));
        assert_eq!(
            apos_consulta(CHAVE, EVENTO, &Ok(xml)).situacao(),
            SituacaoCancelamento::Registrado
        );
    }

    /// Sem o `evento` no `procEventoNFe` da consulta (fora do leiaute), o proc usa o guardado.
    #[test]
    fn consulta_101_sem_o_evento_usa_o_guardado() {
        let xml = ret_cons_sit_com_evento(CHAVE, "101", &proc_da_consulta_com(CHAVE, "1", ""));
        let DesfechoCancelamento::Registrado { proc_evento, .. } = apos_consulta(CHAVE, EVENTO, &Ok(xml)) else {
            panic!();
        };
        assert!(proc_evento.contains(&EVENTO[EVENTO.find("<evento").unwrap()..]));
    }

    #[test]
    fn consulta_101_sem_evento_casado_continua_incerto() {
        for proc in [
            proc_da_consulta(OUTRA, "1"),
            proc_da_consulta(CHAVE, "2"),
            String::new(),
        ] {
            let xml = ret_cons_sit_com_evento(CHAVE, "101", &proc);
            assert_eq!(
                apos_consulta(CHAVE, EVENTO, &Ok(xml)).situacao(),
                SituacaoCancelamento::Incerto
            );
        }
    }

    #[test]
    fn consulta_100_vira_rejeitado_e_falha_continua_incerto() {
        let prot = prot_nfe(CHAVE, "100", "Autorizado o uso da NF-e", Some("135260000000001"));
        let d = apos_consulta(
            CHAVE,
            EVENTO,
            &Ok(ret_cons_sit(CHAVE, "100", "Autorizado o uso da NF-e", &prot)),
        );
        let DesfechoCancelamento::Rejeitado { x_motivo, .. } = d else {
            panic!("{d:?}");
        };
        assert!(x_motivo.unwrap().contains("não foi registrado"));
        for retorno in [
            Err(ErroSefaz::Incerto("x".into())),
            Err(ErroSefaz::SemConexao("x".into())),
            Ok("<ilegivel".into()),
            Ok(ret_cons_sit(CHAVE, "656", "Consumo indevido", "")),
        ] {
            assert_eq!(
                apos_consulta(CHAVE, EVENTO, &retorno).situacao(),
                SituacaoCancelamento::Incerto,
                "{retorno:?}"
            );
        }
    }

    /// CA2: 15 e 255 úteis passam; 14, 256 e 15 com espaços nas pontas (menos de 15 úteis), não.
    #[test]
    fn justificativa_de_15_a_255_sem_as_pontas() {
        assert_eq!(justificativa(&"a".repeat(15)).unwrap().as_str(), "a".repeat(15));
        assert!(justificativa(&"a".repeat(255)).is_ok());
        assert!(justificativa(&"a".repeat(14)).is_err());
        assert!(justificativa(&"a".repeat(256)).is_err());
        assert!(justificativa(&format!("  {}  ", "a".repeat(11))).is_err());
        assert_eq!(
            justificativa(&format!("  {}  ", "a".repeat(15))).unwrap().as_str(),
            "a".repeat(15)
        );
        assert!(justificativa("Nota com erro\nna quantidade").is_err());
        assert!(justificativa("Destinatario errado & <outro>").is_ok());
        let erro = justificativa("curta").unwrap_err();
        assert!(erro.contains("15 a 255"), "{erro}");
    }

    /// CA3: 25 h avisa; 1 h, não.
    #[test]
    fn prazo_de_24_horas() {
        let recbto = "2026-12-01T10:00:02-03:00";
        let base = DateTime::parse_from_rfc3339(recbto).unwrap().with_timezone(&Utc);
        assert!(prazo_vencido(recbto, base + Duration::hours(25)));
        assert!(!prazo_vencido(recbto, base + Duration::hours(1)));
        assert!(!prazo_vencido("ilegível", base + Duration::hours(25)));
    }
}
