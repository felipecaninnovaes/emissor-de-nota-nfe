//! Operações da CLI sobre uma SEFAZ e um validador XSD substituíveis (testes com SEFAZ simulada).
//! Todo pedido passa no XSD antes de sair (R7); cada operação grava o que enviou e o que voltou
//! (R11) e imprime `cStat`, `xMotivo` e protocolo.

use std::io::Write;

use anyhow::Context;
use chrono::{DateTime, FixedOffset};
use nfe_core::ChaveAcesso;
use nfe_sefaz::{Sefaz, Servico};
use nfe_xml::{Esquema, Protocolo, RetornoConsultaProtocolo, RetornoStatus, Situacao, ValidadorXsd};

use crate::mensagens::orientacao;
use crate::saida::Saida;

/// O que toda operação usa.
pub struct Ambiente<'a, S: Sefaz, V: ValidadorXsd> {
    pub sefaz: &'a S,
    pub validador: &'a V,
    pub saida: &'a Saida,
    pub agora: DateTime<FixedOffset>,
}

impl<S: Sefaz, V: ValidadorXsd> Ambiente<'_, S, V> {
    /// Valida no XSD e só então envia.
    pub(crate) async fn enviar(&self, servico: Servico, pedido: &str, esquema: Esquema) -> anyhow::Result<String> {
        self.validador
            .validar(pedido, esquema)
            .context("pedido recusado antes do envio")?;
        Ok(self.sefaz.enviar(servico, pedido).await?)
    }
}

impl<S: Sefaz, V: ValidadorXsd> Ambiente<'_, S, V> {
    /// Valida, grava o documento enviado e envia. Erro incerto vira `None` (o chamador orienta a
    /// consultar, sem repetir); sem conexão é erro (nada saiu).
    pub(crate) async fn enviar_gravando(
        &self,
        servico: Servico,
        pedido: &str,
        esquema: Esquema,
        nome_enviado: &str,
        enviado: &str,
    ) -> anyhow::Result<Option<String>> {
        self.validador
            .validar(pedido, esquema)
            .context("pedido recusado antes do envio")?;
        self.saida.gravar(nome_enviado, enviado)?;
        match self.sefaz.enviar(servico, pedido).await {
            Ok(r) => Ok(Some(r)),
            Err(e) if e.incerto() => Ok(None),
            Err(e) => anyhow::bail!("o pedido não chegou à SEFAZ ({e}); pode tentar de novo"),
        }
    }
}

/// Nomes dos arquivos gravados (R11).
pub mod arquivos {
    pub fn nfe(chave: &str) -> String {
        format!("{chave}-nfe.xml")
    }
    pub fn ret_autorizacao(chave: &str) -> String {
        format!("{chave}-autorizacao-ret.xml")
    }
    pub fn ret_recibo(chave: &str) -> String {
        format!("{chave}-recibo-ret.xml")
    }
    pub fn proc_nfe(chave: &str) -> String {
        format!("{chave}-procNFe.xml")
    }
    pub fn ret_consulta(chave: &str) -> String {
        format!("{chave}-consulta-ret.xml")
    }
    /// Sufixo da tentativa (`""` na primeira, `-2`, `-3`... nas repetições do mesmo pedido).
    fn tentativa(n: u32) -> String {
        if n <= 1 { String::new() } else { format!("-{n}") }
    }
    pub fn evento_cancelamento(chave: &str, seq: u8, n: u32) -> String {
        format!("{chave}-110111-{seq:02}{}-evento.xml", tentativa(n))
    }
    pub fn ret_cancelamento(chave: &str, seq: u8, n: u32) -> String {
        format!("{chave}-110111-{seq:02}{}-ret.xml", tentativa(n))
    }
    pub fn proc_cancelamento(chave: &str, seq: u8) -> String {
        format!("{chave}-110111-{seq:02}-procEvento.xml")
    }
    pub fn inutilizacao(serie: u16, inicio: u32, fim: u32, n: u32) -> String {
        format!("inut-{serie}-{inicio}-{fim}{}-ped.xml", tentativa(n))
    }
    pub fn ret_inutilizacao(serie: u16, inicio: u32, fim: u32, n: u32) -> String {
        format!("inut-{serie}-{inicio}-{fim}{}-ret.xml", tentativa(n))
    }
    pub fn proc_inutilizacao(serie: u16, inicio: u32, fim: u32) -> String {
        format!("inut-{serie}-{inicio}-{fim}.xml")
    }
}

pub(crate) fn imprimir_situacao(out: &mut dyn Write, rotulo: &str, s: &Situacao) -> std::io::Result<()> {
    writeln!(out, "{rotulo}: cStat {} — {}", s.c_stat, s.x_motivo)?;
    if let Some(dica) = orientacao(s.c_stat) {
        writeln!(out, "  Orientação: {dica}")?;
    }
    Ok(())
}

pub(crate) fn imprimir_protocolo(out: &mut dyn Write, p: &Protocolo) -> std::io::Result<()> {
    imprimir_situacao(out, "NF-e", &p.situacao)?;
    if let Some(n) = &p.n_prot {
        writeln!(out, "  Protocolo: {n}")?;
    }
    Ok(())
}

/// `status`: consulta o status do serviço uma vez (sem repetir em laço, por causa do cStat 656).
pub async fn status<S: Sefaz, V: ValidadorXsd>(
    amb: &Ambiente<'_, S, V>,
    out: &mut dyn Write,
) -> anyhow::Result<RetornoStatus> {
    let pedido = nfe_xml::pedido_status(nfe_core::Ambiente::Homologacao, nfe_core::Uf::Sp);
    let base = format!("status-{}", amb.agora.format("%Y%m%dT%H%M%S"));
    amb.validador
        .validar(&pedido, Esquema::ConsStatServ)
        .context("pedido recusado antes do envio")?;
    amb.saida.gravar(&format!("{base}-ped.xml"), &pedido)?;
    let retorno = amb.sefaz.enviar(Servico::StatusServico, &pedido).await?;
    amb.saida.gravar(&format!("{base}-ret.xml"), &retorno)?;
    let r = nfe_xml::ler_status(&retorno)?;
    imprimir_situacao(out, "Status do serviço", &r.situacao)?;
    if let Some(t) = &r.t_med {
        writeln!(out, "  Tempo médio: {t} s")?;
    }
    Ok(r)
}

/// Grava o `procNFe` quando o protocolo é de autorização ou de denegação e a NF-e enviada está na
/// pasta.
pub(crate) fn gravar_proc_se_possivel<S: Sefaz, V: ValidadorXsd>(
    amb: &Ambiente<'_, S, V>,
    chave: &ChaveAcesso,
    protocolo: &Protocolo,
    out: &mut dyn Write,
) -> anyhow::Result<()> {
    let nome_proc = arquivos::proc_nfe(chave.as_str());
    if !(protocolo.autorizado() || protocolo.denegado()) || amb.saida.existe(&nome_proc) {
        return Ok(());
    }
    let nome_nfe = arquivos::nfe(chave.as_str());
    if !amb.saida.existe(&nome_nfe) {
        writeln!(
            out,
            "  A NF-e enviada ({nome_nfe}) não está na pasta de saída; procNFe não gravado."
        )?;
        return Ok(());
    }
    let proc = nfe_xml::montar_nfe_proc(&amb.saida.ler(&nome_nfe)?, protocolo)?;
    let caminho = amb.saida.gravar_novo(&nome_proc, &proc)?;
    writeln!(out, "  procNFe gravado em {}", caminho.display())?;
    Ok(())
}

/// `consultar`: situação e protocolo de uma NF-e pela chave.
pub async fn consultar<S: Sefaz, V: ValidadorXsd>(
    amb: &Ambiente<'_, S, V>,
    chave: &ChaveAcesso,
    out: &mut dyn Write,
) -> anyhow::Result<RetornoConsultaProtocolo> {
    let pedido = nfe_xml::pedido_consulta_protocolo(nfe_core::Ambiente::Homologacao, chave);
    let retorno = amb
        .enviar(Servico::ConsultaProtocolo, &pedido, Esquema::ConsSitNFe)
        .await?;
    amb.saida.gravar(&arquivos::ret_consulta(chave.as_str()), &retorno)?;
    let r = nfe_xml::ler_consulta_protocolo(&retorno)?;
    imprimir_situacao(out, "Consulta", &r.situacao)?;
    if let Some(p) = &r.protocolo {
        imprimir_protocolo(out, p)?;
        gravar_proc_se_possivel(amb, chave, p, out)?;
    }
    Ok(r)
}
