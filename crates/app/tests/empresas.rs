//! Emitentes pelo serviço do app, sem janela (spec 0002, R5).

use emissor_nfe::servicos::{cofre, consultas, empresas};
use emissor_nfe::{COFRE_BLOQUEADO, Estado};
use nfe_db::empresas::FormularioEmpresa;

async fn estado_aberto(nome: &str) -> Estado {
    let dir = std::env::temp_dir().join(format!("emissor-nfe-app-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let estado = Estado::novo(dir);
    cofre::criar(&estado, "café com notas fiscais".into()).await.unwrap();
    estado
}

fn formulario() -> FormularioEmpresa {
    FormularioEmpresa {
        cnpj: "11.222.333/0001-81".into(),
        razao_social: "EMPRESA TESTE LTDA".into(),
        logradouro: "Rua das Flores".into(),
        numero: "100".into(),
        bairro: "Centro".into(),
        codigo_municipio: "3550308".into(),
        uf: "SP".into(),
        cep: "01310-100".into(),
        ie: "110042490114".into(),
        crt: 1,
        ..Default::default()
    }
}

#[tokio::test]
async fn cria_edita_lista_desativa_e_reativa() {
    let estado = estado_aberto("empresas").await;
    let empresa = empresas::salvar(&estado, None, formulario()).await.unwrap();
    let lista = empresas::listar(&estado, false).await.unwrap();
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0].empresa.cnpj.as_str(), "11222333000181");
    assert_eq!(lista[0].certificado, None);

    let editada = empresas::salvar(
        &estado,
        Some(empresa.id),
        FormularioEmpresa {
            nome_fantasia: Some("Loja".into()),
            ..formulario()
        },
    )
    .await
    .unwrap();
    assert_eq!(editada.nome_fantasia.as_deref(), Some("Loja"));

    let erro = empresas::salvar(&estado, None, formulario()).await.unwrap_err();
    assert!(erro.contains("já está cadastrada"), "{erro}");

    empresas::desativar(&estado, empresa.id).await.unwrap();
    assert!(empresas::listar(&estado, false).await.unwrap().is_empty());
    assert_eq!(empresas::listar(&estado, true).await.unwrap().len(), 1);
    empresas::reativar(&estado, empresa.id).await.unwrap();
    let detalhe = empresas::detalhe(&estado, empresa.id).await.unwrap();
    assert!(detalhe.empresa.empresa.ativa);
    assert!(detalhe.certificados.is_empty());
    cofre::bloquear(&estado).await.unwrap();
}

#[tokio::test]
async fn campo_invalido_volta_com_o_nome_do_campo() {
    let estado = estado_aberto("campo").await;
    let erro = empresas::salvar(
        &estado,
        None,
        FormularioEmpresa {
            ie: "110042490115".into(),
            ..formulario()
        },
    )
    .await
    .unwrap_err();
    assert_eq!(erro, "IE: dígito verificador não confere");
    cofre::bloquear(&estado).await.unwrap();
}

/// CA4 nos comandos de dados: com o cofre bloqueado, todos respondem "cofre bloqueado".
#[tokio::test]
async fn bloqueado_responde_cofre_bloqueado() {
    let estado = estado_aberto("bloqueado").await;
    let id = empresas::salvar(&estado, None, formulario()).await.unwrap().id;
    cofre::bloquear(&estado).await.unwrap();

    let erros = [
        empresas::listar(&estado, true).await.err(),
        empresas::detalhe(&estado, id).await.err(),
        empresas::salvar(&estado, None, formulario()).await.err(),
        empresas::desativar(&estado, id).await.err(),
        empresas::reativar(&estado, id).await.err(),
        consultas::consultar_cnpj(&estado, "11222333000181").await.err(),
        consultas::consultar_cep(&estado, "01310100").await.err(),
    ];
    for erro in erros {
        assert_eq!(erro.as_deref(), Some(COFRE_BLOQUEADO));
    }
}

/// Spec 0012, R2 e R3 (serviço): as alíquotas do Simples vão e voltam pela interface (JSON em
/// camelCase no formulário), o erro vem com o campo, e o detalhe traz as duas e a data da mudança.
#[tokio::test]
async fn aliquotas_do_simples_pelo_servico() {
    let estado = estado_aberto("empresas-0012").await;
    let formulario: FormularioEmpresa = serde_json::from_value(serde_json::json!({
        "cnpj": "11.222.333/0001-81", "razaoSocial": "EMPRESA TESTE LTDA", "logradouro": "Rua das Flores",
        "numero": "100", "bairro": "Centro", "codigoMunicipio": "3550308", "uf": "SP", "cep": "01310-100",
        "ie": "110042490114", "crt": 1, "aliquotaIbsSimples": "0,5", "aliquotaCbsSimples": "3,25"
    }))
    .unwrap();
    let empresa = empresas::salvar(&estado, None, formulario.clone()).await.unwrap();
    let detalhe = empresas::detalhe(&estado, empresa.id).await.unwrap();
    let json = serde_json::to_value(&detalhe).unwrap();
    assert_eq!(json["p_ibs_sn_e4"], 5_000);
    assert_eq!(json["p_cbs_sn_e4"], 32_500);
    assert!(json["aliquotas_sn_alteradas_em"].is_string(), "{json}");

    let erro = empresas::salvar(
        &estado,
        Some(empresa.id),
        FormularioEmpresa {
            aliquota_cbs_simples: Some("100,5".into()),
            ..formulario
        },
    )
    .await
    .unwrap_err();
    assert!(erro.starts_with("alíquota efetiva da CBS no Simples:"), "{erro}");

    // Formulário antigo, sem os campos: aceito, sem alíquotas.
    let antigo: FormularioEmpresa = serde_json::from_value(serde_json::json!({
        "cnpj": "12.ABC.345/01DE-35", "razaoSocial": "OUTRA LTDA", "logradouro": "Rua das Flores",
        "numero": "100", "bairro": "Centro", "codigoMunicipio": "3550308", "uf": "SP", "cep": "01310-100",
        "ie": "110042490114", "crt": 1
    }))
    .unwrap();
    let outra = empresas::salvar(&estado, None, antigo).await.unwrap();
    assert_eq!((outra.p_ibs_sn_e4, outra.aliquotas_sn_alteradas_em), (None, None));
}
