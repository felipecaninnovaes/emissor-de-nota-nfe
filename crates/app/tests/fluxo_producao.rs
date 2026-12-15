//! Spec 0008, CA16 (R12): no fluxo de ativação recusada, ativação, emissão, cancelamento e volta
//! para Homologação, a auditoria e o log registram cada passo com o ambiente, e não guardam XML,
//! senha, bytes do `.pfx` nem o CNPJ digitado na confirmação. Arquivo próprio porque o log
//! (`registro::iniciar`) é global no processo.

mod comum;

use std::time::Duration;

use comum::*;
use emissor_nfe::emissao::montagem::{Esperado, FormularioEmissao};
use emissor_nfe::servicos::{ambiente, cadastros, cancelamento, certificados, cofre, empresas, notas};
use emissor_nfe::{Estado, registro};
use nfe_db::cancelamentos::SituacaoCancelamento;
use nfe_db::empresas::Ambiente;
use nfe_db::notas::Situacao;
use nfe_db::numeracao::Numeracao;
use nfe_xml::retornos::exemplos::*;

const SENHA_PFX: &str = "1234";
/// CNPJ digitado errado na primeira tentativa: não pode aparecer na auditoria nem no log.
const CNPJ_ERRADO: &str = "98.765.432/0001-98";
const CNPJ_ERRADO_SEM_PONTUACAO: &str = "98765432000198";

fn contem(palheiro: &[u8], agulha: &[u8]) -> bool {
    palheiro.windows(agulha.len()).any(|w| w == agulha)
}

#[tokio::test]
async fn producao_com_ambiente_e_sem_segredo_em_auditoria_ou_log() {
    let dir = std::env::temp_dir().join(format!("emissor-nfe-app-fluxo-producao-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    registro::iniciar(&dir);
    let estado = Estado::novo(dir.clone());
    cofre::criar(&estado, SENHA.into()).await.unwrap();
    comum::usar_pasta_temporaria(&estado).await;

    let empresa = empresas::salvar(&estado, None, formulario_empresa()).await.unwrap().id;
    let arquivo = certificados::registrar_arquivo(&estado, pfx_de_teste());
    certificados::importar(&estado, empresa, arquivo.id, SENHA_PFX.into())
        .await
        .unwrap();
    let thumbprint = empresas::detalhe(&estado, empresa).await.unwrap().certificados[0]
        .thumbprint
        .clone();
    cadastros::salvar_responsavel_tecnico(&estado, formulario_responsavel())
        .await
        .unwrap();
    let destinatario = cadastros::salvar_destinatario(&estado, empresa, None, formulario_destinatario())
        .await
        .unwrap()
        .id;
    let produto = cadastros::salvar_produto(&estado, empresa, None, formulario_produto())
        .await
        .unwrap()
        .id;
    let f = FormularioEmissao {
        destinatario_id: destinatario,
        itens: vec![linha(produto, "2", "50,00")],
        natureza_operacao: "Venda de mercadoria".into(),
        forma_pagamento: "17".into(),
        consumidor_final: true,
        informacoes_complementares: String::new(),
    };

    // Ativação recusada: CNPJ errado (sem consultar) e status 108.
    let sefaz = SefazSimulada::default();
    ambiente::ativar_producao(&estado, empresa, CNPJ_ERRADO, Numeracao::INICIAL, sefaz.cliente())
        .await
        .unwrap_err();
    let sefaz = SefazSimulada::com(vec![Ok(ret_status("108", "Servico Paralisado Momentaneamente"))]);
    ambiente::ativar_producao(&estado, empresa, "11222333000181", Numeracao::INICIAL, sefaz.cliente())
        .await
        .unwrap_err();

    // Ativação.
    let sefaz = SefazSimulada::com(vec![Ok(ret_status("107", "Servico em Operacao"))]);
    let e = ambiente::ativar_producao(
        &estado,
        empresa,
        "11.222.333/0001-81",
        Numeracao::INICIAL,
        sefaz.cliente(),
    )
    .await
    .unwrap();
    assert_eq!(e.ambiente, Ambiente::Producao);

    // Emissão em Produção.
    let r = notas::preparar(&estado, empresa, f.clone()).await.unwrap();
    let prot = prot_nfe("{CHAVE}", "100", "Autorizado o uso da NF-e", Some("135260000000001"));
    let sefaz = SefazSimulada::com(vec![Ok(ret_envi_protocolo(&prot))]);
    let nota = notas::confirmar(
        &estado,
        empresa,
        f,
        Esperado {
            ambiente: r.ambiente,
            serie: r.serie,
            numero: r.numero,
        },
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap();
    assert_eq!(
        (nota.ambiente, nota.situacao),
        (Ambiente::Producao, Situacao::Autorizada)
    );

    // Cancelamento.
    let sefaz = SefazSimulada::com(vec![Ok(ret_evento(
        "{CHAVE}",
        "135",
        "Evento registrado e vinculado a NF-e",
        Some("135260000000002"),
    ))]);
    let c = cancelamento::cancelar(
        &estado,
        empresa,
        nota.id,
        "Cancelamento de teste em producao",
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap();
    assert_eq!(c.situacao, SituacaoCancelamento::Registrado);

    // Volta para Homologação.
    ambiente::voltar_homologacao(&estado, empresa).await.unwrap();

    cofre::bloquear(&estado).await.unwrap();
    cofre::abrir(&estado, SENHA.into()).await.unwrap();

    let mut auditoria = estado.sessao().unwrap().banco.auditoria(500).await.unwrap();
    auditoria.reverse();
    let passo = |acao: &str| -> Vec<String> {
        auditoria
            .iter()
            .filter(|(_, a, _, _)| a == acao)
            .map(|(_, _, _, d)| d.clone().unwrap_or_default())
            .collect()
    };
    assert_eq!(
        passo("producao_recusada"),
        [
            "CNPJ de confirmação não confere",
            "status da SEFAZ de Produção: cStat 108 (Servico Paralisado Momentaneamente)"
        ]
    );
    assert_eq!(
        passo("producao_ativada"),
        ["série 1, próximo número 1, status cStat 107"]
    );
    let enviada = passo("nfe_enviada");
    assert_eq!(enviada.len(), 1);
    assert!(
        enviada[0].starts_with("ambiente producao, série 1, número 1"),
        "{enviada:?}"
    );
    let cancelada = passo("nfe_cancelamento_enviado");
    assert_eq!(cancelada.len(), 1);
    assert!(
        cancelada[0].starts_with("ambiente producao, série 1, número 1"),
        "{cancelada:?}"
    );
    assert_eq!(passo("homologacao_retomada"), ["de Produção para Homologação"]);
    // A ordem dos passos.
    let acoes: Vec<&str> = auditoria
        .iter()
        .map(|(_, a, _, _)| a.as_str())
        .filter(|a| {
            [
                "producao_recusada",
                "producao_ativada",
                "nfe_enviada",
                "nfe_cancelamento_enviado",
                "homologacao_retomada",
            ]
            .contains(a)
        })
        .collect();
    assert_eq!(
        acoes,
        [
            "producao_recusada",
            "producao_recusada",
            "producao_ativada",
            "nfe_enviada",
            "nfe_cancelamento_enviado",
            "homologacao_retomada"
        ]
    );

    let detalhes: String = auditoria
        .iter()
        .map(|(_, acao, _, detalhe)| format!("{acao} {}\n", detalhe.as_deref().unwrap_or("")))
        .collect();
    assert!(!detalhes.contains('<'), "XML na auditoria:\n{detalhes}");
    for cnpj in [CNPJ_ERRADO, CNPJ_ERRADO_SEM_PONTUACAO] {
        assert!(!detalhes.contains(cnpj), "CNPJ digitado na auditoria");
    }
    assert!(
        !detalhes.replace(&thumbprint, "").contains(SENHA_PFX),
        "senha do .pfx na auditoria"
    );

    let mut log = String::new();
    for _ in 0..100 {
        log = registro::ultimas_linhas(&dir, 20_000);
        if log.matches("cofre aberto").count() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    for (mensagem, ambiente) in [
        ("ativação da Produção recusada", "producao"),
        ("Produção ativada", "producao"),
        ("NF-e enviada", "producao"),
        ("cancelamento da NF-e enviado", "producao"),
        ("volta para Homologação", "homologacao"),
    ] {
        let linhas: Vec<&str> = log.lines().filter(|l| l.contains(mensagem)).collect();
        assert!(!linhas.is_empty(), "sem \"{mensagem}\" no log:\n{log}");
        for linha in linhas {
            assert!(
                linha.contains("ambiente=") && linha.contains(ambiente),
                "sem o ambiente: {linha}"
            );
        }
    }
    for marca in [
        "<NFe",
        "<infNFe",
        "<?xml",
        "<evento",
        "<consStatServ",
        "<retConsStatServ",
        "<tpAmb",
    ] {
        assert!(!log.contains(marca), "{marca} no log");
    }
    for cnpj in [CNPJ_ERRADO, CNPJ_ERRADO_SEM_PONTUACAO] {
        assert!(!log.contains(cnpj), "CNPJ digitado no log");
    }
    let log_sem_horario: String = log
        .lines()
        .map(|linha| {
            linha
                .split_once(' ')
                .map_or(linha, |(_, resto)| resto)
                .replace(&thumbprint, "")
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!log_sem_horario.contains(SENHA_PFX), "senha do .pfx no log");
    let pfx = std::fs::read(pfx_de_teste()).unwrap();
    for (nome, texto) in [("auditoria", &detalhes), ("log", &log)] {
        assert!(!texto.contains(SENHA), "senha mestra no {nome}");
        for trecho in pfx.chunks(32).filter(|t| t.len() == 32) {
            assert!(!contem(texto.as_bytes(), trecho), "bytes do .pfx no {nome}");
        }
    }
    cofre::bloquear(&estado).await.unwrap();
}
