//! Cadastro de empresas emitentes (spec 0002, R5, CA5 e CA6).

use nfe_db::empresas::{FormularioEmpresa, NovaEmpresa};
use nfe_db::{Banco, ErroBanco};

fn formulario() -> FormularioEmpresa {
    FormularioEmpresa {
        cnpj: "11.222.333/0001-81".into(),
        razao_social: "EMPRESA TESTE LTDA".into(),
        nome_fantasia: Some("Loja Teste".into()),
        logradouro: "Rua das Flores".into(),
        numero: "100".into(),
        complemento: None,
        bairro: "Centro".into(),
        codigo_municipio: "3550308".into(),
        uf: "SP".into(),
        cep: "01310-100".into(),
        telefone: Some("1133334444".into()),
        email: Some("contato@empresa.com.br".into()),
        ie: "110.042.490.114".into(),
        crt: 1,
        ..Default::default()
    }
}

fn nova(f: FormularioEmpresa) -> NovaEmpresa {
    NovaEmpresa::de_formulario(f).unwrap()
}

/// O campo recusado, para conferir que a mensagem é a do campo certo.
fn campo_recusado(f: FormularioEmpresa) -> &'static str {
    NovaEmpresa::de_formulario(f).unwrap_err().campo
}

#[tokio::test]
async fn ca5_empresa_com_cnpj_alfanumerico_aparece_na_lista() {
    let banco = Banco::em_memoria().await.unwrap();
    let empresa = banco
        .cadastrar_empresa(&nova(FormularioEmpresa {
            cnpj: "12.abc.345/01de-35".into(),
            ..formulario()
        }))
        .await
        .unwrap();
    assert_eq!(empresa.cnpj.as_str(), "12ABC34501DE35");
    assert_eq!(empresa.crt.codigo(), 1);
    assert_eq!(empresa.endereco.uf.sigla(), "SP");
    assert_eq!(empresa.endereco.cep.as_str(), "01310100");
    assert_eq!(empresa.ie.as_str(), "110042490114");
    assert!(empresa.ativa);
    assert_eq!(banco.empresas(false).await.unwrap(), vec![empresa.clone()]);
    let auditoria = banco.auditoria(10).await.unwrap();
    assert_eq!(auditoria[0].1, "empresa_cadastrada");
    assert_eq!(auditoria[0].2, Some(empresa.id));
}

#[test]
fn ca5_campos_invalidos_sao_recusados_com_o_campo() {
    let casos: [(FormularioEmpresa, &str); 9] = [
        (
            FormularioEmpresa {
                cnpj: "11222333000182".into(),
                ..formulario()
            },
            "CNPJ",
        ),
        (
            FormularioEmpresa {
                uf: "RJ".into(),
                ..formulario()
            },
            "UF",
        ),
        (FormularioEmpresa { crt: 0, ..formulario() }, "CRT"),
        (FormularioEmpresa { crt: 5, ..formulario() }, "CRT"),
        (
            FormularioEmpresa {
                ie: "110042490115".into(),
                ..formulario()
            },
            "IE",
        ),
        (
            FormularioEmpresa {
                codigo_municipio: "355030".into(),
                ..formulario()
            },
            "código do município (IBGE)",
        ),
        (
            FormularioEmpresa {
                cep: "1310".into(),
                ..formulario()
            },
            "CEP",
        ),
        (
            FormularioEmpresa {
                razao_social: "  ".into(),
                ..formulario()
            },
            "razão social",
        ),
        (
            FormularioEmpresa {
                email: Some("sem-arroba".into()),
                ..formulario()
            },
            "e-mail",
        ),
    ];
    for (f, campo) in casos {
        assert_eq!(campo_recusado(f), campo);
    }
}

#[tokio::test]
async fn cnpj_duplicado_e_recusado_e_aponta_o_cadastro_existente() {
    let banco = Banco::em_memoria().await.unwrap();
    let primeira = banco.cadastrar_empresa(&nova(formulario())).await.unwrap();
    let erro = banco
        .cadastrar_empresa(&nova(FormularioEmpresa {
            cnpj: "11222333000181".into(),
            razao_social: "OUTRO NOME".into(),
            ..formulario()
        }))
        .await
        .unwrap_err();
    match erro {
        ErroBanco::EmpresaJaCadastrada { id, .. } => assert_eq!(id, primeira.id),
        outro => panic!("esperava EmpresaJaCadastrada, veio {outro:?}"),
    }
    assert_eq!(banco.empresas(true).await.unwrap().len(), 1);
}

#[tokio::test]
async fn edita_dados_mas_nao_o_cnpj() {
    let banco = Banco::em_memoria().await.unwrap();
    let empresa = banco.cadastrar_empresa(&nova(formulario())).await.unwrap();
    let editada = banco
        .atualizar_empresa(
            empresa.id,
            &nova(FormularioEmpresa {
                razao_social: "EMPRESA TESTE EIRELI".into(),
                crt: 3,
                nome_fantasia: None,
                ..formulario()
            }),
        )
        .await
        .unwrap();
    assert_eq!(editada.razao_social, "EMPRESA TESTE EIRELI");
    assert_eq!(editada.crt.codigo(), 3);
    assert_eq!(editada.nome_fantasia, None);
    assert_eq!(banco.auditoria(1).await.unwrap()[0].1, "empresa_atualizada");

    let erro = banco
        .atualizar_empresa(
            empresa.id,
            &nova(FormularioEmpresa {
                cnpj: "12ABC34501DE35".into(),
                ..formulario()
            }),
        )
        .await
        .unwrap_err();
    assert!(erro.to_string().contains("CNPJ"), "{erro}");
}

#[tokio::test]
async fn ca6_desativar_e_reativar() {
    let banco = Banco::em_memoria().await.unwrap();
    let empresa = banco.cadastrar_empresa(&nova(formulario())).await.unwrap();
    banco.desativar_empresa(empresa.id).await.unwrap();
    assert!(banco.empresas(false).await.unwrap().is_empty());
    let todas = banco.empresas(true).await.unwrap();
    assert_eq!(todas.len(), 1);
    assert!(!todas[0].ativa);
    assert_eq!(banco.auditoria(1).await.unwrap()[0].1, "empresa_desativada");

    banco.reativar_empresa(empresa.id).await.unwrap();
    assert_eq!(banco.empresas(false).await.unwrap(), vec![empresa.clone()]);
    assert_eq!(banco.auditoria(1).await.unwrap()[0].1, "empresa_reativada");

    // Duplicar uma empresa desativada também é recusado (e aponta o cadastro para reativar).
    banco.desativar_empresa(empresa.id).await.unwrap();
    assert!(matches!(
        banco.cadastrar_empresa(&nova(formulario())).await,
        Err(ErroBanco::EmpresaJaCadastrada { ativa: false, .. })
    ));
}

#[tokio::test]
async fn empresa_inexistente() {
    let banco = Banco::em_memoria().await.unwrap();
    assert!(matches!(banco.empresa(99).await, Err(ErroBanco::NaoEncontrado(_))));
    assert!(matches!(
        banco.desativar_empresa(99).await,
        Err(ErroBanco::NaoEncontrado(_))
    ));
}

/// Spec 0011, CA4: o nome do município gravado é o oficial da tabela do IBGE, mesmo que a
/// interface mande outro.
#[tokio::test]
async fn grava_o_nome_oficial_do_municipio() {
    let banco = Banco::em_memoria().await.unwrap();
    let mut json = serde_json::to_value(formulario()).unwrap();
    json["municipio"] = "sao paulo".into();
    let f: FormularioEmpresa = serde_json::from_value(json).unwrap();
    let e = banco.cadastrar_empresa(&nova(f)).await.unwrap();
    assert_eq!(
        (e.endereco.codigo_municipio.as_str(), e.endereco.municipio.as_str()),
        ("3550308", "São Paulo")
    );
    let campinas = FormularioEmpresa {
        codigo_municipio: "3509502".into(),
        ..formulario()
    };
    let e = banco.atualizar_empresa(e.id, &nova(campinas)).await.unwrap();
    assert_eq!(e.endereco.municipio, "Campinas");
}

/// Spec 0011, CA5: dígito verificador errado é recusado como hoje; código com dígito certo, mas
/// fora da tabela da UF, é recusado junto do campo do código.
#[test]
fn codigo_fora_da_tabela_e_recusado() {
    let digito = NovaEmpresa::de_formulario(FormularioEmpresa {
        codigo_municipio: "3550307".into(),
        ..formulario()
    })
    .unwrap_err();
    assert!(digito.motivo.contains("verificador"), "{digito}");
    let fora = NovaEmpresa::de_formulario(FormularioEmpresa {
        codigo_municipio: "3500006".into(),
        ..formulario()
    })
    .unwrap_err();
    assert_eq!(
        fora.to_string(),
        "código do município (IBGE): município não está na tabela do IBGE (DTB 2025)"
    );
}

fn instante(texto: &str) -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::parse_from_rfc3339(texto).unwrap().to_utc()
}

/// Spec 0012, CA7: alíquota efetiva fora de 0 a 100, com letra ou com 5 casas é recusada no campo;
/// vazia, 0 e 100 são aceitas.
#[test]
fn aliquotas_do_simples_validadas_no_campo() {
    for (ibs, cbs, campo) in [
        ("-1", "", "alíquota efetiva do IBS no Simples"),
        ("100,0001", "", "alíquota efetiva do IBS no Simples"),
        ("", "abc", "alíquota efetiva da CBS no Simples"),
        ("", "1,23456", "alíquota efetiva da CBS no Simples"),
    ] {
        let f = FormularioEmpresa {
            aliquota_ibs_simples: Some(ibs.into()),
            aliquota_cbs_simples: Some(cbs.into()),
            ..formulario()
        };
        assert_eq!(campo_recusado(f), campo, "{ibs:?} {cbs:?}");
    }
    let e = nova(FormularioEmpresa {
        aliquota_ibs_simples: Some("0".into()),
        aliquota_cbs_simples: Some("100".into()),
        ..formulario()
    });
    assert_eq!((e.p_ibs_sn_e4, e.p_cbs_sn_e4), (Some(0), Some(1_000_000)));
    let vazia = nova(FormularioEmpresa {
        aliquota_ibs_simples: Some(" ".into()),
        ..formulario()
    });
    assert_eq!((vazia.p_ibs_sn_e4, vazia.p_cbs_sn_e4), (None, None));
}

/// Spec 0012, CA8: salvar sem mudar as alíquotas mantém a data da última mudança; mudar uma delas
/// a atualiza.
#[tokio::test]
async fn data_da_mudanca_so_quando_muda() {
    let banco = Banco::em_memoria().await.unwrap();
    let sem = banco.cadastrar_empresa(&nova(formulario())).await.unwrap();
    assert_eq!((sem.p_ibs_sn_e4, sem.aliquotas_sn_alteradas_em), (None, None));

    let com = FormularioEmpresa {
        aliquota_ibs_simples: Some("0,5".into()),
        aliquota_cbs_simples: Some("3,25".into()),
        ..formulario()
    };
    let e = banco
        .atualizar_empresa_em(sem.id, &nova(com.clone()), instante("2026-12-05T12:00:00Z"))
        .await
        .unwrap();
    assert_eq!((e.p_ibs_sn_e4, e.p_cbs_sn_e4), (Some(5_000), Some(32_500)));
    assert_eq!(e.aliquotas_sn_alteradas_em.as_deref(), Some("2026-12-05T12:00:00Z"));

    // Mesmas alíquotas, escritas de outro jeito, e outro campo mudado: a data fica.
    let mesmo = FormularioEmpresa {
        aliquota_cbs_simples: Some("3.2500".into()),
        nome_fantasia: Some("Outra".into()),
        ..com.clone()
    };
    let e = banco
        .atualizar_empresa_em(sem.id, &nova(mesmo), instante("2026-12-10T12:00:00Z"))
        .await
        .unwrap();
    assert_eq!(e.aliquotas_sn_alteradas_em.as_deref(), Some("2026-12-05T12:00:00Z"));

    let mudou = FormularioEmpresa {
        aliquota_ibs_simples: Some("0,6".into()),
        ..com
    };
    let e = banco
        .atualizar_empresa_em(sem.id, &nova(mudou), instante("2026-12-10T12:00:00Z"))
        .await
        .unwrap();
    assert_eq!(e.p_ibs_sn_e4, Some(6_000));
    assert_eq!(e.aliquotas_sn_alteradas_em.as_deref(), Some("2026-12-10T12:00:00Z"));
    assert_eq!(banco.empresa(sem.id).await.unwrap(), e);

    // Já cadastrada com as alíquotas: a data é a do cadastro.
    let outra = banco
        .cadastrar_empresa_em(
            &nova(FormularioEmpresa {
                cnpj: "12.abc.345/01de-35".into(),
                aliquota_cbs_simples: Some("1".into()),
                ..formulario()
            }),
            instante("2026-12-01T09:30:00Z"),
        )
        .await
        .unwrap();
    assert_eq!(outra.aliquotas_sn_alteradas_em.as_deref(), Some("2026-12-01T09:30:00Z"));
}

/// Spec 0013, R15: o `pCredSN` é opcional, de 0 a 100 com até 4 casas, e a data só muda com ele.
#[tokio::test]
async fn pcredsn_de_0_a_100_e_data_so_quando_muda() {
    for ruim in ["-1", "100,0001", "abc", "1,23456"] {
        let f = FormularioEmpresa {
            credito_icms_simples: Some(ruim.into()),
            ..formulario()
        };
        assert_eq!(
            campo_recusado(f),
            "percentual de crédito do ICMS no Simples",
            "{ruim:?}"
        );
    }
    let banco = Banco::em_memoria().await.unwrap();
    let sem = banco.cadastrar_empresa(&nova(formulario())).await.unwrap();
    assert_eq!((sem.p_cred_sn_e4, sem.p_cred_sn_alterado_em), (None, None));

    let com = FormularioEmpresa {
        credito_icms_simples: Some("1,25".into()),
        ..formulario()
    };
    let e = banco
        .atualizar_empresa_em(sem.id, &nova(com.clone()), instante("2026-12-05T12:00:00Z"))
        .await
        .unwrap();
    assert_eq!(e.p_cred_sn_e4, Some(12_500));
    assert_eq!(e.p_cred_sn_alterado_em.as_deref(), Some("2026-12-05T12:00:00Z"));
    // As alíquotas do IBS/CBS não mudaram: a data delas continua vazia.
    assert_eq!(e.aliquotas_sn_alteradas_em, None);

    let mesmo = FormularioEmpresa {
        credito_icms_simples: Some("1.2500".into()),
        aliquota_ibs_simples: Some("0,5".into()),
        ..com
    };
    let e = banco
        .atualizar_empresa_em(sem.id, &nova(mesmo), instante("2026-12-10T12:00:00Z"))
        .await
        .unwrap();
    assert_eq!(e.p_cred_sn_alterado_em.as_deref(), Some("2026-12-05T12:00:00Z"));
    assert_eq!(e.aliquotas_sn_alteradas_em.as_deref(), Some("2026-12-10T12:00:00Z"));

    let sem_credito = banco
        .atualizar_empresa_em(sem.id, &nova(formulario()), instante("2026-12-11T12:00:00Z"))
        .await
        .unwrap();
    assert_eq!(sem_credito.p_cred_sn_e4, None);
    assert_eq!(
        sem_credito.p_cred_sn_alterado_em.as_deref(),
        Some("2026-12-11T12:00:00Z")
    );
    assert_eq!(banco.empresa(sem.id).await.unwrap(), sem_credito);
}

/// Spec 0013, CA18a (banco): o cadastro continua aceitando CRT 2 e 4.
#[tokio::test]
async fn crt_2_e_4_salvam() {
    let banco = Banco::em_memoria().await.unwrap();
    for (crt, cnpj) in [(2, "11.222.333/0001-81"), (4, "12.abc.345/01de-35")] {
        let e = banco
            .cadastrar_empresa(&nova(FormularioEmpresa {
                cnpj: cnpj.into(),
                crt,
                ..formulario()
            }))
            .await
            .unwrap();
        assert_eq!(e.crt.codigo(), crt);
    }
}

/// Spec 0015, CA1: o emitente novo começa sem a dispensa; ligada e salva, continua ligada ao
/// reabrir, e fica gravada mesmo com outro CRT (sem efeito na emissão).
#[tokio::test]
async fn dispensa_comeca_desligada_e_persiste() {
    let banco = Banco::em_memoria().await.unwrap();
    let e = banco.cadastrar_empresa(&nova(formulario())).await.unwrap();
    assert!(!e.dispensa_ibs_cbs_sn);
    let ligada = FormularioEmpresa {
        dispensa_ibs_cbs_simples: true,
        ..formulario()
    };
    let e = banco.atualizar_empresa(e.id, &nova(ligada.clone())).await.unwrap();
    assert!(e.dispensa_ibs_cbs_sn);
    let ultima = banco.auditoria(1).await.unwrap().remove(0);
    assert_eq!(
        ultima.3.as_deref(),
        Some("dados cadastrais; dispensa do IBS/CBS no Simples ligada")
    );
    assert!(banco.empresa(e.id).await.unwrap().dispensa_ibs_cbs_sn);
    let crt3 = banco
        .atualizar_empresa(e.id, &nova(FormularioEmpresa { crt: 3, ..ligada }))
        .await
        .unwrap();
    assert!(crt3.dispensa_ibs_cbs_sn);
    let desligada = banco.atualizar_empresa(e.id, &nova(formulario())).await.unwrap();
    assert!(!desligada.dispensa_ibs_cbs_sn);
    // Cadastrada já ligada.
    let outra = banco
        .cadastrar_empresa(&nova(FormularioEmpresa {
            cnpj: "12.abc.345/01de-35".into(),
            dispensa_ibs_cbs_simples: true,
            ..formulario()
        }))
        .await
        .unwrap();
    assert!(outra.dispensa_ibs_cbs_sn);
}

/// Spec 0015, R1: o formulário antigo (sem o campo) vale como desligado.
#[test]
fn formulario_sem_o_campo_vale_desligado() {
    let json = serde_json::to_value(formulario()).unwrap();
    let mut objeto = json.as_object().unwrap().clone();
    objeto.remove("dispensaIbsCbsSimples");
    let f: FormularioEmpresa = serde_json::from_value(objeto.into()).unwrap();
    assert!(!f.dispensa_ibs_cbs_simples);
}
