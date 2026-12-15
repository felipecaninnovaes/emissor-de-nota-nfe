//! Reenvio da rejeitada, "Consultar na SEFAZ" da incerta e reconciliação na abertura do cofre
//! (spec 0003, R8 a R10; CA15 e CA16; ADR 0009).

mod comum;

use comum::*;
use emissor_nfe::emissao::montagem::FormularioEmissao;
use emissor_nfe::servicos::{cadastros, cofre, notas};
use nfe_db::notas::{DadosTentativa, Nota, Situacao, TipoXml};
use nfe_sefaz::{ErroSefaz, Servico};
use nfe_xml::retornos::exemplos::*;

/// Chave válida que não é de nenhuma tentativa (o número foi usado fora do app).
const ALHEIA: &str = "35261211222333000181550010000001231876543214";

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

fn autorizado(chave: &str) -> String {
    prot_nfe(chave, "100", "Autorizado o uso da NF-e", Some("135260000000009"))
}

fn duplicidade_539(chave: &str) -> String {
    ret_envi_rejeicao(
        "539",
        &format!("Rejeicao: Duplicidade de NF-e, com diferenca na Chave de Acesso [chNFe:{chave}]"),
    )
}

async fn emitir(c: &Cenario, resposta: Result<String, ErroSefaz>) -> Nota {
    let n = notas::disponibilidade(&c.estado, c.empresa)
        .await
        .unwrap()
        .numeracao
        .proximo_numero;
    let sefaz = SefazSimulada::com(vec![resposta]);
    notas::confirmar(
        &c.estado,
        c.empresa,
        formulario(c),
        comum::esperado(n),
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap()
    .valor
}

async fn consultar(c: &Cenario, nota: &Nota, resposta: Result<String, ErroSefaz>) -> (Nota, SefazSimulada) {
    let sefaz = SefazSimulada::com(vec![resposta]);
    let nota = notas::consultar(&c.estado, c.empresa, nota.id, &ValidadorAceita, |_, _| Ok(&sefaz))
        .await
        .unwrap();
    (nota.valor, sefaz)
}

async fn reenviar(
    c: &Cenario,
    nota: &Nota,
    f: FormularioEmissao,
    resposta: Result<String, ErroSefaz>,
) -> Result<Nota, String> {
    let sefaz = SefazSimulada::com(vec![resposta]);
    notas::reenviar(&c.estado, c.empresa, nota.id, f, &ValidadorAceita, |_, _| Ok(&sefaz))
        .await
        .map(|r| r.valor)
}

/// CA15: a rejeitada corrigida e reenviada usa a mesma série e o mesmo número com outra chave, e o
/// histórico mostra as duas tentativas.
#[tokio::test]
async fn reenvio_usa_o_mesmo_numero() {
    let c = cenario("reconc-ca15").await;
    let rejeitada = emitir(&c, Ok(ret_envi_rejeicao("629", "Rejeicao: Valor do Produto difere"))).await;
    assert_eq!(rejeitada.situacao, Situacao::Rejeitada);

    let mut corrigido = formulario(&c);
    corrigido.itens[0].quantidade = "3".into();
    let nota = reenviar(
        &c,
        &rejeitada,
        corrigido.clone(),
        Ok(ret_envi_protocolo(&autorizado("{CHAVE}"))),
    )
    .await
    .unwrap();
    assert_eq!(nota.id, rejeitada.id);
    assert_eq!(nota.situacao, Situacao::Autorizada);
    assert_eq!((nota.serie, nota.numero), (rejeitada.serie, rejeitada.numero));
    assert_ne!(nota.chave, rejeitada.chave);
    assert_eq!(nota.valor_total_centavos, 15_000);

    let detalhe = notas::detalhe(&c.estado, nota.id).await.unwrap();
    assert_eq!(detalhe.tentativas.len(), 2);
    assert_eq!(detalhe.tentativas[0].chave, rejeitada.chave);
    assert_eq!(detalhe.tentativas[0].c_stat, Some(629));
    assert_eq!(detalhe.tentativas[1].chave, nota.chave);
    assert_eq!(detalhe.formulario, Some(corrigido));
    // O reenvio não consome outro número.
    assert_eq!(
        notas::disponibilidade(&c.estado, c.empresa)
            .await
            .unwrap()
            .numeracao
            .proximo_numero,
        2
    );
}

/// Só a rejeitada reenviável aceita reenvio, e só pelo próprio emitente.
#[tokio::test]
async fn reenvio_recusado_fora_da_rejeitada() {
    let c = cenario("reconc-reenvio-recusado").await;
    let autorizada = emitir(&c, Ok(ret_envi_protocolo(&autorizado("{CHAVE}")))).await;
    let erro = reenviar(&c, &autorizada, formulario(&c), Ok(String::new()))
        .await
        .unwrap_err();
    assert!(erro.contains("só a nota rejeitada"), "{erro}");

    let vazia = SefazSimulada::default();
    let outra_empresa = notas::reenviar(
        &c.estado,
        c.empresa + 1,
        autorizada.id,
        formulario(&c),
        &ValidadorAceita,
        |_, _| Ok(&vazia),
    )
    .await
    .unwrap_err();
    assert!(outra_empresa.contains("não é do emitente"), "{outra_empresa}");
}

/// CA16: falha depois do envio e 204 ficam incertas; a consulta pela chave devolve 100 e a nota
/// fica autorizada, com o procNFe sobre a NF-e guardada. Nada é reenviado.
#[tokio::test]
async fn incerta_consultada_vira_autorizada() {
    for (nome, resposta) in [
        ("falha", Err(ErroSefaz::Incerto("timeout".into()))),
        ("204", Ok(ret_envi_rejeicao("204", "Rejeicao: Duplicidade de NF-e"))),
    ] {
        let c = cenario(&format!("reconc-ca16-{nome}")).await;
        let incerta = emitir(&c, resposta).await;
        assert_eq!(incerta.situacao, Situacao::Incerta);
        let prot = autorizado(&incerta.chave);
        let (nota, sefaz) = consultar(
            &c,
            &incerta,
            Ok(ret_cons_sit(&incerta.chave, "100", "Autorizado o uso da NF-e", &prot)),
        )
        .await;
        assert_eq!(sefaz.servicos(), [Servico::ConsultaProtocolo], "{nome}: só a consulta");
        assert!(sefaz.pedidos.borrow()[0].1.contains(&incerta.chave));
        assert_eq!(nota.situacao, Situacao::Autorizada, "{nome}");
        assert_eq!(nota.protocolo.as_deref(), Some("135260000000009"));
        let banco = c.estado.sessao().unwrap().banco;
        assert!(
            banco
                .xml_da_nota(nota.id, &nota.chave, TipoXml::ProcNfe)
                .await
                .unwrap()
                .is_some()
        );
        assert!(
            banco
                .xml_da_nota(nota.id, &nota.chave, TipoXml::ConsultaRet)
                .await
                .unwrap()
                .is_some()
        );
        // Resolvida a incerta, a emissão volta a ficar disponível.
        assert!(notas::disponibilidade(&c.estado, c.empresa).await.unwrap().disponivel);
    }
}

/// CA16 (539): a chave do `xMotivo` é a de uma tentativa anterior da própria nota; a consulta por
/// ela devolve 100 e a nota fica autorizada com a NF-e daquela tentativa.
#[tokio::test]
async fn duplicidade_539_de_tentativa_propria() {
    let c = cenario("reconc-539-propria").await;
    let primeira = emitir(&c, Ok(ret_envi_rejeicao("225", "Rejeicao: Falha no Schema XML"))).await;
    let incerta = reenviar(&c, &primeira, formulario(&c), Ok(duplicidade_539(&primeira.chave)))
        .await
        .unwrap();
    assert_eq!(incerta.situacao, Situacao::Incerta);
    assert_ne!(incerta.chave, primeira.chave);

    let prot = autorizado(&primeira.chave);
    let (nota, sefaz) = consultar(
        &c,
        &incerta,
        Ok(ret_cons_sit(&primeira.chave, "100", "Autorizado o uso da NF-e", &prot)),
    )
    .await;
    assert!(
        sefaz.pedidos.borrow()[0].1.contains(&primeira.chave),
        "consulta pela chave do xMotivo"
    );
    assert_eq!(nota.situacao, Situacao::Autorizada);
    assert_eq!(nota.chave, primeira.chave);
    let banco = c.estado.sessao().unwrap().banco;
    let nfe = banco
        .xml_da_nota(nota.id, &primeira.chave, TipoXml::Nfe)
        .await
        .unwrap()
        .unwrap();
    let proc = banco
        .xml_da_nota(nota.id, &primeira.chave, TipoXml::ProcNfe)
        .await
        .unwrap()
        .unwrap();
    assert!(proc.contains(&nfe[nfe.find("<NFe").unwrap()..]));
}

/// 539 com chave alheia: o número foi usado fora do app. A nota fica rejeitada sem reenvio e a
/// próxima emissão usa o número seguinte. Uma consulta sem resposta antes não perde a chave.
#[tokio::test]
async fn duplicidade_539_de_chave_alheia() {
    let c = cenario("reconc-539-alheia").await;
    let incerta = emitir(&c, Ok(duplicidade_539(ALHEIA))).await;
    assert_eq!(incerta.situacao, Situacao::Incerta);

    let (ainda, sefaz) = consultar(&c, &incerta, Err(ErroSefaz::Incerto("timeout".into()))).await;
    assert_eq!(ainda.situacao, Situacao::Incerta);
    assert!(sefaz.pedidos.borrow()[0].1.contains(ALHEIA));

    let prot = autorizado(ALHEIA);
    let (nota, sefaz) = consultar(
        &c,
        &ainda,
        Ok(ret_cons_sit(ALHEIA, "100", "Autorizado o uso da NF-e", &prot)),
    )
    .await;
    assert!(sefaz.pedidos.borrow()[0].1.contains(ALHEIA));
    assert_eq!(nota.situacao, Situacao::Rejeitada);
    assert!(!nota.reenviavel);
    assert_eq!(nota.c_stat, Some(539));
    assert!(!notas::detalhe(&c.estado, nota.id).await.unwrap().pode_reenviar);

    let d = notas::disponibilidade(&c.estado, c.empresa).await.unwrap();
    assert!(d.disponivel, "{:?}", d.motivos);
    assert_eq!(d.numeracao.proximo_numero, 2);
}

/// 217 (não consta): depois de uma falha, nada foi autorizado e a nota pode ser reenviada; depois
/// de uma 539, o número conta como usado.
#[tokio::test]
async fn nao_consta() {
    let c = cenario("reconc-217").await;
    let incerta = emitir(&c, Err(ErroSefaz::Incerto("timeout".into()))).await;
    let (nota, _) = consultar(
        &c,
        &incerta,
        Ok(ret_cons_sit(
            &incerta.chave,
            "217",
            "Rejeicao: NF-e nao consta na base de dados da SEFAZ",
            "",
        )),
    )
    .await;
    assert_eq!(nota.situacao, Situacao::Rejeitada);
    assert!(nota.reenviavel);

    let c = cenario("reconc-217-539").await;
    let incerta = emitir(&c, Ok(duplicidade_539(ALHEIA))).await;
    let (nota, _) = consultar(
        &c,
        &incerta,
        Ok(ret_cons_sit(
            ALHEIA,
            "217",
            "Rejeicao: NF-e nao consta na base de dados da SEFAZ",
            "",
        )),
    )
    .await;
    assert_eq!(nota.situacao, Situacao::Rejeitada);
    assert!(!nota.reenviavel);
}

/// Só a incerta é consultada.
#[tokio::test]
async fn consulta_so_da_incerta() {
    let c = cenario("reconc-consulta-recusada").await;
    let autorizada = emitir(&c, Ok(ret_envi_protocolo(&autorizado("{CHAVE}")))).await;
    let sefaz = SefazSimulada::default();
    let erro = notas::consultar(&c.estado, c.empresa, autorizada.id, &ValidadorAceita, |_, _| Ok(&sefaz))
        .await
        .unwrap_err();
    assert!(erro.contains("situação incerta"), "{erro}");
    assert!(sefaz.pedidos.borrow().is_empty());
}

/// O app fechou durante o envio: na próxima abertura do cofre, a nota em `enviando` fica incerta.
#[tokio::test]
async fn enviando_vira_incerta_na_abertura() {
    let c = cenario("reconc-abertura").await;
    let banco = c.estado.sessao().unwrap().banco;
    let (nota_id, _) = banco
        .reservar_numero(
            c.empresa,
            nfe_db::empresas::Ambiente::Homologacao,
            1,
            1,
            &DadosTentativa {
                chave: "35261211222333000181550010000000011000000010",
                nfe_assinada: "<NFe/>",
                destinatario_nome: "Maria",
                valor_total_centavos: 100,
                emitida_em: "2026-12-04T10:00:00-03:00",
                formulario: "{}",
            },
        )
        .await
        .unwrap();
    drop(banco);
    assert_eq!(
        notas::detalhe(&c.estado, nota_id).await.unwrap().nota.situacao,
        Situacao::Enviando
    );

    cofre::bloquear(&c.estado).await.unwrap();
    cofre::abrir(&c.estado, SENHA.into()).await.unwrap();
    let detalhe = notas::detalhe(&c.estado, nota_id).await.unwrap();
    assert_eq!(detalhe.nota.situacao, Situacao::Incerta);
    assert!(detalhe.pode_consultar);
    assert!(!notas::disponibilidade(&c.estado, c.empresa).await.unwrap().disponivel);
}

/// A 539 chega de três jeitos: no lote (`retEnviNFe` sem `protNFe`), dentro do `protNFe` (o normal
/// no envio síncrono, com cStat 104 no lote) e no `protNFe` da consulta do recibo.
fn formatos_539(chave: &str) -> Vec<(&'static str, Vec<Result<String, ErroSefaz>>)> {
    let motivo = format!("Rejeicao: Duplicidade de NF-e, com diferenca na Chave de Acesso [chNFe:{chave}]");
    vec![
        ("lote", vec![Ok(duplicidade_539(chave))]),
        (
            "protNFe",
            vec![Ok(ret_envi_protocolo(&prot_nfe("{CHAVE}", "539", &motivo, None)))],
        ),
        (
            "recibo",
            vec![
                Ok(ret_envi_recibo("351000000000001")),
                Ok(ret_cons_reci(&prot_nfe("{CHAVE}", "539", &motivo, None))),
            ],
        ),
    ]
}

async fn emitir_com(c: &Cenario, respostas: Vec<Result<String, ErroSefaz>>) -> Nota {
    let n = notas::disponibilidade(&c.estado, c.empresa)
        .await
        .unwrap()
        .numeracao
        .proximo_numero;
    let sefaz = SefazSimulada::com(respostas);
    notas::confirmar(
        &c.estado,
        c.empresa,
        formulario(c),
        comum::esperado(n),
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap()
    .valor
}

/// R10 em todos os formatos da 539: a chave do `xMotivo` é de uma tentativa anterior; a consulta vai
/// por ela, a nota fica autorizada e o histórico mostra o 100 na tentativa autorizada e a 539 na
/// que voltou duplicada.
#[tokio::test]
async fn duplicidade_539_propria_em_todos_os_formatos() {
    for (formato, respostas) in formatos_539("{PRIMEIRA}") {
        let c = cenario(&format!("reconc-539-propria-{formato}")).await;
        let primeira = emitir(&c, Ok(ret_envi_rejeicao("225", "Rejeicao: Falha no Schema XML"))).await;
        let respostas = respostas
            .into_iter()
            .map(|r| r.map(|x| x.replace("{PRIMEIRA}", &primeira.chave)))
            .collect();
        let sefaz = SefazSimulada::com(respostas);
        let incerta = notas::reenviar(
            &c.estado,
            c.empresa,
            primeira.id,
            formulario(&c),
            &ValidadorAceita,
            |_, _| Ok(&sefaz),
        )
        .await
        .unwrap();
        assert_eq!(incerta.situacao, Situacao::Incerta, "{formato}");

        let prot = autorizado(&primeira.chave);
        let (nota, sefaz) = consultar(
            &c,
            &incerta,
            Ok(ret_cons_sit(&primeira.chave, "100", "Autorizado o uso da NF-e", &prot)),
        )
        .await;
        assert!(
            sefaz.pedidos.borrow()[0].1.contains(&primeira.chave),
            "{formato}: consulta pela chave do xMotivo"
        );
        assert_eq!(nota.situacao, Situacao::Autorizada, "{formato}");
        assert_eq!(nota.chave, primeira.chave, "{formato}");

        let t = notas::detalhe(&c.estado, nota.id).await.unwrap().tentativas;
        assert_eq!(t[0].chave, primeira.chave);
        assert_eq!(t[0].c_stat, Some(100), "{formato}: o 100 fica na tentativa autorizada");
        assert_eq!(t[1].c_stat, Some(539), "{formato}: a duplicada mantém a 539");
    }
}

/// R10 em todos os formatos da 539 com chave alheia: rejeitada sem reenvio, número consumido.
#[tokio::test]
async fn duplicidade_539_alheia_em_todos_os_formatos() {
    for (formato, respostas) in formatos_539(ALHEIA) {
        let c = cenario(&format!("reconc-539-alheia-{formato}")).await;
        let incerta = emitir_com(&c, respostas).await;
        assert_eq!(incerta.situacao, Situacao::Incerta, "{formato}");
        let prot = autorizado(ALHEIA);
        let (nota, sefaz) = consultar(
            &c,
            &incerta,
            Ok(ret_cons_sit(ALHEIA, "100", "Autorizado o uso da NF-e", &prot)),
        )
        .await;
        assert!(sefaz.pedidos.borrow()[0].1.contains(ALHEIA), "{formato}");
        assert_eq!(nota.situacao, Situacao::Rejeitada, "{formato}");
        assert!(!nota.reenviavel, "{formato}");
        assert_eq!(nota.c_stat, Some(539), "{formato}");
    }
}

/// Spec 0004, CA10: na rejeitada de 2 itens, remover um, adicionar outro e reenviar usa a mesma
/// série e o mesmo número, com os itens novos, e o histórico mostra as duas tentativas.
#[tokio::test]
async fn reenvio_troca_itens() {
    let c = cenario("reconc-0004-ca10").await;
    let extras = produtos_extras(&c, 2).await;
    let dois = FormularioEmissao {
        itens: vec![linha(c.produto, "2", "50,00"), linha(extras[0], "1", "1,00")],
        ..formulario(&c)
    };
    let sefaz = SefazSimulada::com(vec![Ok(ret_envi_rejeicao("629", "Rejeicao: Valor do Produto difere"))]);
    let rejeitada = notas::confirmar(
        &c.estado,
        c.empresa,
        dois,
        comum::esperado(1),
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap();
    assert_eq!(rejeitada.situacao, Situacao::Rejeitada);

    let corrigido = FormularioEmissao {
        itens: vec![linha(c.produto, "2", "50,00"), linha(extras[1], "3", "1,00")],
        ..formulario(&c)
    };
    let sefaz = SefazSimulada::com(vec![Ok(ret_envi_protocolo(&autorizado("{CHAVE}")))]);
    let nota = notas::reenviar(
        &c.estado,
        c.empresa,
        rejeitada.id,
        corrigido.clone(),
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap();
    assert_eq!(nota.situacao, Situacao::Autorizada);
    assert_eq!((nota.serie, nota.numero), (rejeitada.serie, rejeitada.numero));
    assert_eq!(nota.valor_total_centavos, 10_300);
    let lote = sefaz.pedidos.borrow()[0].1.clone();
    assert!(lote.contains(r#"<det nItem="2"><prod><cProd>P2</cProd>"#));
    assert!(!lote.contains("<cProd>P1</cProd>"));

    let detalhe = notas::detalhe(&c.estado, nota.id).await.unwrap();
    assert_eq!(detalhe.tentativas.len(), 2);
    assert_eq!(detalhe.formulario, Some(corrigido));
    assert_eq!(detalhe.quantidade_itens, Some(2));
}

/// Spec 0004, CA11: com o produto de uma linha desativado, o reenvio sem mexer nela é recusado com a
/// mensagem da linha e nada é enviado; sem a linha, o reenvio segue com o cadastro atual.
#[tokio::test]
async fn reenvio_com_produto_desativado() {
    let c = cenario("reconc-0004-ca11").await;
    let extras = produtos_extras(&c, 1).await;
    let dois = FormularioEmissao {
        itens: vec![linha(c.produto, "2", "50,00"), linha(extras[0], "1", "1,00")],
        ..formulario(&c)
    };
    let sefaz = SefazSimulada::com(vec![Ok(ret_envi_rejeicao("629", "Rejeicao: Valor do Produto difere"))]);
    let rejeitada = notas::confirmar(
        &c.estado,
        c.empresa,
        dois.clone(),
        comum::esperado(1),
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap();
    cadastros::desativar_produto(&c.estado, extras[0]).await.unwrap();

    let sefaz = SefazSimulada::default();
    let erro = notas::reenviar(&c.estado, c.empresa, rejeitada.id, dois, &ValidadorAceita, |_, _| {
        Ok(&sefaz)
    })
    .await
    .unwrap_err();
    assert!(erro.contains("linha 2: o produto está desativado"), "{erro}");
    assert!(sefaz.pedidos.borrow().is_empty());
    let detalhe = notas::detalhe(&c.estado, rejeitada.id).await.unwrap();
    assert_eq!(detalhe.tentativas.len(), 1);

    let so_um = FormularioEmissao {
        itens: vec![linha(c.produto, "2", "50,00")],
        ..formulario(&c)
    };
    let nota = reenviar(&c, &rejeitada, so_um, Ok(ret_envi_protocolo(&autorizado("{CHAVE}"))))
        .await
        .unwrap();
    assert_eq!(nota.situacao, Situacao::Autorizada);
    assert_eq!(nota.numero, rejeitada.numero);
}
