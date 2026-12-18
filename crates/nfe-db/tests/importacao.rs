//! Importação de produtos do CSV do Bling (spec 0020): conferência e gravação.

mod comum;

use comum::{banco_com_empresas, formulario_produto};
use nfe_core::Crt;
use nfe_db::importacao::{LinhaImportacao, ModoExistente};
use nfe_db::produtos::{FormularioProduto, NovoProduto};

fn linha(n: usize, codigo: &str) -> LinhaImportacao {
    LinhaImportacao {
        linha: n,
        importar: true,
        codigo: codigo.into(),
        descricao: "Relé auxiliar".into(),
        unidade: "PÇ".into(),
        ncm: "8512.20.22".into(),
        preco: "1234,56".into(),
        origem: "0".into(),
        ativo: true,
        informacoes_adicionais: String::new(),
    }
}

/// CA4: a linha sem código e a de preço 0,00 têm erro; digitados o código e o preço, o "Conferir"
/// as deixa sem erro. O código cadastrado no emitente vira "já cadastrado".
#[tokio::test]
async fn ca4_conferir_depois_de_corrigir() {
    let (banco, emitente, _) = banco_com_empresas().await;
    let existente = NovoProduto::de_formulario(
        FormularioProduto {
            codigo: "7".into(),
            ..formulario_produto()
        },
        Crt::SimplesNacional,
    )
    .unwrap();
    banco.cadastrar_produto(emitente, &existente).await.unwrap();
    let mut linhas = vec![
        linha(2, "7"),
        linha(3, "\t"),
        LinhaImportacao {
            preco: "0,00".into(),
            ..linha(4, "9")
        },
    ];
    let p = banco
        .conferir_importacao(emitente, &linhas, ModoExistente::Ignorar)
        .await
        .unwrap();
    assert!(p.linhas[0].ja_cadastrado && p.linhas[0].erros.is_empty());
    assert!(p.linhas[1].erros[0].to_string().starts_with("linha 3: código:"));
    assert!(p.linhas[2].erros[0].to_string().starts_with("linha 4: preço unitário:"));
    assert_eq!(p.resumo.com_erro, 2);

    linhas[1].codigo = "8".into();
    linhas[2].preco = "10,00".into();
    let p = banco
        .conferir_importacao(emitente, &linhas, ModoExistente::Ignorar)
        .await
        .unwrap();
    assert!(p.linhas.iter().all(|l| l.erros.is_empty()));
    assert_eq!((p.resumo.novos, p.resumo.ignorados, p.resumo.com_erro), (2, 1, 0));
}
