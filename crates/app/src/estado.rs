//! Estado do app: a pasta de dados e, com o cofre aberto, o banco e a chave.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use nfe_db::{Banco, Cofre};
use nfe_pdf::{ErroFonte, Fontes};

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
    /// Emitentes com uma operação na SEFAZ em andamento (status, emissão, cancelamento, carta de correção ou consulta da
    /// nota): uma por vez em cada emitente (spec 0002; spec 0003, R13; spec 0005, R10).
    pub(crate) em_andamento: Mutex<HashSet<i64>>,
    /// Gravações na pasta das notas em andamento (spec 0009): não ocupam o emitente, mas o cofre
    /// não pode ser bloqueado no meio.
    gravacoes: AtomicUsize,
    /// Uma gravação de nota na pasta das notas por vez: quem grava relê a nota dentro da trava, e
    /// o DANFE normal de uma gravação que começou antes do cancelamento nunca fica por cima do
    /// cancelado (spec 0009). Atravessa `await` (é do tokio).
    pub(crate) gravacao_pasta: tokio::sync::Mutex<()>,
    /// De onde vêm as fontes do DANFE gravado na pasta das notas. Os testes trocam por outras.
    pub fontes_danfe: fn() -> Result<Fontes, ErroFonte>,
}

impl Estado {
    pub fn novo(dados: PathBuf) -> Self {
        Self {
            dados,
            sessao: RwLock::new(None),
            arquivos_escolhidos: Mutex::new(Vec::new()),
            em_andamento: Mutex::new(HashSet::new()),
            gravacoes: AtomicUsize::new(0),
            gravacao_pasta: tokio::sync::Mutex::new(()),
            fontes_danfe: Fontes::do_sistema,
        }
    }

    pub fn caminho_banco(&self) -> PathBuf {
        self.dados.join(NOME_BANCO)
    }

    /// Contagem de senhas mestras erradas ainda não auditadas (só o número), ao lado do banco.
    pub fn caminho_senhas_erradas(&self) -> PathBuf {
        self.dados.join(NOME_SENHAS_ERRADAS)
    }

    /// Há alguma operação na SEFAZ (status, emissão ou consulta) ou gravação na pasta das notas
    /// em andamento?
    pub fn operacao_em_andamento(&self) -> bool {
        self.gravacoes.load(Ordering::SeqCst) > 0
            || !self.em_andamento.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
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

/// Marca o emitente com uma operação na SEFAZ em andamento e desmarca ao sair, mesmo com erro.
pub(crate) struct EmAndamento<'a> {
    estado: &'a Estado,
    empresa_id: i64,
}

impl<'a> EmAndamento<'a> {
    /// Recusa se o emitente já tem uma operação em andamento. Marcar antes do primeiro `await`:
    /// assim "Bloquear" já vê a operação e não fecha o banco no meio.
    pub(crate) fn marcar(estado: &'a Estado, empresa_id: i64) -> R<Self> {
        let mut lista = estado.em_andamento.lock().unwrap_or_else(|e| e.into_inner());
        if !lista.insert(empresa_id) {
            return Err(
                "já há uma consulta de status, emissão, cancelamento, carta de correção ou consulta de nota em andamento para este emitente; aguarde"
                    .into(),
            );
        }
        Ok(Self { estado, empresa_id })
    }
}

impl Drop for EmAndamento<'_> {
    fn drop(&mut self) {
        // Mesmo com o mutex envenenado: senão o emitente ficaria "em andamento" até reiniciar.
        self.estado
            .em_andamento
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.empresa_id);
    }
}

/// Marca uma gravação na pasta das notas em andamento e desmarca ao sair, mesmo com erro.
pub(crate) struct GravacaoEmAndamento<'a> {
    estado: &'a Estado,
}

impl<'a> GravacaoEmAndamento<'a> {
    pub(crate) fn marcar(estado: &'a Estado) -> Self {
        estado.gravacoes.fetch_add(1, Ordering::SeqCst);
        Self { estado }
    }
}

impl Drop for GravacaoEmAndamento<'_> {
    fn drop(&mut self) {
        self.estado.gravacoes.fetch_sub(1, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Um pânico com o mutex preso não deixa o emitente "em andamento" para sempre.
    #[test]
    fn mutex_envenenado_ainda_libera_o_emitente() {
        let estado = Estado::novo(std::env::temp_dir());
        let _ = std::thread::scope(|s| {
            s.spawn(|| {
                let _lista = estado.em_andamento.lock().unwrap();
                panic!("envenena o mutex");
            })
            .join()
        });
        assert!(estado.em_andamento.is_poisoned());
        drop(EmAndamento::marcar(&estado, 1).unwrap());
        assert!(!estado.operacao_em_andamento());
        let marcado = EmAndamento::marcar(&estado, 1).unwrap();
        assert!(EmAndamento::marcar(&estado, 1).is_err());
        drop(marcado);
    }

    /// Spec 0009: com uma gravação na pasta das notas em andamento, o cofre não é bloqueado.
    #[test]
    fn gravacao_conta_como_operacao_em_andamento() {
        let estado = Estado::novo(std::env::temp_dir());
        let a = GravacaoEmAndamento::marcar(&estado);
        let b = GravacaoEmAndamento::marcar(&estado);
        assert!(estado.operacao_em_andamento());
        drop(a);
        assert!(estado.operacao_em_andamento());
        drop(b);
        assert!(!estado.operacao_em_andamento());
    }
}
