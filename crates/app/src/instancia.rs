//! Uma instância só do app por pasta de dados: a segunda avisa e sai, em vez de abrir o mesmo
//! banco (spec 0002, casos de borda). A trava é um lock exclusivo do sistema operacional sobre
//! `emissor-nfe.trava`, solto sozinho quando o processo termina, mesmo num travamento (ADR 0007).

use std::fs::{File, TryLockError};
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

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

/// Como [`adquirir`], mas espera até `espera` pela trava. No reinício depois da atualização
/// (spec 0017, R8), o processo novo começa antes de o antigo sair e soltar a trava; sem a espera,
/// ele diria que o app já está aberto e fecharia.
pub fn adquirir_esperando(dados: &Path, espera: Duration) -> io::Result<Option<Trava>> {
    let limite = Instant::now() + espera;
    loop {
        if let Some(trava) = adquirir(dados)? {
            return Ok(Some(trava));
        }
        if Instant::now() >= limite {
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Spec 0017, R8: no reinício depois da atualização, o processo novo nasce antes de o antigo
    /// sair; ele espera a trava ser solta em vez de dizer que o app já está aberto.
    #[test]
    fn espera_a_trava_ser_solta() {
        let dir = std::env::temp_dir().join(format!("emissor-nfe-trava-espera-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let antiga = adquirir(&dir).unwrap().expect("a instância antiga pega a trava");
        let soltar = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(antiga);
        });
        let nova = adquirir_esperando(&dir, Duration::from_secs(5)).unwrap();
        soltar.join().unwrap();
        assert!(nova.is_some(), "a nova pega a trava quando a antiga sai");
        assert!(
            adquirir_esperando(&dir, Duration::from_millis(200)).unwrap().is_none(),
            "com a trava presa, desiste"
        );
        drop(nova);
        let _ = std::fs::remove_dir_all(&dir);
    }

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
