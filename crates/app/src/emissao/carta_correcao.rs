//! O que fazer com cada retorno da carta de correção (evento 110110; spec 0006, R5 e R6). Aqui só
//! se decide; o serviço grava.
//!
//! No envio (`NFeRecepcaoEvento4`):
//! - 135 ou 136 no `retEvento`: registrada, com o `procEventoNFe` montado sobre os bytes enviados.
//! - 573 (duplicidade de evento): incerta; a consulta resolve.
//! - Outro `cStat` no lote ou no `retEvento`: rejeitada; pode pedir de novo, com a mesma sequência.
//! - Falha que garante que nada saiu: rejeitada, sem `cStat`.
//! - Falha depois de começar o envio ou retorno ilegível: incerta.
//!
//! Na consulta pela chave (`NFeConsultaProtocolo4`):
//! - 100, 101 ou 151 com o evento casado (chave, 110110, mesmo `nSeqEvento`) e registrado:
//!   registrada, com o proc montado sobre o `evento` devolvido pela consulta, que é o registrado na
//!   SEFAZ e pode não ser o pedido do app (573 de uma carta feita por fora). Sem ele, sobre o
//!   evento guardado.
//! - 100, 101 ou 151 sem esse evento: rejeitada ("não registrada na SEFAZ").
//! - Qualquer outra coisa ou falha: continua incerta.

use nfe_core::Correcao;
use nfe_db::cartas_correcao::DesfechoCartaCorrecao;
use nfe_sefaz::ErroSefaz;
use nfe_xml::{RetEvento, TP_EVENTO_CARTA_CORRECAO, montar_proc_evento};

use crate::servicos::status::tipo_da_falha;

/// `cStat` do lote de eventos processado.
const LOTE_PROCESSADO: u16 = 128;
/// Duplicidade de evento.
const DUPLICIDADE: u16 = 573;

const CONSULTE: &str = "use \"Consultar na SEFAZ\"; nada será reenviado";

fn incerto(c_stat: Option<u16>, x_motivo: impl Into<String>, falha: Option<&str>) -> DesfechoCartaCorrecao {
    DesfechoCartaCorrecao::Incerto {
        c_stat,
        x_motivo: Some(x_motivo.into()),
        falha: falha.map(str::to_owned),
    }
}

fn rejeitado(c_stat: u16, x_motivo: &str) -> DesfechoCartaCorrecao {
    DesfechoCartaCorrecao::Rejeitado {
        c_stat: Some(c_stat),
        x_motivo: Some(x_motivo.to_owned()),
        falha: None,
    }
}

fn registrado(evento_assinado: &str, ret: &RetEvento) -> DesfechoCartaCorrecao {
    DesfechoCartaCorrecao::Registrado {
        c_stat: ret.situacao.c_stat,
        x_motivo: ret.situacao.x_motivo.clone(),
        n_prot: ret.n_prot.clone().unwrap_or_default(),
        dh_reg_evento: ret.dh_reg_evento.clone(),
        proc_evento: montar_proc_evento(evento_assinado, ret),
    }
}

/// 135 (registrado e vinculado) ou 136 (registrado, não vinculado). O 155 é só do cancelamento.
fn registrada(ret: &RetEvento) -> bool {
    matches!(ret.situacao.c_stat, 135 | 136)
}

/// O evento é a carta de correção desta nota com a sequência `n_seq`?
fn casa(chave: &str, n_seq: u8, e: &RetEvento) -> bool {
    e.ch_nfe.as_deref() == Some(chave)
        && e.tp_evento.as_deref() == Some(TP_EVENTO_CARTA_CORRECAO)
        && e.n_seq_evento.as_deref().and_then(|n| n.parse::<u8>().ok()) == Some(n_seq)
}

/// Retorno de `NFeRecepcaoEvento4` para a carta `n_seq` da nota de `chave` (`evento_assinado` é o
/// evento exatamente como foi enviado).
pub fn apos_envio(
    chave: &str,
    n_seq: u8,
    evento_assinado: &str,
    retorno: &Result<String, ErroSefaz>,
) -> DesfechoCartaCorrecao {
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
                DesfechoCartaCorrecao::Rejeitado {
                    c_stat: None,
                    x_motivo: Some(format!(
                        "o pedido não chegou à SEFAZ ({tipo}); pode enviar a carta de correção de novo"
                    )),
                    falha: Some(tipo.to_owned()),
                }
            };
        }
    };
    let Ok(r) = nfe_xml::ler_evento(xml) else {
        return incerto(
            None,
            format!("retorno da SEFAZ ilegível depois do envio; {CONSULTE}"),
            None,
        );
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
    let outro_evento = ret.ch_nfe.as_deref().is_some_and(|c| c != chave)
        || ret.tp_evento.as_deref().is_some_and(|t| t != TP_EVENTO_CARTA_CORRECAO)
        || ret
            .n_seq_evento
            .as_deref()
            .is_some_and(|n| n.parse::<u8>().ok() != Some(n_seq));
    if outro_evento {
        return incerto(
            Some(ret.situacao.c_stat),
            format!("a SEFAZ devolveu o retorno de outro evento; {CONSULTE}"),
            None,
        );
    }
    if registrada(ret) {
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

/// Retorno de `NFeConsultaProtocolo4` pela chave, para a carta `n_seq` incerta (R6). Uma consulta
/// só; nada é reenviado.
pub fn apos_consulta(
    chave: &str,
    n_seq: u8,
    evento_guardado: &str,
    retorno: &Result<String, ErroSefaz>,
) -> DesfechoCartaCorrecao {
    const DE_NOVO: &str = "a carta de correção continua pendente: consulte de novo mais tarde";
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
    if !matches!(c_stat, 100 | 101 | 151) {
        return incerto(Some(c_stat), format!("{}; {DE_NOVO}", r.situacao.x_motivo), None);
    }
    if let Some(e) = eventos.iter().find(|e| casa(chave, n_seq, e) && registrada(e)) {
        return registrado(e.evento.as_deref().unwrap_or(evento_guardado), e);
    }
    if eventos.iter().any(|e| casa(chave, n_seq, e)) {
        // O evento está lá, mas sem um cStat de registro: na dúvida, não decide.
        return incerto(
            Some(c_stat),
            format!("evento sem registro na consulta; {DE_NOVO}"),
            None,
        );
    }
    DesfechoCartaCorrecao::Rejeitado {
        c_stat: Some(c_stat),
        x_motivo: Some(
            "a carta de correção não foi registrada na SEFAZ; pode enviar de novo com a mesma sequência".into(),
        ),
        falha: None,
    }
}

/// A correção sem os espaços das pontas, validada como `xCorrecao` (15 a 1000 caracteres; R1).
pub fn correcao(texto: &str) -> Result<Correcao, String> {
    Correcao::new(texto.trim()).map_err(|e| format!("correção inválida: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfe_db::cartas_correcao::SituacaoCartaCorrecao;
    use nfe_xml::retornos::exemplos::*;

    const CHAVE: &str = "35261211222333000181550010000001231123456780";
    const OUTRA: &str = "35261211222333000181550010000001231876543214";
    const EVENTO: &str = r#"<?xml version="1.0" encoding="UTF-8"?><evento xmlns="http://www.portalfiscal.inf.br/nfe" versao="1.00"><infEvento Id="ID1101103526"/></evento>"#;

    fn ret(c_stat: &str, n_seq: u8) -> String {
        ret_evento_de(CHAVE, "110110", n_seq, c_stat, "Motivo", Some("135260000000003"))
    }

    fn envio(c_stat: &str) -> DesfechoCartaCorrecao {
        apos_envio(CHAVE, 2, EVENTO, &Ok(ret(c_stat, 2)))
    }

    #[test]
    fn registrada_135_e_136_com_proc_sobre_os_bytes_enviados() {
        for c in ["135", "136"] {
            let DesfechoCartaCorrecao::Registrado {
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
            assert_eq!(n_prot, "135260000000003");
            assert!(dh_reg_evento.is_some());
            assert!(proc_evento.contains(&EVENTO[EVENTO.find("<evento").unwrap()..]));
            assert!(proc_evento.contains("<retEvento "));
        }
    }

    #[test]
    fn cancelamento_fora_de_prazo_155_nao_registra_a_carta() {
        assert!(matches!(
            envio("155"),
            DesfechoCartaCorrecao::Rejeitado { c_stat: Some(155), .. }
        ));
    }

    #[test]
    fn duplicidade_573_fica_incerta() {
        let d = envio("573");
        assert!(matches!(d, DesfechoCartaCorrecao::Incerto { c_stat: Some(573), .. }));
    }

    #[test]
    fn rejeicao_no_retevento_e_no_lote() {
        assert!(matches!(
            envio("594"),
            DesfechoCartaCorrecao::Rejeitado { c_stat: Some(594), .. }
        ));
        let lote = ret("135", 2).replace(
            "<cStat>128</cStat><xMotivo>Lote de Evento Processado</xMotivo>",
            "<cStat>491</cStat><xMotivo>Rejeicao: lote</xMotivo>",
        );
        let d = apos_envio(CHAVE, 2, EVENTO, &Ok(lote));
        let DesfechoCartaCorrecao::Rejeitado { c_stat, x_motivo, .. } = d else {
            panic!("{d:?}");
        };
        assert_eq!((c_stat, x_motivo.as_deref()), (Some(491), Some("Rejeicao: lote")));
    }

    #[test]
    fn sem_conexao_e_rejeitada_sem_cstat() {
        let d = apos_envio(CHAVE, 1, EVENTO, &Err(ErroSefaz::SemConexao("dns".into())));
        let DesfechoCartaCorrecao::Rejeitado {
            c_stat: None, falha, ..
        } = d
        else {
            panic!("{d:?}");
        };
        assert_eq!(falha.as_deref(), Some("sem conexão"));
    }

    #[test]
    fn falha_depois_do_envio_ilegivel_e_outro_evento_ficam_incertos() {
        for retorno in [
            Err(ErroSefaz::Incerto("timeout".into())),
            Err(ErroSefaz::SoapFault("<Fault/>".into())),
            Ok("<html>manutencao</html>".into()),
            Ok(ret_evento_de(OUTRA, "110110", 2, "135", "x", Some("1"))),
            Ok(ret_evento_de(CHAVE, "110111", 1, "135", "x", Some("1"))),
            Ok(ret("135", 3)),
        ] {
            let d = apos_envio(CHAVE, 2, EVENTO, &retorno);
            assert_eq!(d.situacao(), SituacaoCartaCorrecao::Incerto, "{retorno:?}");
        }
    }

    /// O evento que a SEFAZ registrou, com outra correção (carta feita por fora do app).
    const EVENTO_DE_FORA: &str = r#"<evento xmlns="http://www.portalfiscal.inf.br/nfe" versao="1.00"><infEvento Id="ID1101103526"><xCorrecao>registrada por fora</xCorrecao></infEvento></evento>"#;

    /// `procEventoNFe` como a SEFAZ devolve na consulta.
    fn proc_da_consulta(chave: &str, tp: &str, n_seq: u8, evento: &str) -> String {
        let ret = ret_evento_de(chave, tp, n_seq, "135", "Evento registrado", Some("135260000000003"));
        let ret = &ret[ret.find("<retEvento ").unwrap()..ret.find("</retEnvEvento>").unwrap()];
        format!(
            r#"<procEventoNFe xmlns="http://www.portalfiscal.inf.br/nfe" versao="1.00">{evento}{ret}</procEventoNFe>"#
        )
    }

    /// CA10: o proc da consulta é o documento que a SEFAZ registrou, mesmo que o evento seja outro.
    #[test]
    fn consulta_100_com_o_evento_registra_sobre_o_devolvido() {
        let procs = [
            proc_da_consulta(CHAVE, "110110", 1, r#"<evento versao="1.00"/>"#),
            proc_da_consulta(CHAVE, "110110", 2, EVENTO_DE_FORA),
        ];
        let xml = em_soap(&ret_cons_sit_com_eventos(CHAVE, "100", &[&procs[0], &procs[1]]));
        let d = apos_consulta(CHAVE, 2, EVENTO, &Ok(xml));
        let DesfechoCartaCorrecao::Registrado { proc_evento, .. } = d else {
            panic!("{d:?}");
        };
        assert!(proc_evento.contains(EVENTO_DE_FORA), "{proc_evento}");
        assert!(!proc_evento.contains(r#"<infEvento Id="ID1101103526"/>"#));
        // Na nota cancelada depois (101), a carta também se resolve.
        let xml = ret_cons_sit_com_eventos(CHAVE, "101", &[&procs[1]]);
        assert_eq!(
            apos_consulta(CHAVE, 2, EVENTO, &Ok(xml)).situacao(),
            SituacaoCartaCorrecao::Registrado
        );
    }

    #[test]
    fn consulta_sem_o_evento_no_proc_usa_o_guardado() {
        let xml = ret_cons_sit_com_eventos(CHAVE, "100", &[&proc_da_consulta(CHAVE, "110110", 1, "")]);
        let DesfechoCartaCorrecao::Registrado { proc_evento, .. } = apos_consulta(CHAVE, 1, EVENTO, &Ok(xml)) else {
            panic!();
        };
        assert!(proc_evento.contains(&EVENTO[EVENTO.find("<evento").unwrap()..]));
    }

    /// CA11: respondida sem o evento de mesma sequência, a carta vira rejeitada.
    #[test]
    fn consulta_sem_o_evento_casado_vira_rejeitada() {
        for procs in [
            vec![],
            vec![proc_da_consulta(CHAVE, "110110", 1, "")],
            vec![proc_da_consulta(CHAVE, "110111", 2, "")],
            vec![proc_da_consulta(OUTRA, "110110", 2, "")],
        ] {
            let procs: Vec<&str> = procs.iter().map(String::as_str).collect();
            let xml = ret_cons_sit_com_eventos(CHAVE, "100", &procs);
            let d = apos_consulta(CHAVE, 2, EVENTO, &Ok(xml));
            let DesfechoCartaCorrecao::Rejeitado { c_stat, x_motivo, .. } = d else {
                panic!("{d:?}");
            };
            assert_eq!(c_stat, Some(100));
            assert!(x_motivo.unwrap().contains("não foi registrada"));
        }
    }

    #[test]
    fn consulta_que_falha_ou_nao_responde_a_nota_continua_incerta() {
        for retorno in [
            Err(ErroSefaz::Incerto("x".into())),
            Err(ErroSefaz::SemConexao("x".into())),
            Ok("<ilegivel".into()),
            Ok(ret_cons_sit(CHAVE, "656", "Consumo indevido", "")),
            Ok(ret_cons_sit(CHAVE, "217", "NF-e nao consta na base", "")),
        ] {
            assert_eq!(
                apos_consulta(CHAVE, 1, EVENTO, &retorno).situacao(),
                SituacaoCartaCorrecao::Incerto,
                "{retorno:?}"
            );
        }
    }

    /// CA2: 15 e 1000 úteis passam; 14, 1001 e 15 com espaços nas pontas (menos de 15 úteis), não.
    #[test]
    fn correcao_de_15_a_1000_sem_as_pontas() {
        assert_eq!(correcao(&"a".repeat(15)).unwrap().as_str(), "a".repeat(15));
        assert!(correcao(&"a".repeat(1000)).is_ok());
        assert!(correcao(&"a".repeat(14)).is_err());
        assert!(correcao(&"a".repeat(1001)).is_err());
        assert!(correcao(&format!("  {}  ", "a".repeat(12))).is_err());
        assert_eq!(
            correcao(&format!("  {}  ", "a".repeat(15))).unwrap().as_str(),
            "a".repeat(15)
        );
        assert!(correcao("Endereco de entrega\nRua A, 10").is_err());
        assert!(correcao("Endereco de entrega: Rua A & <B>").is_ok());
        let erro = correcao("curta").unwrap_err();
        assert!(erro.contains("15 a 1000"), "{erro}");
    }
}
