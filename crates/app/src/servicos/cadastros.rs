//! Cadastros que a emissão usa (spec 0003, R1 a R4): responsável técnico, série e numeração do
//! emitente, destinatários e produtos. Toda chamada exige o cofre aberto; o banco audita.

use nfe_db::destinatarios::{Destinatario, FormularioDestinatario, NovoDestinatario};
use nfe_db::numeracao::Numeracao;
use nfe_db::produtos::{FormularioProduto, NovoProduto, Produto};
use nfe_db::responsavel::{FormularioResponsavel, ResumoResponsavel};

use crate::{Estado, R, texto};

/// O responsável técnico, sem o código do CSRT; `None` enquanto não foi configurado.
pub async fn responsavel_tecnico(estado: &Estado) -> R<Option<ResumoResponsavel>> {
    let banco = estado.sessao()?.banco;
    Ok(banco.responsavel_tecnico().await.map_err(texto)?.map(|r| r.resumo()))
}

pub async fn salvar_responsavel_tecnico(estado: &Estado, formulario: FormularioResponsavel) -> R<ResumoResponsavel> {
    let banco = estado.sessao()?.banco;
    Ok(banco
        .salvar_responsavel_tecnico(&formulario)
        .await
        .map_err(texto)?
        .resumo())
}

/// Numeração do ambiente atual do emitente (spec 0008, R2).
pub async fn numeracao(estado: &Estado, empresa_id: i64) -> R<Numeracao> {
    let banco = &estado.sessao()?.banco;
    let ambiente = banco.empresa(empresa_id).await.map_err(texto)?.ambiente;
    banco.numeracao(empresa_id, ambiente).await.map_err(texto)
}

/// Altera a numeração do ambiente atual do emitente.
pub async fn alterar_numeracao(estado: &Estado, empresa_id: i64, nova: Numeracao) -> R<Numeracao> {
    let banco = &estado.sessao()?.banco;
    let ambiente = banco.empresa(empresa_id).await.map_err(texto)?.ambiente;
    banco.alterar_numeracao(empresa_id, ambiente, nova).await.map_err(texto)
}

pub async fn listar_destinatarios(estado: &Estado, empresa_id: i64, incluir_desativados: bool) -> R<Vec<Destinatario>> {
    estado
        .sessao()?
        .banco
        .destinatarios(empresa_id, incluir_desativados)
        .await
        .map_err(texto)
}

/// Cria (sem `id`) ou edita o destinatário. Campo inválido volta como "campo: motivo".
pub async fn salvar_destinatario(
    estado: &Estado,
    empresa_id: i64,
    id: Option<i64>,
    formulario: FormularioDestinatario,
) -> R<Destinatario> {
    let banco = estado.sessao()?.banco;
    let novo = NovoDestinatario::de_formulario(formulario).map_err(texto)?;
    match id {
        None => banco.cadastrar_destinatario(empresa_id, &novo).await,
        Some(id) => {
            let atual = banco.destinatario(id).await.map_err(texto)?;
            if atual.empresa_id != empresa_id {
                return Err("o destinatário é de outro emitente".into());
            }
            banco.atualizar_destinatario(id, &novo).await
        }
    }
    .map_err(texto)
}

pub async fn desativar_destinatario(estado: &Estado, id: i64) -> R<()> {
    estado.sessao()?.banco.desativar_destinatario(id).await.map_err(texto)
}

pub async fn reativar_destinatario(estado: &Estado, id: i64) -> R<()> {
    estado.sessao()?.banco.reativar_destinatario(id).await.map_err(texto)
}

pub async fn listar_produtos(estado: &Estado, empresa_id: i64, incluir_desativados: bool) -> R<Vec<Produto>> {
    estado
        .sessao()?
        .banco
        .produtos(empresa_id, incluir_desativados)
        .await
        .map_err(texto)
}

/// Cria (sem `id`) ou edita o produto.
pub async fn salvar_produto(
    estado: &Estado,
    empresa_id: i64,
    id: Option<i64>,
    formulario: FormularioProduto,
) -> R<Produto> {
    let banco = estado.sessao()?.banco;
    let novo = NovoProduto::de_formulario(formulario).map_err(texto)?;
    match id {
        None => banco.cadastrar_produto(empresa_id, &novo).await,
        Some(id) => {
            let atual = banco.produto(id).await.map_err(texto)?;
            if atual.empresa_id != empresa_id {
                return Err("o produto é de outro emitente".into());
            }
            banco.atualizar_produto(id, &novo).await
        }
    }
    .map_err(texto)
}

pub async fn desativar_produto(estado: &Estado, id: i64) -> R<()> {
    estado.sessao()?.banco.desativar_produto(id).await.map_err(texto)
}

pub async fn reativar_produto(estado: &Estado, id: i64) -> R<()> {
    estado.sessao()?.banco.reativar_produto(id).await.map_err(texto)
}
