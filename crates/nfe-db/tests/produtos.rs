//! Produtos por emitente (spec 0003, R4, R14; CA6, CA7).

mod comum;

use comum::{banco_com_empresas, formulario_produto};
use nfe_db::ErroBanco;
use nfe_db::produtos::{FormularioProduto, NovoProduto};

fn novo(f: FormularioProduto) -> NovoProduto {
    NovoProduto::de_formulario(f).unwrap()
}

#[tokio::test]
async fn cadastra_e_edita() {
    let (banco, emitente, _) = banco_com_empresas().await;
    let p = banco
        .cadastrar_produto(emitente, &novo(formulario_produto()))
        .await
        .unwrap();
    assert_eq!(p.ncm.as_str(), "61091000");
    assert_eq!(p.preco_e4, 499_000);
    let editado = banco
        .atualizar_produto(
            p.id,
            &novo(FormularioProduto {
                preco: "12,3456".into(),
                ..formulario_produto()
            }),
        )
        .await
        .unwrap();
    assert_eq!(editado.preco_e4, 123_456);
    let acoes: Vec<_> = banco.auditoria(2).await.unwrap().into_iter().map(|a| a.1).collect();
    assert_eq!(acoes, ["produto_editado", "produto_cadastrado"]);
}

/// Spec 0012, CA9: sem escolha, o produto é 01; o código escolhido é gravado e editado; fora da
/// lista (inclusive vazio) é recusado no campo.
#[tokio::test]
async fn atividade_simples_do_produto() {
    use nfe_core::AtividadeSimples;
    let (banco, emitente, _) = banco_com_empresas().await;
    let p = banco
        .cadastrar_produto(emitente, &novo(formulario_produto()))
        .await
        .unwrap();
    assert_eq!(p.atividade_simples, AtividadeSimples::Revenda);
    let editado = banco
        .atualizar_produto(
            p.id,
            &novo(FormularioProduto {
                atividade_simples: Some("90".into()),
                ..formulario_produto()
            }),
        )
        .await
        .unwrap();
    assert_eq!(editado.atividade_simples, AtividadeSimples::NaoTributavel);
    assert_eq!(banco.produto(p.id).await.unwrap(), editado);
    assert_eq!(
        serde_json::to_value(&editado).unwrap()["atividadeSimples"],
        serde_json::json!("90")
    );
    for ruim in ["05", ""] {
        let e = NovoProduto::de_formulario(FormularioProduto {
            atividade_simples: Some(ruim.into()),
            ..formulario_produto()
        })
        .unwrap_err();
        assert_eq!(e.campo, "atividade no Simples", "{ruim:?}");
    }
}

/// CA7: NCM com 7 dígitos ou código já usado no emitente é recusado.
#[tokio::test]
async fn ca7_ncm_curto_e_codigo_repetido() {
    let e = NovoProduto::de_formulario(FormularioProduto {
        ncm: "6109100".into(),
        ..formulario_produto()
    })
    .unwrap_err();
    assert_eq!(e.campo, "NCM");
    for (f, campo) in [
        (
            FormularioProduto {
                preco: "0".into(),
                ..formulario_produto()
            },
            "preço unitário",
        ),
        (
            FormularioProduto {
                preco: "1,23456".into(),
                ..formulario_produto()
            },
            "preço unitário",
        ),
        (
            FormularioProduto {
                unidade: "UNIDADE".into(),
                ..formulario_produto()
            },
            "unidade",
        ),
        (
            FormularioProduto {
                codigo: "".into(),
                ..formulario_produto()
            },
            "código",
        ),
    ] {
        assert_eq!(NovoProduto::de_formulario(f).unwrap_err().campo, campo);
    }

    let (banco, emitente, outro) = banco_com_empresas().await;
    banco
        .cadastrar_produto(emitente, &novo(formulario_produto()))
        .await
        .unwrap();
    let erro = banco
        .cadastrar_produto(emitente, &novo(formulario_produto()))
        .await
        .unwrap_err();
    assert!(matches!(&erro, ErroBanco::Cadastro(e) if e.campo == "código"), "{erro}");
    assert!(
        erro.to_string()
            .starts_with("código: já há um produto com o código \"001\""),
        "{erro}"
    );
    // Em outro emitente, o mesmo código é aceito.
    banco
        .cadastrar_produto(outro, &novo(formulario_produto()))
        .await
        .unwrap();
}

/// CA6 (parte do banco): desativado sai da lista de ativos; reativado volta.
#[tokio::test]
async fn ca6_desativar_e_reativar() {
    let (banco, emitente, _) = banco_com_empresas().await;
    let p = banco
        .cadastrar_produto(emitente, &novo(formulario_produto()))
        .await
        .unwrap();
    banco.desativar_produto(p.id).await.unwrap();
    assert!(banco.produtos(emitente, false).await.unwrap().is_empty());
    assert_eq!(banco.produtos(emitente, true).await.unwrap().len(), 1);
    banco.reativar_produto(p.id).await.unwrap();
    assert_eq!(
        banco.produtos(emitente, false).await.unwrap(),
        vec![banco.produto(p.id).await.unwrap()]
    );
}
