//! Estado do app: a pasta de dados e, com o cofre aberto, o banco e a chave.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use nfe_db::{Banco, Cofre};

use crate::R;

/// Resposta de todo comando de dados com o cofre fechado (spec 0002, CA4).
pub const COFRE_BLOQUEADO: &str = "cofre bloqueado";

/// Nome do banco na pasta de dados; o cabeçalho do cofre fica ao lado (`emissor-nfe.cofre`).
pub const NOME_BANCO: &str = "emissor-nfe.db";

/// Senhas mestras erradas ainda não auditadas, na pasta de dados. Guarda só o número; vai para a
/// auditoria quando o banco abrir (spec 0002, R11).
pub const NOME_SENHAS_ERRADAS: &str = "emissor-nfe.senhas-erradas";

/// O que só existe com o cofre aberto. Clonar é barato: o banco é um pool e a chave fica num `Arc`,
/// zerada quando o último clone some.
#[derive(Clone)]
pub struct Sessao {
    pub banco: Banco,
    pub cofre: Arc<Cofre>,
}

pub struct Estado {
    /// Pasta de dados do app: banco cifrado, cabeçalho do cofre, trava de instância e logs.
    pub dados: PathBuf,
    /// Lock síncrono, segurado só para clonar ou trocar: nunca atravessa um `await`.
    sessao: RwLock<Option<Sessao>>,
    /// Arquivos escolhidos no diálogo do sistema nesta sessão. A interface só conhece o índice,
    /// nunca o caminho (spec 0002, invariante "o caminho de arquivo nunca vem da interface").
    pub(crate) arquivos_escolhidos: Mutex<Vec<PathBuf>>,
    /// Emitentes com "Status da SEFAZ" em andamento: uma consulta por vez (spec 0002).
    pub(crate) status_em_andamento: Mutex<HashSet<i64>>,
}

impl Estado {
    pub fn novo(dados: PathBuf) -> Self {
        Self {
            dados,
            sessao: RwLock::new(None),
            arquivos_escolhidos: Mutex::new(Vec::new()),
            status_em_andamento: Mutex::new(HashSet::new()),
        }
    }

    pub fn caminho_banco(&self) -> PathBuf {
        self.dados.join(NOME_BANCO)
    }

    /// Contagem de senhas mestras erradas ainda não auditadas (só o número), ao lado do banco.
    pub fn caminho_senhas_erradas(&self) -> PathBuf {
        self.dados.join(NOME_SENHAS_ERRADAS)
    }

    /// Há alguma consulta de "Status da SEFAZ" em andamento?
    pub fn status_em_andamento(&self) -> bool {
        !self
            .status_em_andamento
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty()
    }

    /// A sessão aberta, ou "cofre bloqueado".
    pub fn sessao(&self) -> R<Sessao> {
        self.sessao
            .read()
            .ok()
            .and_then(|s| s.clone())
            .ok_or_else(|| COFRE_BLOQUEADO.to_string())
    }

    pub fn aberto(&self) -> bool {
        self.sessao.read().is_ok_and(|s| s.is_some())
    }

    /// Troca a sessão e devolve a anterior (para fechar o banco).
    pub(crate) fn trocar_sessao(&self, nova: Option<Sessao>) -> Option<Sessao> {
        self.sessao
            .write()
            .ok()
            .and_then(|mut s| std::mem::replace(&mut *s, nova))
    }
}
