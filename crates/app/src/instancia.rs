//! Uma instância só do app por pasta de dados: a segunda avisa e sai, em vez de abrir o mesmo
//! banco (spec 0002, casos de borda). A trava é um lock exclusivo do sistema operacional sobre
//! `emissor-nfe.trava`, solto sozinho quando o processo termina, mesmo num travamento (ADR 0007).

use std::fs::{File, TryLockError};
use std::io;
use std::path::Path;

pub const NOME_TRAVA: &str = "emissor-nfe.trava";

/// Enquanto existir, nenhuma outra instância abre a mesma pasta de dados.
#[derive(Debug)]
pub struct Trava {
    _arquivo: File,
}

/// `Ok(None)` quando outra instância já segura a trava.
pub fn adquirir(dados: &Path) -> io::Result<Option<Trava>> {
    let arquivo = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dados.join(NOME_TRAVA))?;
    match arquivo.try_lock() {
        Ok(()) => Ok(Some(Trava { _arquivo: arquivo })),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn segunda_instancia_recusada() {
        let dir = std::env::temp_dir().join(format!("emissor-nfe-trava-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let primeira = adquirir(&dir).unwrap().expect("a primeira pega a trava");
        assert!(adquirir(&dir).unwrap().is_none(), "a segunda não pode abrir");
        drop(primeira);
        assert!(adquirir(&dir).unwrap().is_some(), "solta ao fechar");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
