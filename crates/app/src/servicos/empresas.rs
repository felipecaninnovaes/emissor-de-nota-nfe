//! Cadastro de emitentes pela interface (spec 0002, R5 e R8). Toda chamada exige o cofre aberto.

use chrono::{DateTime, Utc};
use serde::Serialize;

use nfe_db::certificados::{EmpresaNaLista, ResumoCertificado};
use nfe_db::empresas::{Empresa, FormularioEmpresa, NovaEmpresa};

use crate::{Estado, R, texto};

/// A lista de emitentes, com o aviso de vencimento do certificado ativo calculado agora.
pub async fn listar(estado: &Estado, incluir_desativadas: bool) -> R<Vec<EmpresaNaLista>> {
    listar_em(estado, incluir_desativadas, Utc::now()).await
}

pub async fn listar_em(estado: &Estado, incluir_desativadas: bool, agora: DateTime<Utc>) -> R<Vec<EmpresaNaLista>> {
    let sessao = estado.sessao()?;
    sessao
        .banco
        .lista_de_empresas(incluir_desativadas, agora)
        .await
        .map_err(texto)
}

/// Detalhe do emitente: cadastro, situação do certificado ativo e histórico de certificados.
#[derive(Debug, Clone, Serialize)]
pub struct DetalheEmpresa {
    #[serde(flatten)]
    pub empresa: EmpresaNaLista,
    pub certificados: Vec<ResumoCertificado>,
}

pub async fn detalhe(estado: &Estado, id: i64) -> R<DetalheEmpresa> {
    detalhe_em(estado, id, Utc::now()).await
}

pub async fn detalhe_em(estado: &Estado, id: i64, agora: DateTime<Utc>) -> R<DetalheEmpresa> {
    let banco = estado.sessao()?.banco;
    let empresa = banco.empresa(id).await.map_err(texto)?;
    let certificado = banco.situacao_certificado(id, agora).await.map_err(texto)?;
    Ok(DetalheEmpresa {
        empresa: EmpresaNaLista { empresa, certificado },
        certificados: banco.certificados(id).await.map_err(texto)?,
    })
}

/// Cria (sem `id`) ou edita o emitente. Campo inválido volta como "campo: motivo".
pub async fn salvar(estado: &Estado, id: Option<i64>, formulario: FormularioEmpresa) -> R<Empresa> {
    let banco = estado.sessao()?.banco;
    let nova = NovaEmpresa::de_formulario(formulario).map_err(texto)?;
    match id {
        None => banco.cadastrar_empresa(&nova).await,
        Some(id) => banco.atualizar_empresa(id, &nova).await,
    }
    .map_err(texto)
}

pub async fn desativar(estado: &Estado, id: i64) -> R<()> {
    estado.sessao()?.banco.desativar_empresa(id).await.map_err(texto)
}

pub async fn reativar(estado: &Estado, id: i64) -> R<()> {
    estado.sessao()?.banco.reativar_empresa(id).await.map_err(texto)
}
