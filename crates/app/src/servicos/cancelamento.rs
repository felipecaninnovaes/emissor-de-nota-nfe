//! Cancelamento de NF-e no app (evento 110111; spec 0005, R1 a R7, R10 e R11; ADR 0010).
//!
//! A ordem segue a da emissão (ADR 0009): trava do emitente, conferências, evento assinado e
//! validado no XSD, cliente da SEFAZ; só então o pedido é gravado com o evento, e depois vem o envio
//! e o desfecho. O app nunca reenvia sozinho: o cancelamento incerto espera o "Consultar na SEFAZ".

use chrono::{DateTime, FixedOffset, Utc};
use serde::Serialize;

use nfe_cert::CertificadoA1;
use nfe_core::{Ambiente, ChaveAcesso};
use nfe_db::Banco;
use nfe_db::cancelamentos::{Cancelamento, SituacaoCancelamento, TipoXmlCancelamento};
use nfe_db::notas::{Nota, Situacao, TipoXml};
use nfe_sefaz::{Sefaz, Servico};
use nfe_xml::{Esquema, PedidoCancelamento, ValidadorXsd};

use crate::emissao::cancelamento as desfecho;
use crate::estado::{EmAndamento, GravacaoEmAndamento};
use crate::servicos::arquivamento::{self, ComAviso};
use crate::{Estado, R, Sessao, texto};

/// Dados do diálogo "Cancelar nota" (R1, R2). Nada é gravado para montá-los.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparoCancelamento {
    pub nota_id: i64,
    pub serie: u16,
    pub numero: u32,
    pub chave: String,
    pub destinatario: String,
    pub valor_total_centavos: u64,
    /// `dhRecbto` do protocolo de autorização.
    pub autorizada_em: Option<String>,
    /// A autorização tem mais de 24 h: a SEFAZ pode recusar ou registrar fora de prazo.
    pub aviso_prazo: Option<String>,
}

const AVISO_PRAZO: &str = "a nota foi autorizada há mais de 24 horas: o prazo normal de cancelamento venceu, e a \
     SEFAZ pode recusar o pedido ou registrá-lo fora de prazo";

/// A nota de `nota_id`, conferindo que é do emitente (o id vem da tela).
pub(super) async fn nota_do_emitente(banco: &Banco, empresa_id: i64, nota_id: i64) -> R<Nota> {
    let nota = banco.nota(nota_id).await.map_err(texto)?;
    if nota.empresa_id != empresa_id {
        return Err("esta nota não é do emitente escolhido".into());
    }
    Ok(nota)
}

/// A nota pode receber um pedido de cancelamento: autorizada e sem pedido pendente (R1), nem de
/// cancelamento nem de carta de correção (spec 0006, R7).
async fn exigir_cancelavel(banco: &Banco, nota: &Nota) -> R<()> {
    match nota.situacao {
        Situacao::Autorizada => {}
        Situacao::Cancelada => return Err("a nota já está cancelada".into()),
        _ => return Err("só a nota autorizada pode ser cancelada".into()),
    }
    if banco.cancelamento_pendente(nota.id).await.map_err(texto)?.is_some() {
        return Err(
            "a nota tem um pedido de cancelamento sem resposta: use \"Consultar na SEFAZ\" antes de pedir de novo"
                .into(),
        );
    }
    if banco.carta_correcao_pendente(nota.id).await.map_err(texto)?.is_some() {
        return Err(
            "a nota tem uma carta de correção sem resposta: use \"Consultar na SEFAZ\" antes de cancelar".into(),
        );
    }
    Ok(())
}

/// O `procNFe` guardado da nota autorizada.
async fn proc_nfe(banco: &Banco, nota: &Nota) -> R<String> {
    banco
        .xml_da_nota(nota.id, &nota.chave, TipoXml::ProcNfe)
        .await
        .map_err(texto)?
        .ok_or_else(|| "a nota autorizada não tem o procNFe guardado".to_string())
}

pub async fn preparar(estado: &Estado, empresa_id: i64, nota_id: i64) -> R<PreparoCancelamento> {
    preparar_em(estado, empresa_id, nota_id, Utc::now()).await
}

/// Como [`preparar`], com a data que decide o aviso de prazo.
pub async fn preparar_em(
    estado: &Estado,
    empresa_id: i64,
    nota_id: i64,
    agora: DateTime<Utc>,
) -> R<PreparoCancelamento> {
    let banco = estado.sessao()?.banco;
    let nota = nota_do_emitente(&banco, empresa_id, nota_id).await?;
    exigir_cancelavel(&banco, &nota).await?;
    let protocolo = nfe_xml::ler_proc_nfe(&proc_nfe(&banco, &nota).await?).map_err(texto)?;
    let aviso_prazo = protocolo
        .dh_recbto
        .as_deref()
        .filter(|d| desfecho::prazo_vencido(d, agora))
        .map(|_| AVISO_PRAZO.to_owned());
    Ok(PreparoCancelamento {
        nota_id,
        serie: nota.serie,
        numero: nota.numero,
        chave: nota.chave,
        destinatario: nota.destinatario_nome,
        valor_total_centavos: nota.valor_total_centavos,
        autorizada_em: protocolo.dh_recbto,
        aviso_prazo,
    })
}

/// O certificado ativo do emitente, dentro da validade em `agora`.
pub(super) async fn certificado_valido(sessao: &Sessao, empresa_id: i64, agora: DateTime<Utc>) -> R<CertificadoA1> {
    let certificado = match sessao.banco.certificado_ativo(&sessao.cofre, empresa_id).await {
        Ok(c) => c,
        Err(nfe_db::ErroBanco::NaoEncontrado(_)) => {
            return Err("sem certificado ativo: importe o certificado A1 do emitente".into());
        }
        Err(e) => return Err(texto(e)),
    };
    if certificado.info().vencido_em(agora) {
        return Err(
            "o certificado ativo está vencido ou fora da validade; importe o certificado novo do emitente".into(),
        );
    }
    Ok(certificado)
}

/// `dhEvento`: `agora` no fuso de Brasília (-03:00), sem frações de segundo.
pub(super) fn data_do_evento(agora: DateTime<Utc>) -> DateTime<FixedOffset> {
    let brasilia = FixedOffset::west_opt(3 * 3600).expect("fuso fixo");
    let d = agora.with_timezone(&brasilia);
    d - chrono::Duration::nanoseconds(i64::from(d.timestamp_subsec_nanos()))
}

/// Pede o cancelamento da nota autorizada com a justificativa (R1 a R5). `cliente` monta o acesso à
/// SEFAZ (nos testes, uma simulada) e `validador` confere o XSD.
pub async fn cancelar<S, F, V>(
    estado: &Estado,
    empresa_id: i64,
    nota_id: i64,
    justificativa: &str,
    validador: &V,
    cliente: F,
) -> R<ComAviso<Cancelamento>>
where
    S: Sefaz,
    F: FnOnce(&CertificadoA1, Ambiente) -> R<S>,
    V: ValidadorXsd,
{
    cancelar_em(
        estado,
        empresa_id,
        nota_id,
        justificativa,
        Utc::now(),
        validador,
        cliente,
    )
    .await
}

/// Como [`cancelar`], com a data do evento e da validade do certificado.
pub async fn cancelar_em<S, F, V>(
    estado: &Estado,
    empresa_id: i64,
    nota_id: i64,
    justificativa: &str,
    agora: DateTime<Utc>,
    validador: &V,
    cliente: F,
) -> R<ComAviso<Cancelamento>>
where
    S: Sefaz,
    F: FnOnce(&CertificadoA1, Ambiente) -> R<S>,
    V: ValidadorXsd,
{
    // Desde antes do envio: "Bloquear" não fecha o banco entre o desfecho e a gravação.
    let _gravacao = GravacaoEmAndamento::marcar(estado);
    let evento = cancelar_em_sem_pasta(estado, empresa_id, nota_id, justificativa, agora, validador, cliente).await?;
    Ok(arquivamento::apos_evento(estado, nota_id, evento, true).await)
}

async fn cancelar_em_sem_pasta<S, F, V>(
    estado: &Estado,
    empresa_id: i64,
    nota_id: i64,
    justificativa: &str,
    agora: DateTime<Utc>,
    validador: &V,
    cliente: F,
) -> R<Cancelamento>
where
    S: Sefaz,
    F: FnOnce(&CertificadoA1, Ambiente) -> R<S>,
    V: ValidadorXsd,
{
    let sessao = estado.sessao()?;
    // Antes do primeiro `await`: outra emissão, consulta, cancelamento ou "Bloquear" já veem este (R10).
    let _em_andamento = EmAndamento::marcar(estado, empresa_id)?;
    let banco = &sessao.banco;
    let nota = nota_do_emitente(banco, empresa_id, nota_id).await?;
    exigir_cancelavel(banco, &nota).await?;
    let justificativa = desfecho::justificativa(justificativa)?;
    let certificado = certificado_valido(&sessao, empresa_id, agora).await?;
    let protocolo = nfe_xml::ler_proc_nfe(&proc_nfe(banco, &nota).await?)
        .map_err(texto)?
        .n_prot
        .ok_or("o procNFe guardado não tem o protocolo de autorização (nProt); a nota não pode ser cancelada")?;
    let empresa = banco.empresa(empresa_id).await.map_err(texto)?;
    let data = data_do_evento(agora);
    let evento = nfe_xml::gerar_evento_cancelamento(
        &PedidoCancelamento {
            ambiente: nota.ambiente,
            chave: ChaveAcesso::parse(&nota.chave).map_err(texto)?,
            cnpj: empresa.cnpj.clone(),
            protocolo,
            justificativa: justificativa.clone(),
            data,
            sequencia: 1,
        },
        &certificado,
    )
    .map_err(|e| format!("evento de cancelamento inválido, nada foi gravado: {e}"))?;
    let lote = nfe_xml::lote_evento(&evento.xml, u64::try_from(data.timestamp()).unwrap_or(1));
    validador
        .validar(&lote, Esquema::EnvEventoCancelamento)
        .map_err(|e| format!("cancelamento recusado antes do envio, nada foi gravado: {e}"))?;
    // O cliente antes de gravar: certificado recusado no mTLS não deixa pedido.
    let sefaz = cliente(&certificado, nota.ambiente)?;
    let id = banco
        .registrar_pedido_cancelamento(nota_id, justificativa.as_str(), &evento.xml)
        .await
        .map_err(texto)?;
    let retorno = sefaz.enviar(Servico::RecepcaoEvento, &lote).await;
    let resultado = desfecho::apos_envio(&nota.chave, &evento.xml, &retorno);
    let retornos: Vec<(TipoXmlCancelamento, &str)> = match &retorno {
        Ok(xml) => vec![(TipoXmlCancelamento::EnvioRet, xml.as_str())],
        Err(_) => Vec::new(),
    };
    let c = banco
        .registrar_desfecho_cancelamento(id, &retornos, &resultado, "nfe_cancelamento_enviado")
        .await
        .map_err(texto)?;
    tracing::info!(
        nota_id,
        ambiente = nota.ambiente.texto(),
        serie = nota.serie,
        numero = nota.numero,
        chave = %nota.chave,
        situacao = c.situacao.texto(),
        c_stat = c.c_stat,
        "cancelamento da NF-e enviado"
    );
    Ok(c)
}

/// "Consultar na SEFAZ" do cancelamento incerto (R6): uma consulta pela chave. Nunca reenvia.
pub async fn consultar<S, F, V>(
    estado: &Estado,
    empresa_id: i64,
    nota_id: i64,
    validador: &V,
    cliente: F,
) -> R<ComAviso<Cancelamento>>
where
    S: Sefaz,
    F: FnOnce(&CertificadoA1, Ambiente) -> R<S>,
    V: ValidadorXsd,
{
    // Desde antes do envio: "Bloquear" não fecha o banco entre o desfecho e a gravação.
    let _gravacao = GravacaoEmAndamento::marcar(estado);
    let evento = consultar_sem_pasta(estado, empresa_id, nota_id, validador, cliente).await?;
    Ok(arquivamento::apos_evento(estado, nota_id, evento, true).await)
}

async fn consultar_sem_pasta<S, F, V>(
    estado: &Estado,
    empresa_id: i64,
    nota_id: i64,
    validador: &V,
    cliente: F,
) -> R<Cancelamento>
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
        .cancelamento_pendente(nota_id)
        .await
        .map_err(texto)?
        .filter(|c| c.situacao == SituacaoCancelamento::Incerto)
        .ok_or("só o cancelamento pendente de confirmação é consultado na SEFAZ")?;
    let evento = banco
        .xml_do_cancelamento(pendente.id, TipoXmlCancelamento::Evento)
        .await
        .map_err(texto)?
        .ok_or("o pedido de cancelamento não tem o evento guardado")?;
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
    let resultado = desfecho::apos_consulta(chave.as_str(), &evento, &retorno);
    let retornos: Vec<(TipoXmlCancelamento, &str)> = match &retorno {
        Ok(xml) => vec![(TipoXmlCancelamento::ConsultaRet, xml.as_str())],
        Err(_) => Vec::new(),
    };
    let c = banco
        .registrar_desfecho_cancelamento(pendente.id, &retornos, &resultado, "nfe_cancelamento_consultado")
        .await
        .map_err(texto)?;
    tracing::info!(
        nota_id,
        ambiente = nota.ambiente.texto(),
        serie = nota.serie,
        numero = nota.numero,
        chave = %nota.chave,
        situacao = c.situacao.texto(),
        c_stat = c.c_stat,
        "cancelamento da NF-e consultado"
    );
    Ok(c)
}
