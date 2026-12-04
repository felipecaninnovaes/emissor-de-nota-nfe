//! Exportação da nota autorizada ou denegada (spec 0003, R12): o `procNFe` guardado, byte a byte,
//! e o DANFE em PDF (só da autorizada). Nunca sobrescreve: se um dos arquivos já existe na pasta,
//! nada é gravado.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;

use nfe_db::notas::{Situacao, TipoXml};
use nfe_pdf::{ErroFonte, Fontes};

use crate::{Estado, R, texto};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exportacao {
    /// Nomes dos arquivos gravados, na pasta escolhida.
    pub arquivos: Vec<String>,
}

/// Exporta para `pasta` com as fontes do sistema.
pub async fn exportar(estado: &Estado, empresa_id: i64, nota_id: i64, pasta: &Path) -> R<Exportacao> {
    exportar_com(estado, empresa_id, nota_id, pasta, Fontes::do_sistema).await
}

/// Como [`exportar`], com as fontes do DANFE vindas de `fontes`.
pub async fn exportar_com(
    estado: &Estado,
    empresa_id: i64,
    nota_id: i64,
    pasta: &Path,
    fontes: impl FnOnce() -> Result<Fontes, ErroFonte>,
) -> R<Exportacao> {
    let banco = estado.sessao()?.banco;
    let nota = banco.nota(nota_id).await.map_err(texto)?;
    if nota.empresa_id != empresa_id {
        return Err("esta nota não é do emitente escolhido".into());
    }
    if !matches!(nota.situacao, Situacao::Autorizada | Situacao::Denegada) {
        return Err("só a nota autorizada ou denegada é exportada".into());
    }
    let proc = banco
        .xml_da_nota(nota_id, &nota.chave, TipoXml::ProcNfe)
        .await
        .map_err(texto)?
        .ok_or("o procNFe desta nota não está guardado")?;
    // Tudo em memória antes de gravar: erro no DANFE não deixa arquivo pela metade.
    let mut arquivos: Vec<(String, Vec<u8>)> = vec![(format!("{}-procNFe.xml", nota.chave), proc.clone().into_bytes())];
    if nota.situacao == Situacao::Autorizada {
        let fontes = fontes().map_err(|e| format!("DANFE: {e}"))?;
        let pdf = nfe_pdf::gerar_danfe(&proc, &fontes).map_err(|e| format!("DANFE: {e}"))?;
        arquivos.push((format!("{}-danfe.pdf", nota.chave), pdf));
    }
    if !pasta.is_dir() {
        return Err("a pasta escolhida não existe".into());
    }
    let existentes: Vec<&str> = arquivos
        .iter()
        .filter(|(nome, _)| pasta.join(nome).exists())
        .map(|(nome, _)| nome.as_str())
        .collect();
    if !existentes.is_empty() {
        return Err(format!(
            "já existe na pasta: {}; nada foi sobrescrito. Escolha outra pasta ou mova os arquivos",
            existentes.join(", ")
        ));
    }
    let mut gravados: Vec<PathBuf> = Vec::new();
    for (nome, conteudo) in &arquivos {
        let caminho = pasta.join(nome);
        // `create_new`: se o arquivo apareceu depois da conferência, falha em vez de sobrescrever.
        let gravou = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&caminho)
            .and_then(|mut f| f.write_all(conteudo).and_then(|()| f.sync_all()));
        if let Err(e) = gravou {
            for g in &gravados {
                let _ = std::fs::remove_file(g);
            }
            return Err(format!("não foi possível gravar {nome}: {e}"));
        }
        gravados.push(caminho);
    }
    let nomes: Vec<String> = arquivos.into_iter().map(|(nome, _)| nome).collect();
    banco
        .auditar(
            "nfe_exportada",
            Some(empresa_id),
            Some(&format!(
                "série {}, número {}, chave {}, {}",
                nota.serie,
                nota.numero,
                nota.chave,
                if nomes.len() == 2 { "XML e DANFE" } else { "XML" }
            )),
        )
        .await
        .map_err(texto)?;
    tracing::info!(nota_id, arquivos = nomes.len(), "NF-e exportada");
    Ok(Exportacao { arquivos: nomes })
}
