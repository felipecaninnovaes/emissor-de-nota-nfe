//! Pasta das notas (spec 0009): pasta raiz, gravação de cada nota, gravação automática depois do
//! desfecho e "Gravar as que faltam". A SEFAZ é simulada e a pasta raiz é temporária.

mod comum;

use std::path::{Path, PathBuf};

use comum::*;
use emissor_nfe::emissao::montagem::{Esperado, FormularioEmissao};
use emissor_nfe::servicos::arquivamento::{self, ComAviso, ResultadoGravacao};
use emissor_nfe::servicos::{cancelamento, carta_correcao, exportar, notas};
use emissor_nfe::{pasta_dados, pasta_notas};
use nfe_core::{Ambiente, ChaveAcesso};
use nfe_db::cancelamentos::{Cancelamento, SituacaoCancelamento};
use nfe_db::cartas_correcao::{CartaCorrecao, SituacaoCartaCorrecao};
use nfe_db::notas::{Nota, Situacao, TipoXml};
use nfe_db::numeracao::Numeracao;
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
        informacoes_complementares: String::new(),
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
    .valor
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

/// CA1: sem pasta escolhida, vale `Documents\NF-e` do usuário (`NF-e-dev` no build de debug); a escolhida passa a valer, e "Voltar
/// ao padrão" volta. Cada troca vai para a auditoria (R13).
#[tokio::test]
async fn ca1_pasta_padrao_troca_e_volta() {
    let estado = estado_aberto("pasta-ca1").await;
    let banco = estado.sessao().unwrap().banco;
    banco.remover_configuracao(arquivamento::CHAVE_PASTA).await.unwrap();
    let padrao = pasta_notas::pasta_padrao().unwrap();
    assert!(padrao.ends_with(pasta_notas::nome_pasta_padrao(pasta_dados::DESENVOLVIMENTO)));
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

/// Emite a nota `numero` com a resposta dada e devolve o retorno do serviço, com o aviso.
async fn emitir_com(c: &Cenario, numero: u32, resposta: Result<String, ErroSefaz>) -> ComAviso<Nota> {
    let sefaz = SefazSimulada::com(vec![resposta]);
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

fn autorizado(chave: &str) -> String {
    prot_nfe(chave, "100", "Autorizado o uso da NF-e", Some("135260000000009"))
}

/// Confere a pasta da autorizada: o procNFe byte a byte e o DANFE sem a marca "CANCELADA".
async fn confere_autorizada(c: &Cenario, nota: &Nota) {
    let pasta = pasta_da_nota(c, nota);
    let xml = pasta.join(format!("{}-procNFe.xml", nota.chave));
    let proc = proc_guardado(c, nota).await;
    assert_eq!(std::fs::read(&xml).unwrap(), proc);
    if com_fontes() {
        let proc = String::from_utf8(proc).unwrap();
        assert_eq!(
            std::fs::read(pasta.join(format!("{}-danfe.pdf", nota.chave))).unwrap(),
            nfe_pdf::gerar_danfe(&proc, &Fontes::do_sistema().unwrap()).unwrap()
        );
    }
}

/// CA4: "Confirmar e emitir" autorizada grava o procNFe e o DANFE, sem clique e sem aviso.
#[tokio::test]
async fn ca4_confirmar_grava_a_autorizada() {
    let c = cenario("pasta-ca4-confirmar").await;
    let r = emitir_com(&c, 1, Ok(ret_envi_protocolo(&autorizado("{CHAVE}")))).await;
    assert_eq!(r.situacao, Situacao::Autorizada);
    if com_fontes() {
        assert_eq!(r.aviso_pasta, None);
    }
    confere_autorizada(&c, &r).await;
}

/// CA4 e CA6: a rejeitada não vai para a pasta; corrigida e reenviada, a autorizada vai.
#[tokio::test]
async fn ca4_reenviar_grava_a_autorizada() {
    let c = cenario("pasta-ca4-reenviar").await;
    let rejeitada = emitir_com(&c, 1, Ok(ret_envi_rejeicao("629", "Rejeicao: Valor do Produto difere"))).await;
    assert_eq!(rejeitada.situacao, Situacao::Rejeitada);
    assert_eq!(rejeitada.aviso_pasta, None);
    assert!(nomes(&raiz_notas(&c.estado)).is_empty());

    let sefaz = SefazSimulada::com(vec![Ok(ret_envi_protocolo(&autorizado("{CHAVE}")))]);
    let r = notas::reenviar(
        &c.estado,
        c.empresa,
        rejeitada.id,
        formulario(&c),
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap();
    assert_eq!(r.situacao, Situacao::Autorizada);
    confere_autorizada(&c, &r).await;
}

/// CA4 e CA6: a incerta não vai para a pasta; o "Consultar na SEFAZ" que a resolve como
/// autorizada grava.
#[tokio::test]
async fn ca4_consultar_a_incerta_grava() {
    let c = cenario("pasta-ca4-consultar").await;
    let incerta = emitir_com(&c, 1, Err(ErroSefaz::Incerto("timeout".into()))).await;
    assert_eq!(incerta.situacao, Situacao::Incerta);
    assert!(nomes(&raiz_notas(&c.estado)).is_empty());

    let prot = autorizado(&incerta.chave);
    let sefaz = SefazSimulada::com(vec![Ok(ret_cons_sit(
        &incerta.chave,
        "100",
        "Autorizado o uso da NF-e",
        &prot,
    ))]);
    let r = notas::consultar(&c.estado, c.empresa, incerta.id, &ValidadorAceita, |_, _| Ok(&sefaz))
        .await
        .unwrap();
    assert_eq!(r.situacao, Situacao::Autorizada);
    confere_autorizada(&c, &r).await;
}

/// CA5: a denegada grava só o procNFe.
#[tokio::test]
async fn ca5_denegada_so_procnfe() {
    let c = cenario("pasta-ca5").await;
    let prot = prot_nfe("{CHAVE}", DENEGADA.0, DENEGADA.1, Some("135260000000001"));
    let r = emitir_com(&c, 1, Ok(ret_envi_protocolo(&prot))).await;
    assert_eq!(r.situacao, Situacao::Denegada);
    assert_eq!(r.aviso_pasta, None);
    assert_eq!(nomes(&pasta_da_nota(&c, &r)), [format!("{}-procNFe.xml", r.chave)]);
}

/// CA11: com a raiz em que não se pode escrever, a nota fica autorizada no banco e o retorno traz
/// o aviso com o motivo e o caminho.
#[tokio::test]
async fn ca11_emissao_autorizada_com_aviso() {
    let c = cenario("pasta-ca11-emissao").await;
    let arquivo = c.estado.dados.join("raiz-arquivo");
    std::fs::write(&arquivo, b"x").unwrap();
    let banco = c.estado.sessao().unwrap().banco;
    banco
        .definir_configuracao(arquivamento::CHAVE_PASTA, arquivo.to_str().unwrap())
        .await
        .unwrap();
    let r = emitir_com(&c, 1, Ok(ret_envi_protocolo(&autorizado("{CHAVE}")))).await;
    assert_eq!(r.situacao, Situacao::Autorizada);
    assert_eq!(banco.nota(r.id).await.unwrap().situacao, Situacao::Autorizada);
    let aviso = r.aviso_pasta.as_deref().expect("aviso");
    assert!(aviso.contains(&arquivo.display().to_string()), "{aviso}");
    assert_eq!(auditoria(&c, "nfe_gravacao_na_pasta_falhou").await.len(), 1);
    // A interface recebe os campos da nota e o aviso.
    let json = serde_json::to_value(&r).unwrap();
    assert_eq!(json["situacao"], "autorizada");
    assert_eq!(json["avisoPasta"], aviso);
}

/// CA14: depois de trocar a raiz, a próxima nota vai para a pasta nova, e a da pasta antiga fica.
#[tokio::test]
async fn ca14_troca_da_raiz_vale_para_as_proximas() {
    let mut c = cenario("pasta-ca14").await;
    c.estado.fontes_danfe = sem_fontes;
    let prot = prot_nfe("{CHAVE}", DENEGADA.0, DENEGADA.1, Some("135260000000001"));
    let primeira = emitir_com(&c, 1, Ok(ret_envi_protocolo(&prot))).await;
    let antiga = pasta_da_nota(&c, &primeira).join(format!("{}-procNFe.xml", primeira.chave));
    assert!(antiga.exists());

    let nova_raiz = c.estado.dados.join("nova-raiz");
    std::fs::create_dir_all(&nova_raiz).unwrap();
    arquivamento::definir(&c.estado, &nova_raiz).await.unwrap();
    let segunda = emitir_com(&c, 2, Ok(ret_envi_protocolo(&prot))).await;
    let na_nova = pasta_notas::pasta_mes(
        &nova_raiz,
        segunda.ambiente,
        &formulario_empresa().razao_social,
        &formulario_empresa().cnpj,
        ChaveAcesso::parse(&segunda.chave).unwrap().ano_mes(),
    );
    assert_eq!(nomes(&na_nova), [format!("{}-procNFe.xml", segunda.chave)]);
    assert!(antiga.exists());
    assert!(
        !pasta_da_nota(&c, &segunda)
            .join(format!("{}-procNFe.xml", segunda.chave))
            .exists()
    );
}

/// CA16: exportar para outra pasta funciona como antes; para a própria pasta das notas, é recusado
/// por já existirem os arquivos, sem sobrescrever.
#[tokio::test]
async fn ca16_exportacao_manual_mantida() {
    let mut c = cenario("pasta-ca16").await;
    c.estado.fontes_danfe = sem_fontes;
    let prot = prot_nfe("{CHAVE}", DENEGADA.0, DENEGADA.1, Some("135260000000001"));
    let nota = emitir_com(&c, 1, Ok(ret_envi_protocolo(&prot))).await;
    let pasta = pasta_da_nota(&c, &nota);
    let xml = pasta.join(format!("{}-procNFe.xml", nota.chave));
    let antes = std::fs::read(&xml).unwrap();

    let erro = exportar::exportar(&c.estado, c.empresa, nota.id, &pasta)
        .await
        .unwrap_err();
    assert!(erro.contains("nada foi sobrescrito"), "{erro}");
    assert_eq!(std::fs::read(&xml).unwrap(), antes);

    let outra = c.estado.dados.join("exportada");
    std::fs::create_dir_all(&outra).unwrap();
    let r = exportar::exportar(&c.estado, c.empresa, nota.id, &outra).await.unwrap();
    assert_eq!(r.arquivos, [format!("{}-procNFe.xml", nota.chave)]);
}

/// `retConsSitNFe` com o `procEventoNFe` do evento `tp_evento` registrado (como a SEFAZ devolve).
fn consulta_com_evento(chave: &str, c_stat: &str, tp_evento: &str, seq: u8) -> Result<String, ErroSefaz> {
    let ret = ret_evento_de(
        chave,
        tp_evento,
        seq,
        "135",
        "Evento registrado",
        Some("135260000000004"),
    );
    let ret = &ret[ret.find("<retEvento ").unwrap()..ret.find("</retEnvEvento>").unwrap()];
    let evento = format!(
        r#"<evento versao="1.00"><infEvento Id="ID{tp_evento}{chave}{seq:02}"><xJust>Registrado por fora do app</xJust></infEvento></evento>"#
    );
    let proc = format!(
        r#"<procEventoNFe xmlns="http://www.portalfiscal.inf.br/nfe" versao="1.00">{evento}{ret}</procEventoNFe>"#
    );
    Ok(ret_cons_sit_com_eventos(chave, c_stat, &[&proc]))
}

async fn cancelar_com(c: &Cenario, nota: &Nota, resposta: Result<String, ErroSefaz>) -> ComAviso<Cancelamento> {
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
    .unwrap()
}

async fn corrigir(c: &Cenario, nota: &Nota, resposta: Result<String, ErroSefaz>) -> ComAviso<CartaCorrecao> {
    let sefaz = SefazSimulada::com(vec![resposta]);
    carta_correcao::enviar(
        &c.estado,
        c.empresa,
        nota.id,
        "Endereco de entrega: Rua das Palmeiras, 10",
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap()
}

/// Confere a pasta da cancelada: o procEventoNFe do cancelamento, o DANFE com a marca e o procNFe
/// igual ao de antes.
async fn confere_cancelada(c: &Cenario, nota: &Nota, proc_antes: &[u8]) {
    let pasta = pasta_da_nota(c, nota);
    assert!(
        pasta
            .join(format!("{}-110111-01-procEventoNFe.xml", nota.chave))
            .exists()
    );
    assert_eq!(
        std::fs::read(pasta.join(format!("{}-procNFe.xml", nota.chave))).unwrap(),
        proc_antes
    );
    let proc = String::from_utf8(proc_antes.to_vec()).unwrap();
    assert_eq!(
        std::fs::read(pasta.join(format!("{}-danfe.pdf", nota.chave))).unwrap(),
        nfe_pdf::gerar_danfe_cancelada(&proc, &Fontes::do_sistema().unwrap()).unwrap()
    );
}

/// CA7: com a nota já gravada, o cancelamento registrado no envio grava o procEventoNFe e troca o
/// DANFE pelo cancelado; o procNFe não muda.
#[tokio::test]
async fn ca7_cancelamento_no_envio() {
    if !com_fontes() {
        return;
    }
    let c = cenario("pasta-ca7-envio").await;
    let nota = emitir(&c, 1, AUTORIZADA).await;
    let proc_antes = std::fs::read(pasta_da_nota(&c, &nota).join(format!("{}-procNFe.xml", nota.chave))).unwrap();
    let r = cancelar_com(&c, &nota, evento_registrado("110111", 1)).await;
    assert_eq!(r.situacao, SituacaoCancelamento::Registrado);
    assert_eq!(r.aviso_pasta, None);
    confere_cancelada(&c, &nota, &proc_antes).await;
}

/// CA7: o cancelamento incerto não grava nada; o "Consultar na SEFAZ" que o registra grava.
#[tokio::test]
async fn ca7_cancelamento_na_consulta() {
    if !com_fontes() {
        return;
    }
    let c = cenario("pasta-ca7-consulta").await;
    let nota = emitir(&c, 1, AUTORIZADA).await;
    let pasta = pasta_da_nota(&c, &nota);
    let proc_antes = std::fs::read(pasta.join(format!("{}-procNFe.xml", nota.chave))).unwrap();
    let danfe_antes = std::fs::read(pasta.join(format!("{}-danfe.pdf", nota.chave))).unwrap();
    let incerto = cancelar_com(&c, &nota, Err(ErroSefaz::Incerto("timeout".into()))).await;
    assert_eq!(incerto.situacao, SituacaoCancelamento::Incerto);
    assert_eq!(nomes(&pasta).len(), 2);
    assert_eq!(
        std::fs::read(pasta.join(format!("{}-danfe.pdf", nota.chave))).unwrap(),
        danfe_antes
    );

    let sefaz = SefazSimulada::com(vec![consulta_com_evento(&nota.chave, "101", "110111", 1)]);
    let r = cancelamento::consultar(&c.estado, c.empresa, nota.id, &ValidadorAceita, |_, _| Ok(&sefaz))
        .await
        .unwrap();
    assert_eq!(r.situacao, SituacaoCancelamento::Registrado);
    confere_cancelada(&c, &nota, &proc_antes).await;
}

/// CA8: a carta 2 registrada grava o procEventoNFe dela e o DANFE não muda; carta rejeitada ou
/// incerta não grava nada; a consulta que registra a incerta grava.
#[tokio::test]
async fn ca8_carta_de_correcao() {
    if !com_fontes() {
        return;
    }
    let c = cenario("pasta-ca8").await;
    let nota = emitir(&c, 1, AUTORIZADA).await;
    let pasta = pasta_da_nota(&c, &nota);
    let danfe = pasta.join(format!("{}-danfe.pdf", nota.chave));
    let danfe_antes = std::fs::read(&danfe).unwrap();
    let primeira = corrigir(&c, &nota, evento_registrado("110110", 1)).await;
    assert_eq!(primeira.situacao, SituacaoCartaCorrecao::Registrado);
    let rejeitada = corrigir(
        &c,
        &nota,
        Ok(ret_evento_de("{CHAVE}", "110110", 2, "490", "Rejeicao", None)),
    )
    .await;
    assert_eq!(rejeitada.situacao, SituacaoCartaCorrecao::Rejeitado);
    assert_eq!(nomes(&pasta).len(), 3);
    let segunda = corrigir(&c, &nota, evento_registrado("110110", 2)).await;
    assert_eq!(segunda.situacao, SituacaoCartaCorrecao::Registrado);
    assert_eq!(segunda.aviso_pasta, None);
    let cce2 = pasta.join(format!("{}-110110-02-procEventoNFe.xml", nota.chave));
    assert!(cce2.exists());
    assert_eq!(std::fs::read(&danfe).unwrap(), danfe_antes);

    let incerta = corrigir(&c, &nota, Err(ErroSefaz::Incerto("timeout".into()))).await;
    assert_eq!(incerta.situacao, SituacaoCartaCorrecao::Incerto);
    assert_eq!(nomes(&pasta).len(), 4);
    let sefaz = SefazSimulada::com(vec![consulta_com_evento(&nota.chave, "100", "110110", 3)]);
    let r = carta_correcao::consultar(&c.estado, c.empresa, nota.id, &ValidadorAceita, |_, _| Ok(&sefaz))
        .await
        .unwrap();
    assert_eq!(r.situacao, SituacaoCartaCorrecao::Registrado);
    assert!(
        pasta
            .join(format!("{}-110110-03-procEventoNFe.xml", nota.chave))
            .exists()
    );
    assert_eq!(std::fs::read(&danfe).unwrap(), danfe_antes);
}

/// CA11: com a raiz em que não se pode escrever, o cancelamento e a carta ficam registrados e o
/// retorno traz o aviso, que vai para a auditoria.
#[tokio::test]
async fn ca11_eventos_registrados_com_aviso() {
    let c = cenario("pasta-ca11-eventos").await;
    let nota = emitir(&c, 1, AUTORIZADA).await;
    let arquivo = c.estado.dados.join("raiz-arquivo");
    std::fs::write(&arquivo, b"x").unwrap();
    let banco = c.estado.sessao().unwrap().banco;
    banco
        .definir_configuracao(arquivamento::CHAVE_PASTA, arquivo.to_str().unwrap())
        .await
        .unwrap();
    let carta = corrigir(&c, &nota, evento_registrado("110110", 1)).await;
    assert_eq!(carta.situacao, SituacaoCartaCorrecao::Registrado);
    assert!(
        carta
            .aviso_pasta
            .as_deref()
            .unwrap()
            .contains(&arquivo.display().to_string())
    );
    let cancelado = cancelar_com(&c, &nota, evento_registrado("110111", 1)).await;
    assert_eq!(cancelado.situacao, SituacaoCancelamento::Registrado);
    assert!(
        cancelado
            .aviso_pasta
            .as_deref()
            .unwrap()
            .contains(&arquivo.display().to_string())
    );
    assert_eq!(banco.nota(nota.id).await.unwrap().situacao, Situacao::Cancelada);
    assert_eq!(auditoria(&c, "nfe_gravacao_na_pasta_falhou").await.len(), 2);
}

/// Emite com o ambiente, a série e o número esperados.
async fn emitir_esperado(c: &Cenario, esperado: Esperado, resposta: Result<String, ErroSefaz>) -> Nota {
    let sefaz = SefazSimulada::com(vec![resposta]);
    notas::confirmar(
        &c.estado,
        c.empresa,
        formulario(c),
        esperado,
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap()
    .valor
}

fn em_producao(numero: u32) -> Esperado {
    Esperado {
        ambiente: Ambiente::Producao,
        serie: 1,
        numero,
    }
}

/// Data de modificação de cada arquivo debaixo de `dir`.
fn datas(dir: &Path) -> Vec<(PathBuf, std::time::SystemTime)> {
    let mut v = Vec::new();
    let mut pilha = vec![dir.to_path_buf()];
    while let Some(d) = pilha.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            if e.file_type().unwrap().is_dir() {
                pilha.push(e.path());
            } else {
                v.push((e.path(), e.metadata().unwrap().modified().unwrap()));
            }
        }
    }
    v.sort();
    v
}

/// CA12: com notas autorizada, denegada, cancelada e rejeitada em Homologação e autorizada,
/// autorizada com cancelamento incerto e incerta em Produção, e a pasta vazia, "Gravar as que
/// faltam" grava as quatro que vão para a pasta, cada uma no ambiente dela, pula a do cancelamento
/// incerto e ignora a rejeitada e a incerta. De novo, todas estão completas e nada é reescrito.
#[tokio::test]
async fn ca12_gravar_as_que_faltam_nos_dois_ambientes() {
    if !com_fontes() {
        return;
    }
    let c = cenario("pasta-ca12").await;
    let h_autorizada = emitir(&c, 1, AUTORIZADA).await;
    let h_denegada = emitir(&c, 2, DENEGADA).await;
    let h_cancelada = emitir(&c, 3, AUTORIZADA).await;
    cancelar(&c, &h_cancelada, evento_registrado("110111", 1)).await;
    let h_rejeitada = emitir_esperado(
        &c,
        comum::esperado(4),
        Ok(ret_envi_rejeicao("629", "Rejeicao: Valor do Produto difere")),
    )
    .await;
    assert_eq!(h_rejeitada.situacao, Situacao::Rejeitada);
    let banco = c.estado.sessao().unwrap().banco;
    banco
        .ativar_producao(
            c.empresa,
            Numeracao {
                serie: 1,
                proximo_numero: 1,
            },
            107,
        )
        .await
        .unwrap();
    let autorizacao = || {
        Ok(ret_envi_protocolo(&prot_nfe(
            "{CHAVE}",
            "100",
            "Autorizado o uso da NF-e",
            Some("135260000000001"),
        )))
    };
    let p_autorizada = emitir_esperado(&c, em_producao(1), autorizacao()).await;
    let p_pendente = emitir_esperado(&c, em_producao(2), autorizacao()).await;
    cancelar(&c, &p_pendente, Err(ErroSefaz::Incerto("timeout".into()))).await;
    let p_incerta = emitir_esperado(&c, em_producao(3), Err(ErroSefaz::Incerto("timeout".into()))).await;
    assert_eq!(p_incerta.situacao, Situacao::Incerta);
    limpar(&c);

    let r = arquivamento::gravar_as_que_faltam(&c.estado, c.empresa).await.unwrap();
    assert_eq!((r.gravadas, r.completas), (4, 0), "{r:?}");
    assert!(r.falhas.is_empty(), "{r:?}");
    assert_eq!(r.puladas.len(), 1);
    assert_eq!(r.puladas[0].nota_id, p_pendente.id);
    assert!(r.puladas[0].motivo.contains("cancelamento pendente"), "{r:?}");

    for nota in [&h_autorizada, &h_cancelada, &p_autorizada] {
        assert!(
            pasta_da_nota(&c, nota)
                .join(format!("{}-danfe.pdf", nota.chave))
                .exists()
        );
    }
    assert_eq!(
        nomes(&pasta_da_nota(&c, &h_denegada)).len(),
        6,
        "a pasta de homologação tem 2 + 1 + 3 arquivos das três notas"
    );
    assert!(pasta_da_nota(&c, &p_autorizada).starts_with(raiz_notas(&c.estado)));
    assert!(
        !pasta_da_nota(&c, &p_autorizada)
            .to_string_lossy()
            .contains("Homologação")
    );
    assert_eq!(
        nomes(&pasta_da_nota(&c, &p_autorizada)),
        [
            format!("{}-danfe.pdf", p_autorizada.chave),
            format!("{}-procNFe.xml", p_autorizada.chave),
        ]
    );
    for nota in [&h_rejeitada, &p_incerta, &p_pendente] {
        assert!(
            !pasta_da_nota(&c, nota)
                .join(format!("{}-procNFe.xml", nota.chave))
                .exists()
        );
    }

    let antes = datas(&raiz_notas(&c.estado));
    let r = arquivamento::gravar_as_que_faltam(&c.estado, c.empresa).await.unwrap();
    assert_eq!((r.gravadas, r.completas, r.puladas.len()), (0, 4, 1), "{r:?}");
    assert_eq!(datas(&raiz_notas(&c.estado)), antes);

    let resumos = auditoria(&c, "notas_gravadas_na_pasta").await;
    assert_eq!(resumos.len(), 2);
    assert!(
        resumos
            .iter()
            .any(|d| d.starts_with("gravadas 4, já completas 0, puladas 1")),
        "{resumos:?}"
    );
    assert!(
        resumos.iter().all(|d| d.contains("producao série 1 número 2")),
        "{resumos:?}"
    );
}

/// CA13: na cancelada com só o procNFe na pasta, grava o procEventoNFe e o DANFE cancelado; com o
/// DANFE já na pasta, o DANFE não é refeito.
#[tokio::test]
async fn ca13_cancelada_incompleta() {
    if !com_fontes() {
        return;
    }
    let c = cenario("pasta-ca13").await;
    let nota = emitir(&c, 1, AUTORIZADA).await;
    cancelar(&c, &nota, evento_registrado("110111", 1)).await;
    let pasta = pasta_da_nota(&c, &nota);
    let evento = pasta.join(format!("{}-110111-01-procEventoNFe.xml", nota.chave));
    let danfe = pasta.join(format!("{}-danfe.pdf", nota.chave));
    std::fs::remove_file(&evento).unwrap();
    std::fs::remove_file(&danfe).unwrap();

    let r = arquivamento::gravar_as_que_faltam(&c.estado, c.empresa).await.unwrap();
    assert_eq!(r.gravadas, 1);
    assert!(evento.exists());
    let proc = String::from_utf8(proc_guardado(&c, &nota).await).unwrap();
    assert_eq!(
        std::fs::read(&danfe).unwrap(),
        nfe_pdf::gerar_danfe_cancelada(&proc, &Fontes::do_sistema().unwrap()).unwrap()
    );

    std::fs::write(&danfe, b"DANFE de antes").unwrap();
    std::fs::remove_file(&evento).unwrap();
    let r = arquivamento::gravar_as_que_faltam(&c.estado, c.empresa).await.unwrap();
    assert_eq!(r.gravadas, 1);
    assert!(evento.exists());
    assert_eq!(std::fs::read(&danfe).unwrap(), b"DANFE de antes");
}

/// CA15: a pasta da nota de Homologação gravada é a do mês em `Homologação\`; a do emitente segue o
/// ambiente; uma pasta que não existe dá erro e não é criada.
#[tokio::test]
async fn ca15_pastas_para_abrir() {
    let mut c = cenario("pasta-ca15").await;
    c.estado.fontes_danfe = sem_fontes;
    let nota = emitir(&c, 1, DENEGADA).await;
    let pasta = arquivamento::pasta_da_nota(&c.estado, c.empresa, nota.id)
        .await
        .unwrap();
    assert_eq!(pasta, pasta_da_nota(&c, &nota));
    assert!(pasta.starts_with(raiz_notas(&c.estado).join("Homologação")));
    let (ano, mes) = ChaveAcesso::parse(&nota.chave).unwrap().ano_mes();
    assert!(pasta.ends_with(format!("{ano:04}-{mes:02}")));
    assert_eq!(
        arquivamento::pasta_do_emitente(&c.estado, c.empresa, Ambiente::Homologacao)
            .await
            .unwrap(),
        pasta.parent().unwrap()
    );
    assert!(
        arquivamento::pasta_da_nota(&c.estado, c.empresa + 1, nota.id)
            .await
            .is_err()
    );

    // A de Produção ainda não existe: erro, e nada é criado.
    let erro = arquivamento::pasta_do_emitente(&c.estado, c.empresa, Ambiente::Producao)
        .await
        .unwrap_err();
    assert!(erro.contains("ainda não existe"), "{erro}");
    limpar(&c);
    let erro = arquivamento::pasta_da_nota(&c.estado, c.empresa, nota.id)
        .await
        .unwrap_err();
    assert!(erro.contains("ainda não existe"), "{erro}");
    assert!(arquivamento::pasta_raiz_existente(&c.estado).await.is_err());
    assert!(!raiz_notas(&c.estado).exists());
}

static FONTES_CHAMADAS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static FONTES_SEGURANDO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static FONTES_LIBERADAS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Fontes do sistema, mas a primeira chamada só volta depois de liberada: segura a geração do
/// DANFE no meio de uma gravação.
fn fontes_seguradas() -> Result<Fontes, ErroFonte> {
    use std::sync::atomic::Ordering;
    if FONTES_CHAMADAS.fetch_add(1, Ordering::SeqCst) == 0 {
        FONTES_SEGURANDO.store(true, Ordering::SeqCst);
        while !FONTES_LIBERADAS.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    Fontes::do_sistema()
}

/// Corrida: "Gravar as que faltam" leu a nota ainda autorizada e está gerando o DANFE normal
/// quando o cancelamento é registrado e grava o DANFE cancelado. No fim, fica o DANFE cancelado,
/// nunca o normal por cima dele.
#[test]
fn cancelamento_durante_gravar_as_que_faltam_fica_com_o_danfe_cancelado() {
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};
    if !com_fontes() {
        return;
    }
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let mut c = rt.block_on(cenario("pasta-corrida-cancelamento"));
    let nota = rt.block_on(emitir(&c, 1, AUTORIZADA));
    let danfe = pasta_da_nota(&c, &nota).join(format!("{}-danfe.pdf", nota.chave));
    std::fs::remove_file(&danfe).unwrap();
    c.estado.fontes_danfe = fontes_seguradas;
    let (c, nota) = (&c, &nota);
    std::thread::scope(|s| {
        let faltam = s.spawn(|| {
            rt.handle()
                .block_on(arquivamento::gravar_as_que_faltam(&c.estado, c.empresa))
        });
        while !FONTES_SEGURANDO.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(10));
        }
        let cancelou = s.spawn(|| {
            rt.handle()
                .block_on(cancelar_com(c, nota, evento_registrado("110111", 1)))
        });
        // Sem a correção, o cancelamento termina aqui e grava o DANFE cancelado antes de o
        // normal ser gravado por cima; com ela, espera a gravação em andamento.
        let inicio = Instant::now();
        while !cancelou.is_finished() && inicio.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(10));
        }
        FONTES_LIBERADAS.store(true, Ordering::SeqCst);
        let resumo = faltam.join().unwrap().unwrap();
        assert_eq!(resumo.gravadas, 1);
        let cancelamento = cancelou.join().unwrap();
        assert_eq!(cancelamento.situacao, SituacaoCancelamento::Registrado);
        assert_eq!(cancelamento.aviso_pasta, None);
    });
    let proc = String::from_utf8(rt.block_on(proc_guardado(c, nota))).unwrap();
    let cancelada = nfe_pdf::gerar_danfe_cancelada(&proc, &Fontes::do_sistema().unwrap()).unwrap();
    assert!(
        std::fs::read(&danfe).unwrap() == cancelada,
        "ficou o DANFE normal na nota cancelada"
    );
}

/// Sem as fontes no cancelamento, o DANFE da nota autorizada continua na pasta: o aviso diz isso e
/// como trocá-lo pelo cancelado.
#[tokio::test]
async fn cancelamento_sem_fontes_avisa_que_o_danfe_e_o_de_antes() {
    if !com_fontes() {
        return;
    }
    let mut c = cenario("pasta-cancelamento-sem-fontes").await;
    let nota = emitir(&c, 1, AUTORIZADA).await;
    let danfe = pasta_da_nota(&c, &nota).join(format!("{}-danfe.pdf", nota.chave));
    let antes = std::fs::read(&danfe).unwrap();
    c.estado.fontes_danfe = sem_fontes;
    let r = cancelar_com(&c, &nota, evento_registrado("110111", 1)).await;
    assert_eq!(r.situacao, SituacaoCancelamento::Registrado);
    let aviso = r.aviso_pasta.clone().unwrap();
    assert!(aviso.contains("ainda é o DANFE de antes do cancelamento"), "{aviso}");
    assert!(aviso.contains("Liberation Sans"), "{aviso}");
    assert!(
        aviso.contains("apague-o e use \"Gravar as que faltam na pasta\""),
        "{aviso}"
    );
    assert!(std::fs::read(&danfe).unwrap() == antes);
}

/// CA8: o cancelamento rejeitado não grava nada na pasta (nem tenta: sem fontes, tentar o DANFE
/// daria aviso).
#[tokio::test]
async fn ca8_cancelamento_rejeitado_nao_grava() {
    let mut c = cenario("pasta-ca8-cancelamento-rejeitado").await;
    c.estado.fontes_danfe = sem_fontes;
    let nota = emitir(&c, 1, AUTORIZADA).await;
    let pasta = pasta_da_nota(&c, &nota);
    assert_eq!(nomes(&pasta), [format!("{}-procNFe.xml", nota.chave)]);
    let r = cancelar_com(
        &c,
        &nota,
        Ok(ret_evento_de("{CHAVE}", "110111", 1, "490", "Rejeicao", None)),
    )
    .await;
    assert_eq!(r.situacao, SituacaoCancelamento::Rejeitado);
    assert_eq!(r.aviso_pasta, None);
    assert_eq!(nomes(&pasta), [format!("{}-procNFe.xml", nota.chave)]);
}
