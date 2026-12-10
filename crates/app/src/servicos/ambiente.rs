//! Troca do ambiente do emitente (spec 0008, R3 a R5, R12): ativar a Produção, depois da
//! confirmação pelo CNPJ, das pré-condições e de um status 107 da SEFAZ-SP de Produção, e voltar
//! para Homologação. Toda recusa da ativação vai para a auditoria com o motivo, nunca com o CNPJ
//! digitado.

use chrono::{DateTime, Utc};
use serde::Serialize;

use nfe_cert::CertificadoA1;
use nfe_core::{Ambiente, Uf};
use nfe_db::Banco;
use nfe_db::empresas::Empresa;
use nfe_db::numeracao::Numeracao;
use nfe_sefaz::{Sefaz, Servico};
use nfe_xml::{ler_status, pedido_status};

use super::cancelamento::certificado_valido;
use super::status::tipo_da_falha;
use crate::estado::EmAndamento;
use crate::{Estado, R, texto};

/// O que o diálogo "Ativar Produção" mostra (R3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparoAtivacao {
    pub razao_social: String,
    /// CNPJ com pontuação, para o usuário conferir o que vai digitar.
    pub cnpj: String,
    /// A numeração de Produção guardada (de uma ativação anterior) ou série 1, número 1 (CA8).
    pub numeracao: Numeracao,
    /// Envio sem resposta que impede a troca agora (R4), se houver.
    pub pendencia: Option<String>,
}

/// Dados do diálogo de ativação, sem gravar nada.
pub async fn preparar_ativacao(estado: &Estado, empresa_id: i64) -> R<PreparoAtivacao> {
    let banco = &estado.sessao()?.banco;
    let empresa = banco.empresa(empresa_id).await.map_err(texto)?;
    if empresa.ambiente == Ambiente::Producao {
        return Err("o emitente já está em Produção".into());
    }
    Ok(PreparoAtivacao {
        razao_social: empresa.razao_social,
        cnpj: empresa.cnpj.to_string(),
        numeracao: banco.numeracao(empresa_id, Ambiente::Producao).await.map_err(texto)?,
        pendencia: banco.envio_sem_resposta(empresa_id).await.map_err(texto)?,
    })
}

/// O CNPJ digitado confere com o cadastrado: só letras e números contam, sem diferenciar
/// maiúsculas de minúsculas (CNPJ alfanumérico).
fn cnpj_confere(digitado: &str, cadastrado: &str) -> bool {
    let normalizado: String = digitado
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    !normalizado.is_empty() && normalizado == cadastrado
}

/// Registra a recusa na auditoria e no log e devolve a mensagem para o usuário.
async fn recusar(banco: &Banco, empresa_id: i64, motivo: &str, mensagem: String) -> String {
    if let Err(e) = banco.auditar_recusa_producao(empresa_id, motivo).await {
        return texto(e);
    }
    tracing::warn!(
        empresa_id,
        ambiente = "producao",
        motivo,
        "ativação da Produção recusada"
    );
    mensagem
}

/// Ativa a Produção com a numeração dada (R3, R4). `cnpj_digitado` é a confirmação do diálogo e
/// `cliente` monta o acesso à SEFAZ do ambiente pedido (nos testes, uma simulada).
pub async fn ativar_producao<S, F>(
    estado: &Estado,
    empresa_id: i64,
    cnpj_digitado: &str,
    numeracao: Numeracao,
    cliente: F,
) -> R<Empresa>
where
    S: Sefaz,
    F: FnOnce(&CertificadoA1, Ambiente) -> R<S>,
{
    ativar_producao_em(estado, empresa_id, cnpj_digitado, numeracao, Utc::now(), cliente).await
}

/// Como [`ativar_producao`], com a data que decide se o certificado está vencido.
pub async fn ativar_producao_em<S, F>(
    estado: &Estado,
    empresa_id: i64,
    cnpj_digitado: &str,
    numeracao: Numeracao,
    agora: DateTime<Utc>,
    cliente: F,
) -> R<Empresa>
where
    S: Sefaz,
    F: FnOnce(&CertificadoA1, Ambiente) -> R<S>,
{
    let sessao = estado.sessao()?;
    // Antes do primeiro `await`: nenhuma emissão, consulta ou evento corre durante a troca.
    let _em_andamento = EmAndamento::marcar(estado, empresa_id)?;
    let banco = &sessao.banco;
    let empresa = banco.empresa(empresa_id).await.map_err(texto)?;
    if empresa.ambiente == Ambiente::Producao {
        return Err("o emitente já está em Produção".into());
    }
    if !cnpj_confere(cnpj_digitado, empresa.cnpj.as_str()) {
        return Err(recusar(
            banco,
            empresa_id,
            "CNPJ de confirmação não confere",
            "o CNPJ digitado não confere com o do emitente; a Produção não foi ativada".into(),
        )
        .await);
    }
    if let Err(e) = banco
        .conferir_nova_numeracao(empresa_id, Ambiente::Producao, numeracao)
        .await
    {
        let motivo = format!("numeração de Produção recusada: {e}");
        return Err(recusar(banco, empresa_id, &motivo, motivo.clone()).await);
    }
    if let Some(pendencia) = banco.envio_sem_resposta(empresa_id).await.map_err(texto)? {
        return Err(recusar(banco, empresa_id, &pendencia, pendencia.clone()).await);
    }
    if banco.responsavel_tecnico().await.map_err(texto)?.is_none() {
        let motivo = "responsável técnico não cadastrado";
        return Err(recusar(
            banco,
            empresa_id,
            motivo,
            "configure o responsável técnico antes de ativar a Produção".into(),
        )
        .await);
    }
    let certificado = match certificado_valido(&sessao, empresa_id, agora).await {
        Ok(c) => c,
        Err(e) => return Err(recusar(banco, empresa_id, &e, e.clone()).await),
    };
    let sefaz = match cliente(&certificado, Ambiente::Producao) {
        Ok(s) => s,
        Err(e) => {
            return Err(recusar(banco, empresa_id, "cliente da SEFAZ de Produção não montado", e).await);
        }
    };
    let pedido = pedido_status(Ambiente::Producao, Uf::Sp);
    let resposta = match sefaz.enviar(Servico::StatusServico, &pedido).await {
        Ok(r) => r,
        Err(e) => {
            let motivo = format!("status da SEFAZ de Produção: falha: {}", tipo_da_falha(&e));
            let mensagem = format!("a SEFAZ de Produção não respondeu ao status ({e}); a Produção não foi ativada");
            return Err(recusar(banco, empresa_id, &motivo, mensagem).await);
        }
    };
    let retorno = match ler_status(&resposta) {
        Ok(r) => r,
        Err(e) => {
            let motivo = "status da SEFAZ de Produção: falha: resposta ilegível";
            let mensagem = format!("resposta da SEFAZ de Produção ilegível ({e}); a Produção não foi ativada");
            return Err(recusar(banco, empresa_id, motivo, mensagem).await);
        }
    };
    let c_stat = retorno.situacao.c_stat;
    if c_stat != 107 {
        let motivo = format!(
            "status da SEFAZ de Produção: cStat {c_stat} ({})",
            retorno.situacao.x_motivo
        );
        let mensagem = format!(
            "a SEFAZ de Produção respondeu cStat {c_stat}: {}; a Produção não foi ativada",
            retorno.situacao.x_motivo
        );
        return Err(recusar(banco, empresa_id, &motivo, mensagem).await);
    }
    if let Err(e) = banco.ativar_producao(empresa_id, numeracao, c_stat).await {
        let motivo = texto(e);
        return Err(recusar(banco, empresa_id, &motivo, motivo.clone()).await);
    }
    tracing::info!(
        empresa_id,
        ambiente = "producao",
        serie = numeracao.serie,
        proximo_numero = numeracao.proximo_numero,
        c_stat,
        "Produção ativada"
    );
    banco.empresa(empresa_id).await.map_err(texto)
}

/// Volta o emitente para Homologação (R5): só a confirmação simples do diálogo e nenhum envio sem
/// resposta. A numeração de cada ambiente fica como está.
pub async fn voltar_homologacao(estado: &Estado, empresa_id: i64) -> R<Empresa> {
    let sessao = estado.sessao()?;
    let _em_andamento = EmAndamento::marcar(estado, empresa_id)?;
    let banco = &sessao.banco;
    banco.voltar_homologacao(empresa_id).await.map_err(texto)?;
    tracing::info!(empresa_id, ambiente = "homologacao", "volta para Homologação");
    banco.empresa(empresa_id).await.map_err(texto)
}

#[cfg(test)]
mod testes {
    use super::cnpj_confere;

    #[test]
    fn cnpj_com_ou_sem_pontuacao_e_em_minusculas() {
        assert!(cnpj_confere("11.222.333/0001-81", "11222333000181"));
        assert!(cnpj_confere(" 11222333000181 ", "11222333000181"));
        assert!(cnpj_confere("12.abc.345/01de-35", "12ABC34501DE35"));
        assert!(!cnpj_confere("11.222.333/0001-82", "11222333000181"));
        assert!(!cnpj_confere("", "11222333000181"));
        assert!(!cnpj_confere("./-", "11222333000181"));
    }
}
