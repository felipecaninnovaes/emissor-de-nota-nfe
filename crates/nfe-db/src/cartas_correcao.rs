//! Cartas de correção (CC-e, evento 110110) pedidas no app, só no banco cifrado (spec 0006, R3 a
//! R8, R10 e R11).
//!
//! Cada pedido é um registro em `carta_correcao`, no molde do cancelamento (ADR 0010). Uma nota
//! tem até 20 cartas registradas; o `nSeqEvento` de um pedido novo é o número de registradas + 1, e
//! o rejeitado não conta. A situação da nota não muda. Como em `notas`, o banco não interpreta XML:
//! quem corrige decide o desfecho e manda gravar.
//!
//! A situação, o tipo de XML e o desfecho são os mesmos do cancelamento.

use serde::Serialize;
use sqlx::Row;
use sqlx::sqlite::SqliteRow;

pub use crate::cancelamentos::{
    DesfechoCancelamento as DesfechoCartaCorrecao, SituacaoCancelamento as SituacaoCartaCorrecao,
    TipoXmlCancelamento as TipoXmlCartaCorrecao,
};
use crate::{Banco, ErroBanco, Resultado, agora, auditar_em};

/// Limite de cartas de correção registradas por nota (`nSeqEvento` 1 a 20).
pub const MAXIMO_CARTAS: u8 = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CartaCorrecao {
    pub id: i64,
    pub nota_id: i64,
    pub criado_em: String,
    pub n_seq_evento: u8,
    pub correcao: String,
    pub situacao: SituacaoCartaCorrecao,
    pub c_stat: Option<u16>,
    pub x_motivo: Option<String>,
    pub protocolo: Option<String>,
    pub dh_reg_evento: Option<String>,
    pub falha: Option<String>,
    pub atualizado_em: String,
}

const SELECT_CARTA: &str = "SELECT id, nota_id, criado_em, n_seq_evento, correcao, situacao, c_stat,
    x_motivo, protocolo, dh_reg_evento, falha, atualizado_em FROM carta_correcao";

fn carta_de(r: &SqliteRow) -> Resultado<CartaCorrecao> {
    Ok(CartaCorrecao {
        id: r.get(0),
        nota_id: r.get(1),
        criado_em: r.get(2),
        n_seq_evento: r.get(3),
        correcao: r.get(4),
        situacao: SituacaoCartaCorrecao::de(&r.get::<String, _>(5))?,
        c_stat: r.get(6),
        x_motivo: r.get(7),
        protocolo: r.get(8),
        dh_reg_evento: r.get(9),
        falha: r.get(10),
        atualizado_em: r.get(11),
    })
}

async fn inserir_xml(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    carta_id: i64,
    tipo: TipoXmlCartaCorrecao,
    xml: &str,
) -> Resultado<()> {
    sqlx::query("INSERT INTO carta_correcao_xml (carta_correcao_id, tipo, xml, gravado_em) VALUES (?, ?, ?, ?)")
        .bind(carta_id)
        .bind(tipo.texto())
        .bind(xml)
        .bind(agora())
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Ambiente, série, número, chave e sequência, para a auditoria. Nunca a correção.
fn identificacao(r: &SqliteRow) -> String {
    format!(
        "ambiente {}, série {}, número {}, chave {}, nSeqEvento {}",
        r.get::<String, _>("ambiente"),
        r.get::<i64, _>("serie"),
        r.get::<i64, _>("numero"),
        r.get::<String, _>("chave"),
        r.get::<i64, _>("n_seq_evento")
    )
}

/// A nota tem uma carta de correção em `enviando` ou `incerto` (R7: o cancelamento espera).
pub(crate) async fn tem_carta_pendente(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>, nota_id: i64) -> Resultado<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM carta_correcao WHERE nota_id = ? AND situacao IN ('enviando', 'incerto'))",
    )
    .bind(nota_id)
    .fetch_one(&mut **tx)
    .await?)
}

impl Banco {
    /// Grava o pedido em `enviando` com o evento assinado, antes do envio (R4). Recusa, na mesma
    /// transação, se a nota não está autorizada, se tem cancelamento registrado ou pendente, se já
    /// tem uma carta pendente, se já tem 20 registradas ou se `n_seq_evento` não é registradas + 1.
    /// Devolve o id.
    pub async fn registrar_pedido_carta_correcao(
        &self,
        nota_id: i64,
        correcao: &str,
        n_seq_evento: u8,
        evento_assinado: &str,
    ) -> Resultado<i64> {
        let mut tx = self.transacao().await?;
        let situacao: String = sqlx::query("SELECT situacao FROM nota WHERE id = ?")
            .bind(nota_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(ErroBanco::NaoEncontrado("nota"))?
            .get(0);
        if situacao != "autorizada" {
            return Err(ErroBanco::Regra("só a nota autorizada aceita carta de correção".into()));
        }
        let cancelamento: Option<String> =
            sqlx::query_scalar("SELECT situacao FROM cancelamento WHERE nota_id = ? AND situacao <> 'rejeitado'")
                .bind(nota_id)
                .fetch_optional(&mut *tx)
                .await?;
        if let Some(c) = cancelamento {
            return Err(ErroBanco::Regra(if c == "registrado" {
                "a nota está cancelada e não aceita carta de correção".into()
            } else {
                "a nota tem um pedido de cancelamento sem resposta: use \"Consultar na SEFAZ\"".into()
            }));
        }
        if tem_carta_pendente(&mut tx, nota_id).await? {
            return Err(ErroBanco::Regra(
                "a nota já tem uma carta de correção sem resposta: use \"Consultar na SEFAZ\"".into(),
            ));
        }
        let registradas: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM carta_correcao WHERE nota_id = ? AND situacao = 'registrado'")
                .bind(nota_id)
                .fetch_one(&mut *tx)
                .await?;
        if registradas >= i64::from(MAXIMO_CARTAS) {
            return Err(ErroBanco::Regra(format!(
                "a nota já tem {MAXIMO_CARTAS} cartas de correção registradas, o limite do leiaute"
            )));
        }
        if i64::from(n_seq_evento) != registradas + 1 {
            return Err(ErroBanco::Regra(format!(
                "sequência {n_seq_evento} fora de ordem: a próxima carta de correção é a {}",
                registradas + 1
            )));
        }
        let agora = agora();
        let id: i64 = sqlx::query(
            "INSERT INTO carta_correcao (nota_id, criado_em, n_seq_evento, correcao, situacao, atualizado_em)
             VALUES (?, ?, ?, ?, 'enviando', ?) RETURNING id",
        )
        .bind(nota_id)
        .bind(&agora)
        .bind(n_seq_evento)
        .bind(correcao)
        .bind(&agora)
        .fetch_one(&mut *tx)
        .await?
        .get(0);
        inserir_xml(&mut tx, id, TipoXmlCartaCorrecao::Evento, evento_assinado).await?;
        tx.commit().await?;
        Ok(id)
    }

    /// Grava os retornos e o desfecho do pedido, com a auditoria (`acao` é
    /// `nfe_carta_correcao_enviada` ou `nfe_carta_correcao_consultada`), numa transação só. Só o
    /// pedido em `enviando` ou `incerto` recebe desfecho.
    pub async fn registrar_desfecho_carta_correcao(
        &self,
        id: i64,
        retornos: &[(TipoXmlCartaCorrecao, &str)],
        desfecho: &DesfechoCartaCorrecao,
        acao: &str,
    ) -> Resultado<CartaCorrecao> {
        let mut tx = self.transacao().await?;
        let r = sqlx::query(
            "SELECT c.situacao, n.empresa_id, n.serie, n.numero, n.ambiente, n.chave, c.n_seq_evento
             FROM carta_correcao c JOIN nota n ON n.id = c.nota_id WHERE c.id = ?",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(ErroBanco::NaoEncontrado("carta de correção"))?;
        let atual = SituacaoCartaCorrecao::de(&r.get::<String, _>(0))?;
        if !matches!(atual, SituacaoCartaCorrecao::Enviando | SituacaoCartaCorrecao::Incerto) {
            return Err(ErroBanco::Regra(format!(
                "o pedido de carta de correção já está {}",
                atual.texto()
            )));
        }
        for (tipo, xml) in retornos {
            inserir_xml(&mut tx, id, *tipo, xml).await?;
        }
        let (c_stat, x_motivo, protocolo, dh_reg_evento, falha) = match desfecho {
            DesfechoCartaCorrecao::Registrado {
                c_stat,
                x_motivo,
                n_prot,
                dh_reg_evento,
                proc_evento,
            } => {
                inserir_xml(&mut tx, id, TipoXmlCartaCorrecao::ProcEvento, proc_evento).await?;
                (
                    Some(*c_stat),
                    Some(x_motivo.clone()),
                    Some(n_prot.clone()),
                    dh_reg_evento.clone(),
                    None,
                )
            }
            DesfechoCartaCorrecao::Rejeitado {
                c_stat,
                x_motivo,
                falha,
            }
            | DesfechoCartaCorrecao::Incerto {
                c_stat,
                x_motivo,
                falha,
            } => (*c_stat, x_motivo.clone(), None, None, falha.clone()),
        };
        sqlx::query(
            "UPDATE carta_correcao SET situacao = ?, c_stat = ?, x_motivo = ?, protocolo = ?, dh_reg_evento = ?,
                 falha = ?, atualizado_em = ?
             WHERE id = ?",
        )
        .bind(desfecho.situacao().texto())
        .bind(c_stat)
        .bind(&x_motivo)
        .bind(&protocolo)
        .bind(&dh_reg_evento)
        .bind(&falha)
        .bind(agora())
        .bind(id)
        .execute(&mut *tx)
        .await?;
        let resultado = match (c_stat, &falha) {
            (Some(c), _) => format!("cStat {c}"),
            (None, Some(f)) => format!("falha: {f}"),
            (None, None) => "sem retorno".into(),
        };
        let detalhe = format!("{}, {resultado}, {}", identificacao(&r), desfecho.situacao().texto());
        auditar_em(&mut tx, acao, r.get(1), &detalhe).await?;
        tx.commit().await?;
        self.carta_correcao(id).await
    }

    pub async fn carta_correcao(&self, id: i64) -> Resultado<CartaCorrecao> {
        let r = sqlx::query(&format!("{SELECT_CARTA} WHERE id = ?"))
            .bind(id)
            .fetch_optional(self.pool())
            .await?
            .ok_or(ErroBanco::NaoEncontrado("carta de correção"))?;
        carta_de(&r)
    }

    /// Histórico de pedidos de carta de correção da nota, do primeiro para o último (R8).
    pub async fn cartas_correcao(&self, nota_id: i64) -> Resultado<Vec<CartaCorrecao>> {
        sqlx::query(&format!("{SELECT_CARTA} WHERE nota_id = ? ORDER BY id"))
            .bind(nota_id)
            .fetch_all(self.pool())
            .await?
            .iter()
            .map(carta_de)
            .collect()
    }

    /// Pedido em `enviando` ou `incerto` da nota, se houver.
    pub async fn carta_correcao_pendente(&self, nota_id: i64) -> Resultado<Option<CartaCorrecao>> {
        sqlx::query(&format!(
            "{SELECT_CARTA} WHERE nota_id = ? AND situacao IN ('enviando', 'incerto')"
        ))
        .bind(nota_id)
        .fetch_optional(self.pool())
        .await?
        .as_ref()
        .map(carta_de)
        .transpose()
    }

    /// Cartas `registradas` da nota, em ordem de `nSeqEvento`.
    pub async fn cartas_correcao_registradas(&self, nota_id: i64) -> Resultado<Vec<CartaCorrecao>> {
        sqlx::query(&format!(
            "{SELECT_CARTA} WHERE nota_id = ? AND situacao = 'registrado' ORDER BY n_seq_evento"
        ))
        .bind(nota_id)
        .fetch_all(self.pool())
        .await?
        .iter()
        .map(carta_de)
        .collect()
    }

    /// Último XML de um tipo guardado para o pedido.
    pub async fn xml_da_carta_correcao(&self, id: i64, tipo: TipoXmlCartaCorrecao) -> Resultado<Option<String>> {
        Ok(sqlx::query(
            "SELECT xml FROM carta_correcao_xml WHERE carta_correcao_id = ? AND tipo = ? ORDER BY id DESC LIMIT 1",
        )
        .bind(id)
        .bind(tipo.texto())
        .fetch_optional(self.pool())
        .await?
        .map(|r| r.get(0)))
    }

    /// Pedidos que ficaram em `enviando` (o app fechou durante o envio) viram incertos (R10).
    /// Chamar só na abertura do cofre. Devolve quantos mudaram.
    pub async fn marcar_cartas_correcao_interrompidas(&self) -> Resultado<u64> {
        let mut tx = self.transacao().await?;
        let interrompidas = sqlx::query(
            "SELECT c.id, n.empresa_id, n.serie, n.numero, n.ambiente, n.chave, c.n_seq_evento
             FROM carta_correcao c JOIN nota n ON n.id = c.nota_id WHERE c.situacao = 'enviando'",
        )
        .fetch_all(&mut *tx)
        .await?;
        for r in &interrompidas {
            sqlx::query(
                "UPDATE carta_correcao SET situacao = 'incerto',
                     x_motivo = 'envio interrompido: o app fechou durante o envio', atualizado_em = ?
                 WHERE id = ?",
            )
            .bind(agora())
            .bind(r.get::<i64, _>(0))
            .execute(&mut *tx)
            .await?;
            auditar_em(&mut tx, "nfe_carta_correcao_interrompida", r.get(1), &identificacao(r)).await?;
        }
        tx.commit().await?;
        Ok(interrompidas.len() as u64)
    }
}
