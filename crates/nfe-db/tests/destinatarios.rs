//! Destinatários por emitente (spec 0003, R3, R14; CA4, CA5, CA6).

mod comum;

use comum::{banco_com_empresas, formulario_destinatario};
use nfe_db::ErroBanco;
use nfe_db::destinatarios::{FormularioDestinatario, NovoDestinatario};

fn novo(f: FormularioDestinatario) -> NovoDestinatario {
    NovoDestinatario::de_formulario(f).unwrap()
}

#[tokio::test]
async fn cadastra_lista_e_edita() {
    let (banco, emitente, _) = banco_com_empresas().await;
    let d = banco
        .cadastrar_destinatario(emitente, &novo(formulario_destinatario()))
        .await
        .unwrap();
    assert_eq!((d.tipo.as_str(), d.documento.as_str()), ("cpf", "52998224725"));
    assert_eq!(d.nome, "Maria & Filhos <Teste>");
    assert!(d.ativo && d.ie.is_none());
    assert_eq!(banco.destinatarios(emitente, false).await.unwrap(), vec![d.clone()]);

    let editado = banco
        .atualizar_destinatario(
            d.id,
            &novo(FormularioDestinatario {
                documento: "11.222.333/0001-81".into(),
                ind_ie_dest: 1,
                ie: Some("110.042.490.114".into()),
                ..formulario_destinatario()
            }),
        )
        .await
        .unwrap();
    assert_eq!(editado.tipo, "cnpj");
    assert_eq!(editado.ie.unwrap().as_str(), "110042490114");
    let acoes: Vec<_> = banco.auditoria(5).await.unwrap().into_iter().map(|a| a.1).collect();
    assert_eq!(acoes[..2], ["destinatario_editado", "destinatario_cadastrado"]);
}

/// CA4: CPF com dígito errado, indIEDest 1 sem IE, IE com indIEDest 9, UF que não existe e
/// município de outra UF.
#[test]
fn ca4_campos_invalidos_com_a_mensagem_do_campo() {
    let casos = [
        (
            FormularioDestinatario {
                documento: "529.982.247-24".into(),
                ..formulario_destinatario()
            },
            "CPF/CNPJ",
        ),
        (
            FormularioDestinatario {
                ind_ie_dest: 1,
                ie: None,
                ..formulario_destinatario()
            },
            "IE",
        ),
        (
            FormularioDestinatario {
                ind_ie_dest: 9,
                ie: Some("110042490114".into()),
                ..formulario_destinatario()
            },
            "IE",
        ),
        (
            FormularioDestinatario {
                uf: "XX".into(),
                ..formulario_destinatario()
            },
            "UF",
        ),
        (
            FormularioDestinatario {
                codigo_municipio: "3304557".into(),
                ..formulario_destinatario()
            },
            "código do município (IBGE)",
        ),
        (
            FormularioDestinatario {
                nome: "".into(),
                ..formulario_destinatario()
            },
            "nome",
        ),
    ];
    for (f, campo) in casos {
        let e = NovoDestinatario::de_formulario(f.clone()).unwrap_err();
        assert_eq!(e.campo, campo, "{f:?}: {e}");
    }
}

/// CA5: o mesmo CNPJ, com máscara ou em minúsculas, é duplicado no mesmo emitente; em outro
/// emitente, não.
#[tokio::test]
async fn ca5_documento_duplicado_no_emitente() {
    let (banco, emitente, outro) = banco_com_empresas().await;
    let cnpj = |doc: &str| {
        novo(FormularioDestinatario {
            documento: doc.into(),
            ..formulario_destinatario()
        })
    };
    banco
        .cadastrar_destinatario(emitente, &cnpj("12ABC34501DE35"))
        .await
        .unwrap();
    for doc in ["12.ABC.345/01DE-35", "12abc34501de35"] {
        let erro = banco.cadastrar_destinatario(emitente, &cnpj(doc)).await.unwrap_err();
        assert!(
            matches!(&erro, ErroBanco::Cadastro(e) if e.campo == "CPF/CNPJ")
                && erro.to_string().starts_with("CPF/CNPJ: já há um destinatário"),
            "{erro}"
        );
    }
    banco
        .cadastrar_destinatario(outro, &cnpj("12abc34501de35"))
        .await
        .unwrap();
    // Editar outro destinatário para o documento existente também é recusado.
    let segundo = banco
        .cadastrar_destinatario(emitente, &novo(formulario_destinatario()))
        .await
        .unwrap();
    assert!(
        banco
            .atualizar_destinatario(segundo.id, &cnpj("12ABC34501DE35"))
            .await
            .is_err()
    );
}

/// CA6 (parte do banco): desativado sai da lista de ativos; reativado volta.
#[tokio::test]
async fn ca6_desativar_e_reativar() {
    let (banco, emitente, _) = banco_com_empresas().await;
    let d = banco
        .cadastrar_destinatario(emitente, &novo(formulario_destinatario()))
        .await
        .unwrap();
    banco.desativar_destinatario(d.id).await.unwrap();
    assert!(banco.destinatarios(emitente, false).await.unwrap().is_empty());
    assert_eq!(banco.destinatarios(emitente, true).await.unwrap().len(), 1);
    let erro = banco
        .cadastrar_destinatario(emitente, &novo(formulario_destinatario()))
        .await
        .unwrap_err();
    assert!(erro.to_string().contains("desativado"), "{erro}");
    banco.reativar_destinatario(d.id).await.unwrap();
    assert_eq!(banco.destinatarios(emitente, false).await.unwrap().len(), 1);
    let acoes: Vec<_> = banco.auditoria(2).await.unwrap().into_iter().map(|a| a.1).collect();
    assert_eq!(acoes, ["destinatario_reativado", "destinatario_desativado"]);
    // A auditoria não leva o CPF.
    for (_, _, _, detalhe) in banco.auditoria(10).await.unwrap() {
        assert!(!detalhe.unwrap_or_default().contains("52998224725"));
    }
}

/// Spec 0011, CA4: o destinatário salvo com o município "sao paulo" fica com o nome oficial.
#[tokio::test]
async fn grava_o_nome_oficial_do_municipio() {
    let (banco, emitente, _) = banco_com_empresas().await;
    let mut json = serde_json::to_value(formulario_destinatario()).unwrap();
    json["municipio"] = "sao paulo".into();
    let f: FormularioDestinatario = serde_json::from_value(json).unwrap();
    let d = banco.cadastrar_destinatario(emitente, &novo(f)).await.unwrap();
    assert_eq!(
        (d.endereco.codigo_municipio.as_str(), d.endereco.municipio.as_str()),
        ("3550308", "São Paulo")
    );
}

/// Spec 0011, CA5: código fora da tabela de SP é recusado e o cadastro gravado não muda.
#[tokio::test]
async fn codigo_fora_da_tabela_nao_grava() {
    let (banco, emitente, _) = banco_com_empresas().await;
    let d = banco
        .cadastrar_destinatario(emitente, &novo(formulario_destinatario()))
        .await
        .unwrap();
    for (codigo, trecho) in [
        ("3550307", "verificador"),
        ("3500006", "não está na tabela do IBGE (DTB 2025)"),
    ] {
        let e = NovoDestinatario::de_formulario(FormularioDestinatario {
            codigo_municipio: codigo.into(),
            ..formulario_destinatario()
        })
        .unwrap_err();
        assert_eq!(e.campo, "código do município (IBGE)", "{codigo}");
        assert!(e.motivo.contains(trecho), "{codigo}: {e}");
    }
    assert_eq!(banco.destinatarios(emitente, true).await.unwrap(), vec![d]);
}

/// Spec 0013, CA7: destinatário de MG com IE de MG é aceito, gravado e lido de volta; município de
/// SP com a UF MG é recusado no campo do município.
#[tokio::test]
async fn outra_uf_com_ie_de_formato() {
    let (banco, emitente, _) = banco_com_empresas().await;
    let mg = FormularioDestinatario {
        documento: "11.444.777/0001-61".into(),
        ind_ie_dest: 1,
        ie: Some("062.307.904/0081".into()),
        codigo_municipio: "3106200".into(),
        uf: "MG".into(),
        cep: "30130-000".into(),
        ..formulario_destinatario()
    };
    let d = banco.cadastrar_destinatario(emitente, &novo(mg.clone())).await.unwrap();
    assert_eq!(d.endereco.uf.sigla(), "MG");
    assert_eq!(d.endereco.municipio, "Belo Horizonte");
    assert_eq!(d.ie.as_ref().map(|ie| ie.as_str()), Some("0623079040081"));
    assert_eq!(banco.destinatarios(emitente, true).await.unwrap(), vec![d]);

    let e = NovoDestinatario::de_formulario(FormularioDestinatario {
        codigo_municipio: "3550308".into(),
        ..mg.clone()
    })
    .unwrap_err();
    assert_eq!(e.campo, "código do município (IBGE)");
    // Em SP a IE é conferida com o verificador de SP: a de MG não passa.
    let e = NovoDestinatario::de_formulario(FormularioDestinatario {
        uf: "SP".into(),
        codigo_municipio: "3550308".into(),
        ..mg
    })
    .unwrap_err();
    assert_eq!(e.campo, "IE");
}
