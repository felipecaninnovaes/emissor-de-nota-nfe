//! CA21 (R14): depois do fluxo completo da emissão (cadastros, autorizada, rejeitada e reenviada,
//! incerta e consultada, denegada, exportação), nem a auditoria nem o log guardam XML, senha, bytes
//! do `.pfx` ou o CSRT. Arquivo próprio porque o log (`registro::iniciar`) é global no processo.

mod comum;

use std::path::Path;
use std::time::Duration;

use comum::*;
use emissor_nfe::emissao::montagem::FormularioEmissao;
use emissor_nfe::servicos::{cadastros, certificados, cofre, empresas, exportar, notas};
use emissor_nfe::{Estado, registro};
use nfe_db::notas::{Nota, Situacao};
use nfe_pdf::{ErroFonte, Fontes};
use nfe_sefaz::ErroSefaz;
use nfe_xml::retornos::exemplos::*;

const SENHA_PFX: &str = "1234";

fn contem(palheiro: &[u8], agulha: &[u8]) -> bool {
    palheiro.windows(agulha.len()).any(|w| w == agulha)
}

/// A senha do .pfx como valor próprio: os dígitos não podem estar colados a outra letra ou dígito.
/// Dentro de um número ou de um hexadecimal maior (a chave de acesso, com o cNF sorteado, ou o
/// thumbprint) eles são outro valor, e a busca simples falhava de vez em quando por isso.
fn contem_senha_pfx(texto: &str) -> bool {
    let colado = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    texto
        .match_indices(SENHA_PFX)
        .any(|(i, s)| !colado(texto[..i].chars().next_back()) && !colado(texto[i + s.len()..].chars().next()))
}

#[test]
fn chave_com_a_senha_no_cnf_nao_conta_como_senha_vazada() {
    // O cNF é sorteado a cada emissão; quando sai com "1234", a chave de acesso que a auditoria
    // guarda contém a senha do .pfx de teste sem que a senha tenha vazado.
    let cnpj = nfe_core::Cnpj::parse("11222333000181").unwrap();
    let chave = nfe_core::ChaveAcesso::montar(&nfe_core::CamposChave {
        uf: nfe_core::Uf::Sp,
        ano: 2026,
        mes: 12,
        cnpj: &cnpj,
        serie: nfe_core::Serie::new(1).unwrap(),
        numero: nfe_core::NumeroNf::new(1).unwrap(),
        cnf: nfe_core::CodigoNumerico::new(123_400).unwrap(),
    })
    .unwrap();
    let detalhe = format!("nfe_enviada ambiente homologacao, série 1, número 1, chave {chave}, cStat 100, autorizada");
    assert!(!contem_senha_pfx(&detalhe), "falso positivo: {detalhe}");
    // O thumbprint (hexadecimal) também pode conter os dígitos da senha.
    assert!(!contem_senha_pfx("certificado_importado 9F0A123400BC"));
    // A senha como valor próprio continua sendo encontrada.
    for vazada in [
        "1234",
        "senha 1234",
        "senha=1234;",
        "{\"senha\":\"1234\"}",
        "pfx 1234\n",
    ] {
        assert!(contem_senha_pfx(vazada), "não achou a senha em {vazada:?}");
    }
}

fn formulario(destinatario_id: i64, produto_id: i64) -> FormularioEmissao {
    FormularioEmissao {
        destinatario_id,
        itens: vec![linha(produto_id, "2", "50,00")],
        natureza_operacao: "Venda de mercadoria".into(),
        forma_pagamento: "17".into(),
        consumidor_final: true,
        informacoes_complementares: String::new(),
    }
}

fn prot(c_stat: &str, x_motivo: &str) -> String {
    ret_envi_protocolo(&prot_nfe("{CHAVE}", c_stat, x_motivo, Some("135260000000001")))
}

async fn emitir(estado: &Estado, empresa: i64, f: FormularioEmissao, resposta: Result<String, ErroSefaz>) -> Nota {
    let n = cadastros::numeracao(estado, empresa).await.unwrap().proximo_numero;
    let sefaz = SefazSimulada::com(vec![resposta]);
    notas::confirmar(estado, empresa, f, comum::esperado(n), &ValidadorAceita, |_, _| {
        Ok(&sefaz)
    })
    .await
    .unwrap()
    .valor
}

fn sem_fontes() -> Result<Fontes, ErroFonte> {
    Err(ErroFonte::NaoEncontrada("Liberation Sans", "teste".into()))
}

fn pasta_vazia(base: &Path, nome: &str) -> std::path::PathBuf {
    let p = base.join(nome);
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[tokio::test]
async fn emissao_sem_xml_nem_segredo_em_auditoria_ou_log() {
    let dir = std::env::temp_dir().join(format!("emissor-nfe-app-fluxo-emissao-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    registro::iniciar(&dir);
    let estado = Estado::novo(dir.clone());
    cofre::criar(&estado, SENHA.into()).await.unwrap();
    comum::usar_pasta_temporaria(&estado).await;

    // Cadastros.
    let empresa = empresas::salvar(&estado, None, formulario_empresa()).await.unwrap().id;
    let arquivo = certificados::registrar_arquivo(&estado, pfx_de_teste());
    certificados::importar(&estado, empresa, arquivo.id, SENHA_PFX.into())
        .await
        .unwrap();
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
    let f = || formulario(destinatario, produto);

    // Autorizada.
    let autorizada = emitir(&estado, empresa, f(), Ok(prot("100", "Autorizado o uso da NF-e"))).await;
    assert_eq!(autorizada.situacao, Situacao::Autorizada);
    // Rejeitada e reenviada.
    let rejeitada = emitir(
        &estado,
        empresa,
        f(),
        Ok(ret_envi_rejeicao("225", "Rejeicao: Falha no Schema XML")),
    )
    .await;
    let sefaz = SefazSimulada::com(vec![Ok(prot("100", "Autorizado o uso da NF-e"))]);
    let reenviada = notas::reenviar(&estado, empresa, rejeitada.id, f(), &ValidadorAceita, |_, _| Ok(&sefaz))
        .await
        .unwrap();
    assert_eq!(reenviada.situacao, Situacao::Autorizada);
    // Incerta e consultada.
    let incerta = emitir(&estado, empresa, f(), Err(ErroSefaz::Incerto("timeout".into()))).await;
    let p = prot_nfe(
        &incerta.chave,
        "100",
        "Autorizado o uso da NF-e",
        Some("135260000000002"),
    );
    let sefaz = SefazSimulada::com(vec![Ok(ret_cons_sit(
        &incerta.chave,
        "100",
        "Autorizado o uso da NF-e",
        &p,
    ))]);
    let consultada = notas::consultar(&estado, empresa, incerta.id, &ValidadorAceita, |_, _| Ok(&sefaz))
        .await
        .unwrap();
    assert_eq!(consultada.situacao, Situacao::Autorizada);
    // Denegada, exportada só com o XML; a autorizada com o DANFE, se o sistema tem as fontes.
    let denegada = emitir(
        &estado,
        empresa,
        f(),
        Ok(prot("302", "Uso Denegado: Irregularidade fiscal do destinatario")),
    )
    .await;
    exportar::exportar_com(
        &estado,
        empresa,
        denegada.id,
        &pasta_vazia(&dir, "export-denegada"),
        sem_fontes,
    )
    .await
    .unwrap();
    if Fontes::do_sistema().is_ok() {
        exportar::exportar(&estado, empresa, autorizada.id, &pasta_vazia(&dir, "export-autorizada"))
            .await
            .unwrap();
    }
    cofre::bloquear(&estado).await.unwrap();
    cofre::abrir(&estado, SENHA.into()).await.unwrap();

    // Auditoria: as ações da emissão, sem XML nem segredo.
    let auditoria = estado.sessao().unwrap().banco.auditoria(500).await.unwrap();
    let acoes: Vec<&str> = auditoria.iter().map(|(_, a, _, _)| a.as_str()).collect();
    for esperada in [
        "responsavel_tecnico_alterado",
        "destinatario_cadastrado",
        "produto_cadastrado",
        "nfe_enviada",
        "nfe_consultada",
        "nfe_exportada",
    ] {
        assert!(acoes.contains(&esperada), "falta {esperada} em {acoes:?}");
    }
    let detalhes: String = auditoria
        .iter()
        .map(|(_, acao, _, detalhe)| format!("{acao} {}\n", detalhe.as_deref().unwrap_or("")))
        .collect();
    assert!(!detalhes.contains('<'), "XML na auditoria:\n{detalhes}");
    assert!(
        !detalhes.contains("Maria & Filhos"),
        "nome do destinatário na auditoria"
    );
    assert!(!detalhes.contains("52998224725"), "CPF do destinatário na auditoria");
    assert!(!contem_senha_pfx(&detalhes), "senha do .pfx na auditoria:\n{detalhes}");

    // Log: espera a última linha do fluxo chegar ao arquivo (o gravador é assíncrono).
    let mut log = String::new();
    for _ in 0..100 {
        log = registro::ultimas_linhas(&dir, 20_000);
        if log.matches("cofre aberto").count() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(log.contains("NF-e enviada"), "log incompleto:\n{log}");
    assert!(log.contains("NF-e consultada"));
    for marca in [
        "<NFe",
        "<infNFe",
        "<?xml",
        "nfeProc",
        "<enviNFe",
        "<retEnviNFe",
        "<protNFe",
    ] {
        assert!(!log.contains(marca), "XML ({marca}) no log");
    }
    let log_sem_horario: String = log
        .lines()
        .map(|linha| linha.split_once(' ').map_or(linha, |(_, resto)| resto))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !contem_senha_pfx(&log_sem_horario),
        "senha do .pfx no log:\n{log_sem_horario}"
    );

    let pfx = std::fs::read(pfx_de_teste()).unwrap();
    for (nome, texto) in [("auditoria", &detalhes), ("log", &log)] {
        assert!(!texto.contains(SENHA), "senha mestra no {nome}");
        assert!(!texto.contains(CSRT), "CSRT no {nome}");
        for trecho in pfx.chunks(32).filter(|t| t.len() == 32) {
            assert!(!contem(texto.as_bytes(), trecho), "bytes do .pfx no {nome}");
        }
    }
    cofre::bloquear(&estado).await.unwrap();
}
