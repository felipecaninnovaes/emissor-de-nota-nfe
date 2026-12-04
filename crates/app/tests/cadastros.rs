//! Cadastros da emissão pelo serviço do app, sem janela (spec 0003, R1 a R4, R14; CA6).

mod comum;

use comum::{CSRT, cenario, formulario_destinatario, formulario_produto, formulario_responsavel};
use emissor_nfe::COFRE_BLOQUEADO;
use emissor_nfe::servicos::{cadastros, cofre, empresas};
use nfe_db::numeracao::Numeracao;

#[tokio::test]
async fn responsavel_tecnico_sem_csrt_na_resposta() {
    let c = cenario("cad-responsavel").await;
    let r = cadastros::responsavel_tecnico(&c.estado).await.unwrap().unwrap();
    assert!(r.tem_csrt);
    assert_eq!(r.id_csrt.as_deref(), Some("01"));
    assert!(!serde_json::to_string(&r).unwrap().contains(CSRT));
    let erro = cadastros::salvar_responsavel_tecnico(
        &c.estado,
        nfe_db::responsavel::FormularioResponsavel {
            email: "x".into(),
            ..formulario_responsavel()
        },
    )
    .await
    .unwrap_err();
    assert!(erro.starts_with("e-mail:"), "{erro}");
    cofre::bloquear(&c.estado).await.unwrap();
}

/// CA6: desativados não aparecem para a emissão; reativados voltam.
#[tokio::test]
async fn ca6_inativos_fora_da_escolha() {
    let c = cenario("cad-inativos").await;
    cadastros::desativar_destinatario(&c.estado, c.destinatario)
        .await
        .unwrap();
    cadastros::desativar_produto(&c.estado, c.produto).await.unwrap();
    assert!(
        cadastros::listar_destinatarios(&c.estado, c.empresa, false)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        cadastros::listar_produtos(&c.estado, c.empresa, false)
            .await
            .unwrap()
            .is_empty()
    );
    cadastros::reativar_destinatario(&c.estado, c.destinatario)
        .await
        .unwrap();
    cadastros::reativar_produto(&c.estado, c.produto).await.unwrap();
    assert_eq!(
        cadastros::listar_destinatarios(&c.estado, c.empresa, false)
            .await
            .unwrap()[0]
            .id,
        c.destinatario
    );
    assert_eq!(
        cadastros::listar_produtos(&c.estado, c.empresa, false).await.unwrap()[0].id,
        c.produto
    );
    cofre::bloquear(&c.estado).await.unwrap();
}

#[tokio::test]
async fn editar_cadastro_de_outro_emitente_e_recusado() {
    let c = cenario("cad-outro").await;
    let outro = empresas::salvar(
        &c.estado,
        None,
        nfe_db::empresas::FormularioEmpresa {
            cnpj: "12ABC34501DE35".into(),
            ..comum::formulario_empresa()
        },
    )
    .await
    .unwrap()
    .id;
    assert!(
        cadastros::salvar_destinatario(&c.estado, outro, Some(c.destinatario), formulario_destinatario())
            .await
            .is_err()
    );
    assert!(
        cadastros::salvar_produto(&c.estado, outro, Some(c.produto), formulario_produto())
            .await
            .is_err()
    );
    cofre::bloquear(&c.estado).await.unwrap();
}

#[tokio::test]
async fn numeracao_pelo_servico() {
    let c = cenario("cad-numeracao").await;
    let nova = Numeracao {
        serie: 2,
        proximo_numero: 10,
    };
    assert_eq!(
        cadastros::alterar_numeracao(&c.estado, c.empresa, nova).await.unwrap(),
        nova
    );
    assert_eq!(cadastros::numeracao(&c.estado, c.empresa).await.unwrap(), nova);
    cofre::bloquear(&c.estado).await.unwrap();
}

/// Com o cofre bloqueado, todos os comandos novos respondem "cofre bloqueado" (R13).
#[tokio::test]
async fn bloqueado_responde_cofre_bloqueado() {
    let c = cenario("cad-bloqueado").await;
    cofre::bloquear(&c.estado).await.unwrap();
    let e = &c.estado;
    let erros = [
        cadastros::responsavel_tecnico(e).await.err(),
        cadastros::salvar_responsavel_tecnico(e, formulario_responsavel())
            .await
            .err(),
        cadastros::numeracao(e, c.empresa).await.err(),
        cadastros::alterar_numeracao(
            e,
            c.empresa,
            Numeracao {
                serie: 1,
                proximo_numero: 2,
            },
        )
        .await
        .err(),
        cadastros::listar_destinatarios(e, c.empresa, true).await.err(),
        cadastros::salvar_destinatario(e, c.empresa, None, formulario_destinatario())
            .await
            .err(),
        cadastros::desativar_destinatario(e, c.destinatario).await.err(),
        cadastros::reativar_destinatario(e, c.destinatario).await.err(),
        cadastros::listar_produtos(e, c.empresa, true).await.err(),
        cadastros::salvar_produto(e, c.empresa, None, formulario_produto())
            .await
            .err(),
        cadastros::desativar_produto(e, c.produto).await.err(),
        cadastros::reativar_produto(e, c.produto).await.err(),
    ];
    for erro in erros {
        assert_eq!(erro.as_deref(), Some(COFRE_BLOQUEADO));
    }
}
