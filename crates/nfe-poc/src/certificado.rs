//! Abertura do certificado A1 (R10, R14): a senha vem só do terminal, sem eco, e não é
//! guardada além do necessário (`Zeroizing`). Nunca vem de argumento nem de variável de ambiente.

use std::io::Write;
use std::path::Path;

use anyhow::{Context, bail};
use chrono::{DateTime, Utc};
use nfe_cert::CertificadoA1;
use nfe_core::Cnpj;
use zeroize::Zeroizing;

/// Quem fornece a senha. Na CLI é o terminal; nos testes, um leitor fixo.
pub trait LeitorSenha {
    fn ler(&self, pergunta: &str) -> std::io::Result<Zeroizing<String>>;
}

/// Lê do terminal sem eco (`rpassword`).
pub struct Terminal;

impl LeitorSenha for Terminal {
    fn ler(&self, pergunta: &str) -> std::io::Result<Zeroizing<String>> {
        // A pergunta sai pelo stderr da biblioteca padrão, que no console do Windows escreve em
        // UTF-16: o `prompt_password` do rpassword manda os bytes UTF-8 crus para o console, e os
        // acentos viram lixo na página de código do terminal.
        let mut erro = std::io::stderr();
        write!(erro, "{pergunta}")?;
        erro.flush()?;
        rpassword::read_password().map(Zeroizing::new)
    }
}

/// Abre o `.pfx` e confere validade, uso para autenticação de cliente e CNPJ do emitente,
/// antes de montar qualquer documento.
pub fn abrir(
    pfx: &Path,
    emitente: &Cnpj,
    leitor: &impl LeitorSenha,
    agora: DateTime<Utc>,
) -> anyhow::Result<CertificadoA1> {
    let bytes = Zeroizing::new(
        std::fs::read(pfx).with_context(|| format!("não foi possível ler o certificado {}", pfx.display()))?,
    );
    let senha = leitor
        .ler("Senha do certificado (não aparece ao digitar): ")
        .context("não foi possível ler a senha do terminal")?;
    let certificado = CertificadoA1::carregar(&bytes, &senha)
        .map_err(|e| anyhow::anyhow!("não foi possível abrir o certificado (senha errada ou arquivo inválido): {e}"))?;
    let info = certificado.info();
    if info.vencido_em(agora) {
        bail!("o certificado venceu em {}", info.valido_ate);
    }
    if !info.client_auth {
        bail!("o certificado não tem o uso \"autenticação de cliente\" exigido pelo mTLS da SEFAZ");
    }
    if !info.pertence_a(emitente) {
        bail!("o certificado não é do CNPJ do emitente {emitente} (mesma raiz)");
    }
    Ok(certificado)
}
