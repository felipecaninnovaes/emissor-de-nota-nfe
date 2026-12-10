//! Troca do ambiente do emitente (spec 0008, R3 a R5, R12; ADR 0011): ativar a Produção e voltar
//! para Homologação. A troca e a numeração de Produção vão numa transação com a auditoria, e são
//! recusadas enquanto o emitente tem envio sem resposta, em qualquer ambiente.

use sqlx::Row;

use crate::empresas::{Ambiente, ambiente_do_emitente};
use crate::numeracao::{Numeracao, Tx, conferir_numeracao, gravar_numeracao};
use crate::{Banco, ErroBanco, Resultado, auditar_em};

/// Motivo de o emitente ter um envio sem resposta: nota em envio ou incerta, ou cancelamento ou
/// carta de correção em envio ou incertos, em qualquer ambiente.
async fn envio_sem_resposta_em(tx: &mut Tx<'_>, empresa_id: i64) -> Resultado<Option<String>> {
    let nota = sqlx::query(
        "SELECT ambiente, serie, numero FROM nota
         WHERE empresa_id = ? AND situacao IN ('enviando', 'incerta') ORDER BY id LIMIT 1",
    )
    .bind(empresa_id)
    .fetch_optional(&mut **tx)
    .await?;
    if let Some(r) = nota {
        return Ok(Some(format!(
            "a nota série {}, número {} ({}) está sem resposta da SEFAZ; consulte-a antes",
            r.get::<i64, _>(1),
            r.get::<i64, _>(2),
            nome_do_ambiente(&r.get::<String, _>(0))
        )));
    }
    for (tabela, evento) in [
        ("cancelamento", "o cancelamento"),
        ("carta_correcao", "a carta de correção"),
    ] {
        let pendente = sqlx::query(&format!(
            "SELECT n.ambiente, n.serie, n.numero FROM {tabela} e JOIN nota n ON n.id = e.nota_id
             WHERE n.empresa_id = ? AND e.situacao IN ('enviando', 'incerto') ORDER BY e.id LIMIT 1"
        ))
        .bind(empresa_id)
        .fetch_optional(&mut **tx)
        .await?;
        if let Some(r) = pendente {
            return Ok(Some(format!(
                "{evento} da nota série {}, número {} ({}) está sem resposta da SEFAZ; consulte-o antes",
                r.get::<i64, _>(1),
                r.get::<i64, _>(2),
                nome_do_ambiente(&r.get::<String, _>(0))
            )));
        }
    }
    Ok(None)
}

fn nome_do_ambiente(texto: &str) -> &'static str {
    Ambiente::de(texto).map_or("ambiente desconhecido", Ambiente::nome)
}

impl Banco {
    /// Motivo de o emitente não poder trocar de ambiente agora (R4), se houver.
    pub async fn envio_sem_resposta(&self, empresa_id: i64) -> Resultado<Option<String>> {
        let mut tx = self.pool().begin().await?;
        let motivo = envio_sem_resposta_em(&mut tx, empresa_id).await?;
        tx.commit().await?;
        Ok(motivo)
    }

    /// Passa o emitente para Produção com a numeração de Produção dada, depois do status 107
    /// (R3, R4, R12). Confere de novo, na transação, o ambiente, o envio sem resposta e a numeração.
    pub async fn ativar_producao(&self, empresa_id: i64, numeracao: Numeracao, c_stat: u16) -> Resultado<()> {
        let mut tx = self.transacao().await?;
        if ambiente_do_emitente(&mut tx, empresa_id).await? == Ambiente::Producao {
            return Err(ErroBanco::Regra("o emitente já está em Produção".into()));
        }
        if let Some(motivo) = envio_sem_resposta_em(&mut tx, empresa_id).await? {
            return Err(ErroBanco::Regra(motivo));
        }
        conferir_numeracao(&mut tx, empresa_id, Ambiente::Producao, numeracao).await?;
        gravar_numeracao(&mut tx, empresa_id, Ambiente::Producao, numeracao).await?;
        trocar(&mut tx, empresa_id, Ambiente::Producao).await?;
        let detalhe = format!(
            "série {}, próximo número {}, status cStat {c_stat}",
            numeracao.serie, numeracao.proximo_numero
        );
        auditar_em(&mut tx, "producao_ativada", empresa_id, &detalhe).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Volta o emitente para Homologação (R5). A numeração de cada ambiente fica como está.
    pub async fn voltar_homologacao(&self, empresa_id: i64) -> Resultado<()> {
        let mut tx = self.transacao().await?;
        if ambiente_do_emitente(&mut tx, empresa_id).await? == Ambiente::Homologacao {
            return Err(ErroBanco::Regra("o emitente já está em Homologação".into()));
        }
        if let Some(motivo) = envio_sem_resposta_em(&mut tx, empresa_id).await? {
            return Err(ErroBanco::Regra(motivo));
        }
        trocar(&mut tx, empresa_id, Ambiente::Homologacao).await?;
        auditar_em(
            &mut tx,
            "homologacao_retomada",
            empresa_id,
            "de Produção para Homologação",
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Registra a recusa de uma ativação de Produção, com o motivo (R12). O motivo nunca leva o
    /// CNPJ digitado na confirmação.
    pub async fn auditar_recusa_producao(&self, empresa_id: i64, motivo: &str) -> Resultado<()> {
        self.auditar("producao_recusada", Some(empresa_id), Some(motivo)).await
    }
}

async fn trocar(tx: &mut Tx<'_>, empresa_id: i64, ambiente: Ambiente) -> Resultado<()> {
    sqlx::query("UPDATE empresa SET ambiente = ? WHERE id = ?")
        .bind(ambiente.texto())
        .bind(empresa_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
