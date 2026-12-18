//! Importação de produtos do CSV (spec 0020). O caminho do arquivo vem do seletor do
//! sistema, no lado Rust (como o do `.pfx`), e não sai dele: o arquivo é lido uma vez para a
//! memória, e a interface só recebe as linhas lidas e a prévia (R1). A conferência e a gravação são
//! do `nfe-db`, com a regra do cadastro pelo diálogo.

use std::path::Path;

use nfe_core::Crt;
use nfe_db::importacao::{Desfecho, LinhaImportacao, MENSAGEM_REGIME_NORMAL, ModoExistente, Previa};
use serde::Serialize;

use crate::csv_produtos::{self, ErroArquivo};
use crate::{Estado, R, texto};

/// O que a interface recebe do arquivo lido: as linhas da grade e a prévia delas, sem o caminho.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Leitura {
    pub linhas: Vec<LinhaImportacao>,
    pub previa: Previa,
}

/// Recusa o emitente do Regime Normal (R2) antes de abrir o seletor ou o arquivo.
pub async fn permitida(estado: &Estado, empresa_id: i64) -> R<()> {
    let empresa = estado.sessao()?.banco.empresa(empresa_id).await.map_err(texto)?;
    if empresa.crt == Crt::RegimeNormal {
        return Err(MENSAGEM_REGIME_NORMAL.into());
    }
    Ok(())
}

/// Lê o arquivo escolhido no seletor (só o lado Rust chama) e confere as linhas com o modo padrão
/// (R3 a R7). O caminho e o nome do arquivo não vão para a auditoria nem para o log (R9).
pub async fn ler_arquivo(estado: &Estado, empresa_id: i64, caminho: &Path) -> R<Leitura> {
    permitida(estado, empresa_id).await?;
    let ler = |e: std::io::Error| format!("não foi possível ler o arquivo: {e}");
    if std::fs::metadata(caminho).map_err(ler)?.len() > csv_produtos::TAMANHO_MAXIMO {
        return Err(ErroArquivo::GrandeDemais.to_string());
    }
    let bytes = std::fs::read(caminho).map_err(ler)?;
    let linhas = csv_produtos::ler(&bytes).map_err(texto)?;
    let previa = conferir(estado, empresa_id, &linhas, ModoExistente::default()).await?;
    Ok(Leitura { linhas, previa })
}

/// "Conferir" da prévia (R7): as linhas como estão na grade.
pub async fn conferir(estado: &Estado, empresa_id: i64, linhas: &[LinhaImportacao], modo: ModoExistente) -> R<Previa> {
    estado
        .sessao()?
        .banco
        .conferir_importacao(empresa_id, linhas, modo)
        .await
        .map_err(texto)
}

/// "Importar" (R8): tudo ou nada; com erro, a prévia volta com os erros.
pub async fn importar(
    estado: &Estado,
    empresa_id: i64,
    linhas: &[LinhaImportacao],
    modo: ModoExistente,
) -> R<Desfecho> {
    let desfecho = estado
        .sessao()?
        .banco
        .importar_produtos(empresa_id, linhas, modo)
        .await
        .map_err(texto)?;
    if let Desfecho::Gravado(i) = &desfecho {
        tracing::info!(
            empresa_id,
            criados = i.criados,
            atualizados = i.atualizados,
            ignorados = i.ignorados,
            "produtos importados"
        );
    }
    Ok(desfecho)
}
