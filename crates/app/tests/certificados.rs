//! Certificado A1 pelo serviço do app, sem janela (spec 0002, R7 e R8).

use std::path::PathBuf;

use emissor_nfe::servicos::{certificados, cofre, empresas};
use emissor_nfe::{COFRE_BLOQUEADO, Estado};
use nfe_db::empresas::FormularioEmpresa;

fn pfx_de_teste() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../nfe-cert/tests/fixtures/teste-ecnpj-aes.pfx")
}

async fn estado_com_empresa(nome: &str) -> (Estado, i64) {
    let dir = std::env::temp_dir().join(format!("emissor-nfe-app-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let estado = Estado::novo(dir);
    cofre::criar(&estado, "café com notas fiscais".into()).await.unwrap();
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
    (estado, id)
}

#[tokio::test]
async fn importa_pelo_arquivo_escolhido_e_aparece_na_lista() {
    let (estado, empresa) = estado_com_empresa("cert").await;
    let escolhido = certificados::registrar_arquivo(&estado, pfx_de_teste());
    assert_eq!(escolhido.nome, "teste-ecnpj-aes.pfx");

    let importado = certificados::importar(&estado, empresa, escolhido.id, "1234".into())
        .await
        .unwrap();
    assert!(importado.titular.contains("EMPRESA TESTE"));

    let detalhe = empresas::detalhe(&estado, empresa).await.unwrap();
    assert_eq!(detalhe.certificados.len(), 1);
    assert!(detalhe.certificados[0].ativo);
    assert!(detalhe.empresa.certificado.is_some());

    // Reativar o mesmo certificado (único do histórico) funciona e é auditado.
    certificados::ativar(&estado, empresa, detalhe.certificados[0].id)
        .await
        .unwrap();
    cofre::bloquear(&estado).await.unwrap();
}

#[tokio::test]
async fn so_abre_arquivo_escolhido_no_dialogo() {
    let (estado, empresa) = estado_com_empresa("cert-id").await;
    let erro = certificados::importar(&estado, empresa, 7, "1234".into())
        .await
        .unwrap_err();
    assert!(erro.contains("escolha o arquivo"), "{erro}");
    cofre::bloquear(&estado).await.unwrap();
}

/// Spec 0010, R15: a senha vazia volta com o campo, para a interface marcá-lo.
#[tokio::test]
async fn senha_vazia_volta_com_o_campo() {
    let (estado, empresa) = estado_com_empresa("cert-senha-vazia").await;
    let escolhido = certificados::registrar_arquivo(&estado, pfx_de_teste());
    let erro = certificados::importar(&estado, empresa, escolhido.id, String::new())
        .await
        .unwrap_err();
    assert_eq!(erro, "senha: informe a senha do certificado");
    cofre::bloquear(&estado).await.unwrap();
}

#[tokio::test]
async fn senha_errada_e_recusada_com_mensagem() {
    let (estado, empresa) = estado_com_empresa("cert-senha").await;
    let escolhido = certificados::registrar_arquivo(&estado, pfx_de_teste());
    let erro = certificados::importar(&estado, empresa, escolhido.id, "9999".into())
        .await
        .unwrap_err();
    // Com o campo, para a interface marcar a senha (spec 0010, R15).
    assert!(
        erro.starts_with("senha: ") && erro.contains("senha está errada"),
        "{erro}"
    );
    assert!(
        empresas::detalhe(&estado, empresa)
            .await
            .unwrap()
            .certificados
            .is_empty()
    );
    cofre::bloquear(&estado).await.unwrap();
}

#[tokio::test]
async fn bloqueado_responde_cofre_bloqueado() {
    let (estado, empresa) = estado_com_empresa("cert-bloq").await;
    let escolhido = certificados::registrar_arquivo(&estado, pfx_de_teste());
    cofre::bloquear(&estado).await.unwrap();
    assert_eq!(
        certificados::importar(&estado, empresa, escolhido.id, "1234".into())
            .await
            .err()
            .as_deref(),
        Some(COFRE_BLOQUEADO)
    );
    assert_eq!(
        certificados::ativar(&estado, empresa, 1).await.err().as_deref(),
        Some(COFRE_BLOQUEADO)
    );
}

/// Um A1 tem poucos KB: arquivo grande demais é recusado antes de ser lido inteiro.
#[tokio::test]
async fn arquivo_grande_demais_e_recusado() {
    let (estado, empresa) = estado_com_empresa("cert-grande").await;
    let grande = estado.dados.join("grande.pfx");
    std::fs::write(&grande, vec![0u8; 2 * 1024 * 1024]).unwrap();
    let escolhido = certificados::registrar_arquivo(&estado, grande);
    let erro = certificados::importar(&estado, empresa, escolhido.id, "1234".into())
        .await
        .unwrap_err();
    assert!(erro.contains("grande demais"), "{erro}");
    cofre::bloquear(&estado).await.unwrap();
}
