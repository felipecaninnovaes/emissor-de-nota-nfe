//! Pasta das notas (spec 0009): pasta raiz, gravação de cada nota, gravação automática depois do
//! desfecho e "Gravar as que faltam". A SEFAZ é simulada e a pasta raiz é temporária.

mod comum;

use std::path::{Path, PathBuf};

use comum::*;
use emissor_nfe::emissao::montagem::FormularioEmissao;
use emissor_nfe::pasta_notas;
use emissor_nfe::servicos::arquivamento::{self, ResultadoGravacao};
use emissor_nfe::servicos::{cancelamento, notas};
use nfe_core::ChaveAcesso;
use nfe_db::notas::{Nota, TipoXml};
use nfe_pdf::{ErroFonte, Fontes};
use nfe_sefaz::ErroSefaz;
use nfe_xml::retornos::exemplos::*;

const AUTORIZADA: (&str, &str) = ("100", "Autorizado o uso da NF-e");
const DENEGADA: (&str, &str) = ("302", "Uso Denegado: Irregularidade fiscal do destinatario");

fn formulario(c: &Cenario) -> FormularioEmissao {
    FormularioEmissao {
        destinatario_id: c.destinatario,
        itens: vec![linha(c.produto, "2", "50,00")],
        natureza_operacao: "Venda de mercadoria".into(),
        forma_pagamento: "17".into(),
        consumidor_final: true,
    }
}

/// Emite a nota `numero` com o `cStat` dado.
async fn emitir(c: &Cenario, numero: u32, (c_stat, x_motivo): (&str, &str)) -> Nota {
    let prot = prot_nfe("{CHAVE}", c_stat, x_motivo, Some("135260000000001"));
    let sefaz = SefazSimulada::com(vec![Ok(ret_envi_protocolo(&prot))]);
    notas::confirmar(
        &c.estado,
        c.empresa,
        formulario(c),
        comum::esperado(numero),
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap()
}

/// Cancela a nota com a resposta dada.
async fn cancelar(c: &Cenario, nota: &Nota, resposta: Result<String, ErroSefaz>) {
    let sefaz = SefazSimulada::com(vec![resposta]);
    cancelamento::cancelar(
        &c.estado,
        c.empresa,
        nota.id,
        "Nota emitida com o destinatario errado",
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap();
}

fn evento_registrado(tp_evento: &str, seq: u8) -> Result<String, ErroSefaz> {
    Ok(ret_evento_de(
        "{CHAVE}",
        tp_evento,
        seq,
        "135",
        "Evento registrado",
        Some("135260000000002"),
    ))
}

fn sem_fontes() -> Result<Fontes, ErroFonte> {
    Err(ErroFonte::NaoEncontrada("Liberation Sans", "teste".into()))
}

fn com_fontes() -> bool {
    if Fontes::do_sistema().is_err() {
        eprintln!("sem as fontes do DANFE neste sistema; parte do teste pulada (como no nfe-pdf)");
        return false;
    }
    true
}

/// A pasta do mês da nota no cenário de teste (emitente "EMPRESA TESTE LTDA").
fn pasta_da_nota(c: &Cenario, nota: &Nota) -> PathBuf {
    pasta_notas::pasta_mes(
        &raiz_notas(&c.estado),
        nota.ambiente,
        &formulario_empresa().razao_social,
        &formulario_empresa().cnpj,
        ChaveAcesso::parse(&nota.chave).unwrap().ano_mes(),
    )
}

fn nomes(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .map(|l| {
            l.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

async fn proc_guardado(c: &Cenario, nota: &Nota) -> Vec<u8> {
    c.estado
        .sessao()
        .unwrap()
        .banco
        .xml_da_nota(nota.id, &nota.chave, TipoXml::ProcNfe)
        .await
        .unwrap()
        .unwrap()
        .into_bytes()
}

/// Apaga a pasta das notas do teste (para gravar de novo a partir do zero).
fn limpar(c: &Cenario) {
    let _ = std::fs::remove_dir_all(raiz_notas(&c.estado));
}

async fn auditoria(c: &Cenario, acao: &str) -> Vec<String> {
    c.estado
        .sessao()
        .unwrap()
        .banco
        .auditoria(200)
        .await
        .unwrap()
        .into_iter()
        .filter(|(_, a, _, _)| a == acao)
        .map(|(_, _, _, d)| d.unwrap_or_default())
        .collect()
}

/// CA1: sem pasta escolhida, vale `Documents\NF-e` do usuário; a escolhida passa a valer, e "Voltar
/// ao padrão" volta. Cada troca vai para a auditoria (R13).
#[tokio::test]
async fn ca1_pasta_padrao_troca_e_volta() {
    let estado = estado_aberto("pasta-ca1").await;
    let banco = estado.sessao().unwrap().banco;
    banco.remover_configuracao(arquivamento::CHAVE_PASTA).await.unwrap();
    let padrao = pasta_notas::pasta_padrao().unwrap();
    let r = arquivamento::obter(&estado).await.unwrap();
    assert_eq!(r.atual, padrao.display().to_string());
    assert!(r.padrao);

    let escolhida = estado.dados.join("escolhida");
    std::fs::create_dir_all(&escolhida).unwrap();
    let r = arquivamento::definir(&estado, &escolhida).await.unwrap();
    assert_eq!(r.atual, escolhida.display().to_string());
    assert!(!r.padrao);
    assert_eq!(arquivamento::obter(&estado).await.unwrap(), r);

    let r = arquivamento::voltar_ao_padrao(&estado).await.unwrap();
    assert_eq!(r.atual, padrao.display().to_string());
    assert!(r.padrao);

    let trocas = banco.auditoria(50).await.unwrap();
    let trocas: Vec<_> = trocas
        .iter()
        .filter(|(_, a, _, _)| a == "pasta_notas_alterada")
        .collect();
    assert_eq!(trocas.len(), 2);

    // Pasta que não existe ou relativa: recusada, e a configuração não muda.
    assert!(
        arquivamento::definir(&estado, &estado.dados.join("nao-existe"))
            .await
            .is_err()
    );
    assert!(arquivamento::definir(&estado, Path::new("relativa")).await.is_err());
    assert!(arquivamento::obter(&estado).await.unwrap().padrao);
}

/// R3: a autorizada grava o procNFe (byte a byte) e o DANFE; de novo, já está completa.
#[tokio::test]
async fn autorizada_grava_procnfe_e_danfe() {
    let c = cenario("pasta-autorizada").await;
    let nota = emitir(&c, 1, AUTORIZADA).await;
    limpar(&c);
    let pasta = pasta_da_nota(&c, &nota);
    let xml = format!("{}-procNFe.xml", nota.chave);
    let pdf = format!("{}-danfe.pdf", nota.chave);
    if com_fontes() {
        let r = arquivamento::gravar(&c.estado, nota.id, false).await.unwrap();
        assert_eq!(r, ResultadoGravacao::Gravada);
        assert_eq!(nomes(&pasta), [pdf.clone(), xml.clone()]);
        assert_eq!(std::fs::read(pasta.join(&xml)).unwrap(), proc_guardado(&c, &nota).await);
        assert!(std::fs::read(pasta.join(&pdf)).unwrap().starts_with(b"%PDF"));
        let r = arquivamento::gravar(&c.estado, nota.id, false).await.unwrap();
        assert_eq!(r, ResultadoGravacao::Completa);
        limpar(&c);
    }

    // Sem fontes: o XML é gravado e o DANFE falha com aviso (caso de borda da spec).
    let mut c = c;
    c.estado.fontes_danfe = sem_fontes;
    let r = arquivamento::gravar(&c.estado, nota.id, false).await.unwrap();
    let ResultadoGravacao::ComProblema(aviso) = r else {
        panic!("esperava aviso: {r:?}")
    };
    assert!(aviso.contains("DANFE") && aviso.contains(&pdf), "{aviso}");
    assert_eq!(nomes(&pasta), std::slice::from_ref(&xml));
    let falhas = auditoria(&c, "nfe_gravacao_na_pasta_falhou").await;
    assert_eq!(falhas.len(), 1);
    assert!(falhas[0].contains(&nota.chave) && falhas[0].contains("ambiente homologacao"));
}

/// R3: a denegada grava só o procNFe, sem precisar das fontes.
#[tokio::test]
async fn denegada_grava_so_procnfe() {
    let mut c = cenario("pasta-denegada").await;
    c.estado.fontes_danfe = sem_fontes;
    let nota = emitir(&c, 1, DENEGADA).await;
    limpar(&c);
    let r = arquivamento::gravar(&c.estado, nota.id, false).await.unwrap();
    assert_eq!(r, ResultadoGravacao::Gravada);
    assert_eq!(
        nomes(&pasta_da_nota(&c, &nota)),
        [format!("{}-procNFe.xml", nota.chave)]
    );
}

/// R3: a cancelada grava o procNFe, o procEventoNFe do cancelamento e o DANFE com a marca.
#[tokio::test]
async fn cancelada_grava_os_tres() {
    if !com_fontes() {
        return;
    }
    let c = cenario("pasta-cancelada").await;
    let nota = emitir(&c, 1, AUTORIZADA).await;
    cancelar(&c, &nota, evento_registrado("110111", 1)).await;
    limpar(&c);
    let r = arquivamento::gravar(&c.estado, nota.id, false).await.unwrap();
    assert_eq!(r, ResultadoGravacao::Gravada);
    let pasta = pasta_da_nota(&c, &nota);
    assert_eq!(
        nomes(&pasta),
        [
            format!("{}-110111-01-procEventoNFe.xml", nota.chave),
            format!("{}-danfe.pdf", nota.chave),
            format!("{}-procNFe.xml", nota.chave),
        ]
    );
    let proc = String::from_utf8(proc_guardado(&c, &nota).await).unwrap();
    assert_eq!(
        std::fs::read(pasta.join(format!("{}-danfe.pdf", nota.chave))).unwrap(),
        nfe_pdf::gerar_danfe_cancelada(&proc, &Fontes::do_sistema().unwrap()).unwrap()
    );
}

/// Rejeitada não vai para a pasta.
#[tokio::test]
async fn rejeitada_nao_e_gravada() {
    let c = cenario("pasta-rejeitada").await;
    let sefaz = SefazSimulada::com(vec![Ok(ret_envi_rejeicao("225", "Rejeicao: Falha no Schema XML"))]);
    let nota = notas::confirmar(
        &c.estado,
        c.empresa,
        formulario(&c),
        comum::esperado(1),
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap();
    assert!(arquivamento::gravar(&c.estado, nota.id, false).await.is_err());
    assert!(!raiz_notas(&c.estado).join("Homologação").exists());
}

/// CA11 (no serviço): com uma raiz em que não se pode criar pasta, a gravação devolve o aviso com o
/// motivo e o caminho e grava a auditoria, sem XML nem dados do destinatário.
#[tokio::test]
async fn ca11_raiz_invalida_da_aviso_e_auditoria() {
    let c = cenario("pasta-ca11-servico").await;
    let nota = emitir(&c, 1, DENEGADA).await;
    limpar(&c);
    // Um arquivo no lugar da raiz: nenhuma pasta pode ser criada dentro dele.
    let arquivo = c.estado.dados.join("raiz-arquivo");
    std::fs::write(&arquivo, b"x").unwrap();
    let banco = c.estado.sessao().unwrap().banco;
    banco
        .definir_configuracao(arquivamento::CHAVE_PASTA, arquivo.to_str().unwrap())
        .await
        .unwrap();
    let r = arquivamento::gravar(&c.estado, nota.id, false).await.unwrap();
    let ResultadoGravacao::ComProblema(aviso) = r else {
        panic!("esperava aviso: {r:?}")
    };
    assert!(aviso.contains("não foi possível criar a pasta"), "{aviso}");
    assert!(aviso.contains(&arquivo.display().to_string()), "{aviso}");
    let falhas = auditoria(&c, "nfe_gravacao_na_pasta_falhou").await;
    assert_eq!(falhas.len(), 1);
    let d = &falhas[0];
    assert!(
        d.contains("série 1") && d.contains("número 1") && d.contains(&nota.chave),
        "{d}"
    );
    assert!(
        !d.contains('<') && !d.contains("Maria") && !d.contains("52998224725"),
        "{d}"
    );
}

/// CA10: um procNFe diferente já na pasta fica intacto e gera aviso com o caminho; os demais
/// arquivos da nota são gravados. Igual, conta como gravado e não há aviso.
#[tokio::test]
async fn ca10_conflito_nao_sobrescreve() {
    let mut c = cenario("pasta-ca10").await;
    c.estado.fontes_danfe = sem_fontes;
    let nota = emitir(&c, 1, DENEGADA).await;
    limpar(&c);
    let pasta = pasta_da_nota(&c, &nota);
    std::fs::create_dir_all(&pasta).unwrap();
    let xml = pasta.join(format!("{}-procNFe.xml", nota.chave));

    std::fs::write(&xml, proc_guardado(&c, &nota).await).unwrap();
    let r = arquivamento::gravar(&c.estado, nota.id, false).await.unwrap();
    assert_eq!(r, ResultadoGravacao::Completa);
    assert!(auditoria(&c, "nfe_gravacao_na_pasta_falhou").await.is_empty());

    std::fs::write(&xml, b"outro").unwrap();
    let r = arquivamento::gravar(&c.estado, nota.id, false).await.unwrap();
    let ResultadoGravacao::ComProblema(aviso) = r else {
        panic!("esperava aviso: {r:?}")
    };
    assert!(aviso.contains(&xml.display().to_string()), "{aviso}");
    assert!(aviso.contains("não foi sobrescrito"), "{aviso}");
    assert_eq!(std::fs::read(&xml).unwrap(), b"outro");
}

/// CA10 com a autorizada: o procNFe em conflito fica, e o DANFE é gravado mesmo assim.
#[tokio::test]
async fn ca10_conflito_grava_os_demais() {
    if !com_fontes() {
        return;
    }
    let c = cenario("pasta-ca10-demais").await;
    let nota = emitir(&c, 1, AUTORIZADA).await;
    limpar(&c);
    let pasta = pasta_da_nota(&c, &nota);
    std::fs::create_dir_all(&pasta).unwrap();
    let xml = pasta.join(format!("{}-procNFe.xml", nota.chave));
    std::fs::write(&xml, b"outro").unwrap();
    let r = arquivamento::gravar(&c.estado, nota.id, false).await.unwrap();
    assert!(matches!(r, ResultadoGravacao::ComProblema(_)), "{r:?}");
    assert_eq!(std::fs::read(&xml).unwrap(), b"outro");
    assert!(pasta.join(format!("{}-danfe.pdf", nota.chave)).exists());
}
