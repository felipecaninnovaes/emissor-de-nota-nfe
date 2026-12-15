//! Spec 0005, CA15 (R11): depois do fluxo completo do cancelamento (rejeitado, incerto, consultado e
//! registrado; exportação), nem a auditoria nem o log guardam a justificativa, XML, senha ou bytes
//! do `.pfx`. Arquivo próprio porque o log (`registro::iniciar`) é global no processo.

mod comum;

use std::time::Duration;

use comum::*;
use emissor_nfe::emissao::montagem::FormularioEmissao;
use emissor_nfe::servicos::{cadastros, cancelamento, certificados, cofre, empresas, exportar, notas};
use emissor_nfe::{Estado, registro};
use nfe_db::cancelamentos::SituacaoCancelamento;
use nfe_db::notas::{Nota, Situacao};
use nfe_pdf::Fontes;
use nfe_sefaz::ErroSefaz;
use nfe_xml::retornos::exemplos::*;

const SENHA_PFX: &str = "1234";
/// Trecho que só existe na justificativa: não pode aparecer na auditoria nem no log.
const MARCA: &str = "justificativa-secreta-xyz";

fn contem(palheiro: &[u8], agulha: &[u8]) -> bool {
    palheiro.windows(agulha.len()).any(|w| w == agulha)
}

async fn emitir(estado: &Estado, empresa: i64, f: FormularioEmissao) -> Nota {
    let n = cadastros::numeracao(estado, empresa).await.unwrap().proximo_numero;
    let prot = prot_nfe("{CHAVE}", "100", "Autorizado o uso da NF-e", Some("135260000000001"));
    let sefaz = SefazSimulada::com(vec![Ok(ret_envi_protocolo(&prot))]);
    notas::confirmar(estado, empresa, f, comum::esperado(n), &ValidadorAceita, |_, _| {
        Ok(&sefaz)
    })
    .await
    .unwrap()
    .valor
}

async fn cancelar(
    estado: &Estado,
    empresa: i64,
    nota: &Nota,
    resposta: Result<String, ErroSefaz>,
) -> SituacaoCancelamento {
    let sefaz = SefazSimulada::com(vec![resposta]);
    cancelamento::cancelar(
        estado,
        empresa,
        nota.id,
        &format!("Cancelamento de teste & <{MARCA}>"),
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap()
    .situacao
}

#[tokio::test]
async fn cancelamento_sem_justificativa_xml_nem_segredo_em_auditoria_ou_log() {
    let dir = std::env::temp_dir().join(format!("emissor-nfe-app-fluxo-cancelamento-{}", std::process::id()));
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
    let nota = emitir(&estado, empresa, f).await;

    // Rejeitado, depois incerto, consultado e registrado.
    let rejeicao = ret_evento("{CHAVE}", "501", "Rejeicao: Prazo de cancelamento", None);
    assert_eq!(
        cancelar(&estado, empresa, &nota, Ok(rejeicao)).await,
        SituacaoCancelamento::Rejeitado
    );
    assert_eq!(
        cancelar(&estado, empresa, &nota, Err(ErroSefaz::Incerto("timeout".into()))).await,
        SituacaoCancelamento::Incerto
    );
    let ret = ret_evento(&nota.chave, "135", "Evento registrado", Some("135260000000002"));
    let ret = &ret[ret.find("<retEvento ").unwrap()..ret.find("</retEnvEvento>").unwrap()];
    let proc = format!(
        r#"<procEventoNFe xmlns="http://www.portalfiscal.inf.br/nfe" versao="1.00"><evento versao="1.00"/>{ret}</procEventoNFe>"#
    );
    let sefaz = SefazSimulada::com(vec![Ok(ret_cons_sit_com_evento(&nota.chave, "101", &proc))]);
    let c = cancelamento::consultar(&estado, empresa, nota.id, &ValidadorAceita, |_, _| Ok(&sefaz))
        .await
        .unwrap();
    assert_eq!(c.situacao, SituacaoCancelamento::Registrado);
    assert_eq!(
        notas::detalhe(&estado, nota.id).await.unwrap().nota.situacao,
        Situacao::Cancelada
    );
    // A justificativa fica no banco cifrado (histórico), só não vai à auditoria nem ao log.
    assert!(
        notas::detalhe(&estado, nota.id).await.unwrap().eventos[0]
            .justificativa
            .contains(MARCA)
    );
    let exportou = Fontes::do_sistema().is_ok();
    if exportou {
        let pasta = dir.join("export-cancelada");
        std::fs::create_dir_all(&pasta).unwrap();
        exportar::exportar(&estado, empresa, nota.id, &pasta).await.unwrap();
    }
    cofre::bloquear(&estado).await.unwrap();
    cofre::abrir(&estado, SENHA.into()).await.unwrap();

    let auditoria = estado.sessao().unwrap().banco.auditoria(500).await.unwrap();
    let acoes: Vec<&str> = auditoria.iter().map(|(_, a, _, _)| a.as_str()).collect();
    assert_eq!(acoes.iter().filter(|a| **a == "nfe_cancelamento_enviado").count(), 2);
    assert!(acoes.contains(&"nfe_cancelamento_consultado"), "{acoes:?}");
    if exportou {
        assert!(acoes.contains(&"nfe_cancelada_exportada"), "{acoes:?}");
    }
    let detalhes: String = auditoria
        .iter()
        .map(|(_, acao, _, detalhe)| format!("{acao} {}\n", detalhe.as_deref().unwrap_or("")))
        .collect();
    assert!(!detalhes.contains('<'), "XML na auditoria:\n{detalhes}");
    assert!(!detalhes.contains(MARCA), "justificativa na auditoria");
    assert!(
        !detalhes.contains("Cancelamento de teste"),
        "justificativa na auditoria"
    );
    assert!(detalhes.contains("cStat 501") && detalhes.contains("cStat 135"));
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
    assert!(log.contains("cancelamento da NF-e enviado"), "log incompleto:\n{log}");
    assert!(log.contains("cancelamento da NF-e consultado"));
    // R11: o log identifica a nota por série, número e chave.
    for linha in log
        .lines()
        .filter(|l| l.contains("cancelamento da NF-e") || l.contains("NF-e exportada"))
    {
        assert!(
            linha.contains(&format!("chave={}", nota.chave))
                && linha.contains(&format!("serie={}", nota.serie))
                && linha.contains(&format!("numero={}", nota.numero)),
            "log sem série, número e chave: {linha}"
        );
    }
    for marca in [
        "<evento",
        "<infEvento",
        "<?xml",
        "procEventoNFe",
        "<envEvento",
        "<retEvento",
        MARCA,
    ] {
        assert!(!log.contains(marca), "{marca} no log");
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
