//! `cancelar` (evento 110111) e `inutilizar` (R6–R8, R11). Resultado da SEFAZ que não é sucesso
//! (ex.: 573, duplicidade de evento) é informado, não tratado como falha da CLI.

use std::io::Write;

use chrono::Datelike;
use nfe_core::{ChaveAcesso, Cnpj, FaixaInutilizacao, Justificativa, Serie, Uf};
use nfe_sefaz::{Sefaz, Servico};
use nfe_xml::{Assinante, Esquema, PedidoCancelamento, PedidoInutilizacao, Situacao, ValidadorXsd};

use crate::operacoes::{Ambiente, arquivos, imprimir_situacao};

pub struct Cancelamento {
    pub chave: ChaveAcesso,
    pub cnpj: Cnpj,
    /// Sem protocolo, a CLI lê do `<chave>-procNFe.xml` da pasta de saída.
    pub protocolo: Option<String>,
    pub justificativa: Justificativa,
    pub sequencia: u8,
}

pub async fn cancelar<S: Sefaz, V: ValidadorXsd>(
    amb: &Ambiente<'_, S, V>,
    c: &Cancelamento,
    assinante: &impl Assinante,
    out: &mut dyn Write,
) -> anyhow::Result<Option<Situacao>> {
    let protocolo = match &c.protocolo {
        Some(p) => p.clone(),
        None => {
            let proc = amb.saida.ler(&arquivos::proc_nfe(c.chave.as_str()))?;
            nfe_xml::ler_proc_nfe(&proc)?
                .n_prot
                .ok_or_else(|| anyhow::anyhow!("o procNFe gravado não tem nProt; informe --protocolo"))?
        }
    };
    let evento = nfe_xml::gerar_evento_cancelamento(
        &PedidoCancelamento {
            ambiente: nfe_core::Ambiente::Homologacao,
            chave: c.chave.clone(),
            cnpj: c.cnpj.clone(),
            protocolo,
            justificativa: c.justificativa.clone(),
            data: amb.agora,
            sequencia: c.sequencia,
        },
        assinante,
    )?;
    let lote = nfe_xml::lote_evento(&evento.xml, u64::try_from(amb.agora.timestamp()).unwrap_or(1));
    let chave = c.chave.as_str();
    let n = amb
        .saida
        .proxima_tentativa(|n| arquivos::evento_cancelamento(chave, c.sequencia, n));
    let retorno = amb
        .enviar_gravando(
            Servico::RecepcaoEvento,
            &lote,
            Esquema::EnvEventoCancelamento,
            &arquivos::evento_cancelamento(chave, c.sequencia, n),
            &evento.xml,
        )
        .await?;
    let Some(retorno) = retorno else {
        writeln!(
            out,
            "Situação do cancelamento incerta. NÃO repita às cegas: rode `nfe-poc consultar --chave {chave}`."
        )?;
        return Ok(None);
    };
    amb.saida
        .gravar(&arquivos::ret_cancelamento(chave, c.sequencia, n), &retorno)?;
    let r = nfe_xml::ler_evento(&retorno)?;
    imprimir_situacao(out, "Lote de evento", &r.situacao)?;
    let Some(ret) = r.eventos.first() else {
        return Ok(Some(r.situacao));
    };
    imprimir_situacao(out, "Cancelamento", &ret.situacao)?;
    if let Some(n) = &ret.n_prot {
        writeln!(out, "  Protocolo: {n}")?;
    }
    if ret.registrado() {
        let proc = nfe_xml::montar_proc_evento(&evento.xml, ret);
        let caminho = amb
            .saida
            .gravar_novo(&arquivos::proc_cancelamento(chave, c.sequencia), &proc)?;
        writeln!(out, "  procEventoNFe gravado em {}", caminho.display())?;
    }
    Ok(Some(ret.situacao.clone()))
}

pub struct Inutilizacao {
    pub cnpj: Cnpj,
    pub serie: Serie,
    pub faixa: FaixaInutilizacao,
    pub justificativa: Justificativa,
}

pub async fn inutilizar<S: Sefaz, V: ValidadorXsd>(
    amb: &Ambiente<'_, S, V>,
    i: &Inutilizacao,
    assinante: &impl Assinante,
    out: &mut dyn Write,
) -> anyhow::Result<Option<Situacao>> {
    let doc = nfe_xml::gerar_inutilizacao(
        &PedidoInutilizacao {
            uf: Uf::Sp,
            ano: amb.agora.year(),
            cnpj: i.cnpj.clone(),
            serie: i.serie,
            faixa: i.faixa,
            justificativa: i.justificativa.clone(),
        },
        assinante,
    )?;
    let (s, ini, fim) = (i.serie.valor(), i.faixa.inicio.valor(), i.faixa.fim.valor());
    let n = amb.saida.proxima_tentativa(|n| arquivos::inutilizacao(s, ini, fim, n));
    let retorno = amb
        .enviar_gravando(
            Servico::Inutilizacao,
            &doc.xml,
            Esquema::InutNFe,
            &arquivos::inutilizacao(s, ini, fim, n),
            &doc.xml,
        )
        .await?;
    let Some(retorno) = retorno else {
        writeln!(
            out,
            "Situação da inutilização incerta. Repetir o mesmo pedido é seguro (a SEFAZ responde com duplicidade), \
             mas espere alguns minutos."
        )?;
        return Ok(None);
    };
    amb.saida
        .gravar(&arquivos::ret_inutilizacao(s, ini, fim, n), &retorno)?;
    let r = nfe_xml::ler_inutilizacao(&retorno)?;
    imprimir_situacao(out, "Inutilização", &r.situacao)?;
    if let Some(n) = &r.n_prot {
        writeln!(out, "  Protocolo: {n}")?;
    }
    if r.homologada() {
        let proc = nfe_xml::montar_proc_inutilizacao(&doc.xml, &r);
        let caminho = amb
            .saida
            .gravar_novo(&arquivos::proc_inutilizacao(s, ini, fim), &proc)?;
        writeln!(out, "  ProcInutNFe gravado em {}", caminho.display())?;
    }
    Ok(Some(r.situacao))
}
