//! CA16 (R10, R14): a senha só vem do leitor (terminal sem eco na CLI), nunca de argumento nem de
//! variável de ambiente, e não aparece em mensagens.

mod comum;

use std::process::Command;

use comum::*;
use nfe_core::Cnpj;
use nfe_poc::certificado::abrir;

fn pfx_temporario() -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("nfe-poc-senha-{}.pfx", std::process::id()));
    std::fs::write(&p, PFX).unwrap();
    p
}

#[test]
fn senha_vem_do_leitor() {
    let pfx = pfx_temporario();
    let emitente = Cnpj::parse("11222333000181").unwrap();
    abrir(&pfx, &emitente, &LeitorFixo("1234"), agora().to_utc()).unwrap();
}

#[test]
fn senha_errada_nao_aparece_na_mensagem() {
    let pfx = pfx_temporario();
    let emitente = Cnpj::parse("11222333000181").unwrap();
    let segredo = "segredo-que-nao-pode-vazar-9f3a";
    let erro = abrir(&pfx, &emitente, &LeitorFixo(segredo), agora().to_utc()).unwrap_err();
    let texto = format!("{erro:#} {erro:?}");
    assert!(texto.contains("senha errada"), "{texto}");
    assert!(!texto.contains(segredo), "{texto}");
}

#[test]
fn recusa_certificado_de_outro_cnpj() {
    let pfx = pfx_temporario();
    let outro = Cnpj::parse("12ABC34501DE35").unwrap();
    let erro = abrir(&pfx, &outro, &LeitorFixo("1234"), agora().to_utc()).unwrap_err();
    assert!(format!("{erro:#}").contains("não é do CNPJ do emitente"));
}

#[test]
fn cli_nao_aceita_senha_por_argumento_nem_por_ambiente() {
    let bin = env!("CARGO_BIN_EXE_nfe-poc");
    let saida = Command::new(bin).args(["--senha", "x", "status"]).output().unwrap();
    assert!(!saida.status.success());
    assert!(String::from_utf8_lossy(&saida.stderr).contains("--senha"));

    // Com variáveis de ambiente "tentadoras" e sem terminal, a CLI não abre o certificado: falha
    // antes, na configuração inexistente, sem ler senha de lugar nenhum.
    let saida = Command::new(bin)
        .args(["--config", "nao-existe.toml", "status"])
        .env("NFE_PFX_SENHA", "x")
        .env("NFSE_PFX_SENHA", "x")
        .output()
        .unwrap();
    assert!(!saida.status.success());
    assert!(String::from_utf8_lossy(&saida.stderr).contains("configuração"));
}
