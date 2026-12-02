//! Senha mestra pelo serviço do app, sem janela (spec 0002, R3, R4, CA4).

use emissor_nfe::servicos::cofre;
use emissor_nfe::{COFRE_BLOQUEADO, Estado};

const SENHA: &str = "café com notas fiscais";

fn estado(nome: &str) -> Estado {
    let dir = std::env::temp_dir().join(format!("emissor-nfe-app-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Estado::novo(dir)
}

#[tokio::test]
async fn primeira_abertura_cria_e_as_seguintes_abrem() {
    let estado = estado("cria");
    let s = cofre::situacao(&estado).await.unwrap();
    assert!(!s.existe && !s.aberto);

    cofre::criar(&estado, SENHA.into()).await.unwrap();
    assert!(estado.dados.join("emissor-nfe.db").exists());
    assert!(estado.dados.join("emissor-nfe.cofre").exists());
    let s = cofre::situacao(&estado).await.unwrap();
    assert!(s.existe && s.aberto);

    cofre::bloquear(&estado).await.unwrap();
    let erro = cofre::abrir(&estado, "outra senha qualquer".into()).await.unwrap_err();
    assert_eq!(erro, "senha mestra incorreta");
    assert!(!estado.aberto());
    cofre::abrir(&estado, SENHA.into()).await.unwrap();

    let acoes: Vec<String> = estado
        .sessao()
        .unwrap()
        .banco
        .auditoria(10)
        .await
        .unwrap()
        .into_iter()
        .map(|(_, acao, _, detalhe)| format!("{acao} {}", detalhe.unwrap_or_default()))
        .collect();
    assert_eq!(
        acoes,
        [
            "cofre_aberto ",
            "senha_incorreta 1 tentativa(s) antes desta abertura",
            "cofre_bloqueado ",
            "cofre_aberto ",
            "cofre_criado ",
        ]
    );
    cofre::bloquear(&estado).await.unwrap();
}

/// CA4: bloqueado, os dados respondem "cofre bloqueado" até a senha ser informada de novo.
#[tokio::test]
async fn ca4_bloquear_exige_senha() {
    let estado = estado("bloquear");
    cofre::criar(&estado, SENHA.into()).await.unwrap();
    assert!(estado.sessao().is_ok());

    cofre::bloquear(&estado).await.unwrap();
    assert_eq!(estado.sessao().err().as_deref(), Some(COFRE_BLOQUEADO));
    assert!(!cofre::situacao(&estado).await.unwrap().aberto);
    // Bloquear de novo não faz mal.
    cofre::bloquear(&estado).await.unwrap();

    cofre::abrir(&estado, SENHA.into()).await.unwrap();
    assert!(estado.sessao().is_ok());
    cofre::bloquear(&estado).await.unwrap();
}

#[tokio::test]
async fn senha_fraca_nao_cria_nada() {
    let estado = estado("fraca");
    let erro = cofre::criar(&estado, "1234567890".into()).await.unwrap_err();
    assert!(erro.contains("fácil de adivinhar"), "{erro}");
    assert!(!estado.dados.join("emissor-nfe.db").exists());
    assert!(!cofre::situacao(&estado).await.unwrap().existe);
}

/// Senha mestra errada e o app fechado antes da senha certa: as tentativas chegam à auditoria na
/// próxima abertura, mesmo em outra execução (R11).
#[tokio::test]
async fn senha_errada_sobrevive_ao_fechar_o_app() {
    let primeira = estado("senha-errada-reinicio");
    cofre::criar(&primeira, SENHA.into()).await.unwrap();
    cofre::bloquear(&primeira).await.unwrap();
    cofre::abrir(&primeira, "outra senha qualquer".into())
        .await
        .unwrap_err();
    cofre::abrir(&primeira, "mais uma senha errada".into())
        .await
        .unwrap_err();
    let dados = primeira.dados.clone();
    drop(primeira);

    let segunda = Estado::novo(dados);
    cofre::abrir(&segunda, SENHA.into()).await.unwrap();
    let auditoria = segunda.sessao().unwrap().banco.auditoria(2).await.unwrap();
    assert_eq!(auditoria[1].1, "senha_incorreta");
    assert_eq!(auditoria[1].3.as_deref(), Some("2 tentativa(s) antes desta abertura"));
    cofre::bloquear(&segunda).await.unwrap();

    // Contadas uma vez só: a abertura seguinte não repete o registro.
    cofre::abrir(&segunda, SENHA.into()).await.unwrap();
    let acoes: Vec<String> = segunda
        .sessao()
        .unwrap()
        .banco
        .auditoria(2)
        .await
        .unwrap()
        .into_iter()
        .map(|(_, acao, _, _)| acao)
        .collect();
    assert_eq!(acoes, ["cofre_aberto", "cofre_bloqueado"]);
    cofre::bloquear(&segunda).await.unwrap();
}

/// Falha ao auditar o bloqueio não deixa o cofre meio bloqueado: a sessão sai e o bloqueio vale.
#[tokio::test]
async fn bloquear_com_falha_na_auditoria_ainda_bloqueia() {
    let estado = estado("bloquear-falha");
    cofre::criar(&estado, SENHA.into()).await.unwrap();
    // Banco já fechado: a auditoria do bloqueio falha.
    estado.sessao().unwrap().banco.fechar().await;
    cofre::bloquear(&estado).await.unwrap();
    assert!(!estado.aberto());
    assert_eq!(estado.sessao().err().as_deref(), Some(COFRE_BLOQUEADO));
}

/// Contagem que sobrou de um cofre antigo (apagado) não entra na auditoria do cofre novo.
#[tokio::test]
async fn cofre_novo_ignora_contagem_antiga() {
    let estado = estado("contagem-antiga");
    std::fs::write(estado.caminho_senhas_erradas(), "3").unwrap();
    cofre::criar(&estado, SENHA.into()).await.unwrap();
    let acoes: Vec<String> = estado
        .sessao()
        .unwrap()
        .banco
        .auditoria(10)
        .await
        .unwrap()
        .into_iter()
        .map(|(_, acao, _, _)| acao)
        .collect();
    assert!(!acoes.iter().any(|a| a == "senha_incorreta"), "{acoes:?}");
    assert!(!estado.caminho_senhas_erradas().exists());
    cofre::bloquear(&estado).await.unwrap();
}
