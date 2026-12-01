//! `danfe`: gera o PDF a partir do `<chave>-procNFe.xml` da pasta de saída (R13). Não usa o
//! certificado nem a rede.

use std::io::Write;
use std::path::PathBuf;

use nfe_core::ChaveAcesso;
use nfe_pdf::Fontes;

use crate::operacoes::arquivos;
use crate::saida::Saida;

pub fn nome_pdf(chave: &str) -> String {
    format!("{chave}.danfe.pdf")
}

pub fn danfe(saida: &Saida, chave: &ChaveAcesso, fontes: &Fontes, out: &mut dyn Write) -> anyhow::Result<PathBuf> {
    let proc = saida.ler(&arquivos::proc_nfe(chave.as_str()))?;
    let pdf = nfe_pdf::gerar_danfe(&proc, fontes)?;
    let caminho = saida.caminho(&nome_pdf(chave.as_str()));
    std::fs::write(&caminho, pdf)?;
    writeln!(out, "DANFE gravado em {}", caminho.display())?;
    Ok(caminho)
}
