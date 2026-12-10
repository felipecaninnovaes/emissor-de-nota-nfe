//! "Status da SEFAZ" por emitente (spec 0002, R10): consulta `NFeStatusServico4` da SEFAZ-SP no
//! ambiente do emitente (spec 0008, R6) com o certificado ativo, pelo `nfe-sefaz` da Fase 0. A
//! auditoria registra a consulta só com o ambiente e o `cStat`, o `tMed` ou o tipo da falha, nunca
//! o XML.

use chrono::{DateTime, Utc};
use serde::Serialize;

use nfe_cert::CertificadoA1;
use nfe_core::{Ambiente, Uf};
use nfe_db::ErroBanco;
use nfe_sefaz::{ErroSefaz, Sefaz, Servico};
use nfe_xml::{ler_status, pedido_status};

use crate::estado::EmAndamento;
use crate::{Estado, R, texto};

/// Quem autoriza a NF-e de cada UF. Nesta fase só SP, que tem autorizador próprio (spec 0002).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Autorizador {
    Sp,
}

pub fn autorizador(uf: Uf) -> Option<Autorizador> {
    match uf {
        Uf::Sp => Some(Autorizador::Sp),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResultadoStatus {
    pub c_stat: u16,
    pub x_motivo: String,
    /// Tempo médio de resposta informado pela SEFAZ, em segundos.
    pub t_med: Option<String>,
    pub orientacao: Option<&'static str>,
}

/// Orientação para os `cStat` do status do serviço. Textos de `nfe-poc/src/mensagens.rs`.
pub fn orientacao(c_stat: u16) -> Option<&'static str> {
    Some(match c_stat {
        107 => "serviço em operação.",
        108 | 109 => "serviço da SEFAZ paralisado; tente mais tarde.",
        656 => "consumo indevido: a SEFAZ bloqueou por excesso de consultas; espere cerca de 1 hora antes de repetir.",
        _ => return None,
    })
}

/// O tipo da falha, para a auditoria (sem o texto da resposta).
pub(crate) fn tipo_da_falha(e: &ErroSefaz) -> &'static str {
    match e {
        ErroSefaz::Identidade(_) => "certificado recusado no mTLS",
        ErroSefaz::Raiz(_) => "raiz ICP-Brasil inválida",
        ErroSefaz::SemConexao(_) => "sem conexão",
        ErroSefaz::Incerto(_) => "sem resposta",
        ErroSefaz::SoapFault(_) => "SOAP Fault",
        ErroSefaz::Http { .. } => "HTTP inesperado",
        ErroSefaz::Formato(_) => "resposta ilegível",
    }
}

/// Consulta o status com o certificado ativo do emitente. `cliente` monta o acesso à SEFAZ a
/// partir do certificado (nos testes, uma SEFAZ simulada).
pub async fn consultar<S, F>(estado: &Estado, empresa_id: i64, cliente: F) -> R<ResultadoStatus>
where
    S: Sefaz,
    F: FnOnce(&CertificadoA1, Ambiente) -> R<S>,
{
    consultar_em(estado, empresa_id, Utc::now(), cliente).await
}

/// Como [`consultar`], com a data que decide se o certificado ativo está vencido.
pub async fn consultar_em<S, F>(
    estado: &Estado,
    empresa_id: i64,
    agora: DateTime<Utc>,
    cliente: F,
) -> R<ResultadoStatus>
where
    S: Sefaz,
    F: FnOnce(&CertificadoA1, Ambiente) -> R<S>,
{
    let sessao = estado.sessao()?;
    // Marcada antes do primeiro `await`: "Bloquear" já vê a consulta e não fecha o banco no meio.
    let _em_andamento = EmAndamento::marcar(estado, empresa_id)?;
    let banco = &sessao.banco;
    let empresa = banco.empresa(empresa_id).await.map_err(texto)?;
    if !empresa.ativa {
        return Err("o emitente está desativado; reative-o para consultar a SEFAZ".into());
    }
    if autorizador(empresa.endereco.uf).is_none() {
        return Err(format!("a UF {} ainda não é atendida", empresa.endereco.uf));
    }
    let certificado = match banco.certificado_ativo(&sessao.cofre, empresa_id).await {
        Ok(c) => c,
        Err(ErroBanco::NaoEncontrado(_)) => {
            return Err("sem certificado ativo: importe o certificado A1 do emitente".into());
        }
        Err(e) => return Err(texto(e)),
    };
    // Vencido, o mTLS falharia com uma mensagem técnica; melhor dizer o que fazer.
    let info = certificado.info();
    if info.vencido_em(agora) {
        return Err(format!(
            "o certificado ativo está vencido ou fora da validade ({} a {}); importe o certificado novo do emitente",
            info.valido_de.format("%d/%m/%Y"),
            info.valido_ate.format("%d/%m/%Y")
        ));
    }
    let sefaz = cliente(&certificado, empresa.ambiente)?;
    let resposta = match sefaz
        .enviar(Servico::StatusServico, &pedido_status(empresa.ambiente, Uf::Sp))
        .await
    {
        Ok(r) => r,
        Err(e) => {
            let tipo = tipo_da_falha(&e);
            banco
                .auditar(
                    "status_consultado",
                    Some(empresa_id),
                    Some(&format!("ambiente {}; falha: {tipo}", empresa.ambiente.texto())),
                )
                .await
                .map_err(texto)?;
            tracing::warn!(
                empresa_id,
                ambiente = empresa.ambiente.texto(),
                falha = tipo,
                "status da SEFAZ sem resposta"
            );
            return Err(texto(e));
        }
    };
    let retorno = match ler_status(&resposta) {
        Ok(r) => r,
        Err(e) => {
            banco
                .auditar(
                    "status_consultado",
                    Some(empresa_id),
                    Some(&format!(
                        "ambiente {}; falha: resposta ilegível",
                        empresa.ambiente.texto()
                    )),
                )
                .await
                .map_err(texto)?;
            tracing::warn!(
                empresa_id,
                ambiente = empresa.ambiente.texto(),
                "status da SEFAZ com resposta ilegível"
            );
            return Err(format!("resposta da SEFAZ ilegível: {e}"));
        }
    };
    let c_stat = retorno.situacao.c_stat;
    let detalhe = format!(
        "ambiente {}; cStat {c_stat}; tMed {}",
        empresa.ambiente.texto(),
        retorno.t_med.as_deref().unwrap_or("-")
    );
    banco
        .auditar("status_consultado", Some(empresa_id), Some(&detalhe))
        .await
        .map_err(texto)?;
    tracing::info!(
        empresa_id,
        ambiente = empresa.ambiente.texto(),
        c_stat,
        "status da SEFAZ consultado"
    );
    Ok(ResultadoStatus {
        c_stat,
        x_motivo: retorno.situacao.x_motivo,
        t_med: retorno.t_med,
        orientacao: orientacao(c_stat),
    })
}
