//! Cadastros da emissão pelo serviço do app, sem janela (spec 0003, R1 a R4, R14; CA6; spec 0010,
//! R3, R5, R7, R8; CA4, CA5; spec 0019, CA6).

mod comum;

use comum::{CSRT, cenario, formulario_destinatario, formulario_produto, formulario_responsavel, produtos_extras};
use emissor_nfe::COFRE_BLOQUEADO;
use emissor_nfe::servicos::{cadastros, cofre, consultas, empresas};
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
        cadastros::buscar_destinatarios(&c.estado, c.empresa, "")
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        cadastros::buscar_produtos(&c.estado, c.empresa, "")
            .await
            .unwrap()
            .is_empty()
    );
    cadastros::reativar_destinatario(&c.estado, c.destinatario)
        .await
        .unwrap();
    cadastros::reativar_produto(&c.estado, c.produto).await.unwrap();
    assert_eq!(
        cadastros::buscar_destinatarios(&c.estado, c.empresa, "").await.unwrap()[0].id,
        c.destinatario
    );
    assert_eq!(
        cadastros::buscar_produtos(&c.estado, c.empresa, "").await.unwrap()[0].id,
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
        cadastros::listar_destinatarios(e, c.empresa, "", true, 0, 25)
            .await
            .err(),
        cadastros::buscar_destinatarios(e, c.empresa, "").await.err(),
        cadastros::destinatario_por_id(e, c.empresa, c.destinatario).await.err(),
        cadastros::salvar_destinatario(e, c.empresa, None, formulario_destinatario())
            .await
            .err(),
        cadastros::desativar_destinatario(e, c.destinatario).await.err(),
        cadastros::reativar_destinatario(e, c.destinatario).await.err(),
        cadastros::listar_produtos(e, c.empresa, "", true, 0, 25).await.err(),
        cadastros::buscar_produtos(e, c.empresa, "").await.err(),
        cadastros::produtos_por_id(e, c.empresa, &[c.produto]).await.err(),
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

/// Spec 0010, CA4 e CA5 pelo serviço: a busca da emissão traz só os ativos do emitente, até 20,
/// e a página traz o total.
#[tokio::test]
async fn busca_e_pagina_pelo_servico() {
    let c = cenario("cad-busca").await;
    let extras = produtos_extras(&c, 25).await;
    cadastros::desativar_produto(&c.estado, extras[0]).await.unwrap();
    let achados = cadastros::buscar_produtos(&c.estado, c.empresa, "").await.unwrap();
    assert_eq!(achados.len(), 20);
    assert!(achados.iter().all(|p| p.ativo && p.empresa_id == c.empresa));

    let pagina = cadastros::listar_produtos(&c.estado, c.empresa, "", true, 1, 25)
        .await
        .unwrap();
    assert_eq!((pagina.itens.len(), pagina.total), (1, 26));
    let sem_desativados = cadastros::listar_produtos(&c.estado, c.empresa, "", false, 0, 25)
        .await
        .unwrap();
    assert_eq!(sem_desativados.total, 25);
    // Um porPagina enorme vira o teto de 100 por página, sem estourar a conta.
    let grande = cadastros::listar_produtos(&c.estado, c.empresa, "", true, 0, usize::MAX)
        .await
        .unwrap();
    assert_eq!(grande.itens.len(), 26);

    let nome = cadastros::destinatario_por_id(&c.estado, c.empresa, c.destinatario)
        .await
        .unwrap()
        .unwrap()
        .nome;
    let termo: String = nome.chars().take(4).collect();
    let destinatarios = cadastros::buscar_destinatarios(&c.estado, c.empresa, &termo.to_uppercase())
        .await
        .unwrap();
    assert_eq!(destinatarios.len(), 1);
    let pagina = cadastros::listar_destinatarios(&c.estado, c.empresa, &termo, false, 0, 25)
        .await
        .unwrap();
    assert_eq!(pagina.total, 1);
    cofre::bloquear(&c.estado).await.unwrap();
}

/// Spec 0019, CA6: a lista, a busca da emissão, a busca por id e o salvar trazem a descrição do NCM
/// que está na tabela; o código fora dela vem sem descrição e é gravado como veio.
#[tokio::test]
async fn produtos_com_a_descricao_do_ncm() {
    let c = cenario("cad-ncm").await;
    let fora = cadastros::salvar_produto(
        &c.estado,
        c.empresa,
        None,
        nfe_db::produtos::FormularioProduto {
            codigo: "002".into(),
            ncm: "6109.10.99".into(),
            ..formulario_produto()
        },
    )
    .await
    .unwrap();
    assert_eq!((fora.ncm.as_str(), fora.descricao_ncm), ("61091099", None));

    let descricao = nfe_core::ncm::descricao("61091000");
    assert!(descricao.is_some());
    let esperado = |p: &cadastros::ProdutoComNcm| match p.ncm.as_str() {
        "61091000" => descricao,
        _ => None,
    };
    let pagina = cadastros::listar_produtos(&c.estado, c.empresa, "", true, 0, 25)
        .await
        .unwrap();
    let busca = cadastros::buscar_produtos(&c.estado, c.empresa, "").await.unwrap();
    let por_id = cadastros::produtos_por_id(&c.estado, c.empresa, &[c.produto, fora.id])
        .await
        .unwrap();
    for lista in [&pagina.itens, &busca, &por_id] {
        let ncms: Vec<&str> = lista.iter().map(|p| p.ncm.as_str()).collect();
        assert_eq!(ncms.len(), 2, "{ncms:?}");
        assert!(ncms.contains(&"61091000") && ncms.contains(&"61091099"), "{ncms:?}");
        for p in lista {
            assert_eq!(p.descricao_ncm, esperado(p), "{}", p.ncm.as_str());
        }
    }

    // No JSON da interface, o produto é o mesmo de antes, com "descricaoNcm" a mais.
    let json = serde_json::to_value(&busca).unwrap();
    for p in json.as_array().unwrap() {
        assert!(
            p["id"].is_i64() && p["precoE4"].is_u64() && p["tributacao"].is_object(),
            "{p}"
        );
        let ncm = p["ncm"].as_str().unwrap();
        assert_eq!(
            p["descricaoNcm"].as_str(),
            if ncm == "61091000" { descricao } else { None }
        );
    }
    cofre::bloquear(&c.estado).await.unwrap();
}

/// Spec 0010, R7: o reenvio acha o destinatário e os produtos da nota mesmo desativados, nunca os
/// de outro emitente.
#[tokio::test]
async fn reenvio_acha_desativados_so_do_emitente() {
    let c = cenario("cad-por-id").await;
    cadastros::desativar_destinatario(&c.estado, c.destinatario)
        .await
        .unwrap();
    cadastros::desativar_produto(&c.estado, c.produto).await.unwrap();
    let d = cadastros::destinatario_por_id(&c.estado, c.empresa, c.destinatario)
        .await
        .unwrap()
        .unwrap();
    assert!(!d.ativo);
    let ps = cadastros::produtos_por_id(&c.estado, c.empresa, &[c.produto])
        .await
        .unwrap();
    assert_eq!(ps.len(), 1);
    assert!(!ps[0].ativo);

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
    assert_eq!(
        cadastros::destinatario_por_id(&c.estado, outro, c.destinatario)
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        cadastros::destinatario_por_id(&c.estado, c.empresa, 9999)
            .await
            .unwrap(),
        None
    );
    assert!(
        cadastros::produtos_por_id(&c.estado, outro, &[c.produto])
            .await
            .unwrap()
            .is_empty()
    );
    cofre::bloquear(&c.estado).await.unwrap();
}

/// Spec 0011, CA8: a busca de CEP pelo nome da rua exige a sessão e recusa o pedido inválido sem
/// consultar o ViaCEP (os casos de recusa estão em `servicos::consultas`).
#[tokio::test]
async fn busca_de_cep_por_endereco_recusa_antes_da_consulta() {
    let c = cenario("cad-busca-cep").await;
    for (uf, municipio, rua, campo) in [
        ("SP", "3550308", "Pa", "nome da rua:"),
        ("SP", "3500006", "Paulista", "cidade:"),
        ("RJ", "3304557", "Atlântica", "UF:"),
    ] {
        let e = consultas::buscar_cep_por_endereco(&c.estado, uf, municipio, rua)
            .await
            .unwrap_err();
        assert!(e.starts_with(campo), "{e}");
    }
    cofre::bloquear(&c.estado).await.unwrap();
    let e = consultas::buscar_cep_por_endereco(&c.estado, "SP", "3550308", "Paulista")
        .await
        .unwrap_err();
    assert_eq!(e, COFRE_BLOQUEADO);
}

/// Spec 0012, R3 (serviço): o produto grava o `cAtivSN` escolhido (JSON em camelCase), recusa o
/// código fora da lista com o campo e, sem o campo, fica com 01.
#[tokio::test]
async fn atividade_simples_do_produto_pelo_servico() {
    let c = cenario("cad-0012").await;
    let f: nfe_db::produtos::FormularioProduto = serde_json::from_value(serde_json::json!({
        "codigo": "002", "descricao": "Serviço de embalagem", "ncm": "61091000", "unidade": "UN",
        "preco": "10,00", "atividadeSimples": "02"
    }))
    .unwrap();
    let p = cadastros::salvar_produto(&c.estado, c.empresa, None, f.clone())
        .await
        .unwrap();
    assert_eq!(p.atividade_simples.codigo(), "02");
    let erro = cadastros::salvar_produto(
        &c.estado,
        c.empresa,
        Some(p.id),
        nfe_db::produtos::FormularioProduto {
            atividade_simples: Some("05".into()),
            ..f
        },
    )
    .await
    .unwrap_err();
    assert!(erro.starts_with("atividade no Simples:"), "{erro}");
    let padrao = cadastros::produtos_por_id(&c.estado, c.empresa, &[c.produto])
        .await
        .unwrap();
    assert_eq!(padrao[0].atividade_simples.codigo(), "01");
}

/// Spec 0013, R3 e R4 (serviço): a tributação do produto é conferida com o CRT do emitente.
#[tokio::test]
async fn salvar_produto_usa_o_crt_do_emitente() {
    let c = cenario("cad-0013").await;
    // CRT 1: o CST do ICMS não é pedido, o CSOSN é.
    let f: nfe_db::produtos::FormularioProduto = serde_json::from_value(serde_json::json!({
        "codigo": "003", "descricao": "Caneca", "ncm": "69120000", "unidade": "UN", "preco": "10,00",
        "csosn": "101", "cfopInterno": "5405", "cfopInterestadual": "6405"
    }))
    .unwrap();
    let p = cadastros::salvar_produto(&c.estado, c.empresa, None, f.clone())
        .await
        .unwrap();
    assert_eq!(p.tributacao.csosn.unwrap().codigo(), "101");
    assert_eq!(p.tributacao.cfop_interno.as_str(), "5405");

    // CRT 3: sem CST do ICMS, recusado com o campo.
    let mut empresa = comum::formulario_empresa();
    empresa.crt = 3;
    empresas::salvar(&c.estado, Some(c.empresa), empresa).await.unwrap();
    let erro = cadastros::salvar_produto(&c.estado, c.empresa, Some(p.id), f.clone())
        .await
        .unwrap_err();
    assert!(erro.starts_with("CST do ICMS:"), "{erro}");
    let normal = nfe_db::produtos::FormularioProduto {
        cst_icms: Some("00".into()),
        aliquota_icms: Some("18".into()),
        ..f
    };
    let p = cadastros::salvar_produto(&c.estado, c.empresa, Some(p.id), normal)
        .await
        .unwrap();
    assert_eq!(p.tributacao.icms_normal.as_ref().unwrap().p_icms_e4, Some(180_000));
    assert_eq!(p.tributacao.csosn.unwrap().codigo(), "101");
}

/// Spec 0016, CA4: o produto copiado (mesmos campos, outro código) é um produto novo, e o original
/// não muda; com o mesmo código, é recusado com o erro no campo do código.
#[tokio::test]
async fn ca4_produto_copiado_com_outro_codigo() {
    let c = cenario("cad-0016-copia").await;
    let original: nfe_db::produtos::FormularioProduto = serde_json::from_value(serde_json::json!({
        "codigo": "P-001", "descricao": "Camiseta azul P", "ncm": "61091000", "unidade": "PC",
        "preco": "39,9", "atividadeSimples": "01", "origem": "1", "csosn": "101",
        "cfopInterno": "5405", "cfopInterestadual": "6404", "cstIbsCbs": "200",
        "cClassTrib": "200001", "reducaoAliquotaIbsCbs": "60"
    }))
    .unwrap();
    let p = cadastros::salvar_produto(&c.estado, c.empresa, None, original.clone())
        .await
        .unwrap();
    let copia = nfe_db::produtos::FormularioProduto {
        codigo: "P-002".into(),
        ..original.clone()
    };
    let q = cadastros::salvar_produto(&c.estado, c.empresa, None, copia)
        .await
        .unwrap();
    assert_ne!(q.id, p.id);
    assert!(q.ativo);
    assert_eq!(q.codigo, "P-002");
    let sem_id_e_codigo = |x: &nfe_db::produtos::Produto| nfe_db::produtos::Produto {
        id: 0,
        codigo: String::new(),
        ..x.clone()
    };
    assert_eq!(sem_id_e_codigo(&q), sem_id_e_codigo(&p));
    let ids = [p.id, q.id];
    let lidos = cadastros::produtos_por_id(&c.estado, c.empresa, &ids).await.unwrap();
    assert_eq!(lidos.iter().find(|x| x.id == p.id), Some(&p), "o original não muda");

    let erro = cadastros::salvar_produto(&c.estado, c.empresa, None, original)
        .await
        .unwrap_err();
    assert!(erro.starts_with("código: já há um produto"), "{erro}");
}
