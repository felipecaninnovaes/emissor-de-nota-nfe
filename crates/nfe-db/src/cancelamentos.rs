//! Cancelamentos de NF-e (evento 110111) pedidos no app, só no banco cifrado (spec 0005, R4 a R8,
//! R10 e R11; ADR 0010).
//!
//! Cada pedido é um registro em `cancelamento`; a nota com um pedido `registrado` é lida como
//! [`Situacao::Cancelada`](crate::notas::Situacao::Cancelada), e `nota.situacao` nunca muda. Como
//! em `notas`, o banco não interpreta XML: quem cancela decide o desfecho e manda gravar.

use serde::Serialize;
use sqlx::Row;
use sqlx::sqlite::SqliteRow;

use crate::{Banco, ErroBanco, Resultado, agora, auditar_em};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SituacaoCancelamento {
    Enviando,
    Registrado,
    Rejeitado,
    Incerto,
}

impl SituacaoCancelamento {
    pub fn texto(self) -> &'static str {
        match self {
            Self::Enviando => "enviando",
            Self::Registrado => "registrado",
            Self::Rejeitado => "rejeitado",
            Self::Incerto => "incerto",
        }
    }

    pub(crate) fn de(s: &str) -> Resultado<Self> {
        Ok(match s {
            "enviando" => Self::Enviando,
            "registrado" => Self::Registrado,
            "rejeitado" => Self::Rejeitado,
            "incerto" => Self::Incerto,
            outro => return Err(ErroBanco::DadoInvalido(format!("situação do cancelamento {outro:?}"))),
        })
    }
}

/// Tipo de XML guardado de um pedido de cancelamento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoXmlCancelamento {
    /// Evento assinado, exatamente como foi enviado.
    Evento,
    /// `retEnvEvento`.
    EnvioRet,
    /// `retConsSitNFe` da consulta do cancelamento incerto.
    ConsultaRet,
    ProcEvento,
}

impl TipoXmlCancelamento {
    pub(crate) fn texto(self) -> &'static str {
        match self {
            Self::Evento => "evento",
            Self::EnvioRet => "envio-ret",
            Self::ConsultaRet => "consulta-ret",
            Self::ProcEvento => "procEventoNFe",
        }
    }
}

/// Desfecho de um envio ou de uma consulta do cancelamento, já interpretado por quem cancela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesfechoCancelamento {
    /// 135, 136 ou 155: a nota passa a ser lida como cancelada.
    Registrado {
        c_stat: u16,
        x_motivo: String,
        n_prot: String,
        dh_reg_evento: Option<String>,
        proc_evento: String,
    },
    /// Nada registrado: a nota continua autorizada e aceita outro pedido.
    Rejeitado {
        c_stat: Option<u16>,
        x_motivo: Option<String>,
        falha: Option<String>,
    },
    /// Sem certeza: só a consulta pela chave resolve.
    Incerto {
        c_stat: Option<u16>,
        x_motivo: Option<String>,
        falha: Option<String>,
    },
}

impl DesfechoCancelamento {
    pub fn situacao(&self) -> SituacaoCancelamento {
        match self {
            Self::Registrado { .. } => SituacaoCancelamento::Registrado,
            Self::Rejeitado { .. } => SituacaoCancelamento::Rejeitado,
            Self::Incerto { .. } => SituacaoCancelamento::Incerto,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cancelamento {
    pub id: i64,
    pub nota_id: i64,
    pub criado_em: String,
    pub n_seq_evento: u8,
    pub justificativa: String,
    pub situacao: SituacaoCancelamento,
    pub c_stat: Option<u16>,
    pub x_motivo: Option<String>,
    pub protocolo: Option<String>,
    pub dh_reg_evento: Option<String>,
    pub falha: Option<String>,
    pub atualizado_em: String,
}

const SELECT_CANCELAMENTO: &str = "SELECT id, nota_id, criado_em, n_seq_evento, justificativa, situacao, c_stat,
    x_motivo, protocolo, dh_reg_evento, falha, atualizado_em FROM cancelamento";

fn cancelamento_de(r: &SqliteRow) -> Resultado<Cancelamento> {
    Ok(Cancelamento {
        id: r.get(0),
        nota_id: r.get(1),
        criado_em: r.get(2),
        n_seq_evento: r.get(3),
        justificativa: r.get(4),
        situacao: SituacaoCancelamento::de(&r.get::<String, _>(5))?,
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
    cancelamento_id: i64,
    tipo: TipoXmlCancelamento,
    xml: &str,
) -> Resultado<()> {
    sqlx::query("INSERT INTO cancelamento_xml (cancelamento_id, tipo, xml, gravado_em) VALUES (?, ?, ?, ?)")
        .bind(cancelamento_id)
        .bind(tipo.texto())
        .bind(xml)
        .bind(agora())
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Ambiente, série, número e chave da nota, para a auditoria.
fn identificacao(r: &SqliteRow) -> String {
    format!(
        "ambiente {}, série {}, número {}, chave {}",
        r.get::<String, _>("ambiente"),
        r.get::<i64, _>("serie"),
        r.get::<i64, _>("numero"),
        r.get::<String, _>("chave")
    )
}

impl Banco {
    /// Grava o pedido em `enviando` com o evento assinado, antes do envio (R4). Recusa se a nota não
    /// está autorizada ou já tem um pedido vivo (enviando, incerto ou registrado). Devolve o id.
    pub async fn registrar_pedido_cancelamento(
        &self,
        nota_id: i64,
        justificativa: &str,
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
            return Err(ErroBanco::Regra("só a nota autorizada pode ser cancelada".into()));
        }
        let vivo: Option<String> =
            sqlx::query_scalar("SELECT situacao FROM cancelamento WHERE nota_id = ? AND situacao <> 'rejeitado'")
                .bind(nota_id)
                .fetch_optional(&mut *tx)
                .await?;
        if let Some(vivo) = vivo {
            return Err(ErroBanco::Regra(if vivo == "registrado" {
                "a nota já está cancelada".into()
            } else {
                "a nota já tem um pedido de cancelamento sem resposta: use \"Consultar na SEFAZ\"".into()
            }));
        }
        // Spec 0006, R7: um evento pendente por nota.
        if crate::cartas_correcao::tem_carta_pendente(&mut tx, nota_id).await? {
            return Err(ErroBanco::Regra(
                "a nota tem uma carta de correção sem resposta: use \"Consultar na SEFAZ\" antes de cancelar".into(),
            ));
        }
        let agora = agora();
        let id: i64 = sqlx::query(
            "INSERT INTO cancelamento (nota_id, criado_em, n_seq_evento, justificativa, situacao, atualizado_em)
             VALUES (?, ?, 1, ?, 'enviando', ?) RETURNING id",
        )
        .bind(nota_id)
        .bind(&agora)
        .bind(justificativa)
        .bind(&agora)
        .fetch_one(&mut *tx)
        .await?
        .get(0);
        inserir_xml(&mut tx, id, TipoXmlCancelamento::Evento, evento_assinado).await?;
        tx.commit().await?;
        Ok(id)
    }

    /// Grava os retornos e o desfecho do pedido, com a auditoria (`acao` é
    /// `nfe_cancelamento_enviado` ou `nfe_cancelamento_consultado`), numa transação só. Só o pedido
    /// em `enviando` ou `incerto` recebe desfecho.
    pub async fn registrar_desfecho_cancelamento(
        &self,
        id: i64,
        retornos: &[(TipoXmlCancelamento, &str)],
        desfecho: &DesfechoCancelamento,
        acao: &str,
    ) -> Resultado<Cancelamento> {
        let mut tx = self.transacao().await?;
        let r = sqlx::query(
            "SELECT c.situacao, n.empresa_id, n.serie, n.numero, n.ambiente, n.chave
             FROM cancelamento c JOIN nota n ON n.id = c.nota_id WHERE c.id = ?",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(ErroBanco::NaoEncontrado("cancelamento"))?;
        let atual = SituacaoCancelamento::de(&r.get::<String, _>(0))?;
        if !matches!(atual, SituacaoCancelamento::Enviando | SituacaoCancelamento::Incerto) {
            return Err(ErroBanco::Regra(format!(
                "o pedido de cancelamento já está {}",
                atual.texto()
            )));
        }
        for (tipo, xml) in retornos {
            inserir_xml(&mut tx, id, *tipo, xml).await?;
        }
        let (c_stat, x_motivo, protocolo, dh_reg_evento, falha) = match desfecho {
            DesfechoCancelamento::Registrado {
                c_stat,
                x_motivo,
                n_prot,
                dh_reg_evento,
                proc_evento,
            } => {
                inserir_xml(&mut tx, id, TipoXmlCancelamento::ProcEvento, proc_evento).await?;
                (
                    Some(*c_stat),
                    Some(x_motivo.clone()),
                    Some(n_prot.clone()),
                    dh_reg_evento.clone(),
                    None,
                )
            }
            DesfechoCancelamento::Rejeitado {
                c_stat,
                x_motivo,
                falha,
            }
            | DesfechoCancelamento::Incerto {
                c_stat,
                x_motivo,
                falha,
            } => (*c_stat, x_motivo.clone(), None, None, falha.clone()),
        };
        sqlx::query(
            "UPDATE cancelamento SET situacao = ?, c_stat = ?, x_motivo = ?, protocolo = ?, dh_reg_evento = ?,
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
        self.cancelamento(id).await
    }

    pub async fn cancelamento(&self, id: i64) -> Resultado<Cancelamento> {
        let r = sqlx::query(&format!("{SELECT_CANCELAMENTO} WHERE id = ?"))
            .bind(id)
            .fetch_optional(self.pool())
            .await?
            .ok_or(ErroBanco::NaoEncontrado("cancelamento"))?;
        cancelamento_de(&r)
    }

    /// Histórico de pedidos de cancelamento da nota, do primeiro para o último (R8).
    pub async fn cancelamentos(&self, nota_id: i64) -> Resultado<Vec<Cancelamento>> {
        sqlx::query(&format!("{SELECT_CANCELAMENTO} WHERE nota_id = ? ORDER BY id"))
            .bind(nota_id)
            .fetch_all(self.pool())
            .await?
            .iter()
            .map(cancelamento_de)
            .collect()
    }

    /// Pedido em `enviando` ou `incerto` da nota, se houver.
    pub async fn cancelamento_pendente(&self, nota_id: i64) -> Resultado<Option<Cancelamento>> {
        sqlx::query(&format!(
            "{SELECT_CANCELAMENTO} WHERE nota_id = ? AND situacao IN ('enviando', 'incerto')"
        ))
        .bind(nota_id)
        .fetch_optional(self.pool())
        .await?
        .as_ref()
        .map(cancelamento_de)
        .transpose()
    }

    /// Pedido `registrado` da nota, se houver (a nota cancelada).
    pub async fn cancelamento_registrado(&self, nota_id: i64) -> Resultado<Option<Cancelamento>> {
        sqlx::query(&format!(
            "{SELECT_CANCELAMENTO} WHERE nota_id = ? AND situacao = 'registrado'"
        ))
        .bind(nota_id)
        .fetch_optional(self.pool())
        .await?
        .as_ref()
        .map(cancelamento_de)
        .transpose()
    }

    /// Último XML de um tipo guardado para o pedido.
    pub async fn xml_do_cancelamento(&self, id: i64, tipo: TipoXmlCancelamento) -> Resultado<Option<String>> {
        Ok(sqlx::query(
            "SELECT xml FROM cancelamento_xml WHERE cancelamento_id = ? AND tipo = ? ORDER BY id DESC LIMIT 1",
        )
        .bind(id)
        .bind(tipo.texto())
        .fetch_optional(self.pool())
        .await?
        .map(|r| r.get(0)))
    }

    /// Pedidos que ficaram em `enviando` (o app fechou durante o envio) viram incertos (R10).
    /// Chamar só na abertura do cofre. Devolve quantos mudaram.
    pub async fn marcar_cancelamentos_interrompidos(&self) -> Resultado<u64> {
        let mut tx = self.transacao().await?;
        let interrompidos = sqlx::query(
            "SELECT c.id, n.empresa_id, n.serie, n.numero, n.ambiente, n.chave
             FROM cancelamento c JOIN nota n ON n.id = c.nota_id WHERE c.situacao = 'enviando'",
        )
        .fetch_all(&mut *tx)
        .await?;
        for r in &interrompidos {
            sqlx::query(
                "UPDATE cancelamento SET situacao = 'incerto',
                     x_motivo = 'envio interrompido: o app fechou durante o envio', atualizado_em = ?
                 WHERE id = ?",
            )
            .bind(agora())
            .bind(r.get::<i64, _>(0))
            .execute(&mut *tx)
            .await?;
            auditar_em(&mut tx, "nfe_cancelamento_interrompido", r.get(1), &identificacao(r)).await?;
        }
        tx.commit().await?;
        Ok(interrompidos.len() as u64)
    }
}
