//! Senha mestra: criar o cofre na primeira abertura, abrir, bloquear (spec 0002, R3 e R4).

use std::sync::Arc;

use serde::Serialize;
use zeroize::Zeroizing;

use nfe_db::{Banco, ErroBanco, ErroCofre};

use crate::{Estado, R, Sessao, texto};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SituacaoCofre {
    pub existe: bool,
    pub aberto: bool,
}

pub async fn situacao(estado: &Estado) -> R<SituacaoCofre> {
    Ok(SituacaoCofre {
        existe: Banco::cofre_existe(estado.caminho_banco()).await.map_err(texto)?,
        aberto: estado.aberto(),
    })
}

/// Primeira abertura: cria `emissor-nfe.cofre` e `emissor-nfe.db` com a senha mestra.
pub async fn criar(estado: &Estado, senha: String) -> R<()> {
    let senha = Zeroizing::new(senha);
    let (banco, cofre) = Banco::criar_protegido(estado.caminho_banco(), senha.to_string())
        .await
        .map_err(texto)?;
    iniciar(estado, banco, cofre).await
}

/// Abre o banco com a senha mestra. Senha errada não apaga nem recria nada; as tentativas erradas
/// vão para a auditoria na próxima abertura (o banco não abre sem a senha certa).
pub async fn abrir(estado: &Estado, senha: String) -> R<()> {
    let senha = Zeroizing::new(senha);
    match Banco::abrir_protegido(estado.caminho_banco(), senha.to_string()).await {
        Ok((banco, cofre)) => iniciar(estado, banco, cofre).await,
        Err(ErroBanco::Cofre(ErroCofre::SenhaIncorreta)) => {
            if let Ok(mut n) = estado.senhas_erradas.lock() {
                *n += 1;
            }
            tracing::warn!("senha mestra incorreta");
            Err(ErroCofre::SenhaIncorreta.to_string())
        }
        Err(e) => Err(texto(e)),
    }
}

async fn iniciar(estado: &Estado, banco: Banco, cofre: nfe_db::Cofre) -> R<()> {
    let erradas = estado
        .senhas_erradas
        .lock()
        .map(|mut n| std::mem::take(&mut *n))
        .unwrap_or(0);
    if erradas > 0 {
        banco
            .auditar(
                "senha_incorreta",
                None,
                Some(&format!("{erradas} tentativa(s) antes desta abertura")),
            )
            .await
            .map_err(texto)?;
    }
    banco.auditar("cofre_aberto", None, None).await.map_err(texto)?;
    let anterior = estado.trocar_sessao(Some(Sessao {
        banco,
        cofre: Arc::new(cofre),
    }));
    if let Some(s) = anterior {
        s.banco.fechar().await;
    }
    tracing::info!("cofre aberto");
    Ok(())
}

/// Descarta a chave da memória e fecha o banco; os comandos de dados voltam a responder
/// "cofre bloqueado" até a senha ser informada de novo.
pub async fn bloquear(estado: &Estado) -> R<()> {
    if let Some(sessao) = estado.trocar_sessao(None) {
        sessao
            .banco
            .auditar("cofre_bloqueado", None, None)
            .await
            .map_err(texto)?;
        sessao.banco.fechar().await;
        tracing::info!("cofre bloqueado");
    }
    Ok(())
}
