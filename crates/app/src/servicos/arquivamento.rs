//! Pasta das notas (spec 0009; ADR 0012): a pasta raiz configurável e a gravação, sem clique, do
//! XML e do DANFE de cada nota autorizada, denegada ou cancelada.
//!
//! Gravar nunca muda o desfecho: falha ou conflito viram aviso, vão para a auditoria e o log, e a
//! nota continua como a SEFAZ respondeu (R7). Nada além da auditoria é gravado no banco.

use std::path::{Path, PathBuf};

use serde::Serialize;

use nfe_core::{Ambiente, ChaveAcesso};
use nfe_db::Banco;
use nfe_db::cancelamentos::{Cancelamento, SituacaoCancelamento};
use nfe_db::cartas_correcao::{CartaCorrecao, SituacaoCartaCorrecao};
use nfe_db::notas::{Nota, Situacao};

use crate::estado::GravacaoEmAndamento;
use crate::pasta_notas::{self, Gravacao};
use crate::servicos::exportar::{documentos_da_nota, nome_danfe};
use crate::{Estado, R, texto};

/// Chave da pasta raiz na tabela `configuracao`. Sem ela, vale a pasta padrão da máquina.
pub const CHAVE_PASTA: &str = "pasta_notas";

const SEM_PADRAO: &str =
    "não foi possível achar a pasta Documentos do usuário; escolha a pasta das notas em Configurações";

/// A pasta raiz para a tela Configurações.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PastaNotas {
    pub atual: String,
    /// É a pasta padrão (nenhuma foi escolhida).
    pub padrao: bool,
}

/// A pasta raiz das notas: a escolhida ou, sem escolha, a padrão desta máquina (R1).
pub async fn pasta_raiz(banco: &Banco) -> R<PathBuf> {
    match banco.configuracao(CHAVE_PASTA).await.map_err(texto)? {
        Some(p) => Ok(PathBuf::from(p)),
        None => pasta_notas::pasta_padrao().ok_or_else(|| SEM_PADRAO.to_owned()),
    }
}

/// A pasta raiz atual (R9).
pub async fn obter(estado: &Estado) -> R<PastaNotas> {
    let banco = estado.sessao()?.banco;
    descrever(&banco).await
}

async fn descrever(banco: &Banco) -> R<PastaNotas> {
    let padrao = banco.configuracao(CHAVE_PASTA).await.map_err(texto)?.is_none();
    let atual = pasta_raiz(banco).await?;
    Ok(PastaNotas {
        atual: atual.display().to_string(),
        padrao,
    })
}

/// Troca a pasta raiz pela escolhida no seletor do sistema. Vale para as próximas gravações; os
/// arquivos já gravados ficam onde estão (R9).
pub async fn definir(estado: &Estado, pasta: &Path) -> R<PastaNotas> {
    if !pasta.is_absolute() || !pasta.is_dir() {
        return Err("escolha uma pasta que exista".into());
    }
    let texto_pasta = pasta
        .to_str()
        .ok_or("o caminho da pasta tem caracteres que o app não guarda; escolha outra pasta")?;
    let banco = estado.sessao()?.banco;
    let anterior = pasta_raiz(&banco).await.unwrap_or_default();
    banco
        .definir_configuracao(CHAVE_PASTA, texto_pasta)
        .await
        .map_err(texto)?;
    auditar_troca(&banco, &anterior, pasta).await?;
    descrever(&banco).await
}

/// Volta à pasta padrão (R9).
pub async fn voltar_ao_padrao(estado: &Estado) -> R<PastaNotas> {
    let banco = estado.sessao()?.banco;
    let anterior = pasta_raiz(&banco).await.unwrap_or_default();
    banco.remover_configuracao(CHAVE_PASTA).await.map_err(texto)?;
    let nova = pasta_raiz(&banco).await.unwrap_or_default();
    auditar_troca(&banco, &anterior, &nova).await?;
    descrever(&banco).await
}

async fn auditar_troca(banco: &Banco, anterior: &Path, nova: &Path) -> R<()> {
    banco
        .auditar(
            "pasta_notas_alterada",
            None,
            Some(&format!(
                "de {} para {}; os arquivos já gravados ficam onde estão",
                anterior.display(),
                nova.display()
            )),
        )
        .await
        .map_err(texto)?;
    tracing::info!(pasta = %nova.display(), "pasta das notas alterada");
    Ok(())
}

/// O que um serviço devolve à interface, com o aviso da pasta das notas, se a gravação falhou
/// (R7). No JSON, os campos de `valor` e `avisoPasta`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComAviso<T> {
    #[serde(flatten)]
    pub valor: T,
    pub aviso_pasta: Option<String>,
}

impl<T> std::ops::Deref for ComAviso<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.valor
    }
}

/// O que a gravação de uma nota fez.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoGravacao {
    /// Algum arquivo foi escrito agora; nenhum problema.
    Gravada,
    /// Todos os arquivos já estavam na pasta.
    Completa,
    /// Falha ou conflito: o texto diz o motivo e o caminho. Os demais arquivos foram gravados.
    ComProblema(String),
}

/// Grava na pasta das notas o que falta da nota (autorizada, denegada ou cancelada), com as
/// regras de nome, conflito e gravação segura (R2, R3, R5, R6). Com `substituir_danfe` (a nota
/// passou a cancelada), o DANFE é refeito. Falha ou conflito vão para a auditoria e o log; a
/// gravação bem-sucedida, só para o log (R13).
pub async fn gravar(estado: &Estado, nota_id: i64, substituir_danfe: bool) -> R<ResultadoGravacao> {
    let _gravacao = GravacaoEmAndamento::marcar(estado);
    let banco = estado.sessao()?.banco;
    gravar_nota(estado, &banco, nota_id, substituir_danfe).await
}

/// Depois de um desfecho gravado no banco: grava a nota e devolve o aviso para a interface, se
/// houver (R4, R7). Nunca falha: um erro vira aviso.
pub(crate) async fn aviso_apos_desfecho(estado: &Estado, nota_id: i64, substituir_danfe: bool) -> Option<String> {
    match gravar(estado, nota_id, substituir_danfe).await {
        Ok(ResultadoGravacao::ComProblema(aviso)) | Err(aviso) => Some(aviso),
        Ok(_) => None,
    }
}

/// Depois do desfecho de uma emissão, reenvio ou consulta (R4a): grava a nota autorizada ou
/// denegada; as demais não vão para a pasta (CA6).
pub(crate) async fn apos_emissao(estado: &Estado, nota: Nota) -> ComAviso<Nota> {
    let aviso = if matches!(nota.situacao, Situacao::Autorizada | Situacao::Denegada) {
        aviso_apos_desfecho(estado, nota.id, false).await
    } else {
        None
    };
    ComAviso {
        valor: nota,
        aviso_pasta: aviso,
    }
}

/// Depois do desfecho de um cancelamento ou de uma carta de correção (R4b, R4c): com o evento
/// registrado, grava o que falta da nota; o cancelamento troca o DANFE pelo cancelado. Evento
/// rejeitado ou incerto não grava nada (CA8).
pub(crate) async fn apos_evento<T: EventoRegistrado>(
    estado: &Estado,
    nota_id: i64,
    evento: T,
    cancelamento: bool,
) -> ComAviso<T> {
    let aviso = if evento.registrado() {
        aviso_apos_desfecho(estado, nota_id, cancelamento).await
    } else {
        None
    };
    ComAviso {
        valor: evento,
        aviso_pasta: aviso,
    }
}

/// Cancelamento ou carta de correção que a SEFAZ registrou.
pub(crate) trait EventoRegistrado {
    fn registrado(&self) -> bool;
}

impl EventoRegistrado for Cancelamento {
    fn registrado(&self) -> bool {
        self.situacao == SituacaoCancelamento::Registrado
    }
}

impl EventoRegistrado for CartaCorrecao {
    fn registrado(&self) -> bool {
        self.situacao == SituacaoCartaCorrecao::Registrado
    }
}

/// Grava a nota `nota_id` lida do banco dentro da trava de gravação: duas gravações da mesma nota
/// nunca se cruzam, e a que vem depois vê a situação que a nota tem agora (uma cancelada no meio
/// de "Gravar as que faltam" fica com o DANFE cancelado).
async fn gravar_nota(estado: &Estado, banco: &Banco, nota_id: i64, substituir_danfe: bool) -> R<ResultadoGravacao> {
    let _trava = estado.gravacao_pasta.lock().await;
    let nota = &banco.nota(nota_id).await.map_err(texto)?;
    if !matches!(
        nota.situacao,
        Situacao::Autorizada | Situacao::Denegada | Situacao::Cancelada
    ) {
        return Err("só a nota autorizada, denegada ou cancelada é gravada na pasta das notas".into());
    }
    let (gravou, problemas) = match gravar_arquivos(estado, banco, nota, substituir_danfe).await {
        Ok(r) => r,
        Err(e) => (false, vec![e]),
    };
    let resultado = if !problemas.is_empty() {
        let motivo = problemas.join("; ");
        let aviso = format!(
            "a NF-e série {} número {} não foi gravada por completo na pasta das notas: {motivo}",
            nota.serie, nota.numero
        );
        let detalhe = format!(
            "ambiente {}, série {}, número {}, chave {}, {motivo}",
            nota.ambiente.texto(),
            nota.serie,
            nota.numero,
            nota.chave
        );
        if let Err(e) = banco
            .auditar("nfe_gravacao_na_pasta_falhou", Some(nota.empresa_id), Some(&detalhe))
            .await
        {
            // O desfecho já está gravado: falhar aqui só perde o registro, que fica no log abaixo.
            tracing::warn!(erro = %e, "não foi possível auditar a falha de gravação na pasta das notas");
        }
        tracing::warn!(
            nota_id = nota.id,
            ambiente = nota.ambiente.texto(),
            serie = nota.serie,
            numero = nota.numero,
            chave = %nota.chave,
            motivo = %motivo,
            "NF-e não gravada por completo na pasta das notas"
        );
        ResultadoGravacao::ComProblema(aviso)
    } else if gravou {
        tracing::info!(
            nota_id = nota.id,
            ambiente = nota.ambiente.texto(),
            serie = nota.serie,
            numero = nota.numero,
            chave = %nota.chave,
            "NF-e gravada na pasta das notas"
        );
        ResultadoGravacao::Gravada
    } else {
        ResultadoGravacao::Completa
    };
    Ok(resultado)
}

/// Grava cada arquivo e devolve se escreveu algum e os problemas (um por arquivo), sem parar no
/// primeiro: os demais arquivos da nota são gravados (CA10).
async fn gravar_arquivos(
    estado: &Estado,
    banco: &Banco,
    nota: &Nota,
    substituir_danfe: bool,
) -> R<(bool, Vec<String>)> {
    let docs = documentos_da_nota(banco, nota).await?;
    let empresa = banco.empresa(nota.empresa_id).await.map_err(texto)?;
    let ano_mes = ChaveAcesso::parse(&nota.chave).map_err(texto)?.ano_mes();
    let raiz = pasta_raiz(banco).await?;
    let pasta = pasta_notas::pasta_mes(
        &raiz,
        nota.ambiente,
        &empresa.razao_social,
        empresa.cnpj.as_str(),
        ano_mes,
    );
    std::fs::create_dir_all(&pasta).map_err(|e| format!("não foi possível criar a pasta {}: {e}", pasta.display()))?;
    let mut gravou = false;
    let mut problemas = Vec::new();
    for (nome, conteudo) in &docs.xmls {
        let caminho = pasta.join(nome);
        match pasta_notas::gravar_xml(&caminho, conteudo) {
            Ok(Gravacao::Gravado) => gravou = true,
            Ok(Gravacao::JaExistia) => {}
            Ok(Gravacao::Conflito) => problemas.push(format!(
                "{} já existe com outro conteúdo e não foi sobrescrito",
                caminho.display()
            )),
            Err(e) => problemas.push(format!("não foi possível gravar {}: {e}", caminho.display())),
        }
    }
    if docs.tem_danfe {
        let caminho = pasta.join(nome_danfe(&nota.chave));
        let fontes = estado.fontes_danfe;
        let gerar = || {
            let fontes = fontes().map_err(|e| format!("DANFE: {e}"))?;
            docs.danfe(&fontes)
        };
        match pasta_notas::gravar_danfe(&caminho, gerar, substituir_danfe) {
            Ok(Gravacao::Gravado) => gravou = true,
            Ok(_) => {}
            // O DANFE da nota autorizada continua na pasta: sem as fontes, ou aberto no leitor de
            // PDF e por isso não trocado. "Gravar as que faltam" não o refaz enquanto ele existir.
            Err(e) if substituir_danfe && caminho.exists() => problemas.push(format!(
                "{} ainda é o DANFE de antes do cancelamento ({e}); apague-o e use \"Gravar as que faltam na pasta\" (se o PDF estiver aberto, feche-o antes)",
                caminho.display()
            )),
            Err(e) => problemas.push(format!("não foi possível gravar {}: {e}", caminho.display())),
        }
    }
    Ok((gravou, problemas))
}

/// Uma nota que "Gravar as que faltam" pulou ou não conseguiu gravar, com o motivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotaNaoGravada {
    pub nota_id: i64,
    pub ambiente: Ambiente,
    pub serie: u16,
    pub numero: u32,
    pub motivo: String,
}

/// O que "Gravar as que faltam" fez (R8).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumoGravacao {
    /// Notas com algum arquivo gravado agora.
    pub gravadas: usize,
    /// Notas que já tinham todos os arquivos na pasta.
    pub completas: usize,
    pub puladas: Vec<NotaNaoGravada>,
    pub falhas: Vec<NotaNaoGravada>,
}

/// "Gravar as que faltam na pasta" (R8): para o emitente, nos dois ambientes, grava o que falta de
/// cada nota autorizada, denegada ou cancelada (o DANFE só se não existir). Pula a nota com
/// cancelamento pendente de confirmação. Não ocupa o emitente (só lê o banco), mas o cofre não é
/// bloqueado no meio.
pub async fn gravar_as_que_faltam(estado: &Estado, empresa_id: i64) -> R<ResumoGravacao> {
    let _gravacao = GravacaoEmAndamento::marcar(estado);
    let banco = estado.sessao()?.banco;
    banco.empresa(empresa_id).await.map_err(texto)?;
    let mut resumo = ResumoGravacao::default();
    for ambiente in [Ambiente::Producao, Ambiente::Homologacao] {
        for nota in banco.notas(empresa_id, ambiente).await.map_err(texto)? {
            if !matches!(
                nota.situacao,
                Situacao::Autorizada | Situacao::Denegada | Situacao::Cancelada
            ) {
                continue;
            }
            let nao_gravada = |motivo: String| NotaNaoGravada {
                nota_id: nota.id,
                ambiente: nota.ambiente,
                serie: nota.serie,
                numero: nota.numero,
                motivo,
            };
            if banco.cancelamento_pendente(nota.id).await.map_err(texto)?.is_some() {
                resumo.puladas.push(nao_gravada(
                    "cancelamento pendente de confirmação; use \"Consultar na SEFAZ\" antes".into(),
                ));
                continue;
            }
            match gravar_nota(estado, &banco, nota.id, false).await {
                Ok(ResultadoGravacao::Gravada) => resumo.gravadas += 1,
                Ok(ResultadoGravacao::Completa) => resumo.completas += 1,
                Ok(ResultadoGravacao::ComProblema(motivo)) | Err(motivo) => resumo.falhas.push(nao_gravada(motivo)),
            }
        }
    }
    let identificar = |lista: &[NotaNaoGravada]| {
        lista
            .iter()
            .map(|n| format!("{} série {} número {}", n.ambiente.texto(), n.serie, n.numero))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut detalhe = format!(
        "gravadas {}, já completas {}, puladas {}, com falha {}",
        resumo.gravadas,
        resumo.completas,
        resumo.puladas.len(),
        resumo.falhas.len()
    );
    if !resumo.puladas.is_empty() {
        detalhe.push_str(&format!(
            "; puladas por cancelamento pendente: {}",
            identificar(&resumo.puladas)
        ));
    }
    if !resumo.falhas.is_empty() {
        detalhe.push_str(&format!("; com falha: {}", identificar(&resumo.falhas)));
    }
    banco
        .auditar("notas_gravadas_na_pasta", Some(empresa_id), Some(&detalhe))
        .await
        .map_err(texto)?;
    tracing::info!(
        empresa_id,
        gravadas = resumo.gravadas,
        completas = resumo.completas,
        puladas = resumo.puladas.len(),
        falhas = resumo.falhas.len(),
        "gravar as que faltam na pasta das notas"
    );
    Ok(resumo)
}

/// A pasta, se já existe. Abrir nunca cria a pasta (R10, CA15).
fn existente(pasta: PathBuf) -> R<PathBuf> {
    if pasta.is_dir() {
        Ok(pasta)
    } else {
        Err(format!(
            "a pasta {} ainda não existe: nenhuma nota foi gravada nela",
            pasta.display()
        ))
    }
}

/// A pasta raiz das notas, para "Abrir" em Configurações.
pub async fn pasta_raiz_existente(estado: &Estado) -> R<PathBuf> {
    existente(pasta_raiz(&estado.sessao()?.banco).await?)
}

/// A pasta do emitente no ambiente (`[Homologação\]<RAZÃO - CNPJ>`), para "Abrir pasta" na tela
/// Notas (R10).
pub async fn pasta_do_emitente(estado: &Estado, empresa_id: i64, ambiente: Ambiente) -> R<PathBuf> {
    let banco = estado.sessao()?.banco;
    let empresa = banco.empresa(empresa_id).await.map_err(texto)?;
    let raiz = pasta_raiz(&banco).await?;
    existente(pasta_notas::pasta_emitente(
        &raiz,
        ambiente,
        &empresa.razao_social,
        empresa.cnpj.as_str(),
    ))
}

/// A pasta do mês da nota autorizada, denegada ou cancelada, para "Abrir pasta" no detalhe (R10).
pub async fn pasta_da_nota(estado: &Estado, empresa_id: i64, nota_id: i64) -> R<PathBuf> {
    let banco = estado.sessao()?.banco;
    let nota = banco.nota(nota_id).await.map_err(texto)?;
    if nota.empresa_id != empresa_id {
        return Err("esta nota não é do emitente escolhido".into());
    }
    if !matches!(
        nota.situacao,
        Situacao::Autorizada | Situacao::Denegada | Situacao::Cancelada
    ) {
        return Err("só a nota autorizada, denegada ou cancelada fica na pasta das notas".into());
    }
    let empresa = banco.empresa(empresa_id).await.map_err(texto)?;
    let raiz = pasta_raiz(&banco).await?;
    existente(pasta_notas::pasta_mes(
        &raiz,
        nota.ambiente,
        &empresa.razao_social,
        empresa.cnpj.as_str(),
        ChaveAcesso::parse(&nota.chave).map_err(texto)?.ano_mes(),
    ))
}

/// Abre a pasta no gerenciador de arquivos do sistema. O caminho vai como argumento, nunca por
/// shell (restrição de segurança da spec). Adaptado de `abrir_no_sistema` do Emissor de NFS-e.
pub fn abrir_no_sistema(pasta: &Path) -> R<()> {
    let programa = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(programa)
        .arg(pasta)
        .spawn()
        .map(drop)
        .map_err(|e| format!("não foi possível abrir {}: {e}", pasta.display()))
}
