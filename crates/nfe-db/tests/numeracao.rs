//! Responsável técnico e série/numeração por emitente (spec 0003, R1, R2, R14; CA2).

use nfe_db::empresas::{FormularioEmpresa, NovaEmpresa};
use nfe_db::numeracao::Numeracao;
use nfe_db::responsavel::FormularioResponsavel;
use nfe_db::{Banco, ErroBanco};

pub fn formulario_empresa() -> FormularioEmpresa {
    FormularioEmpresa {
        cnpj: "11.222.333/0001-81".into(),
        razao_social: "EMPRESA TESTE LTDA".into(),
        nome_fantasia: None,
        logradouro: "Rua das Flores".into(),
        numero: "100".into(),
        complemento: None,
        bairro: "Centro".into(),
        codigo_municipio: "3550308".into(),
        municipio: "São Paulo".into(),
        uf: "SP".into(),
        cep: "01310-100".into(),
        telefone: None,
        email: None,
        ie: "110.042.490.114".into(),
        crt: 1,
    }
}

async fn banco_com_empresa() -> (Banco, i64) {
    let banco = Banco::em_memoria().await.unwrap();
    let empresa = banco
        .cadastrar_empresa(&NovaEmpresa::de_formulario(formulario_empresa()).unwrap())
        .await
        .unwrap();
    (banco, empresa.id)
}

const CSRT: &str = "G8063VRTNDMO886SFNK5LDUDEI24XJ22YIPO";

fn formulario_responsavel() -> FormularioResponsavel {
    FormularioResponsavel {
        cnpj: "11.222.333/0001-81".into(),
        contato: "Fulano de Tal".into(),
        email: "suporte@exemplo.com.br".into(),
        fone: "(11) 3000-0000".into(),
        id_csrt: Some("01".into()),
        csrt: Some(CSRT.into()),
    }
}

#[tokio::test]
async fn numeracao_padrao_e_serie_1_numero_1() {
    let (banco, id) = banco_com_empresa().await;
    assert_eq!(
        banco.numeracao(id).await.unwrap(),
        Numeracao {
            serie: 1,
            proximo_numero: 1
        }
    );
}

/// CA2: próximo número 10 → 9 é recusado; 15 é aceito.
#[tokio::test]
async fn ca2_proximo_numero_so_sobe() {
    let (banco, id) = banco_com_empresa().await;
    let dez = Numeracao {
        serie: 1,
        proximo_numero: 10,
    };
    banco.alterar_numeracao(id, dez).await.unwrap();
    let erro = banco
        .alterar_numeracao(
            id,
            Numeracao {
                proximo_numero: 9,
                ..dez
            },
        )
        .await
        .unwrap_err();
    assert!(erro.to_string().contains("só pode subir"), "{erro}");
    banco
        .alterar_numeracao(
            id,
            Numeracao {
                proximo_numero: 15,
                ..dez
            },
        )
        .await
        .unwrap();
    assert_eq!(banco.numeracao(id).await.unwrap().proximo_numero, 15);
    let auditoria = banco.auditoria(1).await.unwrap();
    assert_eq!(auditoria[0].1, "numeracao_alterada");
    assert!(auditoria[0].3.as_deref().unwrap().contains("10 → 15"));
}

#[tokio::test]
async fn serie_e_numero_fora_da_faixa() {
    let (banco, id) = banco_com_empresa().await;
    for nova in [
        Numeracao {
            serie: 890,
            proximo_numero: 1,
        },
        Numeracao {
            serie: 1,
            proximo_numero: 1_000_000_000,
        },
        Numeracao {
            serie: 1,
            proximo_numero: 0,
        },
    ] {
        assert!(matches!(
            banco.alterar_numeracao(id, nova).await,
            Err(ErroBanco::Regra(_))
        ));
    }
    // Série muda enquanto não há nota.
    banco
        .alterar_numeracao(
            id,
            Numeracao {
                serie: 0,
                proximo_numero: 1,
            },
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn responsavel_tecnico_sem_csrt_na_auditoria() {
    let banco = Banco::em_memoria().await.unwrap();
    assert!(banco.responsavel_tecnico().await.unwrap().is_none());
    let r = banco
        .salvar_responsavel_tecnico(&formulario_responsavel())
        .await
        .unwrap();
    assert_eq!(r.fone, "1130000000");
    assert_eq!(r.csrt.as_ref().unwrap().codigo, CSRT);
    assert!(!format!("{r:?}").contains(CSRT), "Debug não mostra o CSRT");
    assert!(!serde_json::to_string(&r.resumo()).unwrap().contains(CSRT));

    // idCSRT sem código mantém o código gravado.
    let mantido = banco
        .salvar_responsavel_tecnico(&FormularioResponsavel {
            id_csrt: Some("02".into()),
            csrt: None,
            ..formulario_responsavel()
        })
        .await
        .unwrap();
    let csrt = mantido.csrt.unwrap();
    assert_eq!((csrt.id.as_str(), csrt.codigo.as_str()), ("02", CSRT));

    // Sem idCSRT e sem código: sem CSRT.
    let sem = banco
        .salvar_responsavel_tecnico(&FormularioResponsavel {
            id_csrt: None,
            csrt: None,
            ..formulario_responsavel()
        })
        .await
        .unwrap();
    assert!(sem.csrt.is_none());
    assert!(banco.responsavel_tecnico().await.unwrap().unwrap().csrt.is_none());

    for (_, acao, empresa, detalhe) in banco.auditoria(10).await.unwrap() {
        assert_eq!(acao, "responsavel_tecnico_alterado");
        assert_eq!(empresa, None);
        assert!(!detalhe.unwrap_or_default().contains(CSRT));
    }
}

#[tokio::test]
async fn responsavel_tecnico_invalido() {
    let banco = Banco::em_memoria().await.unwrap();
    for (f, campo) in [
        (
            FormularioResponsavel {
                cnpj: "11222333000182".into(),
                ..formulario_responsavel()
            },
            "CNPJ",
        ),
        (
            FormularioResponsavel {
                contato: "".into(),
                ..formulario_responsavel()
            },
            "contato",
        ),
        (
            FormularioResponsavel {
                email: "sem-arroba".into(),
                ..formulario_responsavel()
            },
            "e-mail",
        ),
        (
            FormularioResponsavel {
                fone: "".into(),
                ..formulario_responsavel()
            },
            "telefone",
        ),
        (
            FormularioResponsavel {
                id_csrt: Some("1".into()),
                ..formulario_responsavel()
            },
            "idCSRT",
        ),
        (
            FormularioResponsavel {
                csrt: Some("curto".into()),
                ..formulario_responsavel()
            },
            "CSRT",
        ),
        (
            FormularioResponsavel {
                id_csrt: None,
                ..formulario_responsavel()
            },
            "idCSRT",
        ),
        // idCSRT sem código e sem CSRT gravado.
        (
            FormularioResponsavel {
                csrt: None,
                ..formulario_responsavel()
            },
            "CSRT",
        ),
    ] {
        match banco.salvar_responsavel_tecnico(&f).await {
            Err(ErroBanco::Cadastro(e)) => assert_eq!(e.campo, campo, "{f:?}"),
            outro => panic!("{f:?}: {outro:?}"),
        }
    }
    assert!(banco.responsavel_tecnico().await.unwrap().is_none());
}
