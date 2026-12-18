//! Cadastros que a emissão usa (spec 0003, R1 a R4): responsável técnico, série e numeração do
//! emitente, destinatários e produtos. Toda chamada exige o cofre aberto; o banco audita.

use nfe_db::ErroBanco;
use nfe_db::busca::{LIMITE_BUSCA, Pagina};
use nfe_db::destinatarios::{Destinatario, FormularioDestinatario, NovoDestinatario};
use nfe_db::numeracao::Numeracao;
use nfe_db::produtos::{FormularioProduto, NovoProduto, Produto};
use nfe_db::responsavel::{FormularioResponsavel, ResumoResponsavel};

use std::ops::Deref;

use serde::Serialize;

use crate::{Estado, R, texto};

/// O produto como a interface o recebe: o cadastro e a descrição do NCM na tabela do Siscomex,
/// `None` fora dela (spec 0019, R7 e R8). No JSON, os campos do produto mais `descricaoNcm`.
/// A descrição só informa: o NCM gravado é o do cadastro, e a emissão não a usa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProdutoComNcm {
    #[serde(flatten)]
    pub produto: Produto,
    pub descricao_ncm: Option<&'static str>,
}

impl From<Produto> for ProdutoComNcm {
    fn from(produto: Produto) -> Self {
        let descricao_ncm = nfe_core::ncm::descricao(produto.ncm.as_str());
        Self { produto, descricao_ncm }
    }
}

/// Os campos do produto ficam à mão (`p.id`), como antes do invólucro.
impl Deref for ProdutoComNcm {
    type Target = Produto;

    fn deref(&self) -> &Produto {
        &self.produto
    }
}

fn com_ncm(produtos: Vec<Produto>) -> Vec<ProdutoComNcm> {
    produtos.into_iter().map(ProdutoComNcm::from).collect()
}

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

/// Teto de itens por página das telas Destinatários e Produtos (spec 0010, R8).
const MAXIMO_POR_PAGINA: usize = 100;

/// Tela Destinatários (spec 0010, R8): os que casam com o termo, uma página por vez (de 0).
pub async fn listar_destinatarios(
    estado: &Estado,
    empresa_id: i64,
    termo: &str,
    incluir_desativados: bool,
    pagina: usize,
    por_pagina: usize,
) -> R<Pagina<Destinatario>> {
    estado
        .sessao()?
        .banco
        .listar_destinatarios(
            empresa_id,
            termo,
            incluir_desativados,
            pagina,
            por_pagina.min(MAXIMO_POR_PAGINA),
        )
        .await
        .map_err(texto)
}

/// Busca da emissão (spec 0010, R3): os ativos do emitente que casam com o termo, até 20.
pub async fn buscar_destinatarios(estado: &Estado, empresa_id: i64, termo: &str) -> R<Vec<Destinatario>> {
    estado
        .sessao()?
        .banco
        .buscar_destinatarios(empresa_id, termo, LIMITE_BUSCA)
        .await
        .map_err(texto)
}

/// O destinatário, mesmo desativado, para o reenvio da rejeitada (spec 0010, R7). `None` se não
/// existe ou é de outro emitente.
pub async fn destinatario_por_id(estado: &Estado, empresa_id: i64, id: i64) -> R<Option<Destinatario>> {
    match estado.sessao()?.banco.destinatario(id).await {
        Ok(d) => Ok((d.empresa_id == empresa_id).then_some(d)),
        Err(ErroBanco::NaoEncontrado(_)) => Ok(None),
        Err(e) => Err(texto(e)),
    }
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

/// Tela Produtos (spec 0010, R8): os que casam com o termo, uma página por vez (de 0).
pub async fn listar_produtos(
    estado: &Estado,
    empresa_id: i64,
    termo: &str,
    incluir_desativados: bool,
    pagina: usize,
    por_pagina: usize,
) -> R<Pagina<ProdutoComNcm>> {
    let pagina = estado
        .sessao()?
        .banco
        .listar_produtos(
            empresa_id,
            termo,
            incluir_desativados,
            pagina,
            por_pagina.min(MAXIMO_POR_PAGINA),
        )
        .await
        .map_err(texto)?;
    Ok(Pagina {
        itens: com_ncm(pagina.itens),
        total: pagina.total,
    })
}

/// Busca da linha de item (spec 0010, R5): os ativos do emitente que casam com o termo, até 20.
pub async fn buscar_produtos(estado: &Estado, empresa_id: i64, termo: &str) -> R<Vec<ProdutoComNcm>> {
    estado
        .sessao()?
        .banco
        .buscar_produtos(empresa_id, termo, LIMITE_BUSCA)
        .await
        .map(com_ncm)
        .map_err(texto)
}

/// Os produtos do emitente com estes ids, mesmo desativados, para o reenvio da rejeitada
/// (spec 0010, R7). Os de outro emitente ficam de fora.
pub async fn produtos_por_id(estado: &Estado, empresa_id: i64, ids: &[i64]) -> R<Vec<ProdutoComNcm>> {
    estado
        .sessao()?
        .banco
        .produtos_por_id(empresa_id, ids)
        .await
        .map(com_ncm)
        .map_err(texto)
}

/// Cria (sem `id`) ou edita o produto.
pub async fn salvar_produto(
    estado: &Estado,
    empresa_id: i64,
    id: Option<i64>,
    formulario: FormularioProduto,
) -> R<ProdutoComNcm> {
    let banco = estado.sessao()?.banco;
    // A tributação do produto é conferida com o CRT do emitente (spec 0013, R3, R4).
    let crt = banco.empresa(empresa_id).await.map_err(texto)?.crt;
    let novo = NovoProduto::de_formulario(formulario, crt).map_err(texto)?;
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
    .map(ProdutoComNcm::from)
    .map_err(texto)
}

pub async fn desativar_produto(estado: &Estado, id: i64) -> R<()> {
    estado.sessao()?.banco.desativar_produto(id).await.map_err(texto)
}

pub async fn reativar_produto(estado: &Estado, id: i64) -> R<()> {
    estado.sessao()?.banco.reativar_produto(id).await.map_err(texto)
}
