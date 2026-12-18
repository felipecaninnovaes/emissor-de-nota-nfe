//! Produtos por emitente (spec 0003, R4, R14; CA6, CA7).

mod comum;

use comum::{banco_com_empresas, formulario_produto};
use nfe_core::{Crt, Csosn, CstIbsCbs, CstIcms};
use nfe_db::ErroBanco;
use nfe_db::produtos::{FormularioProduto, IcmsDoRegime, IcmsNormal, NovoProduto};

fn novo(f: FormularioProduto) -> NovoProduto {
    NovoProduto::de_formulario(f, Crt::SimplesNacional).unwrap()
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
        let e = NovoProduto::de_formulario(
            FormularioProduto {
                atividade_simples: Some(ruim.into()),
                ..formulario_produto()
            },
            Crt::SimplesNacional,
        )
        .unwrap_err();
        assert_eq!(e.campo, "atividade no Simples", "{ruim:?}");
    }
}

/// CA7: NCM com 7 dígitos ou código já usado no emitente é recusado.
#[tokio::test]
async fn ca7_ncm_curto_e_codigo_repetido() {
    let e = NovoProduto::de_formulario(
        FormularioProduto {
            ncm: "6109100".into(),
            ..formulario_produto()
        },
        Crt::SimplesNacional,
    )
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
        assert_eq!(
            NovoProduto::de_formulario(f, Crt::SimplesNacional).unwrap_err().campo,
            campo
        );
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

/// Formulário com a tributação do Regime Normal: CST 00 com alíquota de 18%.
fn normal(cst: &str) -> FormularioProduto {
    FormularioProduto {
        cst_icms: Some(cst.into()),
        aliquota_icms: Some("18".into()),
        ..formulario_produto()
    }
}

fn campo_do_erro(f: FormularioProduto, crt: Crt) -> &'static str {
    NovoProduto::de_formulario(f, crt).unwrap_err().campo
}

/// Spec 0013, CA2: os CFOPs do produto, com o prefixo do destino e o erro no campo.
#[test]
fn cfops_do_produto() {
    for ruim in ["6102", "510", "51a2", ""] {
        let f = FormularioProduto {
            cfop_interno: Some(ruim.into()),
            ..formulario_produto()
        };
        assert_eq!(campo_do_erro(f, Crt::SimplesNacional), "CFOP dentro de SP", "{ruim:?}");
    }
    let f = FormularioProduto {
        cfop_interestadual: Some("5102".into()),
        ..formulario_produto()
    };
    assert_eq!(campo_do_erro(f, Crt::SimplesNacional), "CFOP para fora de SP");
    let p = NovoProduto::de_formulario(
        FormularioProduto {
            cfop_interno: Some("5405".into()),
            cfop_interestadual: Some("6405".into()),
            ..formulario_produto()
        },
        Crt::SimplesNacional,
    )
    .unwrap();
    assert_eq!(
        (p.cfop_interno.as_str(), p.cfop_interestadual.as_str()),
        ("5405", "6405")
    );
}

/// Spec 0013, CA3 (CRT 1): o CSOSN é da lista; vazio ou 500 são recusados.
#[test]
fn crt1_exige_csosn_da_lista() {
    for ruim in ["", "500"] {
        let f = FormularioProduto {
            csosn: Some(ruim.into()),
            ..formulario_produto()
        };
        assert_eq!(campo_do_erro(f, Crt::SimplesNacional), "CSOSN", "{ruim:?}");
    }
    let p = NovoProduto::de_formulario(
        FormularioProduto {
            csosn: Some("101".into()),
            origem: Some("2".into()),
            ..formulario_produto()
        },
        Crt::SimplesNacional,
    )
    .unwrap();
    assert_eq!(p.icms, IcmsDoRegime::Simples(Csosn::ComCredito));
    assert_eq!(p.origem.codigo(), "2");
    // Sem CSOSN no formulário, 102 (R9); com CRT 2 e 4, também o CSOSN.
    for crt in [Crt::SimplesExcessoSublimite, Crt::Mei] {
        assert_eq!(
            NovoProduto::de_formulario(formulario_produto(), crt).unwrap().icms,
            IcmsDoRegime::Simples(Csosn::SemCredito)
        );
    }
}

/// Spec 0013, CA3 (CRT 3): os campos que o CST pede.
#[test]
fn crt3_exige_campos_do_cst() {
    assert_eq!(campo_do_erro(formulario_produto(), Crt::RegimeNormal), "CST do ICMS");
    let sem = |cst: &str, f: fn(&mut FormularioProduto)| {
        let mut form = FormularioProduto {
            c_benef: Some("SEM CBENEF".into()),
            reducao_base: Some("10".into()),
            percentual_diferido: Some("10".into()),
            ..normal(cst)
        };
        f(&mut form);
        campo_do_erro(form, Crt::RegimeNormal)
    };
    assert_eq!(sem("20", |f| f.reducao_base = None), "redução da base");
    assert_eq!(
        sem("51", |f| f.percentual_diferido = Some("".into())),
        "percentual diferido"
    );
    assert_eq!(sem("00", |f| f.aliquota_icms = None), "alíquota interna do ICMS");
    assert_eq!(
        sem("00", |f| f.aliquota_icms = Some("100,0001".into())),
        "alíquota interna do ICMS"
    );
    // Alíquota 0 com CST 00 é aceita (casos de borda da spec).
    let zero = NovoProduto::de_formulario(
        FormularioProduto {
            aliquota_icms: Some("0".into()),
            ..normal("00")
        },
        Crt::RegimeNormal,
    )
    .unwrap();
    assert!(matches!(
        zero.icms,
        IcmsDoRegime::Normal(IcmsNormal { p_icms_e4: Some(0), .. })
    ));
}

/// Spec 0013, R4: campo que o CST não usa não é gravado; opcional pode ficar vazio.
#[test]
fn cst_que_nao_usa_o_campo_nao_grava() {
    let p = NovoProduto::de_formulario(
        FormularioProduto {
            c_benef: Some("SEM CBENEF".into()),
            reducao_base: Some("10".into()),
            percentual_diferido: Some("abc".into()),
            ..normal("40")
        },
        Crt::RegimeNormal,
    )
    .unwrap();
    assert_eq!(
        p.icms,
        IcmsDoRegime::Normal(IcmsNormal {
            cst: CstIcms::Isenta,
            p_icms_e4: None,
            p_red_bc_e4: None,
            p_dif_e4: None,
        })
    );
    let noventa = NovoProduto::de_formulario(
        FormularioProduto {
            c_benef: Some("SEM CBENEF".into()),
            aliquota_icms: Some("".into()),
            ..normal("90")
        },
        Crt::RegimeNormal,
    )
    .unwrap();
    assert!(matches!(
        noventa.icms,
        IcmsDoRegime::Normal(IcmsNormal {
            p_icms_e4: None,
            p_red_bc_e4: None,
            ..
        })
    ));
    let cinquenta_e_um = NovoProduto::de_formulario(
        FormularioProduto {
            c_benef: Some("SEM CBENEF".into()),
            percentual_diferido: Some("33,3333".into()),
            ..normal("51")
        },
        Crt::RegimeNormal,
    )
    .unwrap();
    assert!(matches!(
        cinquenta_e_um.icms,
        IcmsDoRegime::Normal(IcmsNormal {
            p_icms_e4: Some(180_000),
            p_red_bc_e4: None,
            p_dif_e4: Some(333_333),
            ..
        })
    ));
}

/// Spec 0013, CA4: o `cBenef` é obrigatório com os CST 20 a 90 e opcional com o 00.
#[test]
fn cbenef_obrigatorio_pelo_cst() {
    assert_eq!(campo_do_erro(normal("40"), Crt::RegimeNormal), "cBenef");
    for bom in ["SP123456", "SP12345678", "SEM CBENEF"] {
        let p = NovoProduto::de_formulario(
            FormularioProduto {
                c_benef: Some(bom.into()),
                ..normal("40")
            },
            Crt::RegimeNormal,
        )
        .unwrap();
        assert_eq!(p.c_benef.unwrap().as_str(), bom);
    }
    for ruim in ["SP1234", "SP 123456"] {
        let f = FormularioProduto {
            c_benef: Some(ruim.into()),
            ..normal("40")
        };
        assert_eq!(campo_do_erro(f, Crt::RegimeNormal), "cBenef", "{ruim:?}");
    }
    assert_eq!(
        NovoProduto::de_formulario(normal("00"), Crt::RegimeNormal)
            .unwrap()
            .c_benef,
        None
    );
}

/// Spec 0013, CA5: o CST do IBS/CBS, o `cClassTrib` com o prefixo do CST e a redução com o 200.
#[test]
fn ibs_cbs_200_e_410() {
    let f = |cst: &str, class: &str, reducao: Option<&str>| FormularioProduto {
        cst_ibs_cbs: Some(cst.into()),
        c_class_trib: Some(class.into()),
        reducao_aliquota_ibs_cbs: reducao.map(Into::into),
        ..formulario_produto()
    };
    let crt = Crt::SimplesNacional;
    assert_eq!(campo_do_erro(f("200", "000001", Some("60")), crt), "cClassTrib");
    for ruim in [None, Some("0"), Some("100")] {
        assert_eq!(
            campo_do_erro(f("200", "200003", ruim), crt),
            "redução da alíquota do IBS/CBS",
            "{ruim:?}"
        );
    }
    let p = NovoProduto::de_formulario(f("200", "200003", Some("60")), crt).unwrap();
    assert_eq!(
        (p.cst_ibs_cbs, p.p_red_aliq_e4),
        (CstIbsCbs::AliquotaReduzida, Some(600_000))
    );
    let p = NovoProduto::de_formulario(f("410", "410001", Some("60")), crt).unwrap();
    assert_eq!(
        (p.cst_ibs_cbs, p.c_class_trib.as_str(), p.p_red_aliq_e4),
        (CstIbsCbs::Imunidade, "410001", None)
    );
    assert_eq!(campo_do_erro(f("011", "011001", None), crt), "CST do IBS/CBS");
}

/// Spec 0013, R8 e R9: a tributação é gravada e lida; a edição com o outro CRT só troca o grupo de
/// ICMS daquele regime.
#[tokio::test]
async fn edicao_mantem_o_grupo_do_outro_regime() {
    let (banco, emitente, _) = banco_com_empresas().await;
    let p = banco
        .cadastrar_produto(emitente, &novo(formulario_produto()))
        .await
        .unwrap();
    let t = &p.tributacao;
    assert_eq!(
        (
            t.origem.codigo(),
            t.cfop_interno.as_str(),
            t.cfop_interestadual.as_str()
        ),
        ("0", "5102", "6102")
    );
    assert_eq!(
        (t.csosn, &t.icms_normal, &t.c_benef),
        (Some(Csosn::SemCredito), &None, &None)
    );
    assert_eq!((t.cst_ibs_cbs.codigo(), t.c_class_trib.as_str()), ("000", "000001"));

    // O emitente passa ao Regime Normal: o produto ganha o CST e mantém o CSOSN.
    let f = FormularioProduto {
        reducao_base: Some("33,33".into()),
        c_benef: Some("SP123456".into()),
        cst_ibs_cbs: Some("200".into()),
        c_class_trib: Some("200003".into()),
        reducao_aliquota_ibs_cbs: Some("60".into()),
        ..normal("20")
    };
    let editado = banco
        .atualizar_produto(p.id, &NovoProduto::de_formulario(f, Crt::RegimeNormal).unwrap())
        .await
        .unwrap();
    let t = &editado.tributacao;
    assert_eq!(t.csosn, Some(Csosn::SemCredito));
    assert_eq!(
        t.icms_normal,
        Some(IcmsNormal {
            cst: CstIcms::ReducaoBase,
            p_icms_e4: Some(180_000),
            p_red_bc_e4: Some(333_300),
            p_dif_e4: None,
        })
    );
    assert_eq!(t.c_benef.as_ref().unwrap().as_str(), "SP123456");
    assert_eq!(t.p_red_aliq_e4, Some(600_000));
    assert_eq!(banco.produto(p.id).await.unwrap(), editado);

    // De volta ao Simples: o CST continua guardado.
    let simples = banco
        .atualizar_produto(
            p.id,
            &novo(FormularioProduto {
                csosn: Some("300".into()),
                ..formulario_produto()
            }),
        )
        .await
        .unwrap();
    assert_eq!(simples.tributacao.csosn, Some(Csosn::Imune));
    assert_eq!(simples.tributacao.icms_normal, editado.tributacao.icms_normal);

    // Produto novo do Regime Normal não tem CSOSN.
    let p2 = banco
        .cadastrar_produto(
            emitente,
            &NovoProduto::de_formulario(
                FormularioProduto {
                    codigo: "002".into(),
                    ..normal("00")
                },
                Crt::RegimeNormal,
            )
            .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(p2.tributacao.csosn, None);
    assert_eq!(
        serde_json::to_value(&p2).unwrap()["tributacao"]["icmsNormal"]["cst"],
        serde_json::json!("00")
    );
}

/// Spec 0018, CA7: o texto padrão é normalizado ao salvar; só espaços e quebras ficam sem texto; o
/// texto longo ou com caractere fora do `TString` é recusado com o prefixo do campo, e nada muda.
#[tokio::test]
async fn ca7_informacoes_adicionais_do_produto() {
    let (banco, emitente, _) = banco_com_empresas().await;
    let com = |texto: &str| FormularioProduto {
        informacoes_adicionais: Some(texto.into()),
        ..formulario_produto()
    };
    let p = banco
        .cadastrar_produto(emitente, &novo(com("  Lote\n42 ")))
        .await
        .unwrap();
    assert_eq!(p.informacoes_adicionais.as_deref(), Some("Lote 42"));
    assert_eq!(banco.produto(p.id).await.unwrap(), p);
    assert_eq!(
        serde_json::to_value(&p).unwrap()["informacoesAdicionais"],
        serde_json::json!("Lote 42")
    );

    let vazio = banco.atualizar_produto(p.id, &novo(com(" \r\n\t "))).await.unwrap();
    assert_eq!(vazio.informacoes_adicionais, None);
    // Sem o campo no formulário (a tela antiga), o produto fica sem texto.
    assert_eq!(novo(formulario_produto()).informacoes_adicionais, None);

    let limite = "é".repeat(500);
    let no_limite = banco.atualizar_produto(p.id, &novo(com(&limite))).await.unwrap();
    assert_eq!(no_limite.informacoes_adicionais, Some(limite.clone()));
    for (texto, mensagem) in [
        (
            format!("{limite}x"),
            "informacoesAdicionais: o texto tem 501 caracteres; o limite é 500",
        ),
        (
            "Placa € 1".to_owned(),
            "informacoesAdicionais: o caractere \"€\" não é aceito pela NF-e",
        ),
    ] {
        let erro = NovoProduto::de_formulario(com(&texto), Crt::SimplesNacional).unwrap_err();
        assert_eq!(erro.to_string(), mensagem);
    }
    assert_eq!(banco.produto(p.id).await.unwrap(), no_limite);
}
