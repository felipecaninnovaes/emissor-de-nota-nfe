//! Exportação da nota autorizada ou denegada (spec 0003, R12): o `procNFe` guardado, byte a byte,
//! e o DANFE em PDF (só da autorizada). A cancelada leva também o `procEventoNFe` guardado e o DANFE
//! com a marca "CANCELADA" (spec 0005, R9). A autorizada ou cancelada leva também o
//! `procEventoNFe` de cada carta de correção registrada (spec 0006, R9). Nunca sobrescreve: se um
//! dos arquivos já existe na pasta, nada é gravado.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;

use nfe_db::Banco;
use nfe_db::cancelamentos::TipoXmlCancelamento;
use nfe_db::cartas_correcao::TipoXmlCartaCorrecao;
use nfe_db::notas::{Nota, Situacao, TipoXml};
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
    if !matches!(
        nota.situacao,
        Situacao::Autorizada | Situacao::Denegada | Situacao::Cancelada
    ) {
        return Err("só a nota autorizada, denegada ou cancelada é exportada".into());
    }
    if banco.cancelamento_pendente(nota_id).await.map_err(texto)?.is_some() {
        return Err(
            "a nota tem um cancelamento pendente de confirmação: use \"Consultar na SEFAZ\" antes de exportar".into(),
        );
    }
    let docs = documentos_da_nota(&banco, &nota).await?;
    // Tudo em memória antes de gravar: erro no DANFE não deixa arquivo pela metade.
    let mut arquivos = docs.xmls.clone();
    if docs.tem_danfe {
        let fontes = fontes().map_err(|e| format!("DANFE: {e}"))?;
        arquivos.push((nome_danfe(&nota.chave), docs.danfe(&fontes)?));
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
    let (acao, mut conteudo) = match nota.situacao {
        Situacao::Cancelada => (
            "nfe_cancelada_exportada",
            format!(
                "XML, evento de cancelamento (cStat {}) e DANFE",
                docs.c_stat_cancelamento
                    .map_or_else(|| "?".to_owned(), |c| c.to_string())
            ),
        ),
        _ if docs.tem_danfe => ("nfe_exportada", "XML e DANFE".to_owned()),
        _ => ("nfe_exportada", "XML".to_owned()),
    };
    if !docs.sequencias_cce.is_empty() {
        let sequencias: Vec<String> = docs.sequencias_cce.iter().map(u8::to_string).collect();
        conteudo.push_str(&format!(", cartas de correção nSeqEvento {}", sequencias.join(", ")));
    }
    banco
        .auditar(
            acao,
            Some(empresa_id),
            Some(&format!(
                "série {}, número {}, chave {}, {conteudo}",
                nota.serie, nota.numero, nota.chave
            )),
        )
        .await
        .map_err(texto)?;
    tracing::info!(
        nota_id,
        serie = nota.serie,
        numero = nota.numero,
        chave = %nota.chave,
        arquivos = nomes.len(),
        "NF-e exportada"
    );
    Ok(Exportacao { arquivos: nomes })
}

/// Os documentos de uma nota autorizada, denegada ou cancelada, com os nomes de arquivo da
/// exportação (spec 0009, R3; ADR 0012). O DANFE é gerado à parte, só quando vai ser gravado.
#[derive(Debug, Clone)]
pub(crate) struct DocumentosNota {
    /// `procNFe`, `procEventoNFe` do cancelamento e de cada carta registrada, nessa ordem, byte a
    /// byte como guardados.
    pub xmls: Vec<(String, Vec<u8>)>,
    /// O `procNFe`, de onde sai o DANFE.
    pub proc: String,
    /// Autorizada ou cancelada (a denegada não tem DANFE).
    pub tem_danfe: bool,
    pub cancelada: bool,
    /// `cStat` do cancelamento registrado, para a auditoria.
    pub c_stat_cancelamento: Option<u16>,
    /// `nSeqEvento` das cartas de correção registradas.
    pub sequencias_cce: Vec<u8>,
}

impl DocumentosNota {
    /// O DANFE, com a marca "CANCELADA" na nota cancelada.
    pub(crate) fn danfe(&self, fontes: &Fontes) -> R<Vec<u8>> {
        let gerar = if self.cancelada {
            nfe_pdf::gerar_danfe_cancelada
        } else {
            nfe_pdf::gerar_danfe
        };
        gerar(&self.proc, fontes).map_err(|e| format!("DANFE: {e}"))
    }
}

/// Nome do DANFE da nota.
pub(crate) fn nome_danfe(chave: &str) -> String {
    format!("{chave}-danfe.pdf")
}

/// Lê do banco os XMLs da nota (autorizada, denegada ou cancelada). A carta de correção pendente
/// não entra (spec 0006, R6).
pub(crate) async fn documentos_da_nota(banco: &Banco, nota: &Nota) -> R<DocumentosNota> {
    let proc = banco
        .xml_da_nota(nota.id, &nota.chave, TipoXml::ProcNfe)
        .await
        .map_err(texto)?
        .ok_or("o procNFe desta nota não está guardado")?;
    let mut xmls: Vec<(String, Vec<u8>)> = vec![(format!("{}-procNFe.xml", nota.chave), proc.clone().into_bytes())];
    let cancelada = nota.situacao == Situacao::Cancelada;
    let mut c_stat_cancelamento = None;
    if cancelada {
        let pedido = banco
            .cancelamento_registrado(nota.id)
            .await
            .map_err(texto)?
            .ok_or("o cancelamento registrado desta nota não foi encontrado")?;
        let proc_evento = banco
            .xml_do_cancelamento(pedido.id, TipoXmlCancelamento::ProcEvento)
            .await
            .map_err(texto)?
            .ok_or("o procEventoNFe do cancelamento não está guardado")?;
        xmls.push((
            format!("{}-110111-{:02}-procEventoNFe.xml", nota.chave, pedido.n_seq_evento),
            proc_evento.into_bytes(),
        ));
        c_stat_cancelamento = pedido.c_stat;
    }
    // Spec 0006, R9: um arquivo por carta de correção registrada, em ordem de sequência.
    let tem_danfe = matches!(nota.situacao, Situacao::Autorizada | Situacao::Cancelada);
    let mut sequencias_cce = Vec::new();
    if tem_danfe {
        for carta in banco.cartas_correcao_registradas(nota.id).await.map_err(texto)? {
            let proc_evento = banco
                .xml_da_carta_correcao(carta.id, TipoXmlCartaCorrecao::ProcEvento)
                .await
                .map_err(texto)?
                .ok_or_else(|| {
                    format!(
                        "o procEventoNFe da carta de correção {} não está guardado",
                        carta.n_seq_evento
                    )
                })?;
            xmls.push((
                format!("{}-110110-{:02}-procEventoNFe.xml", nota.chave, carta.n_seq_evento),
                proc_evento.into_bytes(),
            ));
            sequencias_cce.push(carta.n_seq_evento);
        }
    }
    Ok(DocumentosNota {
        xmls,
        proc,
        tem_danfe,
        cancelada,
        c_stat_cancelamento,
        sequencias_cce,
    })
}
