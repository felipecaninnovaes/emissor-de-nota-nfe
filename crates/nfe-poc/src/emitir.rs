//! `emitir` (R7–R9, R11, R12; ADRs 0005 e 0006).
//!
//! Idempotência: a chave de acesso identifica a nota. Depois que o lote sai, qualquer dúvida
//! (timeout, conexão caída, retorno ilegível, duplicidade 204/539) leva a **uma** consulta pela
//! chave (na 539, a chave já autorizada que a SEFAZ informa no `xMotivo`); a CLI nunca
//! reenvia sozinha. Antes de enviar, a CLI recusa repetir série e número que já têm NF-e gravada na
//! pasta de saída, a menos que se peça `--forcar`.

use std::io::Write;

use anyhow::{Context, bail};
use nfe_core::ChaveAcesso;
use nfe_sefaz::{Sefaz, Servico};
use nfe_xml::{Assinante, DadosNfe, Esquema, Protocolo, Situacao, ValidadorXsd};

use crate::operacoes::{Ambiente, arquivos, consultar, gravar_proc_se_possivel, imprimir_protocolo, imprimir_situacao};

/// Como terminou a emissão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoEmissao {
    Autorizada {
        n_prot: Option<String>,
    },
    Rejeitada {
        c_stat: u16,
    },
    /// Uso denegado: o número foi consumido; o `procNFe` fica guardado e a nota não circula.
    Denegada {
        c_stat: u16,
        n_prot: Option<String>,
    },
    /// Recibo recebido, lote ainda em processamento: consultar depois.
    EmProcessamento {
        recibo: String,
    },
    /// Não se sabe se a nota foi autorizada: consultar pela chave antes de qualquer reenvio.
    Incerta,
}

impl ResultadoEmissao {
    /// Só a autorização conclui a emissão; o resto sai da CLI com código diferente de zero.
    pub fn concluida(&self) -> bool {
        matches!(self, ResultadoEmissao::Autorizada { .. })
    }
}

/// NF-e já gravada na pasta para o mesmo CNPJ, série e número.
fn ja_emitida(amb_saida: &crate::Saida, chave: &ChaveAcesso) -> Option<String> {
    let alvo = (&chave.as_str()[6..20], chave.serie(), chave.numero());
    amb_saida.nomes().into_iter().find(|nome| {
        let Some(outra) = nome
            .strip_suffix("-procNFe.xml")
            .or_else(|| nome.strip_suffix("-nfe.xml"))
            .and_then(|c| ChaveAcesso::parse(c).ok())
        else {
            return false;
        };
        (&outra.as_str()[6..20], outra.serie(), outra.numero()) == alvo
    })
}

const DENEGADA: &str = "  Uso denegado: o número foi consumido por esta NF-e, que não pode circular nem ser cancelada. \
                        Não emita de novo com este número nem o inutilize; use o próximo.";

fn duplicidade(c_stat: u16) -> bool {
    matches!(c_stat, 204 | 539)
}

/// Chave informada pela SEFAZ no `xMotivo` da 539 (`... [chNFe:<44 posições>]`).
fn chave_no_motivo(x_motivo: &str) -> Option<ChaveAcesso> {
    let (_, resto) = x_motivo.split_once("chNFe:")?;
    let resto = resto.trim_start();
    let fim = resto.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(resto.len());
    ChaveAcesso::parse(&resto[..fim]).ok()
}

pub async fn emitir<S: Sefaz, V: ValidadorXsd>(
    amb: &Ambiente<'_, S, V>,
    dados: &DadosNfe,
    assinante: &impl Assinante,
    forcar: bool,
    out: &mut dyn Write,
) -> anyhow::Result<ResultadoEmissao> {
    let nfe = nfe_xml::gerar_nfe(dados)?;
    let chave = nfe.chave.clone();
    if !forcar && let Some(existente) = ja_emitida(amb.saida, &chave) {
        bail!(
            "já existe {existente} para a série {} e o número {} na pasta de saída. Consulte essa nota \
             (`nfe-poc consultar --chave ...`) e só use --forcar se tiver certeza de que ela não foi autorizada",
            dados.serie,
            dados.numero
        );
    }
    let assinada = nfe.assinar(assinante)?;
    let id_lote = u64::try_from(amb.agora.timestamp()).unwrap_or(1);
    let lote = nfe_xml::lote_nfe(&assinada, id_lote);
    amb.validador
        .validar(&lote, Esquema::EnviNFe)
        .context("NF-e recusada antes do envio")?;

    let nome_nfe = arquivos::nfe(chave.as_str());
    if forcar {
        amb.saida.gravar(&nome_nfe, &assinada)?;
    } else {
        amb.saida.gravar_novo(&nome_nfe, &assinada)?;
    }
    writeln!(out, "Chave de acesso: {}", chave.formatada())?;

    let retorno = match amb.sefaz.enviar(Servico::Autorizacao, &lote).await {
        Ok(r) => r,
        Err(e) if e.incerto() => {
            writeln!(out, "Situação incerta depois do envio ({e}).")?;
            return reconciliar(amb, &chave, out).await;
        }
        Err(e) => bail!("a NF-e não chegou à SEFAZ ({e}); pode tentar de novo"),
    };
    amb.saida.gravar(&arquivos::ret_autorizacao(chave.as_str()), &retorno)?;
    let r = match nfe_xml::ler_autorizacao(&retorno) {
        Ok(r) => r,
        Err(e) => {
            writeln!(out, "Retorno da SEFAZ ilegível depois do envio ({e}).")?;
            return reconciliar(amb, &chave, out).await;
        }
    };
    imprimir_situacao(out, "Lote", &r.situacao)?;

    if let Some(p) = &r.protocolo {
        return tratar_protocolo(amb, &chave, p, out).await;
    }
    if let Some(recibo) = &r.recibo {
        return consultar_recibo(amb, &chave, recibo, out).await;
    }
    if duplicidade(r.situacao.c_stat) {
        return tratar_duplicidade(amb, &chave, &r.situacao, out).await;
    }
    Ok(ResultadoEmissao::Rejeitada {
        c_stat: r.situacao.c_stat,
    })
}

async fn tratar_protocolo<S: Sefaz, V: ValidadorXsd>(
    amb: &Ambiente<'_, S, V>,
    chave: &ChaveAcesso,
    p: &Protocolo,
    out: &mut dyn Write,
) -> anyhow::Result<ResultadoEmissao> {
    imprimir_protocolo(out, p)?;
    if p.autorizado() {
        gravar_proc_se_possivel(amb, chave, p, out)?;
        return Ok(ResultadoEmissao::Autorizada {
            n_prot: p.n_prot.clone(),
        });
    }
    if p.denegado() {
        gravar_proc_se_possivel(amb, chave, p, out)?;
        writeln!(out, "{DENEGADA}")?;
        return Ok(ResultadoEmissao::Denegada {
            c_stat: p.situacao.c_stat,
            n_prot: p.n_prot.clone(),
        });
    }
    if duplicidade(p.situacao.c_stat) {
        return tratar_duplicidade(amb, chave, &p.situacao, out).await;
    }
    writeln!(
        out,
        "  Nada foi autorizado e o número não foi usado: corrija e emita de novo com --forcar."
    )?;
    Ok(ResultadoEmissao::Rejeitada {
        c_stat: p.situacao.c_stat,
    })
}

/// Recibo (103): uma consulta a `NFeRetAutorizacao4`; sem laço, para não cair no cStat 656.
async fn consultar_recibo<S: Sefaz, V: ValidadorXsd>(
    amb: &Ambiente<'_, S, V>,
    chave: &ChaveAcesso,
    recibo: &str,
    out: &mut dyn Write,
) -> anyhow::Result<ResultadoEmissao> {
    writeln!(out, "Recibo {recibo}; consultando o processamento do lote.")?;
    let pedido = nfe_xml::pedido_consulta_recibo(nfe_core::Ambiente::Homologacao, recibo)?;
    let retorno = match amb.enviar(Servico::RetAutorizacao, &pedido, Esquema::ConsReciNFe).await {
        Ok(r) => r,
        Err(e) => {
            writeln!(
                out,
                "Não foi possível consultar o recibo ({e:#}). NÃO reenvie: rode `nfe-poc consultar --chave {chave}`."
            )?;
            return Ok(ResultadoEmissao::EmProcessamento {
                recibo: recibo.to_string(),
            });
        }
    };
    amb.saida.gravar(&arquivos::ret_recibo(chave.as_str()), &retorno)?;
    let r = match nfe_xml::ler_consulta_recibo(&retorno) {
        Ok(r) => r,
        Err(e) => {
            writeln!(
                out,
                "Retorno da consulta do recibo ilegível ({e}). NÃO reenvie: rode `nfe-poc consultar --chave {chave}`."
            )?;
            return Ok(ResultadoEmissao::EmProcessamento {
                recibo: recibo.to_string(),
            });
        }
    };
    imprimir_situacao(out, "Lote", &r.situacao)?;
    match r.protocolos.iter().find(|p| p.chave == chave.as_str()) {
        Some(p) => tratar_protocolo(amb, chave, p, out).await,
        None => {
            writeln!(
                out,
                "Lote ainda em processamento. Consulte mais tarde com `nfe-poc consultar --chave {chave}`."
            )?;
            Ok(ResultadoEmissao::EmProcessamento {
                recibo: recibo.to_string(),
            })
        }
    }
}

/// 204 (esta chave já existe na SEFAZ) → consulta esta chave. 539 (o número já foi usado por outra
/// chave) → consulta a chave informada no `xMotivo`, ou esta, se a SEFAZ não a informou; esta
/// chave foi rejeitada em definitivo e o número não está livre.
async fn tratar_duplicidade<S: Sefaz, V: ValidadorXsd>(
    amb: &Ambiente<'_, S, V>,
    chave: &ChaveAcesso,
    situacao: &Situacao,
    out: &mut dyn Write,
) -> anyhow::Result<ResultadoEmissao> {
    if situacao.c_stat != 539 {
        return reconciliar(amb, chave, out).await;
    }
    let outra = chave_no_motivo(&situacao.x_motivo);
    let alvo = outra.as_ref().unwrap_or(chave);
    writeln!(
        out,
        "Consultando a NF-e pela chave {alvo} antes de qualquer novo envio (nada será reenviado)."
    )?;
    if let Err(e) = consultar(amb, alvo, out).await {
        writeln!(out, "Não foi possível consultar ({e:#}).")?;
    }
    match &outra {
        Some(o) => writeln!(
            out,
            "Este número (na mesma série) já foi usado pela NF-e {o}; esta chave ({chave}) não foi autorizada. \
             Não emita de novo com este número: use o próximo número livre."
        )?,
        None => writeln!(
            out,
            "Este número (na mesma série) já foi usado por outra chave de acesso, que a SEFAZ não informou; esta \
             chave ({chave}) não foi autorizada. Não emita de novo com este número: use o próximo número livre."
        )?,
    }
    Ok(ResultadoEmissao::Rejeitada { c_stat: 539 })
}

/// R12: uma consulta pela chave; nunca reenvia.
async fn reconciliar<S: Sefaz, V: ValidadorXsd>(
    amb: &Ambiente<'_, S, V>,
    chave: &ChaveAcesso,
    out: &mut dyn Write,
) -> anyhow::Result<ResultadoEmissao> {
    writeln!(
        out,
        "Consultando a NF-e pela chave antes de qualquer novo envio (nada será reenviado)."
    )?;
    match consultar(amb, chave, out).await {
        Ok(r) => match r.protocolo {
            Some(p) if p.autorizado() => Ok(ResultadoEmissao::Autorizada { n_prot: p.n_prot }),
            Some(p) if p.denegado() => {
                writeln!(out, "{DENEGADA}")?;
                Ok(ResultadoEmissao::Denegada {
                    c_stat: p.situacao.c_stat,
                    n_prot: p.n_prot,
                })
            }
            _ => {
                writeln!(
                    out,
                    "A NF-e não aparece autorizada. Confira a situação acima antes de decidir; a CLI não reenvia."
                )?;
                Ok(ResultadoEmissao::Incerta)
            }
        },
        Err(e) => {
            writeln!(
                out,
                "Não foi possível consultar ({e:#}). NÃO reenvie: rode `nfe-poc consultar --chave {chave}` mais tarde."
            )?;
            Ok(ResultadoEmissao::Incerta)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_a_chave_do_motivo_da_539() {
        let chave = "35261211222333000181550010000001231123456780";
        let motivo = format!("Rejeicao: Duplicidade de NF-e com diferenca na Chave de Acesso [chNFe:{chave}]");
        assert_eq!(chave_no_motivo(&motivo).unwrap().as_str(), chave);
        assert!(chave_no_motivo("Rejeicao: Duplicidade de NF-e com diferenca na Chave de Acesso").is_none());
        assert!(chave_no_motivo("[chNFe:123]").is_none());
        assert_eq!(
            chave_no_motivo(&format!("Duplicidade [chNFe: {chave}][nRec:351000000000001]"))
                .unwrap()
                .as_str(),
            chave
        );
    }
}
