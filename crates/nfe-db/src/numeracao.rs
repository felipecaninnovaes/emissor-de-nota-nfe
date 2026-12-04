//! Série e próximo número da NF-e por emitente (spec 0003, R2). O próximo número só sobe; a série
//! só muda enquanto o emitente não tem nota gravada. A reserva do número na emissão fica em
//! [`crate::notas`] (ADR 0009).

use serde::Serialize;
use sqlx::Row;

use crate::{Banco, ErroBanco, Resultado, auditar_em};

/// Maior série da emissão normal (890 a 999 são de contingência e uso da SEFAZ).
pub const SERIE_MAXIMA: u16 = 889;
pub const NUMERO_MAXIMO: u32 = 999_999_999;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Numeracao {
    pub serie: u16,
    pub proximo_numero: u32,
}

impl Banco {
    pub async fn numeracao(&self, empresa_id: i64) -> Resultado<Numeracao> {
        let r = sqlx::query("SELECT serie, proximo_numero FROM empresa WHERE id = ?")
            .bind(empresa_id)
            .fetch_optional(self.pool())
            .await?
            .ok_or(ErroBanco::NaoEncontrado("empresa"))?;
        Ok(Numeracao {
            serie: r.get(0),
            proximo_numero: r.get(1),
        })
    }

    /// Altera a série e o próximo número. Recusa número menor que o atual, número ou série fora da
    /// faixa e troca de série com nota gravada.
    pub async fn alterar_numeracao(&self, empresa_id: i64, nova: Numeracao) -> Resultado<Numeracao> {
        if nova.serie > SERIE_MAXIMA {
            return Err(ErroBanco::Regra(format!("a série vai de 0 a {SERIE_MAXIMA}")));
        }
        if !(1..=NUMERO_MAXIMO).contains(&nova.proximo_numero) {
            return Err(ErroBanco::Regra("o próximo número vai de 1 a 999.999.999".into()));
        }
        let mut tx = self.transacao().await?;
        let r = sqlx::query("SELECT serie, proximo_numero FROM empresa WHERE id = ?")
            .bind(empresa_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(ErroBanco::NaoEncontrado("empresa"))?;
        let atual = Numeracao {
            serie: r.get(0),
            proximo_numero: r.get(1),
        };
        if nova == atual {
            return Ok(atual);
        }
        if nova.proximo_numero < atual.proximo_numero {
            return Err(ErroBanco::Regra(format!(
                "o próximo número só pode subir: o atual é {}",
                atual.proximo_numero
            )));
        }
        if nova.serie != atual.serie && tem_nota(&mut tx, empresa_id).await? {
            return Err(ErroBanco::Regra(
                "a série não pode mudar depois que o emitente tem nota gravada".into(),
            ));
        }
        sqlx::query("UPDATE empresa SET serie = ?, proximo_numero = ? WHERE id = ?")
            .bind(nova.serie)
            .bind(nova.proximo_numero)
            .bind(empresa_id)
            .execute(&mut *tx)
            .await?;
        let detalhe = format!(
            "série {} → {}; próximo número {} → {}",
            atual.serie, nova.serie, atual.proximo_numero, nova.proximo_numero
        );
        auditar_em(&mut tx, "numeracao_alterada", empresa_id, &detalhe).await?;
        tx.commit().await?;
        Ok(nova)
    }
}

/// O emitente já tem alguma nota gravada (em qualquer situação)?
async fn tem_nota(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>, empresa_id: i64) -> Resultado<bool> {
    let tem = sqlx::query("SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'nota')")
        .fetch_one(&mut **tx)
        .await?
        .get::<bool, _>(0);
    if !tem {
        return Ok(false);
    }
    Ok(sqlx::query("SELECT EXISTS (SELECT 1 FROM nota WHERE empresa_id = ?)")
        .bind(empresa_id)
        .fetch_one(&mut **tx)
        .await?
        .get(0))
}
