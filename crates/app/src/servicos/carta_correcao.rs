//! Carta de correção (CC-e, evento 110110) no app (spec 0006, R1 a R7, R10 e R11).
//!
//! Segue o cancelamento (spec 0005): trava do emitente, conferências, evento assinado e validado no
//! XSD, cliente da SEFAZ; só então o pedido é gravado com o evento, e depois vem o envio e o
//! desfecho. O `nSeqEvento` é o número de cartas registradas + 1. O app nunca reenvia sozinho: a
//! carta incerta espera o "Consultar na SEFAZ", e enquanto isso a nota não aceita outra carta nem o
//! cancelamento (R7).

use chrono::{DateTime, Utc};
use serde::Serialize;

use nfe_cert::CertificadoA1;
use nfe_core::{Ambiente, ChaveAcesso};
use nfe_db::Banco;
use nfe_db::cartas_correcao::{CartaCorrecao, MAXIMO_CARTAS, SituacaoCartaCorrecao, TipoXmlCartaCorrecao};
use nfe_db::notas::{Nota, Situacao};
use nfe_sefaz::{Sefaz, Servico};
use nfe_xml::{Esquema, PedidoCartaCorrecao, ValidadorXsd, X_COND_USO};

use super::cancelamento::{certificado_valido, data_do_evento, nota_do_emitente};
use crate::emissao::carta_correcao as desfecho;
use crate::estado::{EmAndamento, GravacaoEmAndamento};
use crate::servicos::arquivamento::{self, ComAviso};
use crate::{Estado, R, texto};

/// Dados do diálogo "Carta de correção" (R1, R2). Nada é gravado para montá-los.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparoCartaCorrecao {
    pub nota_id: i64,
    pub serie: u16,
    pub numero: u32,
    pub chave: String,
    pub destinatario: String,
    /// `nSeqEvento` da nova carta (registradas + 1).
    pub sequencia: u8,
    pub maximo: u8,
    /// Correção da última carta registrada, que a nova substitui (R2). `None` na primeira.
    pub correcao_anterior: Option<String>,
    /// Condições de uso (`xCondUso`), como vão no evento.
    pub condicoes_de_uso: &'static str,
}

/// A nota pode receber uma carta de correção (R1, R7): autorizada (não cancelada), sem cancelamento
/// nem carta pendentes e com menos de 20 cartas registradas. Devolve as registradas.
async fn exigir_corrigivel(banco: &Banco, nota: &Nota) -> R<Vec<CartaCorrecao>> {
    match nota.situacao {
        Situacao::Autorizada => {}
        Situacao::Cancelada => return Err("a nota está cancelada e não aceita carta de correção".into()),
        _ => return Err("só a nota autorizada aceita carta de correção".into()),
    }
    if banco.cancelamento_pendente(nota.id).await.map_err(texto)?.is_some() {
        return Err(
            "a nota tem um pedido de cancelamento sem resposta: use \"Consultar na SEFAZ\" antes da carta de correção"
                .into(),
        );
    }
    if banco.carta_correcao_pendente(nota.id).await.map_err(texto)?.is_some() {
        return Err(
            "a nota tem uma carta de correção sem resposta: use \"Consultar na SEFAZ\" antes de enviar outra".into(),
        );
    }
    let registradas = banco.cartas_correcao_registradas(nota.id).await.map_err(texto)?;
    if registradas.len() >= usize::from(MAXIMO_CARTAS) {
        return Err(format!(
            "a nota já tem {MAXIMO_CARTAS} cartas de correção registradas, o limite do leiaute"
        ));
    }
    Ok(registradas)
}

/// `nSeqEvento` da próxima carta.
fn proxima_sequencia(registradas: &[CartaCorrecao]) -> u8 {
    // Menos de 20, conferido em `exigir_corrigivel`.
    registradas.len() as u8 + 1
}

pub async fn preparar(estado: &Estado, empresa_id: i64, nota_id: i64) -> R<PreparoCartaCorrecao> {
    let banco = estado.sessao()?.banco;
    let nota = nota_do_emitente(&banco, empresa_id, nota_id).await?;
    let registradas = exigir_corrigivel(&banco, &nota).await?;
    Ok(PreparoCartaCorrecao {
        nota_id,
        serie: nota.serie,
        numero: nota.numero,
        chave: nota.chave,
        destinatario: nota.destinatario_nome,
        sequencia: proxima_sequencia(&registradas),
        maximo: MAXIMO_CARTAS,
        correcao_anterior: registradas.last().map(|c| c.correcao.clone()),
        condicoes_de_uso: X_COND_USO,
    })
}

/// Envia uma carta de correção da nota autorizada com o texto da correção (R1 a R5). `cliente`
/// monta o acesso à SEFAZ (nos testes, uma simulada) e `validador` confere o XSD.
pub async fn enviar<S, F, V>(
    estado: &Estado,
    empresa_id: i64,
    nota_id: i64,
    correcao: &str,
    validador: &V,
    cliente: F,
) -> R<ComAviso<CartaCorrecao>>
where
    S: Sefaz,
    F: FnOnce(&CertificadoA1, Ambiente) -> R<S>,
    V: ValidadorXsd,
{
    enviar_em(estado, empresa_id, nota_id, correcao, Utc::now(), validador, cliente).await
}

/// Como [`enviar`], com a data do evento e da validade do certificado.
pub async fn enviar_em<S, F, V>(
    estado: &Estado,
    empresa_id: i64,
    nota_id: i64,
    correcao: &str,
    agora: DateTime<Utc>,
    validador: &V,
    cliente: F,
) -> R<ComAviso<CartaCorrecao>>
where
    S: Sefaz,
    F: FnOnce(&CertificadoA1, Ambiente) -> R<S>,
    V: ValidadorXsd,
{
    // Desde antes do envio: "Bloquear" não fecha o banco entre o desfecho e a gravação.
    let _gravacao = GravacaoEmAndamento::marcar(estado);
    let evento = enviar_em_sem_pasta(estado, empresa_id, nota_id, correcao, agora, validador, cliente).await?;
    Ok(arquivamento::apos_evento(estado, nota_id, evento, false).await)
}

async fn enviar_em_sem_pasta<S, F, V>(
    estado: &Estado,
    empresa_id: i64,
    nota_id: i64,
    correcao: &str,
    agora: DateTime<Utc>,
    validador: &V,
    cliente: F,
) -> R<CartaCorrecao>
where
    S: Sefaz,
    F: FnOnce(&CertificadoA1, Ambiente) -> R<S>,
    V: ValidadorXsd,
{
    let sessao = estado.sessao()?;
    // Antes do primeiro `await`: outra emissão, consulta, cancelamento, carta ou "Bloquear" já veem esta (R10).
    let _em_andamento = EmAndamento::marcar(estado, empresa_id)?;
    let banco = &sessao.banco;
    let nota = nota_do_emitente(banco, empresa_id, nota_id).await?;
    let registradas = exigir_corrigivel(banco, &nota).await?;
    let correcao = desfecho::correcao(correcao)?;
    let certificado = certificado_valido(&sessao, empresa_id, agora).await?;
    let sequencia = proxima_sequencia(&registradas);
    let empresa = banco.empresa(empresa_id).await.map_err(texto)?;
    let data = data_do_evento(agora);
    let evento = nfe_xml::gerar_evento_carta_correcao(
        &PedidoCartaCorrecao {
            ambiente: nota.ambiente,
            chave: ChaveAcesso::parse(&nota.chave).map_err(texto)?,
            cnpj: empresa.cnpj.clone(),
            correcao: correcao.clone(),
            data,
            sequencia,
        },
        &certificado,
    )
    .map_err(|e| format!("evento de carta de correção inválido, nada foi gravado: {e}"))?;
    let lote = nfe_xml::lote_evento(&evento.xml, u64::try_from(data.timestamp()).unwrap_or(1));
    validador
        .validar(&lote, Esquema::EnvEventoCartaCorrecao)
        .map_err(|e| format!("carta de correção recusada antes do envio, nada foi gravado: {e}"))?;
    // O cliente antes de gravar: certificado recusado no mTLS não deixa pedido.
    let sefaz = cliente(&certificado, nota.ambiente)?;
    let id = banco
        .registrar_pedido_carta_correcao(nota_id, correcao.as_str(), sequencia, &evento.xml)
        .await
        .map_err(texto)?;
    let retorno = sefaz.enviar(Servico::RecepcaoEvento, &lote).await;
    let resultado = desfecho::apos_envio(&nota.chave, sequencia, &evento.xml, &retorno);
    let retornos: Vec<(TipoXmlCartaCorrecao, &str)> = match &retorno {
        Ok(xml) => vec![(TipoXmlCartaCorrecao::EnvioRet, xml.as_str())],
        Err(_) => Vec::new(),
    };
    let c = banco
        .registrar_desfecho_carta_correcao(id, &retornos, &resultado, "nfe_carta_correcao_enviada")
        .await
        .map_err(texto)?;
    // Nunca a correção (R11).
    tracing::info!(
        nota_id,
        ambiente = nota.ambiente.texto(),
        serie = nota.serie,
        numero = nota.numero,
        chave = %nota.chave,
        n_seq_evento = sequencia,
        situacao = c.situacao.texto(),
        c_stat = c.c_stat,
        "carta de correção da NF-e enviada"
    );
    Ok(c)
}

/// "Consultar na SEFAZ" da carta de correção incerta (R6): uma consulta pela chave. Nunca reenvia.
pub async fn consultar<S, F, V>(
    estado: &Estado,
    empresa_id: i64,
    nota_id: i64,
    validador: &V,
    cliente: F,
) -> R<ComAviso<CartaCorrecao>>
where
    S: Sefaz,
    F: FnOnce(&CertificadoA1, Ambiente) -> R<S>,
    V: ValidadorXsd,
{
    // Desde antes do envio: "Bloquear" não fecha o banco entre o desfecho e a gravação.
    let _gravacao = GravacaoEmAndamento::marcar(estado);
    let evento = consultar_sem_pasta(estado, empresa_id, nota_id, validador, cliente).await?;
    Ok(arquivamento::apos_evento(estado, nota_id, evento, false).await)
}

async fn consultar_sem_pasta<S, F, V>(
    estado: &Estado,
    empresa_id: i64,
    nota_id: i64,
    validador: &V,
    cliente: F,
) -> R<CartaCorrecao>
where
    S: Sefaz,
    F: FnOnce(&CertificadoA1, Ambiente) -> R<S>,
    V: ValidadorXsd,
{
    let sessao = estado.sessao()?;
    let _em_andamento = EmAndamento::marcar(estado, empresa_id)?;
    let banco = &sessao.banco;
    let nota = nota_do_emitente(banco, empresa_id, nota_id).await?;
    let pendente = banco
        .carta_correcao_pendente(nota_id)
        .await
        .map_err(texto)?
        .filter(|c| c.situacao == SituacaoCartaCorrecao::Incerto)
        .ok_or("só a carta de correção pendente de confirmação é consultada na SEFAZ")?;
    let evento = banco
        .xml_da_carta_correcao(pendente.id, TipoXmlCartaCorrecao::Evento)
        .await
        .map_err(texto)?
        .ok_or("o pedido de carta de correção não tem o evento guardado")?;
    let chave = ChaveAcesso::parse(&nota.chave).map_err(texto)?;
    let pedido = nfe_xml::pedido_consulta_protocolo(nota.ambiente, &chave);
    validador
        .validar(&pedido, Esquema::ConsSitNFe)
        .map_err(|e| format!("consulta recusada antes do envio: {e}"))?;
    let certificado = sessao
        .banco
        .certificado_ativo(&sessao.cofre, empresa_id)
        .await
        .map_err(texto)?;
    let sefaz = cliente(&certificado, nota.ambiente)?;
    let retorno = sefaz.enviar(Servico::ConsultaProtocolo, &pedido).await;
    let resultado = desfecho::apos_consulta(chave.as_str(), pendente.n_seq_evento, &evento, &retorno);
    let retornos: Vec<(TipoXmlCartaCorrecao, &str)> = match &retorno {
        Ok(xml) => vec![(TipoXmlCartaCorrecao::ConsultaRet, xml.as_str())],
        Err(_) => Vec::new(),
    };
    let c = banco
        .registrar_desfecho_carta_correcao(pendente.id, &retornos, &resultado, "nfe_carta_correcao_consultada")
        .await
        .map_err(texto)?;
    tracing::info!(
        nota_id,
        ambiente = nota.ambiente.texto(),
        serie = nota.serie,
        numero = nota.numero,
        chave = %nota.chave,
        n_seq_evento = pendente.n_seq_evento,
        situacao = c.situacao.texto(),
        c_stat = c.c_stat,
        "carta de correção da NF-e consultada"
    );
    Ok(c)
}
