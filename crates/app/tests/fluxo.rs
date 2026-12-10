//! CA13 (R11, R12): depois de um fluxo completo, nem a auditoria nem o log guardam a senha mestra,
//! a senha do `.pfx` ou os bytes do `.pfx`.

use std::path::PathBuf;
use std::time::Duration;

use emissor_nfe::servicos::{certificados, cofre, empresas, status};
use emissor_nfe::{Estado, registro};
use nfe_db::empresas::FormularioEmpresa;
use nfe_sefaz::{ErroSefaz, Sefaz, Servico};
use nfe_xml::retornos::exemplos::ret_status;

const SENHA_MESTRA: &str = "frase secreta do escritório";
const SENHA_PFX: &str = "1234";

struct Sefaz107;

impl Sefaz for Sefaz107 {
    async fn enviar(&self, _: Servico, _: &str) -> Result<String, ErroSefaz> {
        Ok(ret_status("107", "Servico em Operacao"))
    }
}

fn pfx_de_teste() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../nfe-cert/tests/fixtures/teste-ecnpj-aes.pfx")
}

fn contem(palheiro: &[u8], agulha: &[u8]) -> bool {
    palheiro.windows(agulha.len()).any(|w| w == agulha)
}

#[tokio::test]
async fn nenhum_segredo_em_auditoria_ou_log() {
    let dir = std::env::temp_dir().join(format!("emissor-nfe-app-fluxo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    registro::iniciar(&dir);
    let estado = Estado::novo(dir.clone());

    // Fluxo completo, com uma senha mestra errada no meio.
    cofre::criar(&estado, SENHA_MESTRA.into()).await.unwrap();
    let id = empresas::salvar(
        &estado,
        None,
        FormularioEmpresa {
            cnpj: "11222333000181".into(),
            razao_social: "EMPRESA TESTE LTDA".into(),
            logradouro: "Rua das Flores".into(),
            numero: "100".into(),
            bairro: "Centro".into(),
            codigo_municipio: "3550308".into(),
            municipio: "São Paulo".into(),
            uf: "SP".into(),
            cep: "01310100".into(),
            ie: "110042490114".into(),
            crt: 1,
            ..Default::default()
        },
    )
    .await
    .unwrap()
    .id;
    let arquivo = certificados::registrar_arquivo(&estado, pfx_de_teste());
    let erro = certificados::importar(&estado, id, arquivo.id, "senha-errada-do-pfx".into())
        .await
        .unwrap_err();
    assert!(!erro.contains("senha-errada-do-pfx"));
    certificados::importar(&estado, id, arquivo.id, SENHA_PFX.into())
        .await
        .unwrap();
    let thumbprint = empresas::detalhe(&estado, id).await.unwrap().certificados[0]
        .thumbprint
        .clone();
    status::consultar(&estado, id, |_, _| Ok(Sefaz107)).await.unwrap();
    cofre::bloquear(&estado).await.unwrap();
    assert!(cofre::abrir(&estado, "senha mestra errada!".into()).await.is_err());
    cofre::abrir(&estado, SENHA_MESTRA.into()).await.unwrap();

    // Auditoria: as ações esperadas, sem segredo. O thumbprint (hexadecimal) sai antes da busca
    // pela senha curta do .pfx, que poderia aparecer nele por acaso.
    let auditoria = estado.sessao().unwrap().banco.auditoria(100).await.unwrap();
    let acoes: Vec<&str> = auditoria.iter().map(|(_, a, _, _)| a.as_str()).collect();
    for esperada in [
        "cofre_criado",
        "cofre_aberto",
        "empresa_cadastrada",
        "certificado_importado",
        "status_consultado",
        "cofre_bloqueado",
        "senha_incorreta",
    ] {
        assert!(acoes.contains(&esperada), "falta {esperada} em {acoes:?}");
    }
    let texto_auditoria: String = auditoria
        .iter()
        .map(|(quando, acao, _, detalhe)| format!("{quando} {acao} {}\n", detalhe.as_deref().unwrap_or("")))
        .collect();
    // O horário da auditoria (`…T08:12:34Z`) também pode conter "1234"; fica de fora da busca.
    let sem_thumbprint: String = auditoria
        .iter()
        .map(|(_, acao, _, detalhe)| {
            format!(
                "{acao} {}
",
                detalhe.as_deref().unwrap_or("")
            )
        })
        .collect::<String>()
        .replace(&thumbprint, "");
    assert!(!texto_auditoria.contains(SENHA_MESTRA));
    assert!(!sem_thumbprint.contains(SENHA_PFX), "{texto_auditoria}");
    assert!(!texto_auditoria.contains("senha mestra errada!"));

    // Log: o gravador é assíncrono; espera a última linha do fluxo chegar ao arquivo.
    let mut log = String::new();
    for _ in 0..100 {
        log = registro::ultimas_linhas(&dir, 10_000);
        if log.matches("cofre aberto").count() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(log.contains("status da SEFAZ consultado"), "log incompleto:\n{log}");
    assert!(log.contains("senha mestra incorreta"));
    let pfx = std::fs::read(pfx_de_teste()).unwrap();
    // Cada linha começa com o horário (com microssegundos), que pode conter "1234" por acaso; a
    // busca da senha curta olha só o resto da linha, sem o thumbprint.
    let log_sem_thumbprint: String = log
        .lines()
        .map(|linha| {
            linha
                .split_once(' ')
                .map_or(linha, |(_, resto)| resto)
                .replace(&thumbprint, "")
        })
        .collect::<Vec<_>>()
        .join("\n");
    for (nome, texto) in [("auditoria", &texto_auditoria), ("log", &log)] {
        assert!(!texto.contains(SENHA_MESTRA), "senha mestra no {nome}");
        assert!(!texto.contains("senha mestra errada!"), "senha errada no {nome}");
        assert!(!texto.contains("senha-errada-do-pfx"), "senha errada do .pfx no {nome}");
        for trecho in pfx.chunks(32).filter(|t| t.len() == 32) {
            assert!(!contem(texto.as_bytes(), trecho), "bytes do .pfx no {nome}");
        }
    }
    assert!(!log_sem_thumbprint.contains(SENHA_PFX), "senha do .pfx no log:\n{log}");
    cofre::bloquear(&estado).await.unwrap();
}
