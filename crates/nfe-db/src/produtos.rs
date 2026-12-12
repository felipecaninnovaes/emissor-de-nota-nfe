//! Produtos por emitente (spec 0003, R4): código único no emitente, NCM com 8 dígitos, unidade e
//! preço unitário com até 4 casas. Nunca são apagados.

use serde::{Deserialize, Serialize};
use sqlx::Row;
use sqlx::sqlite::SqliteRow;

use nfe_core::{AtividadeSimples, ErroCadastro, Ncm, decimal_e4};

use crate::busca::{Pagina, Termo, ordenar_produtos, paginar};
use crate::empresas::{erro, invalido, texto_ate};
use crate::{Banco, ErroBanco, Resultado, agora, auditar_em};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormularioProduto {
    pub codigo: String,
    pub descricao: String,
    pub ncm: String,
    pub unidade: String,
    /// Com vírgula ou ponto, até 4 casas (`"12,50"`).
    pub preco: String,
    /// `cAtivSN` (01, 02, 03, 04 ou 90); sem escolha, 01 (spec 0012, R3).
    #[serde(default)]
    pub atividade_simples: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NovoProduto {
    pub codigo: String,
    pub descricao: String,
    pub ncm: Ncm,
    pub unidade: String,
    pub preco_e4: u64,
    pub atividade_simples: AtividadeSimples,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Produto {
    pub id: i64,
    pub empresa_id: i64,
    pub codigo: String,
    pub descricao: String,
    pub ncm: Ncm,
    pub unidade: String,
    /// Preço unitário em décimos de milésimo.
    pub preco_e4: u64,
    pub ativo: bool,
    /// `cAtivSN` do item (spec 0012, R3).
    pub atividade_simples: AtividadeSimples,
}

impl NovoProduto {
    pub fn de_formulario(f: FormularioProduto) -> Result<Self, ErroCadastro> {
        Ok(Self {
            // `cProd` (1 a 60), `xProd` (1 a 120), `uCom` (1 a 6).
            codigo: texto_ate("código", &f.codigo, 1, 60)?,
            descricao: texto_ate("descrição", &f.descricao, 1, 120)?,
            ncm: Ncm::parse(&f.ncm)?,
            unidade: texto_ate("unidade", &f.unidade, 1, 6)?,
            preco_e4: decimal_e4("preço unitário", &f.preco, 4)?,
            atividade_simples: match f.atividade_simples {
                None => AtividadeSimples::default(),
                Some(codigo) => codigo.parse()?,
            },
        })
    }
}

const SELECT: &str = "SELECT id, empresa_id, codigo, descricao, ncm, unidade, preco_e4, ativo, c_ativ_sn FROM produto";

fn produto_de(r: &SqliteRow) -> Resultado<Produto> {
    Ok(Produto {
        id: r.get(0),
        empresa_id: r.get(1),
        codigo: r.get(2),
        descricao: r.get(3),
        ncm: Ncm::parse(&r.get::<String, _>(4)).map_err(|e| invalido("ncm", e))?,
        unidade: r.get(5),
        preco_e4: u64::try_from(r.get::<i64, _>(6)).map_err(|e| invalido("preço", e))?,
        ativo: r.get(7),
        atividade_simples: r.get::<String, _>(8).parse().map_err(|e| invalido("c_ativ_sn", e))?,
    })
}

async fn codigo_repetido(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    empresa_id: i64,
    codigo: &str,
    exceto: Option<i64>,
) -> Resultado<()> {
    let existente = sqlx::query("SELECT ativo FROM produto WHERE empresa_id = ? AND codigo = ? AND id IS NOT ?")
        .bind(empresa_id)
        .bind(codigo)
        .bind(exceto)
        .fetch_optional(&mut **tx)
        .await?;
    match existente {
        // Com o campo, para a interface marcar o código (spec 0010, R15).
        Some(r) => Err(erro(
            "código",
            format!(
                "já há um produto com o código {codigo:?} neste emitente{}",
                if r.get::<bool, _>(0) {
                    ""
                } else {
                    " (desativado: reative-o)"
                }
            ),
        )
        .into()),
        None => Ok(()),
    }
}

fn preco(p: u64) -> Resultado<i64> {
    i64::try_from(p).map_err(|_| ErroBanco::Regra("preço grande demais".into()))
}

impl Banco {
    pub async fn cadastrar_produto(&self, empresa_id: i64, novo: &NovoProduto) -> Resultado<Produto> {
        self.empresa(empresa_id).await?;
        let mut tx = self.transacao().await?;
        codigo_repetido(&mut tx, empresa_id, &novo.codigo, None).await?;
        let id: i64 = sqlx::query(
            "INSERT INTO produto (empresa_id, codigo, descricao, ncm, unidade, preco_e4, c_ativ_sn, criado_em,
                 atualizado_em)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(empresa_id)
        .bind(&novo.codigo)
        .bind(&novo.descricao)
        .bind(novo.ncm.as_str())
        .bind(&novo.unidade)
        .bind(preco(novo.preco_e4)?)
        .bind(novo.atividade_simples.codigo())
        .bind(agora())
        .bind(agora())
        .fetch_one(&mut *tx)
        .await?
        .get(0);
        auditar_em(
            &mut tx,
            "produto_cadastrado",
            empresa_id,
            &format!("produto {id} ({})", novo.codigo),
        )
        .await?;
        tx.commit().await?;
        self.produto(id).await
    }

    pub async fn produto(&self, id: i64) -> Resultado<Produto> {
        let r = sqlx::query(&format!("{SELECT} WHERE id = ?"))
            .bind(id)
            .fetch_optional(self.pool())
            .await?
            .ok_or(ErroBanco::NaoEncontrado("produto"))?;
        produto_de(&r)
    }

    /// Produtos do emitente por código, sem diferenciar maiúsculas; os desativados só com
    /// `incluir_desativados`.
    pub async fn produtos(&self, empresa_id: i64, incluir_desativados: bool) -> Resultado<Vec<Produto>> {
        let filtro = if incluir_desativados { "" } else { "AND ativo = 1" };
        let mut lista = sqlx::query(&format!("{SELECT} WHERE empresa_id = ? {filtro}"))
            .bind(empresa_id)
            .fetch_all(self.pool())
            .await?
            .iter()
            .map(produto_de)
            .collect::<Resultado<Vec<_>>>()?;
        ordenar_produtos(&mut lista);
        Ok(lista)
    }

    /// Busca da linha de item (spec 0010, R5): os ativos do emitente que casam com o termo (R2),
    /// até `limite`.
    pub async fn buscar_produtos(&self, empresa_id: i64, termo: &str, limite: usize) -> Resultado<Vec<Produto>> {
        let termo = Termo::novo(termo);
        Ok(self
            .produtos(empresa_id, false)
            .await?
            .into_iter()
            .filter(|p| termo.casa_produto(p))
            .take(limite)
            .collect())
    }

    /// Tela Produtos (spec 0010, R8): os que casam com o termo, uma página por vez.
    pub async fn listar_produtos(
        &self,
        empresa_id: i64,
        termo: &str,
        incluir_desativados: bool,
        pagina: usize,
        por_pagina: usize,
    ) -> Resultado<Pagina<Produto>> {
        let termo = Termo::novo(termo);
        let lista = self
            .produtos(empresa_id, incluir_desativados)
            .await?
            .into_iter()
            .filter(|p| termo.casa_produto(p))
            .collect();
        Ok(paginar(lista, pagina, por_pagina))
    }

    /// Produtos do emitente com estes ids, inclusive os desativados (reenvio da rejeitada, spec
    /// 0010, R7). Id de outro emitente ou inexistente fica de fora.
    pub async fn produtos_por_id(&self, empresa_id: i64, ids: &[i64]) -> Resultado<Vec<Produto>> {
        let ids: std::collections::HashSet<i64> = ids.iter().copied().collect();
        Ok(self
            .produtos(empresa_id, true)
            .await?
            .into_iter()
            .filter(|p| ids.contains(&p.id))
            .collect())
    }

    pub async fn atualizar_produto(&self, id: i64, dados: &NovoProduto) -> Resultado<Produto> {
        let atual = self.produto(id).await?;
        let mut tx = self.transacao().await?;
        codigo_repetido(&mut tx, atual.empresa_id, &dados.codigo, Some(id)).await?;
        sqlx::query(
            "UPDATE produto SET codigo = ?, descricao = ?, ncm = ?, unidade = ?, preco_e4 = ?, c_ativ_sn = ?,
                 atualizado_em = ?
             WHERE id = ?",
        )
        .bind(&dados.codigo)
        .bind(&dados.descricao)
        .bind(dados.ncm.as_str())
        .bind(&dados.unidade)
        .bind(preco(dados.preco_e4)?)
        .bind(dados.atividade_simples.codigo())
        .bind(agora())
        .bind(id)
        .execute(&mut *tx)
        .await?;
        auditar_em(
            &mut tx,
            "produto_editado",
            atual.empresa_id,
            &format!("produto {id} ({})", dados.codigo),
        )
        .await?;
        tx.commit().await?;
        self.produto(id).await
    }

    pub async fn desativar_produto(&self, id: i64) -> Resultado<()> {
        self.produto_ativo(id, false, "produto_desativado").await
    }

    pub async fn reativar_produto(&self, id: i64) -> Resultado<()> {
        self.produto_ativo(id, true, "produto_reativado").await
    }

    async fn produto_ativo(&self, id: i64, ativo: bool, acao: &str) -> Resultado<()> {
        let atual = self.produto(id).await?;
        let mut tx = self.transacao().await?;
        sqlx::query("UPDATE produto SET ativo = ?, atualizado_em = ? WHERE id = ?")
            .bind(ativo)
            .bind(agora())
            .bind(id)
            .execute(&mut *tx)
            .await?;
        auditar_em(&mut tx, acao, atual.empresa_id, &format!("produto {id}")).await?;
        tx.commit().await?;
        Ok(())
    }
}
