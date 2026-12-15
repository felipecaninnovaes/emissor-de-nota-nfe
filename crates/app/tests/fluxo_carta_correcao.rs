//! Spec 0006, CA16 (R11): depois do fluxo completo da carta de correção (rejeitada, incerta,
//! consultada e registrada; segunda carta; exportação), nem a auditoria nem o log guardam o texto da
//! correção, XML, senha ou bytes do `.pfx`. Arquivo próprio porque o log (`registro::iniciar`) é
//! global no processo.

mod comum;

use std::time::Duration;

use comum::*;
use emissor_nfe::emissao::montagem::FormularioEmissao;
use emissor_nfe::servicos::{cadastros, carta_correcao, certificados, cofre, empresas, exportar, notas};
use emissor_nfe::{Estado, registro};
use nfe_db::cartas_correcao::SituacaoCartaCorrecao;
use nfe_db::notas::Nota;
use nfe_pdf::Fontes;
use nfe_sefaz::ErroSefaz;
use nfe_xml::retornos::exemplos::*;

const SENHA_PFX: &str = "1234";
/// Trecho que só existe na correção: não pode aparecer na auditoria nem no log.
const MARCA: &str = "correcao-secreta-xyz";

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

async fn corrigir(
    estado: &Estado,
    empresa: i64,
    nota: &Nota,
    resposta: Result<String, ErroSefaz>,
) -> SituacaoCartaCorrecao {
    let sefaz = SefazSimulada::com(vec![resposta]);
    carta_correcao::enviar(
        estado,
        empresa,
        nota.id,
        &format!("Dados adicionais & <{MARCA}>"),
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap()
    .situacao
}

#[tokio::test]
async fn carta_correcao_sem_correcao_xml_nem_segredo_em_auditoria_ou_log() {
    let dir = std::env::temp_dir().join(format!("emissor-nfe-app-fluxo-cce-{}", std::process::id()));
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

    // Rejeitada, depois incerta, consultada e registrada; e uma segunda carta.
    let rejeicao = ret_evento_de("{CHAVE}", "110110", 1, "490", "Rejeicao: Evento nao permitido", None);
    assert_eq!(
        corrigir(&estado, empresa, &nota, Ok(rejeicao)).await,
        SituacaoCartaCorrecao::Rejeitado
    );
    assert_eq!(
        corrigir(&estado, empresa, &nota, Err(ErroSefaz::Incerto("timeout".into()))).await,
        SituacaoCartaCorrecao::Incerto
    );
    let ret = ret_evento_de(
        &nota.chave,
        "110110",
        1,
        "135",
        "Evento registrado",
        Some("135260000000003"),
    );
    let ret = &ret[ret.find("<retEvento ").unwrap()..ret.find("</retEnvEvento>").unwrap()];
    let proc = format!(
        r#"<procEventoNFe xmlns="http://www.portalfiscal.inf.br/nfe" versao="1.00"><evento versao="1.00"/>{ret}</procEventoNFe>"#
    );
    let sefaz = SefazSimulada::com(vec![Ok(ret_cons_sit_com_eventos(&nota.chave, "100", &[&proc]))]);
    let c = carta_correcao::consultar(&estado, empresa, nota.id, &ValidadorAceita, |_, _| Ok(&sefaz))
        .await
        .unwrap();
    assert_eq!(c.situacao, SituacaoCartaCorrecao::Registrado);
    let segunda = ret_evento_de(
        "{CHAVE}",
        "110110",
        2,
        "135",
        "Evento registrado",
        Some("135260000000004"),
    );
    assert_eq!(
        corrigir(&estado, empresa, &nota, Ok(segunda)).await,
        SituacaoCartaCorrecao::Registrado
    );
    // A correção fica no banco cifrado (histórico), só não vai à auditoria nem ao log.
    let d = notas::detalhe(&estado, nota.id).await.unwrap();
    assert_eq!(d.cartas_correcao.len(), 3);
    assert!(d.cartas_correcao.iter().all(|c| c.correcao.contains(MARCA)));
    let exportou = Fontes::do_sistema().is_ok();
    if exportou {
        let pasta = dir.join("export-cce");
        std::fs::create_dir_all(&pasta).unwrap();
        exportar::exportar(&estado, empresa, nota.id, &pasta).await.unwrap();
    }
    cofre::bloquear(&estado).await.unwrap();
    cofre::abrir(&estado, SENHA.into()).await.unwrap();

    let auditoria = estado.sessao().unwrap().banco.auditoria(500).await.unwrap();
    let acoes: Vec<&str> = auditoria.iter().map(|(_, a, _, _)| a.as_str()).collect();
    assert_eq!(acoes.iter().filter(|a| **a == "nfe_carta_correcao_enviada").count(), 3);
    assert!(acoes.contains(&"nfe_carta_correcao_consultada"), "{acoes:?}");
    if exportou {
        assert!(acoes.contains(&"nfe_exportada"), "{acoes:?}");
    }
    let detalhes: String = auditoria
        .iter()
        .map(|(_, acao, _, detalhe)| format!("{acao} {}\n", detalhe.as_deref().unwrap_or("")))
        .collect();
    assert!(!detalhes.contains('<'), "XML na auditoria:\n{detalhes}");
    assert!(!detalhes.contains(MARCA), "correção na auditoria");
    assert!(!detalhes.contains("Dados adicionais"), "correção na auditoria");
    assert!(detalhes.contains("cStat 490") && detalhes.contains("cStat 135"));
    assert!(detalhes.contains("nSeqEvento 2"));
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
    assert!(
        log.contains("carta de correção da NF-e enviada"),
        "log incompleto:\n{log}"
    );
    assert!(log.contains("carta de correção da NF-e consultada"));
    // R11: o log identifica a nota por série, número, chave e sequência.
    for linha in log.lines().filter(|l| l.contains("carta de correção da NF-e")) {
        assert!(
            linha.contains(&format!("chave={}", nota.chave))
                && linha.contains(&format!("serie={}", nota.serie))
                && linha.contains(&format!("numero={}", nota.numero))
                && linha.contains("n_seq_evento="),
            "log sem série, número, chave e sequência: {linha}"
        );
    }
    for marca in [
        "<evento",
        "<infEvento",
        "<?xml",
        "procEventoNFe",
        "<envEvento",
        "<retEvento",
        "xCorrecao",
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
