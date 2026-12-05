//! O que fazer com cada retorno da SEFAZ (spec 0003, R8 e R10; ADRs 0005, 0006 e 0009). Copiado das
//! regras de `nfe-poc/src/emitir.rs`, sem arquivos: aqui só se decide, e o serviço grava.
//!
//! - 100 ou 150: autorizada, com o `procNFe` montado sobre os bytes enviados.
//! - 110, 301, 302 ou 303: denegada, com o `procNFe` e o número consumido.
//! - 103: uma consulta do recibo; sem protocolo, a nota fica incerta.
//! - 204 ou 539, retorno ilegível ou falha depois de começar o envio: incerta.
//! - Falha que garante que nada saiu (DNS, conexão ou TLS recusados): rejeitada e reenviável.
//! - Qualquer outro `cStat`: rejeitada e reenviável com o mesmo número.

use nfe_core::ChaveAcesso;
use nfe_db::notas::Desfecho;
use nfe_sefaz::ErroSefaz;
use nfe_xml::{Protocolo, Situacao, montar_nfe_proc};

use crate::servicos::status::tipo_da_falha;

/// Depois do envio do lote: ou já há desfecho, ou é preciso consultar o recibo (103).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AposEnvio {
    Desfecho(Desfecho),
    ConsultarRecibo(String),
}

fn incerta(c_stat: Option<u16>, x_motivo: impl Into<String>, falha: Option<&str>) -> Desfecho {
    Desfecho::Incerta {
        c_stat,
        x_motivo: x_motivo.into(),
        falha: falha.map(str::to_owned),
    }
}

fn rejeitada(situacao: &Situacao) -> Desfecho {
    Desfecho::Rejeitada {
        c_stat: Some(situacao.c_stat),
        x_motivo: situacao.x_motivo.clone(),
        reenviavel: true,
        falha: None,
    }
}

/// Falha de comunicação: só a que garante que nada saiu deixa reenviar; na dúvida, incerta.
fn falha_de_comunicacao(e: &ErroSefaz) -> Desfecho {
    let tipo = tipo_da_falha(e);
    if e.incerto() {
        incerta(
            None,
            format!("sem resposta confiável da SEFAZ ({tipo}); use \"Consultar na SEFAZ\" antes de qualquer reenvio"),
            Some(tipo),
        )
    } else {
        Desfecho::Rejeitada {
            c_stat: None,
            x_motivo: format!("a NF-e não chegou à SEFAZ ({tipo}); pode reenviar com o mesmo número"),
            reenviavel: true,
            falha: Some(tipo.to_owned()),
        }
    }
}

fn duplicidade(c_stat: u16) -> bool {
    matches!(c_stat, 204 | 539)
}

/// Protocolo da NF-e enviada (`nfe_assinada` é a NF-e exatamente como foi enviada).
pub fn de_protocolo(nfe_assinada: &str, p: &Protocolo) -> Desfecho {
    if p.autorizado() || p.denegado() {
        let proc_nfe = match montar_nfe_proc(nfe_assinada, p) {
            Ok(proc_nfe) => proc_nfe,
            Err(e) => {
                return incerta(
                    Some(p.situacao.c_stat),
                    format!("protocolo recebido, mas o procNFe não pôde ser montado ({e})"),
                    None,
                );
            }
        };
        let (chave, protocolo, c_stat, x_motivo) = (
            p.chave.clone(),
            p.n_prot.clone().unwrap_or_default(),
            p.situacao.c_stat,
            p.situacao.x_motivo.clone(),
        );
        return if p.autorizado() {
            Desfecho::Autorizada {
                chave,
                protocolo,
                c_stat,
                x_motivo,
                proc_nfe,
            }
        } else {
            Desfecho::Denegada {
                chave,
                protocolo,
                c_stat,
                x_motivo,
                proc_nfe,
            }
        };
    }
    if duplicidade(p.situacao.c_stat) {
        return incerta(Some(p.situacao.c_stat), p.situacao.x_motivo.clone(), None);
    }
    rejeitada(&p.situacao)
}

/// Retorno de `NFeAutorizacao4` para a NF-e de `chave`.
pub fn apos_envio(chave: &str, nfe_assinada: &str, retorno: &Result<String, ErroSefaz>) -> AposEnvio {
    let xml = match retorno {
        Ok(xml) => xml,
        Err(e) => return AposEnvio::Desfecho(falha_de_comunicacao(e)),
    };
    let r = match nfe_xml::ler_autorizacao(xml) {
        Ok(r) => r,
        Err(_) => return AposEnvio::Desfecho(incerta(None, "retorno da SEFAZ ilegível depois do envio", None)),
    };
    if let Some(p) = &r.protocolo {
        if p.chave != chave {
            return AposEnvio::Desfecho(incerta(
                Some(p.situacao.c_stat),
                "a SEFAZ devolveu o protocolo de outra chave",
                None,
            ));
        }
        return AposEnvio::Desfecho(de_protocolo(nfe_assinada, p));
    }
    if let Some(recibo) = &r.recibo {
        return AposEnvio::ConsultarRecibo(recibo.clone());
    }
    if duplicidade(r.situacao.c_stat) {
        return AposEnvio::Desfecho(incerta(Some(r.situacao.c_stat), r.situacao.x_motivo.clone(), None));
    }
    AposEnvio::Desfecho(rejeitada(&r.situacao))
}

/// Retorno da consulta do recibo (uma só, sem laço, por causa do cStat 656).
pub fn apos_recibo(chave: &str, nfe_assinada: &str, retorno: &Result<String, ErroSefaz>) -> Desfecho {
    const CONSULTE: &str = "use \"Consultar na SEFAZ\" mais tarde; nada será reenviado";
    let xml = match retorno {
        Ok(xml) => xml,
        Err(e) => {
            return incerta(
                None,
                format!("não foi possível consultar o recibo ({}); {CONSULTE}", tipo_da_falha(e)),
                Some(tipo_da_falha(e)),
            );
        }
    };
    let r = match nfe_xml::ler_consulta_recibo(xml) {
        Ok(r) => r,
        Err(_) => {
            return incerta(
                None,
                format!("retorno da consulta do recibo ilegível; {CONSULTE}"),
                None,
            );
        }
    };
    match r.protocolos.iter().find(|p| p.chave == chave) {
        Some(p) => de_protocolo(nfe_assinada, p),
        None => incerta(
            Some(r.situacao.c_stat),
            format!("lote ainda em processamento ({}); {CONSULTE}", r.situacao.x_motivo),
            None,
        ),
    }
}

/// Chave informada pela SEFAZ no `xMotivo` da 539 (`... [chNFe:<44 posições>]`). Copiada de
/// `nfe-poc/src/emitir.rs`.
pub fn chave_no_motivo(x_motivo: &str) -> Option<ChaveAcesso> {
    let (_, resto) = x_motivo.split_once("chNFe:")?;
    let resto = resto.trim_start();
    let fim = resto.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(resto.len());
    ChaveAcesso::parse(&resto[..fim]).ok()
}

/// "NF-e não consta na base de dados da SEFAZ".
const NAO_CONSTA: u16 = 217;

/// Retorno de `NFeConsultaProtocolo4` pela chave `alvo` (R10). `tentativas` são as chaves e as NF-e
/// assinadas das tentativas da nota; `origem_539` diz que a consulta veio de uma 539.
pub fn apos_consulta(
    alvo: &str,
    tentativas: &[(String, String)],
    origem_539: bool,
    retorno: &Result<String, ErroSefaz>,
) -> Desfecho {
    let xml = match retorno {
        Ok(xml) => xml,
        Err(e) => {
            return incerta(
                None,
                format!(
                    "não foi possível consultar a SEFAZ ({}); tente de novo mais tarde",
                    tipo_da_falha(e)
                ),
                Some(tipo_da_falha(e)),
            );
        }
    };
    let r = match nfe_xml::ler_consulta_protocolo(xml) {
        Ok(r) => r,
        Err(_) => return incerta(None, "retorno da consulta ilegível; tente de novo mais tarde", None),
    };
    let numero_usado_fora = |c_stat: u16, chave: &str| Desfecho::Rejeitada {
        c_stat: Some(c_stat),
        x_motivo: format!(
            "este número já foi usado por outra NF-e ({chave}), que não foi emitida por esta nota; não reenvie: emita com o próximo número"
        ),
        reenviavel: false,
        falha: None,
    };
    if let Some(p) = r.protocolo.as_ref().filter(|p| p.autorizado() || p.denegado()) {
        if p.chave != alvo {
            return incerta(
                Some(p.situacao.c_stat),
                "a SEFAZ devolveu o protocolo de outra chave",
                None,
            );
        }
        return match tentativas.iter().find(|(chave, _)| *chave == p.chave) {
            Some((_, nfe)) => de_protocolo(nfe, p),
            None => numero_usado_fora(539, &p.chave),
        };
    }
    if r.situacao.c_stat == NAO_CONSTA {
        if origem_539 {
            // A SEFAZ disse que o número foi usado por outra chave, e a consultada não existe.
            return numero_usado_fora(539, "chave não informada pela SEFAZ");
        }
        return Desfecho::Rejeitada {
            c_stat: Some(NAO_CONSTA),
            x_motivo: format!(
                "{}: nada foi autorizado; corrija se precisar e reenvie com o mesmo número",
                r.situacao.x_motivo
            ),
            reenviavel: true,
            falha: None,
        };
    }
    incerta(
        Some(r.situacao.c_stat),
        format!(
            "{}; a situação continua incerta: consulte de novo mais tarde",
            r.situacao.x_motivo
        ),
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfe_xml::retornos::exemplos::*;

    const CHAVE: &str = "35261211222333000181550010000001231123456780";
    const OUTRA: &str = "35261211222333000181550010000001231876543214";

    fn nfe(chave: &str) -> String {
        format!(
            r#"<NFe xmlns="http://www.portalfiscal.inf.br/nfe"><infNFe versao="4.00" Id="NFe{chave}"></infNFe></NFe>"#
        )
    }

    fn autorizado(chave: &str) -> String {
        prot_nfe(chave, "100", "Autorizado o uso da NF-e", Some("135260000000001"))
    }

    #[test]
    fn autorizada_com_proc() {
        let r = apos_envio(CHAVE, &nfe(CHAVE), &Ok(ret_envi_protocolo(&autorizado(CHAVE))));
        let AposEnvio::Desfecho(Desfecho::Autorizada {
            chave,
            protocolo,
            proc_nfe,
            ..
        }) = r
        else {
            panic!("{r:?}");
        };
        assert_eq!((chave.as_str(), protocolo.as_str()), (CHAVE, "135260000000001"));
        assert!(proc_nfe.contains(&nfe(CHAVE)) && proc_nfe.contains("<protNFe"));
    }

    #[test]
    fn denegada_302() {
        let prot = prot_nfe(CHAVE, "302", "Uso Denegado", Some("135260000000002"));
        let r = apos_envio(CHAVE, &nfe(CHAVE), &Ok(ret_envi_protocolo(&prot)));
        assert!(
            matches!(r, AposEnvio::Desfecho(Desfecho::Denegada { c_stat: 302, .. })),
            "{r:?}"
        );
    }

    #[test]
    fn rejeicao_e_reenviavel() {
        let prot = prot_nfe(CHAVE, "225", "Rejeicao: Falha no Schema XML", None);
        let r = apos_envio(CHAVE, &nfe(CHAVE), &Ok(ret_envi_protocolo(&prot)));
        assert!(
            matches!(
                r,
                AposEnvio::Desfecho(Desfecho::Rejeitada {
                    c_stat: Some(225),
                    reenviavel: true,
                    ..
                })
            ),
            "{r:?}"
        );
        let lote = apos_envio(
            CHAVE,
            &nfe(CHAVE),
            &Ok(ret_envi_rejeicao("215", "Rejeicao: Falha no schema")),
        );
        assert!(matches!(
            lote,
            AposEnvio::Desfecho(Desfecho::Rejeitada { c_stat: Some(215), .. })
        ));
    }

    #[test]
    fn recibo_103_e_consulta() {
        assert_eq!(
            apos_envio(CHAVE, &nfe(CHAVE), &Ok(ret_envi_recibo("351000000000001"))),
            AposEnvio::ConsultarRecibo("351000000000001".into())
        );
        let r = apos_recibo(CHAVE, &nfe(CHAVE), &Ok(ret_cons_reci(&autorizado(CHAVE))));
        assert!(matches!(r, Desfecho::Autorizada { .. }), "{r:?}");
        let r = apos_recibo(CHAVE, &nfe(CHAVE), &Ok(ret_cons_reci("")));
        assert!(matches!(r, Desfecho::Incerta { .. }), "{r:?}");
        let r = apos_recibo(CHAVE, &nfe(CHAVE), &Err(ErroSefaz::Incerto("timeout".into())));
        assert!(matches!(r, Desfecho::Incerta { .. }), "{r:?}");
    }

    #[test]
    fn duplicidade_ilegivel_e_falha_depois_do_envio_ficam_incertas() {
        for retorno in [
            Ok(ret_envi_rejeicao("204", "Rejeicao: Duplicidade de NF-e")),
            Ok(ret_envi_protocolo(&prot_nfe(
                CHAVE,
                "539",
                &format!("Rejeicao: Duplicidade de NF-e com diferenca na Chave de Acesso [chNFe:{OUTRA}]"),
                None,
            ))),
            Ok("<html>manutencao</html>".into()),
            Err(ErroSefaz::Incerto("timeout".into())),
            Err(ErroSefaz::SoapFault("<Fault/>".into())),
        ] {
            let r = apos_envio(CHAVE, &nfe(CHAVE), &retorno);
            assert!(
                matches!(r, AposEnvio::Desfecho(Desfecho::Incerta { .. })),
                "{retorno:?}: {r:?}"
            );
        }
    }

    #[test]
    fn sem_conexao_e_rejeitada_reenviavel() {
        let r = apos_envio(CHAVE, &nfe(CHAVE), &Err(ErroSefaz::SemConexao("dns".into())));
        let AposEnvio::Desfecho(Desfecho::Rejeitada {
            c_stat: None,
            reenviavel: true,
            falha: Some(f),
            ..
        }) = r
        else {
            panic!("{r:?}");
        };
        assert_eq!(f, "sem conexão");
    }

    #[test]
    fn le_a_chave_do_motivo_da_539() {
        let motivo = format!("Rejeicao: Duplicidade de NF-e com diferenca na Chave de Acesso [chNFe:{CHAVE}]");
        assert_eq!(chave_no_motivo(&motivo).unwrap().as_str(), CHAVE);
        assert!(chave_no_motivo("Rejeicao: Duplicidade").is_none());
        assert!(chave_no_motivo("[chNFe:123]").is_none());
        assert_eq!(
            chave_no_motivo(&format!("Duplicidade [chNFe: {CHAVE}][nRec:351000000000001]"))
                .unwrap()
                .as_str(),
            CHAVE
        );
    }

    #[test]
    fn consulta_resolve_pela_tentativa_da_propria_nota() {
        let tentativas = vec![(CHAVE.to_string(), nfe(CHAVE)), (OUTRA.to_string(), nfe(OUTRA))];
        let r = apos_consulta(
            CHAVE,
            &tentativas,
            true,
            &Ok(ret_cons_sit(
                CHAVE,
                "100",
                "Autorizado o uso da NF-e",
                &autorizado(CHAVE),
            )),
        );
        let Desfecho::Autorizada { chave, proc_nfe, .. } = r else {
            panic!("{r:?}");
        };
        assert_eq!(chave, CHAVE);
        assert!(proc_nfe.contains(&nfe(CHAVE)));
    }

    #[test]
    fn consulta_de_chave_alheia_consome_o_numero() {
        let tentativas = vec![(CHAVE.to_string(), nfe(CHAVE))];
        let r = apos_consulta(
            OUTRA,
            &tentativas,
            true,
            &Ok(ret_cons_sit(
                OUTRA,
                "100",
                "Autorizado o uso da NF-e",
                &autorizado(OUTRA),
            )),
        );
        assert!(
            matches!(
                r,
                Desfecho::Rejeitada {
                    c_stat: Some(539),
                    reenviavel: false,
                    ..
                }
            ),
            "{r:?}"
        );
    }

    #[test]
    fn nao_consta_libera_o_reenvio_salvo_na_539() {
        let tentativas = vec![(CHAVE.to_string(), nfe(CHAVE))];
        let retorno = Ok(ret_cons_sit(
            CHAVE,
            "217",
            "Rejeicao: NF-e nao consta na base de dados da SEFAZ",
            "",
        ));
        assert!(matches!(
            apos_consulta(CHAVE, &tentativas, false, &retorno),
            Desfecho::Rejeitada {
                c_stat: Some(217),
                reenviavel: true,
                ..
            }
        ));
        assert!(matches!(
            apos_consulta(CHAVE, &tentativas, true, &retorno),
            Desfecho::Rejeitada { reenviavel: false, .. }
        ));
        // Falha na consulta mantém incerta.
        assert!(matches!(
            apos_consulta(CHAVE, &tentativas, false, &Err(ErroSefaz::Incerto("x".into()))),
            Desfecho::Incerta { .. }
        ));
    }
}
