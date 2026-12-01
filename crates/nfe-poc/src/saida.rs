//! Pasta de saída: XML enviados e retornados (R11). Arquivos de autorização (`procNFe`,
//! `procEvento`, inutilização homologada) nunca são sobrescritos; pedidos repetidos de evento e de
//! inutilização ganham um sufixo de tentativa em vez de apagar os anteriores.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::Context;

#[derive(Debug, Clone)]
pub struct Saida {
    pasta: PathBuf,
}

impl Saida {
    pub fn new(pasta: impl Into<PathBuf>) -> Self {
        Self { pasta: pasta.into() }
    }

    pub fn pasta(&self) -> &Path {
        &self.pasta
    }

    pub fn caminho(&self, nome: &str) -> PathBuf {
        self.pasta.join(nome)
    }

    pub fn existe(&self, nome: &str) -> bool {
        self.caminho(nome).is_file()
    }

    pub fn ler(&self, nome: &str) -> anyhow::Result<String> {
        let c = self.caminho(nome);
        std::fs::read_to_string(&c).with_context(|| format!("não foi possível ler {}", c.display()))
    }

    /// Nomes dos arquivos da pasta (vazio se ela ainda não existe).
    pub fn nomes(&self) -> Vec<String> {
        let Ok(entradas) = std::fs::read_dir(&self.pasta) else {
            return Vec::new();
        };
        entradas
            .filter_map(Result::ok)
            .filter_map(|e| e.file_name().into_string().ok())
            .collect()
    }

    /// Primeira tentativa (1, 2, ...) cujo arquivo, com o nome que `nome` dá a ela, ainda não existe.
    pub fn proxima_tentativa(&self, nome: impl Fn(u32) -> String) -> u32 {
        (1..).find(|&n| !self.existe(&nome(n))).unwrap_or(1)
    }

    /// Grava (ou substitui) um arquivo.
    pub fn gravar(&self, nome: &str, conteudo: &str) -> anyhow::Result<PathBuf> {
        std::fs::create_dir_all(&self.pasta)
            .with_context(|| format!("não foi possível criar {}", self.pasta.display()))?;
        let c = self.caminho(nome);
        std::fs::write(&c, conteudo).with_context(|| format!("não foi possível gravar {}", c.display()))?;
        Ok(c)
    }

    /// Grava um arquivo que não pode existir ainda.
    pub fn gravar_novo(&self, nome: &str, conteudo: &str) -> anyhow::Result<PathBuf> {
        std::fs::create_dir_all(&self.pasta)
            .with_context(|| format!("não foi possível criar {}", self.pasta.display()))?;
        let c = self.caminho(nome);
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&c)
            .with_context(|| format!("{} já existe ou não pôde ser criado; nada foi sobrescrito", c.display()))?;
        f.write_all(conteudo.as_bytes())
            .and_then(|()| f.sync_all())
            .with_context(|| format!("não foi possível gravar {}", c.display()))?;
        Ok(c)
    }
}
