//! Importação de produtos do CSV do Bling (spec 0020): conferência e gravação.

mod comum;

use comum::{banco_com_empresas, formulario_empresa, formulario_produto};
use nfe_core::{AtividadeSimples, Crt, Csosn, CstIbsCbs, Origem};
use nfe_db::Banco;
use nfe_db::empresas::{FormularioEmpresa, NovaEmpresa};
use nfe_db::importacao::{Desfecho, Importados, LinhaImportacao, MENSAGEM_REGIME_NORMAL, ModoExistente};
use nfe_db::produtos::{FormularioProduto, NovoProduto, Produto};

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

async fn cadastrar(banco: &Banco, emitente: i64, f: FormularioProduto) -> Produto {
    let novo = NovoProduto::de_formulario(f, Crt::SimplesNacional).unwrap();
    banco.cadastrar_produto(emitente, &novo).await.unwrap()
}

/// O produto "7" do emitente: CSOSN 101 e desativado (CA5).
async fn sete_desativado(banco: &Banco, emitente: i64) -> Produto {
    let p = cadastrar(
        banco,
        emitente,
        FormularioProduto {
            codigo: "7".into(),
            csosn: Some("101".into()),
            cfop_interno: Some("5405".into()),
            ..formulario_produto()
        },
    )
    .await;
    banco.desativar_produto(p.id).await.unwrap();
    banco.produto(p.id).await.unwrap()
}

fn sete_do_arquivo() -> LinhaImportacao {
    LinhaImportacao {
        descricao: "Relé novo".into(),
        ncm: "8536.41.00".into(),
        unidade: "PÇ".into(),
        preco: "99,90".into(),
        origem: "2".into(),
        informacoes_adicionais: "Garantia de 6 meses".into(),
        ..linha(2, "7")
    }
}

async fn gravado(banco: &Banco, emitente: i64, linhas: &[LinhaImportacao], modo: ModoExistente) -> Importados {
    match banco.importar_produtos(emitente, linhas, modo).await.unwrap() {
        Desfecho::Gravado(i) => i,
        Desfecho::ComErros(p) => panic!("erros inesperados: {:?}", p.linhas),
    }
}

/// CA5: com "ignorar", o produto "7" não muda.
#[tokio::test]
async fn ca5_ignorar_nao_muda_o_existente() {
    let (banco, emitente, _) = banco_com_empresas().await;
    let antes = sete_desativado(&banco, emitente).await;
    let r = gravado(&banco, emitente, &[sete_do_arquivo()], ModoExistente::Ignorar).await;
    assert_eq!(
        r,
        Importados {
            criados: 0,
            atualizados: 0,
            ignorados: 1
        }
    );
    assert_eq!(banco.produto(antes.id).await.unwrap(), antes);
}

/// CA5: com "atualizar", os dados do arquivo entram, e a tributação e a situação ficam.
#[tokio::test]
async fn ca5_atualizar_mantem_tributacao_e_situacao() {
    let (banco, emitente, _) = banco_com_empresas().await;
    let antes = sete_desativado(&banco, emitente).await;
    let r = gravado(&banco, emitente, &[sete_do_arquivo()], ModoExistente::Atualizar).await;
    assert_eq!((r.criados, r.atualizados, r.ignorados), (0, 1, 0));
    let depois = banco.produto(antes.id).await.unwrap();
    assert_eq!(depois.descricao, "Relé novo");
    assert_eq!(depois.ncm.as_str(), "85364100");
    assert_eq!(depois.unidade, "PÇ");
    assert_eq!(depois.preco_e4, 999_000);
    assert_eq!(depois.tributacao.origem, "2".parse::<Origem>().unwrap());
    assert_eq!(depois.informacoes_adicionais.as_deref(), Some("Garantia de 6 meses"));
    assert_eq!(depois.tributacao.csosn, Some(Csosn::ComCredito));
    assert_eq!(depois.tributacao.cfop_interno.as_str(), "5405");
    assert!(!depois.ativo, "a situação do existente fica");
    assert_eq!(banco.produtos(emitente, true).await.unwrap().len(), 1);
}

/// CA6: uma linha marcada com erro: nada é gravado e os erros voltam.
#[tokio::test]
async fn ca6_linha_com_erro_nao_grava_nada() {
    let (banco, emitente, _) = banco_com_empresas().await;
    let auditoria_antes = banco.auditoria(1000).await.unwrap().len();
    let linhas = [
        linha(2, "A"),
        LinhaImportacao {
            preco: "0,00".into(),
            ..linha(3, "B")
        },
    ];
    match banco
        .importar_produtos(emitente, &linhas, ModoExistente::Ignorar)
        .await
        .unwrap()
    {
        Desfecho::ComErros(p) => {
            assert!(p.linhas[1].erros[0].to_string().starts_with("linha 3: preço unitário:"));
        }
        Desfecho::Gravado(_) => panic!("gravou com erro"),
    }
    assert!(banco.produtos(emitente, true).await.unwrap().is_empty());
    assert_eq!(banco.auditoria(1000).await.unwrap().len(), auditoria_antes);
}

/// CA6: desmarcada a linha com erro, as outras são gravadas; a desmarcada não entra.
#[tokio::test]
async fn ca6_desmarcada_nao_entra_e_quantidades() {
    let (banco, emitente, _) = banco_com_empresas().await;
    cadastrar(
        &banco,
        emitente,
        FormularioProduto {
            codigo: "C".into(),
            ..formulario_produto()
        },
    )
    .await;
    let linhas = [
        linha(2, "A"),
        LinhaImportacao {
            importar: false,
            preco: "0,00".into(),
            ..linha(3, "B")
        },
        linha(4, "C"),
        linha(5, "D"),
    ];
    let r = gravado(&banco, emitente, &linhas, ModoExistente::Ignorar).await;
    assert_eq!(
        r,
        Importados {
            criados: 2,
            atualizados: 0,
            ignorados: 1
        }
    );
    let codigos: Vec<_> = banco
        .produtos(emitente, true)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.codigo)
        .collect();
    assert_eq!(codigos, ["A", "C", "D"]);
}

/// CA7: o código cadastrado entre a prévia e a gravação segue a opção de R6, sem duplicar.
#[tokio::test]
async fn ca7_cadastrado_entre_a_previa_e_a_gravacao() {
    for (modo, esperado) in [
        (ModoExistente::Ignorar, (0, 0, 1)),
        (ModoExistente::Atualizar, (0, 1, 0)),
    ] {
        let (banco, emitente, _) = banco_com_empresas().await;
        let linhas = [sete_do_arquivo()];
        let previa = banco.conferir_importacao(emitente, &linhas, modo).await.unwrap();
        assert_eq!(previa.resumo.novos, 1);
        cadastrar(
            &banco,
            emitente,
            FormularioProduto {
                codigo: "7".into(),
                ..formulario_produto()
            },
        )
        .await;
        let r = gravado(&banco, emitente, &linhas, modo).await;
        assert_eq!((r.criados, r.atualizados, r.ignorados), esperado);
        let produtos = banco.produtos(emitente, true).await.unwrap();
        assert_eq!(produtos.len(), 1);
        let esperada = if modo == ModoExistente::Atualizar {
            "Relé novo"
        } else {
            "Camiseta de algodão"
        };
        assert_eq!(produtos[0].descricao, esperada);
    }
}

/// CA8: os produtos novos têm a tributação padrão do cadastro; o inativo vem desativado; o texto
/// padrão é gravado.
#[tokio::test]
async fn ca8_tributacao_padrao_e_inativo() {
    let (banco, emitente, _) = banco_com_empresas().await;
    let linhas = [
        LinhaImportacao {
            informacoes_adicionais: "Garantia de 12 meses".into(),
            ..linha(2, "A")
        },
        LinhaImportacao {
            ativo: false,
            ..linha(3, "B")
        },
    ];
    gravado(&banco, emitente, &linhas, ModoExistente::Ignorar).await;
    let produtos = banco.produtos(emitente, true).await.unwrap();
    for p in &produtos {
        let t = &p.tributacao;
        assert_eq!(
            (t.cfop_interno.as_str(), t.cfop_interestadual.as_str()),
            ("5102", "6102")
        );
        assert_eq!(t.csosn, Some(Csosn::SemCredito));
        assert_eq!(t.icms_normal, None);
        assert_eq!(p.atividade_simples, AtividadeSimples::Revenda);
        assert_eq!(
            (t.cst_ibs_cbs, t.c_class_trib.as_str()),
            (CstIbsCbs::Integral, "000001")
        );
        assert_eq!(p.unidade, "PÇ");
        assert_eq!(p.ncm.as_str(), "85122022");
        assert_eq!(p.preco_e4, 12_345_600);
    }
    assert!(produtos[0].ativo);
    assert_eq!(
        produtos[0].informacoes_adicionais.as_deref(),
        Some("Garantia de 12 meses")
    );
    assert!(!produtos[1].ativo, "o inativo vem desativado");
    assert_eq!(banco.buscar_produtos(emitente, "", 20).await.unwrap().len(), 1);
}

/// CA9: o emitente do Regime Normal é recusado na gravação, e nada é gravado.
#[tokio::test]
async fn ca9_crt_3_nao_grava() {
    let (banco, emitente, _) = banco_com_empresas().await;
    let normal = NovaEmpresa::de_formulario(FormularioEmpresa {
        crt: 3,
        ..formulario_empresa("11.222.333/0001-81")
    })
    .unwrap();
    banco.atualizar_empresa(emitente, &normal).await.unwrap();
    for modo in [ModoExistente::Ignorar, ModoExistente::Atualizar] {
        let e = banco
            .importar_produtos(emitente, &[linha(2, "A")], modo)
            .await
            .unwrap_err();
        assert_eq!(e.to_string(), MENSAGEM_REGIME_NORMAL);
    }
    let e = banco
        .conferir_importacao(emitente, &[linha(2, "A")], ModoExistente::Ignorar)
        .await
        .unwrap_err();
    assert_eq!(e.to_string(), MENSAGEM_REGIME_NORMAL);
    assert!(banco.produtos(emitente, true).await.unwrap().is_empty());
}

/// CA10: um registro por produto criado ou atualizado e um produtos_importados com as
/// quantidades; nenhum leva a descrição nem as informações adicionais.
#[tokio::test]
async fn ca10_auditoria_por_produto_e_resumo_sem_texto() {
    let (banco, emitente, _) = banco_com_empresas().await;
    sete_desativado(&banco, emitente).await;
    let antes = banco.auditoria(1000).await.unwrap().len();
    let linhas = [
        sete_do_arquivo(),
        LinhaImportacao {
            descricao: "Lâmpada secreta".into(),
            informacoes_adicionais: "Texto reservado".into(),
            ..linha(3, "A")
        },
        linha(4, "B"),
    ];
    gravado(&banco, emitente, &linhas, ModoExistente::Atualizar).await;
    let todos = banco.auditoria(1000).await.unwrap();
    let novos = &todos[..todos.len() - antes];
    let mut acoes: Vec<_> = novos.iter().map(|a| a.1.as_str()).collect();
    acoes.sort_unstable();
    assert_eq!(
        acoes,
        [
            "produto_cadastrado",
            "produto_cadastrado",
            "produto_editado",
            "produtos_importados"
        ]
    );
    let resumo = novos.iter().find(|a| a.1 == "produtos_importados").unwrap();
    assert_eq!(resumo.2, Some(emitente));
    assert_eq!(resumo.3.as_deref(), Some("criados 2, atualizados 1, ignorados 0"));
    for (_, _, _, detalhe) in novos {
        let detalhe = detalhe.as_deref().unwrap_or("");
        for proibido in ["Relé", "Lâmpada", "secreta", "Garantia", "reservado"] {
            assert!(!detalhe.contains(proibido), "{detalhe:?} contém {proibido:?}");
        }
    }
}
