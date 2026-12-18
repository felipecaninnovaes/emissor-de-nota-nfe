//! Importação de produtos do CSV do Bling pelo app, sem janela (spec 0020).

mod comum;

use std::path::PathBuf;

use comum::*;
use emissor_nfe::emissao::montagem::{FormularioEmissao, LinhaEmissao};
use emissor_nfe::servicos::importacao::{self, Leitura};
use emissor_nfe::servicos::{cadastros, notas};
use nfe_db::importacao::{Desfecho, Importados, LinhaImportacao, MENSAGEM_REGIME_NORMAL, ModoExistente};

/// O CSV sintético no formato do Bling (BOM, CRLF, 59 colunas).
fn sintetico() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/produtos-bling.csv")
}

/// Uma cópia do arquivo com este nome na pasta do teste.
fn copia(c: &Cenario, nome: &str, conteudo: &[u8]) -> PathBuf {
    let pasta = c.estado.dados.join("entrada");
    std::fs::create_dir_all(&pasta).unwrap();
    let caminho = pasta.join(nome);
    std::fs::write(&caminho, conteudo).unwrap();
    caminho
}

async fn ler(c: &Cenario) -> Leitura {
    importacao::ler_arquivo(&c.estado, c.empresa, &sintetico())
        .await
        .unwrap()
}

/// As linhas do sintético sem erro: o código digitado na 3 e o preço corrigido na 5.
fn corrigidas(mut linhas: Vec<LinhaImportacao>) -> Vec<LinhaImportacao> {
    linhas[1].codigo = "16".into();
    linhas[3].preco = "3,50".into();
    linhas
}

async fn importar(c: &Cenario, linhas: &[LinhaImportacao], modo: ModoExistente) -> Importados {
    match importacao::importar(&c.estado, c.empresa, linhas, modo).await.unwrap() {
        Desfecho::Gravado(i) => i,
        Desfecho::ComErros(p) => panic!("erros inesperados: {:?}", p.linhas),
    }
}

/// CA1 (R1, R3, R4): o arquivo do disco vira as linhas da grade, com a linha do arquivo.
#[tokio::test]
async fn ca1_le_o_csv_sintetico_do_disco() {
    let c = cenario("importacao-ca1").await;
    let l = ler(&c).await;
    assert_eq!(l.linhas.iter().map(|l| l.linha).collect::<Vec<_>>(), [2, 3, 4, 5, 6]);
    assert_eq!(l.linhas[0].codigo, "7");
    assert_eq!(l.linhas[2].preco, "1234,56");
    assert_eq!(l.previa.linhas.len(), 5);
}

/// CA3 (R3): acima de 10 MB, recusado pelo tamanho antes de ler.
#[tokio::test]
async fn ca3_arquivo_acima_de_10_mb_recusado() {
    let c = cenario("importacao-ca3").await;
    let grande = copia(&c, "grande.csv", &vec![b' '; 10 * 1024 * 1024 + 1]);
    let e = importacao::ler_arquivo(&c.estado, c.empresa, &grande)
        .await
        .unwrap_err();
    assert!(e.contains("10 MB"), "{e}");
}

/// CA4 (R5, R7): a linha sem código e a de preço 0,00 têm erro; corrigidas, o "Conferir" as deixa
/// sem erro; duas marcadas com o mesmo código recebem o erro, com o número da outra.
#[tokio::test]
async fn ca4_previa_com_os_erros_e_conferir_corrigido() {
    let c = cenario("importacao-ca4").await;
    let l = ler(&c).await;
    let mensagens: Vec<Vec<String>> = l
        .previa
        .linhas
        .iter()
        .map(|p| p.erros.iter().map(ToString::to_string).collect())
        .collect();
    assert!(mensagens[1][0].starts_with("linha 3: código:"), "{mensagens:?}");
    assert!(mensagens[3][0].starts_with("linha 5: preço unitário:"), "{mensagens:?}");
    for i in [0, 2, 4] {
        assert!(mensagens[i].is_empty(), "{mensagens:?}");
    }
    assert_eq!(l.previa.resumo.com_erro, 2);

    let mut linhas = corrigidas(l.linhas);
    let p = importacao::conferir(&c.estado, c.empresa, &linhas, ModoExistente::Ignorar)
        .await
        .unwrap();
    assert!(p.linhas.iter().all(|l| l.erros.is_empty()));
    assert_eq!(p.resumo.novos, 5);

    linhas[1].codigo = "7".into();
    let p = importacao::conferir(&c.estado, c.empresa, &linhas, ModoExistente::Ignorar)
        .await
        .unwrap();
    assert_eq!(
        p.linhas[0].erros[0].to_string(),
        "linha 2: código: repetido nas linhas 3"
    );
    assert_eq!(
        p.linhas[1].erros[0].to_string(),
        "linha 3: código: repetido nas linhas 2"
    );
}

/// CA8 (R4, R8, R10): o produto importado com texto padrão preenche a linha da emissão, e o texto
/// sai no item que vai para o gerador (o `infAdProd`).
#[tokio::test]
async fn ca8_produto_importado_sai_no_inf_ad_prod() {
    let c = cenario("importacao-ca8").await;
    let linhas = corrigidas(ler(&c).await.linhas);
    importar(&c, &linhas, ModoExistente::Ignorar).await;
    let bateria = cadastros::buscar_produtos(&c.estado, c.empresa, "Bateria")
        .await
        .unwrap()
        .remove(0);
    let texto = bateria.informacoes_adicionais.clone().unwrap();
    assert_eq!(texto, "Garantia de 12 meses");
    let f = FormularioEmissao {
        destinatario_id: c.destinatario,
        itens: vec![LinhaEmissao {
            informacoes_adicionais: texto.clone(),
            ..linha(bateria.id, "1", "1234,56")
        }],
        natureza_operacao: "Venda de mercadoria".into(),
        forma_pagamento: "17".into(),
        consumidor_final: true,
        informacoes_complementares: String::new(),
    };
    let r = notas::preparar(&c.estado, c.empresa, f).await.unwrap();
    assert_eq!(r.itens[0].informacoes_adicionais.as_deref(), Some(texto.as_str()));
}

/// CA9 (R2): com o emitente do Regime Normal, a leitura é recusada sem abrir o arquivo (o caminho
/// nem existe), e a gravação também.
#[tokio::test]
async fn ca9_crt_3_recusa_a_leitura() {
    let c = cenario("importacao-ca9").await;
    let linhas = corrigidas(ler(&c).await.linhas);
    regime_normal(&c).await;
    let inexistente = c.estado.dados.join("nao-existe.csv");
    let e = importacao::ler_arquivo(&c.estado, c.empresa, &inexistente)
        .await
        .unwrap_err();
    assert_eq!(e, MENSAGEM_REGIME_NORMAL);
    assert_eq!(
        importacao::permitida(&c.estado, c.empresa).await.unwrap_err(),
        MENSAGEM_REGIME_NORMAL
    );
    let e = importacao::importar(&c.estado, c.empresa, &linhas, ModoExistente::Ignorar)
        .await
        .unwrap_err();
    assert_eq!(e, MENSAGEM_REGIME_NORMAL);
    let produtos = cadastros::listar_produtos(&c.estado, c.empresa, "", true, 0, 100)
        .await
        .unwrap();
    assert_eq!(produtos.total, 1, "só o produto do cenário");
}

/// CA10 (R9): o caminho e o nome do arquivo não vão para a auditoria; o `produtos_importados` leva
/// as quantidades.
#[tokio::test]
async fn ca10_auditoria_sem_o_nome_do_arquivo() {
    let c = cenario("importacao-ca10").await;
    let caminho = copia(&c, "lista-confidencial-xyz.csv", &std::fs::read(sintetico()).unwrap());
    let l = importacao::ler_arquivo(&c.estado, c.empresa, &caminho).await.unwrap();
    let r = importar(&c, &corrigidas(l.linhas), ModoExistente::Ignorar).await;
    assert_eq!((r.criados, r.atualizados, r.ignorados), (5, 0, 0));
    let auditoria = c.estado.sessao().unwrap().banco.auditoria(1000).await.unwrap();
    assert!(
        auditoria
            .iter()
            .any(|a| a.1 == "produtos_importados" && a.3.as_deref() == Some("criados 5, atualizados 0, ignorados 0"))
    );
    let pasta = caminho.parent().unwrap().to_string_lossy().into_owned();
    for (_, acao, _, detalhe) in &auditoria {
        let detalhe = detalhe.as_deref().unwrap_or("");
        assert!(!detalhe.contains("confidencial"), "{acao}: {detalhe}");
        assert!(!detalhe.contains(&pasta), "{acao}: {detalhe}");
    }
}

/// R10: a busca da emissão e a lista mostram os importados sem reabrir o app; o desativado fica só
/// na lista com os desativados. Importar de novo com "ignorar" não muda nada.
#[tokio::test]
async fn r10_busca_mostra_os_importados() {
    let c = cenario("importacao-r10").await;
    let linhas = corrigidas(ler(&c).await.linhas);
    importar(&c, &linhas, ModoExistente::Ignorar).await;
    let achados = cadastros::buscar_produtos(&c.estado, c.empresa, "Relé").await.unwrap();
    assert_eq!(achados[0].codigo, "7");
    assert!(
        cadastros::buscar_produtos(&c.estado, c.empresa, "Farol")
            .await
            .unwrap()
            .is_empty()
    );
    let todos = cadastros::listar_produtos(&c.estado, c.empresa, "", true, 0, 100)
        .await
        .unwrap();
    assert_eq!(todos.total, 6);

    let de_novo = importar(&c, &linhas, ModoExistente::Ignorar).await;
    assert_eq!((de_novo.criados, de_novo.ignorados), (0, 5));
    let depois = cadastros::listar_produtos(&c.estado, c.empresa, "", true, 0, 100)
        .await
        .unwrap();
    assert_eq!(depois.itens, todos.itens);
}
