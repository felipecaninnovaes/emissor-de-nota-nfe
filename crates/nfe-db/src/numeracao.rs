//! Série e próximo número da NF-e por emitente e ambiente (spec 0003, R2; spec 0008, R2; ADR 0011).
//! O próximo número só sobe; a série só muda enquanto o emitente não tem nota gravada naquele
//! ambiente. A reserva do número na emissão fica em [`crate::notas`] (ADR 0009).

use serde::Serialize;
use sqlx::Row;

use crate::empresas::Ambiente;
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

impl Numeracao {
    /// Sem linha em `numeracao`: série 1, próximo número 1.
    pub const INICIAL: Numeracao = Numeracao {
        serie: 1,
        proximo_numero: 1,
    };
}

pub(crate) type Tx<'a> = sqlx::Transaction<'a, sqlx::Sqlite>;

/// Numeração do emitente no ambiente, dentro da transação. Emitente inexistente é erro.
pub(crate) async fn numeracao_em(tx: &mut Tx<'_>, empresa_id: i64, ambiente: Ambiente) -> Resultado<Numeracao> {
    sqlx::query("SELECT 1 FROM empresa WHERE id = ?")
        .bind(empresa_id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(ErroBanco::NaoEncontrado("empresa"))?;
    Ok(
        sqlx::query("SELECT serie, proximo_numero FROM numeracao WHERE empresa_id = ? AND ambiente = ?")
            .bind(empresa_id)
            .bind(ambiente.texto())
            .fetch_optional(&mut **tx)
            .await?
            .map(|r| Numeracao {
                serie: r.get(0),
                proximo_numero: r.get(1),
            })
            .unwrap_or(Numeracao::INICIAL),
    )
}

/// Grava a numeração do emitente no ambiente (cria a linha se faltar).
pub(crate) async fn gravar_numeracao(
    tx: &mut Tx<'_>,
    empresa_id: i64,
    ambiente: Ambiente,
    n: Numeracao,
) -> Resultado<()> {
    sqlx::query(
        "INSERT INTO numeracao (empresa_id, ambiente, serie, proximo_numero) VALUES (?, ?, ?, ?)
         ON CONFLICT (empresa_id, ambiente) DO UPDATE SET serie = excluded.serie,
             proximo_numero = excluded.proximo_numero",
    )
    .bind(empresa_id)
    .bind(ambiente.texto())
    .bind(n.serie)
    .bind(n.proximo_numero)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Confere uma numeração nova contra a atual do ambiente: faixas, número que só sobe e série fixa
/// depois da primeira nota naquele ambiente. Devolve a atual.
pub(crate) async fn conferir_numeracao(
    tx: &mut Tx<'_>,
    empresa_id: i64,
    ambiente: Ambiente,
    nova: Numeracao,
) -> Resultado<Numeracao> {
    if nova.serie > SERIE_MAXIMA {
        return Err(ErroBanco::Regra(format!("a série vai de 0 a {SERIE_MAXIMA}")));
    }
    if !(1..=NUMERO_MAXIMO).contains(&nova.proximo_numero) {
        return Err(ErroBanco::Regra("o próximo número vai de 1 a 999.999.999".into()));
    }
    let atual = numeracao_em(tx, empresa_id, ambiente).await?;
    if nova.proximo_numero < atual.proximo_numero {
        return Err(ErroBanco::Regra(format!(
            "o próximo número em {} só pode subir: o atual é {}",
            ambiente.nome(),
            atual.proximo_numero
        )));
    }
    if nova.serie != atual.serie && tem_nota(tx, empresa_id, ambiente).await? {
        return Err(ErroBanco::Regra(format!(
            "a série não pode mudar depois que o emitente tem nota gravada em {}",
            ambiente.nome()
        )));
    }
    Ok(atual)
}

impl Banco {
    /// Confere, sem gravar, se `nova` pode ser a numeração de `ambiente` (as regras de
    /// [`Banco::alterar_numeracao`]); devolve a atual. Para recusar antes de falar com a SEFAZ.
    pub async fn conferir_nova_numeracao(
        &self,
        empresa_id: i64,
        ambiente: Ambiente,
        nova: Numeracao,
    ) -> Resultado<Numeracao> {
        let mut tx = self.pool().begin().await?;
        let atual = conferir_numeracao(&mut tx, empresa_id, ambiente, nova).await?;
        tx.rollback().await?;
        Ok(atual)
    }

    pub async fn numeracao(&self, empresa_id: i64, ambiente: Ambiente) -> Resultado<Numeracao> {
        let mut tx = self.pool().begin().await?;
        let n = numeracao_em(&mut tx, empresa_id, ambiente).await?;
        tx.commit().await?;
        Ok(n)
    }

    /// Altera a série e o próximo número do ambiente. Recusa número menor que o atual, número ou
    /// série fora da faixa e troca de série com nota gravada naquele ambiente.
    pub async fn alterar_numeracao(
        &self,
        empresa_id: i64,
        ambiente: Ambiente,
        nova: Numeracao,
    ) -> Resultado<Numeracao> {
        let mut tx = self.transacao().await?;
        let atual = conferir_numeracao(&mut tx, empresa_id, ambiente, nova).await?;
        if nova == atual {
            return Ok(atual);
        }
        gravar_numeracao(&mut tx, empresa_id, ambiente, nova).await?;
        let detalhe = format!(
            "ambiente {}; série {} → {}; próximo número {} → {}",
            ambiente.texto(),
            atual.serie,
            nova.serie,
            atual.proximo_numero,
            nova.proximo_numero
        );
        auditar_em(&mut tx, "numeracao_alterada", empresa_id, &detalhe).await?;
        tx.commit().await?;
        Ok(nova)
    }
}

/// O emitente já tem alguma nota gravada no ambiente (em qualquer situação)?
async fn tem_nota(tx: &mut Tx<'_>, empresa_id: i64, ambiente: Ambiente) -> Resultado<bool> {
    Ok(
        sqlx::query("SELECT EXISTS (SELECT 1 FROM nota WHERE empresa_id = ? AND ambiente = ?)")
            .bind(empresa_id)
            .bind(ambiente.texto())
            .fetch_one(&mut **tx)
            .await?
            .get(0),
    )
}
