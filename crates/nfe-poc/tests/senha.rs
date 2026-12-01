//! CA16 (R10, R14): a senha só vem do leitor (terminal sem eco na CLI), nunca de argumento nem de
//! variável de ambiente, e não aparece em mensagens.

mod comum;

use std::process::Command;

use comum::*;
use nfe_core::Cnpj;
use nfe_poc::certificado::abrir;

/// Um arquivo por teste: os testes rodam em paralelo e não podem gravar o mesmo caminho.
fn pfx_temporario(nome: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("nfe-poc-senha-{nome}-{}.pfx", std::process::id()));
    std::fs::write(&p, PFX).unwrap();
    p
}

#[test]
fn senha_vem_do_leitor() {
    let pfx = pfx_temporario("senha_vem_do_leitor");
    let emitente = Cnpj::parse("11222333000181").unwrap();
    abrir(&pfx, &emitente, &LeitorFixo("1234"), agora().to_utc()).unwrap();
}

#[test]
fn senha_errada_nao_aparece_na_mensagem() {
    let pfx = pfx_temporario("senha_errada_nao_aparece_na_mensagem");
    let emitente = Cnpj::parse("11222333000181").unwrap();
    let segredo = "segredo-que-nao-pode-vazar-9f3a";
    let erro = abrir(&pfx, &emitente, &LeitorFixo(segredo), agora().to_utc()).unwrap_err();
    let texto = format!("{erro:#} {erro:?}");
    assert!(texto.contains("senha errada"), "{texto}");
    assert!(!texto.contains(segredo), "{texto}");
}

#[test]
fn recusa_certificado_de_outro_cnpj() {
    let pfx = pfx_temporario("recusa_certificado_de_outro_cnpj");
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

/// Conta as leituras e guarda as perguntas feitas.
struct LeitorEspiao(std::cell::RefCell<Vec<String>>);

impl nfe_poc::certificado::LeitorSenha for LeitorEspiao {
    fn ler(&self, pergunta: &str) -> std::io::Result<zeroize::Zeroizing<String>> {
        self.0.borrow_mut().push(pergunta.to_string());
        Ok(zeroize::Zeroizing::new("1234".to_string()))
    }
}

#[test]
fn senha_e_pedida_uma_vez_sem_eco_e_nao_vai_para_a_saida() {
    let pfx = pfx_temporario("uma_vez");
    let emitente = Cnpj::parse("11222333000181").unwrap();
    let leitor = LeitorEspiao(Default::default());
    let certificado = abrir(&pfx, &emitente, &leitor, agora().to_utc()).unwrap();
    assert_eq!(leitor.0.borrow().len(), 1);
    assert!(leitor.0.borrow()[0].contains("não aparece ao digitar"));

    // Fluxo completo com o certificado aberto: nada gravado nem impresso contém o .pfx.
    let saida = saida_temporaria("senha-fluxo");
    let sefaz = SefazSimulada::com(vec![Ok(nfe_xml::retornos::exemplos::ret_envi_rejeicao(
        "225",
        "Rejeicao: Falha no Schema XML",
    ))]);
    let amb = nfe_poc::Ambiente {
        sefaz: &sefaz,
        validador: &ValidadorAceita,
        saida: &saida,
        agora: agora(),
    };
    let mut out = Vec::new();
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    rt.block_on(nfe_poc::emitir::emitir(
        &amb,
        &nfe_xml::nfe::dados_de_exemplo(),
        &certificado,
        false,
        &mut out,
    ))
    .unwrap();
    let mut textos = vec![out];
    for nome in saida.nomes() {
        assert!(!nome.ends_with(".pfx") && !nome.ends_with(".p12"), "{nome}");
        textos.push(std::fs::read(saida.caminho(&nome)).unwrap());
    }
    for t in textos {
        assert!(!t.windows(PFX.len()).any(|w| w == PFX));
        assert!(!String::from_utf8_lossy(&t).to_lowercase().contains("senha"));
    }
}
