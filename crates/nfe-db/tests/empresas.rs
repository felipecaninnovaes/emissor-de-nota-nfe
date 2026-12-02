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
        municipio: "São Paulo".into(),
        uf: "SP".into(),
        cep: "01310-100".into(),
        telefone: Some("1133334444".into()),
        email: Some("contato@empresa.com.br".into()),
        ie: "110.042.490.114".into(),
        crt: 1,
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
