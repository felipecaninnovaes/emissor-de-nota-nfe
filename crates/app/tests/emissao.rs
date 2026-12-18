//! Emissão no app com SEFAZ simulada, sem janela (spec 0003, R1, R5 a R8, R13; CA1, CA8 a CA14,
//! CA16 parte, CA17 e CA19).

mod comum;

use comum::*;
use emissor_nfe::emissao::montagem::{FormularioEmissao, LinhaEmissao};
use emissor_nfe::servicos::{cadastros, cofre, notas, status};
use nfe_db::notas::{Situacao, TipoXml};
use nfe_sefaz::{ErroSefaz, Servico};
use nfe_xml::retornos::exemplos::*;
use nfe_xml::{Esquema, ValidadorXsd};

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

fn autorizado() -> String {
    ret_envi_protocolo(&prot_nfe(
        "{CHAVE}",
        "100",
        "Autorizado o uso da NF-e",
        Some("135260000000001"),
    ))
}

async fn proximo(c: &Cenario) -> u32 {
    cadastros::numeracao(&c.estado, c.empresa).await.unwrap().proximo_numero
}

async fn emitir(c: &Cenario, sefaz: &SefazSimulada) -> Result<nfe_db::notas::Nota, String> {
    let n = proximo(c).await;
    notas::confirmar(
        &c.estado,
        c.empresa,
        formulario(c),
        comum::esperado(n),
        &ValidadorAceita,
        |_, _| Ok(sefaz),
    )
    .await
    .map(|r| r.valor)
}

/// CA1: sem responsável técnico a emissão fica indisponível; configurado, fica disponível.
#[tokio::test]
async fn sem_responsavel_indisponivel() {
    let c = cenario_com("emissao-ca1", true, false).await;
    let d = notas::disponibilidade(&c.estado, c.empresa).await.unwrap();
    assert!(!d.disponivel);
    assert!(
        d.motivos.iter().any(|m| m.contains("responsável técnico")),
        "{:?}",
        d.motivos
    );
    let sefaz = SefazSimulada::default();
    let erro = emitir(&c, &sefaz).await.unwrap_err();
    assert!(erro.contains("responsável técnico"), "{erro}");
    assert!(sefaz.pedidos.borrow().is_empty());

    cadastros::salvar_responsavel_tecnico(&c.estado, formulario_responsavel())
        .await
        .unwrap();
    let d = notas::disponibilidade(&c.estado, c.empresa).await.unwrap();
    assert!(d.disponivel, "{:?}", d.motivos);
    assert_eq!(d.numeracao.proximo_numero, 1);
}

#[tokio::test]
async fn sem_certificado_indisponivel() {
    let c = cenario_com("emissao-sem-cert", false, true).await;
    let d = notas::disponibilidade(&c.estado, c.empresa).await.unwrap();
    assert!(
        d.motivos.iter().any(|m| m.contains("sem certificado ativo")),
        "{:?}",
        d.motivos
    );
}

/// CA8: quantidade 0, preço 0 ou natureza vazia são recusados sem reservar número.
#[tokio::test]
async fn revisao_recusa_valores_invalidos() {
    let c = cenario("emissao-ca8").await;
    for (campo, mudar) in [
        (
            "quantidade",
            (|f: &mut FormularioEmissao| f.itens[0].quantidade = "0".into()) as fn(&mut FormularioEmissao),
        ),
        ("preço unitário", |f| f.itens[0].preco_unitario = "0,00".into()),
        ("natureza da operação", |f| f.natureza_operacao = "  ".into()),
        ("forma de pagamento", |f| f.forma_pagamento = "99".into()),
        ("consumidor final", |f| f.consumidor_final = false),
    ] {
        let mut f = formulario(&c);
        mudar(&mut f);
        let erro = notas::preparar(&c.estado, c.empresa, f).await.unwrap_err();
        assert!(erro.contains(campo), "{campo}: {erro}");
    }
    assert!(notas::listar(&c.estado, c.empresa, None).await.unwrap().is_empty());
    assert_eq!(proximo(&c).await, 1);
}

/// CA9 e R6: a revisão mostra o que vai na nota e não grava nada.
#[tokio::test]
async fn revisao_nao_grava() {
    let c = cenario("emissao-ca9").await;
    let r = notas::preparar(&c.estado, c.empresa, formulario(&c)).await.unwrap();
    assert_eq!((r.serie, r.numero), (1, 1));
    assert_eq!(r.valor_total_centavos, 10_000);
    assert_eq!(r.destinatario, "Maria & Filhos <Teste>");
    assert_eq!(r.forma_pagamento, "17 — PIX");
    // Spec 0012, CA12: em homologação, as linhas do Simples no lugar do IBS estadual, municipal e CBS.
    assert!(
        r.tributos.contains(&"IBS no Simples (0,5%): R$ 0,50".to_owned())
            && r.tributos.contains(&"CBS no Simples (3,25%): R$ 3,25".to_owned()),
        "{:?}",
        r.tributos
    );
    assert!(
        !r.tributos.iter().any(|t| t.starts_with("IBS estadual")
            || t.starts_with("IBS municipal")
            || (t.starts_with("CBS ") && !t.starts_with("CBS no Simples"))),
        "{:?}",
        r.tributos
    );
    assert_eq!((r.ibs_centavos, r.cbs_centavos), (50, 325));
    // "Cancelar" é simplesmente não confirmar.
    assert!(notas::listar(&c.estado, c.empresa, None).await.unwrap().is_empty());
    assert_eq!(proximo(&c).await, 1);
}

/// R4: preço com 4 casas; o total arredonda para centavos.
#[tokio::test]
async fn revisao_com_quatro_casas() {
    let c = cenario("emissao-4casas").await;
    let mut f = formulario(&c);
    f.itens[0].quantidade = "3".into();
    f.itens[0].preco_unitario = "0,3333".into();
    let r = notas::preparar(&c.estado, c.empresa, f).await.unwrap();
    assert_eq!(r.itens[0].preco_unitario_e4, 3_333);
    assert_eq!(r.itens[0].valor_centavos, 100);
    assert_eq!(r.valor_total_centavos, 100);
}

/// Spec 0004, CA7: sem linha, linha de quantidade 0, o mesmo produto em duas linhas, linha que dá
/// R$ 0,00 ou 991 linhas são recusados com a mensagem da linha, sem reservar número.
#[tokio::test]
async fn linhas_invalidas_recusadas_sem_reservar() {
    let c = cenario("emissao-0004-ca7").await;
    let extras = produtos_extras(&c, 2).await;
    let casos: Vec<(Vec<emissor_nfe::emissao::montagem::LinhaEmissao>, &str)> = vec![
        (vec![], "adicione pelo menos um item"),
        (
            vec![linha(c.produto, "1", "50,00"), linha(extras[0], "0", "1,00")],
            "linha 2: quantidade",
        ),
        (
            vec![
                linha(c.produto, "1", "50,00"),
                linha(extras[0], "1", "1,00"),
                linha(c.produto, "2", "50,00"),
            ],
            "linha 3: o produto 001 já está na linha 1",
        ),
        (
            vec![linha(extras[1], "0,0001", "0,0001")],
            "linha 1: o valor da linha dá R$ 0,00",
        ),
        (
            vec![linha(extras[0], "1", "1,00"), linha(extras[1], "1", "1,00001")],
            "linha 2: preço unitário",
        ),
        (
            vec![linha(c.produto, "1", "50,00"), linha(9_999, "1", "1,00")],
            "linha 2: o produto não existe mais",
        ),
        (
            (0..991).map(|_| linha(c.produto, "1", "1,00")).collect(),
            "no máximo 990 itens",
        ),
    ];
    for (itens, esperado) in casos {
        let f = emissor_nfe::emissao::montagem::FormularioEmissao {
            itens,
            ..formulario(&c)
        };
        let erro = notas::preparar(&c.estado, c.empresa, f.clone()).await.unwrap_err();
        assert!(erro.contains(esperado), "{esperado}: {erro}");
        let sefaz = SefazSimulada::default();
        let erro = notas::confirmar(&c.estado, c.empresa, f, comum::esperado(1), &ValidadorAceita, |_, _| {
            Ok(&sefaz)
        })
        .await;
        assert!(erro.is_err());
        assert!(sefaz.pedidos.borrow().is_empty());
    }
    assert!(notas::listar(&c.estado, c.empresa, None).await.unwrap().is_empty());
    assert_eq!(proximo(&c).await, 1);
}

/// Três linhas de R$ 0,33 e mais uma: IBS e CBS da revisão são a soma dos itens, iguais aos do XML.
fn tres_linhas(c: &Cenario, extras: &[i64]) -> FormularioEmissao {
    FormularioEmissao {
        itens: vec![
            linha(extras[0], "1", "0,33"),
            linha(c.produto, "2,5", "50,00"),
            linha(extras[1], "3", "0,3333"),
        ],
        ..formulario(c)
    }
}

/// Spec 0004, CA8: a revisão traz as 3 linhas na ordem, o valor de cada uma, o total e o IBS e a
/// CBS totais iguais aos do XML gerado.
#[tokio::test]
async fn revisao_com_tres_linhas() {
    let c = cenario("emissao-0004-ca8").await;
    let extras = produtos_extras(&c, 2).await;
    let r = notas::preparar(&c.estado, c.empresa, tres_linhas(&c, &extras))
        .await
        .unwrap();
    let codigos: Vec<&str> = r.itens.iter().map(|i| i.codigo.as_str()).collect();
    assert_eq!(codigos, ["P1", "001", "P2"]);
    let valores: Vec<u64> = r.itens.iter().map(|i| i.valor_centavos).collect();
    assert_eq!(valores, [33, 12_500, 100]);
    assert_eq!(r.valor_total_centavos, 12_633);
    // Simples (spec 0012), por item: CBS 3,25% = 0,01 (0,010725) + 4,06 (4,0625) + 0,03 (0,0325);
    // IBS 0,5% = 0,00 (0,00165) + 0,63 (0,625) + 0,01 (0,005).
    assert_eq!(r.cbs_centavos, 410);
    assert_eq!(r.ibs_centavos, 64);
    assert!(
        r.tributos.iter().any(|t| t == "CBS no Simples (3,25%): R$ 4,10"),
        "{:?}",
        r.tributos
    );

    // O XML enviado traz os mesmos totais.
    let sefaz = SefazSimulada::com(vec![Ok(autorizado())]);
    let nota = notas::confirmar(
        &c.estado,
        c.empresa,
        tres_linhas(&c, &extras),
        comum::esperado(1),
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap();
    assert_eq!(nota.valor_total_centavos, 12_633);
    let lote = sefaz.pedidos.borrow()[0].1.clone();
    for trecho in [
        "<vNF>126.33</vNF>",
        "<gTribSN><vIBSSN>0.64</vIBSSN><vCBSSN>4.10</vCBSSN></gTribSN></IBSCBSTot>",
        "<cAtivSN>01</cAtivSN>",
    ] {
        assert!(lote.contains(trecho), "{trecho}");
    }
}

/// Spec 0012, CA10: com as regras de 2027 (homologação) e o emitente sem a alíquota da CBS, revisar
/// e confirmar são recusados com a mensagem de R6, sem reservar número nem falar com a SEFAZ.
#[tokio::test]
async fn ca10_sem_aliquota_nada_reserva() {
    use emissor_nfe::emissao::montagem::SEM_ALIQUOTAS_DO_SIMPLES;
    use emissor_nfe::servicos::empresas;
    let c = cenario("emissao-0012-ca10").await;
    let sem_cbs = nfe_db::empresas::FormularioEmpresa {
        aliquota_cbs_simples: None,
        ..formulario_empresa()
    };
    empresas::salvar(&c.estado, Some(c.empresa), sem_cbs).await.unwrap();

    let erro = notas::preparar(&c.estado, c.empresa, formulario(&c)).await.unwrap_err();
    assert_eq!(erro, SEM_ALIQUOTAS_DO_SIMPLES);
    let sefaz = SefazSimulada::com(vec![Ok(autorizado())]);
    let erro = notas::confirmar(
        &c.estado,
        c.empresa,
        formulario(&c),
        comum::esperado(1),
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap_err();
    assert_eq!(erro, SEM_ALIQUOTAS_DO_SIMPLES);
    assert!(sefaz.pedidos.borrow().is_empty());
    assert!(sefaz.ambientes.borrow().is_empty());
    assert!(notas::listar(&c.estado, c.empresa, None).await.unwrap().is_empty());
    assert_eq!(proximo(&c).await, 1);
}

/// Spec 0012, CA11 (serviço): alíquotas mudadas num mês anterior ao do `dhEmi` trazem o aviso na
/// revisão, que continua liberada; no mesmo mês, não.
#[tokio::test]
async fn ca11_aviso_de_aliquota_antiga_na_revisao() {
    use chrono::{DateTime, Utc};
    let c = cenario("emissao-0012-ca11").await;
    let instante = |t: &str| DateTime::parse_from_rfc3339(t).unwrap().with_timezone(&Utc);
    let banco = c.estado.sessao().unwrap().banco.clone();
    let mudada = nfe_db::empresas::NovaEmpresa::de_formulario(nfe_db::empresas::FormularioEmpresa {
        aliquota_ibs_simples: Some("0,6".into()),
        ..formulario_empresa()
    })
    .unwrap();
    banco
        .atualizar_empresa_em(c.empresa, &mudada, instante("2026-12-20T12:00:00Z"))
        .await
        .unwrap();
    let vence = emissor_nfe::servicos::empresas::detalhe(&c.estado, c.empresa)
        .await
        .unwrap()
        .certificados[0]
        .valido_ate;
    assert!(
        vence > instante("2027-01-06T00:00:00Z"),
        "certificado de teste vence em {vence}"
    );

    let r = notas::preparar_em(&c.estado, c.empresa, formulario(&c), instante("2027-01-05T13:00:00Z"))
        .await
        .unwrap();
    assert_eq!(r.avisos.len(), 1, "{:?}", r.avisos);
    assert!(r.avisos[0].contains("20/12/2026"), "{:?}", r.avisos);
    let r = notas::preparar_em(&c.estado, c.empresa, formulario(&c), instante("2026-12-25T13:00:00Z"))
        .await
        .unwrap();
    assert!(r.avisos.is_empty(), "{:?}", r.avisos);
}

/// CA11: NF-e recusada no XSD não vai à SEFAZ nem consome número.
#[tokio::test]
async fn xsd_recusado_nao_reserva() {
    let c = cenario("emissao-ca11").await;
    let sefaz = SefazSimulada::default();
    let erro = notas::confirmar(
        &c.estado,
        c.empresa,
        formulario(&c),
        comum::esperado(1),
        &ValidadorRecusa,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap_err();
    assert!(erro.contains("nada foi gravado"), "{erro}");
    assert!(sefaz.pedidos.borrow().is_empty());
    assert!(notas::listar(&c.estado, c.empresa, None).await.unwrap().is_empty());
    assert_eq!(proximo(&c).await, 1);
}

/// O número da revisão tem de ser o atual: se mudou, nada é gravado.
#[tokio::test]
async fn numeracao_mudou_desde_a_revisao() {
    let c = cenario("emissao-mudou").await;
    cadastros::alterar_numeracao(
        &c.estado,
        c.empresa,
        nfe_db::numeracao::Numeracao {
            serie: 1,
            proximo_numero: 15,
        },
    )
    .await
    .unwrap();
    let sefaz = SefazSimulada::default();
    let erro = notas::confirmar(
        &c.estado,
        c.empresa,
        formulario(&c),
        comum::esperado(1),
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap_err();
    assert!(erro.contains("numeração mudou"), "{erro}");
    assert!(sefaz.pedidos.borrow().is_empty());
}

/// Certificado recusado ao montar o cliente: nada é reservado.
#[tokio::test]
async fn cliente_recusado_nao_reserva() {
    let c = cenario("emissao-cliente").await;
    let erro = notas::confirmar::<&SefazSimulada, _, _>(
        &c.estado,
        c.empresa,
        formulario(&c),
        comum::esperado(1),
        &ValidadorAceita,
        |_, _| Err("certificado não aceito para mTLS".into()),
    )
    .await
    .unwrap_err();
    assert!(erro.contains("mTLS"), "{erro}");
    assert_eq!(proximo(&c).await, 1);
}

/// CA12: 100 deixa a nota autorizada, com o procNFe sobre os bytes enviados, e avança o número.
#[tokio::test]
async fn autorizada_com_proc() {
    let c = cenario("emissao-ca12").await;
    let sefaz = SefazSimulada::com(vec![Ok(autorizado())]);
    let nota = emitir(&c, &sefaz).await.unwrap();
    assert_eq!(nota.situacao, Situacao::Autorizada);
    assert_eq!((nota.serie, nota.numero), (1, 1));
    assert_eq!(nota.protocolo.as_deref(), Some("135260000000001"));
    assert_eq!(nota.c_stat, Some(100));
    assert_eq!(sefaz.servicos(), [Servico::Autorizacao]);
    assert_eq!(proximo(&c).await, 2);

    let banco = c.estado.sessao().unwrap().banco;
    let nfe = banco
        .xml_da_nota(nota.id, &nota.chave, TipoXml::Nfe)
        .await
        .unwrap()
        .unwrap();
    let proc = banco
        .xml_da_nota(nota.id, &nota.chave, TipoXml::ProcNfe)
        .await
        .unwrap()
        .unwrap();
    // A declaração XML sai ao embutir; o elemento `<NFe>` vai byte a byte.
    let elemento = &nfe[nfe.find("<NFe").unwrap()..];
    assert!(proc.contains(elemento), "o procNFe tem os bytes exatos da NF-e enviada");
    assert!(sefaz.pedidos.borrow()[0].1.contains(elemento));
    assert!(
        banco
            .xml_da_nota(nota.id, &nota.chave, TipoXml::AutorizacaoRet)
            .await
            .unwrap()
            .is_some()
    );
    let detalhe = notas::detalhe(&c.estado, nota.id).await.unwrap();
    assert!(detalhe.pode_exportar && !detalhe.pode_reenviar && !detalhe.pode_consultar);
    assert_eq!(detalhe.formulario, Some(formulario(&c)));
    assert_eq!(detalhe.tentativas.len(), 1);
}

/// CA13: 302 deixa a nota denegada, com procNFe e número consumido.
#[tokio::test]
async fn denegada_consome_numero() {
    let c = cenario("emissao-ca13").await;
    let prot = prot_nfe(
        "{CHAVE}",
        "302",
        "Uso Denegado: Irregularidade fiscal do destinatario",
        Some("135260000000002"),
    );
    let sefaz = SefazSimulada::com(vec![Ok(ret_envi_protocolo(&prot))]);
    let nota = emitir(&c, &sefaz).await.unwrap();
    assert_eq!(nota.situacao, Situacao::Denegada);
    assert_eq!(proximo(&c).await, 2);
    let banco = c.estado.sessao().unwrap().banco;
    assert!(
        banco
            .xml_da_nota(nota.id, &nota.chave, TipoXml::ProcNfe)
            .await
            .unwrap()
            .is_some()
    );
}

/// CA14: 103 e, na consulta do recibo, 100.
#[tokio::test]
async fn recibo_e_depois_autorizada() {
    let c = cenario("emissao-ca14").await;
    let prot = prot_nfe("{CHAVE}", "100", "Autorizado o uso da NF-e", Some("135260000000003"));
    let sefaz = SefazSimulada::com(vec![Ok(ret_envi_recibo("351000000000001")), Ok(ret_cons_reci(&prot))]);
    let nota = emitir(&c, &sefaz).await.unwrap();
    assert_eq!(nota.situacao, Situacao::Autorizada);
    assert_eq!(sefaz.servicos(), [Servico::Autorizacao, Servico::RetAutorizacao]);
    let banco = c.estado.sessao().unwrap().banco;
    assert!(
        banco
            .xml_da_nota(nota.id, &nota.chave, TipoXml::ReciboRet)
            .await
            .unwrap()
            .is_some()
    );
}

/// Rejeição 2xx: rejeitada e reenviável, o número fica com a nota.
#[tokio::test]
async fn rejeitada_reenviavel() {
    let c = cenario("emissao-rejeitada").await;
    let sefaz = SefazSimulada::com(vec![Ok(ret_envi_rejeicao("225", "Rejeicao: Falha no Schema XML"))]);
    let nota = emitir(&c, &sefaz).await.unwrap();
    assert_eq!(nota.situacao, Situacao::Rejeitada);
    assert!(nota.reenviavel);
    assert_eq!(nota.c_stat, Some(225));
    assert_eq!(proximo(&c).await, 2);
    let detalhe = notas::detalhe(&c.estado, nota.id).await.unwrap();
    assert!(detalhe.pode_reenviar);
    // Spec 0010, R17: só a autorizada oferece "Emitir outra para este destinatário".
    assert!(!detalhe.pode_emitir_outra);
    // Rejeitada não bloqueia a próxima emissão.
    assert!(notas::disponibilidade(&c.estado, c.empresa).await.unwrap().disponivel);
}

/// Spec 0010, R17: "Emitir outra para este destinatário" na autorizada, só com o destinatário ativo.
#[tokio::test]
async fn emitir_outra_so_com_destinatario_ativo() {
    let c = cenario("emissao-emitir-outra").await;
    let sefaz = SefazSimulada::com(vec![Ok(autorizado())]);
    let nota = emitir(&c, &sefaz).await.unwrap();
    assert!(notas::detalhe(&c.estado, nota.id).await.unwrap().pode_emitir_outra);
    cadastros::desativar_destinatario(&c.estado, c.destinatario)
        .await
        .unwrap();
    assert!(!notas::detalhe(&c.estado, nota.id).await.unwrap().pode_emitir_outra);
    cofre::bloquear(&c.estado).await.unwrap();
}

/// Spec 0016, CA2: o formulário copiado do detalhe emite com o próximo número do emitente, e a
/// nota original não muda.
#[tokio::test]
async fn ca2_copia_emite_com_o_proximo_numero() {
    let c = cenario("emissao-copia").await;
    let sefaz = SefazSimulada::com(vec![Ok(autorizado()), Ok(autorizado())]);
    let original = emitir(&c, &sefaz).await.unwrap();
    let detalhe = notas::detalhe(&c.estado, original.id).await.unwrap();
    assert!(detalhe.pode_copiar);
    let copia = detalhe.formulario.unwrap();
    assert_eq!(copia, formulario(&c));
    let n = proximo(&c).await;
    let nova = notas::confirmar(
        &c.estado,
        c.empresa,
        copia,
        comum::esperado(n),
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap()
    .valor;
    assert_eq!(nova.situacao, Situacao::Autorizada);
    assert_eq!(nova.numero, original.numero + 1);
    assert_ne!(nova.chave, original.chave);
    assert_eq!(notas::detalhe(&c.estado, original.id).await.unwrap().nota, original);
    cofre::bloquear(&c.estado).await.unwrap();
}

/// Sem conexão: não chegou à SEFAZ, a nota fica rejeitada e reenviável com o mesmo número.
#[tokio::test]
async fn sem_conexao_reenviavel() {
    let c = cenario("emissao-sem-conexao").await;
    let sefaz = SefazSimulada::com(vec![Err(ErroSefaz::SemConexao("dns".into()))]);
    let nota = emitir(&c, &sefaz).await.unwrap();
    assert_eq!(nota.situacao, Situacao::Rejeitada);
    assert!(nota.reenviavel);
}

/// CA16 (parte) e CA17: falha depois do envio, 204 ou 539 deixam a nota incerta, nada é reenviado
/// e a próxima emissão é recusada com orientação para consultar.
#[tokio::test]
async fn incerta_bloqueia_a_proxima() {
    for (nome, resposta) in [
        ("incerto", Err(ErroSefaz::Incerto("timeout".into()))),
        (
            "204",
            Ok(ret_envi_rejeicao(
                "204",
                "Rejeicao: Duplicidade de NF-e [nRec:351000000000001]",
            )),
        ),
        (
            "539",
            Ok(ret_envi_rejeicao(
                "539",
                "Rejeicao: Duplicidade de NF-e, com diferenca na Chave de Acesso [chNFe:35261211222333000181550010000000011000000010]",
            )),
        ),
    ] {
        let c = cenario(&format!("emissao-ca16-{nome}")).await;
        let sefaz = SefazSimulada::com(vec![resposta]);
        let nota = emitir(&c, &sefaz).await.unwrap();
        assert_eq!(nota.situacao, Situacao::Incerta, "{nome}");
        assert_eq!(sefaz.servicos(), [Servico::Autorizacao], "{nome}: nada reenviado");
        assert!(notas::detalhe(&c.estado, nota.id).await.unwrap().pode_consultar);

        let d = notas::disponibilidade(&c.estado, c.empresa).await.unwrap();
        assert!(
            d.motivos.iter().any(|m| m.contains("Consultar na SEFAZ")),
            "{:?}",
            d.motivos
        );
        let outra = SefazSimulada::default();
        let erro = emitir(&c, &outra).await.unwrap_err();
        assert!(erro.contains("Consultar na SEFAZ"), "{erro}");
        assert!(outra.pedidos.borrow().is_empty());
        assert!(notas::preparar(&c.estado, c.empresa, formulario(&c)).await.is_err());
    }
}

/// CA19: com uma emissão em andamento, segunda emissão, status e "Bloquear" são recusados.
#[tokio::test]
async fn emissao_concorrente_recusada() {
    let c = cenario("emissao-ca19").await;
    let (liberar, portao) = tokio::sync::oneshot::channel();
    let sefaz = SefazSimulada::com(vec![Ok(autorizado())]);
    *sefaz.portao.borrow_mut() = Some(portao);

    let primeira = emitir(&c, &sefaz);
    let outras = async {
        while sefaz.pedidos.borrow().is_empty() {
            tokio::task::yield_now().await;
        }
        let outra = SefazSimulada::default();
        let segunda = notas::confirmar(
            &c.estado,
            c.empresa,
            formulario(&c),
            comum::esperado(2),
            &ValidadorAceita,
            |_, _| Ok(&outra),
        )
        .await;
        let status = status::consultar(&c.estado, c.empresa, |_, _| Ok(&outra)).await;
        let bloqueio = cofre::bloquear(&c.estado).await;
        let _ = liberar.send(());
        assert!(outra.pedidos.borrow().is_empty());
        (segunda, status, bloqueio)
    };
    let (r1, (segunda, status, bloqueio)) = tokio::join!(primeira, outras);
    assert_eq!(r1.unwrap().situacao, Situacao::Autorizada);
    assert!(segunda.unwrap_err().contains("em andamento"));
    assert!(status.unwrap_err().contains("em andamento"));
    assert!(bloqueio.unwrap_err().contains("aguarde"));
    // Terminada a emissão, a próxima é aceita com o número seguinte.
    let sefaz = SefazSimulada::com(vec![Ok(autorizado())]);
    assert_eq!(emitir(&c, &sefaz).await.unwrap().numero, 2);
    cofre::bloquear(&c.estado).await.unwrap();
}

/// CA10: quando a SEFAZ recebe o envio, a NF-e assinada já está gravada com o número reservado, e o
/// lote passa no XSD oficial (com o `xmllint` do PATH e os XSD embutidos).
#[tokio::test]
#[ignore = "precisa do xmllint no PATH (just test-xml)"]
async fn gravada_antes_do_envio_e_valida_no_xsd() {
    let c = cenario("emissao-ca10").await;
    let validador = emissor_nfe::xsd::validador(&c.estado.dados).unwrap();
    let (liberar, portao) = tokio::sync::oneshot::channel();
    let sefaz = SefazSimulada::com(vec![Ok(autorizado())]);
    *sefaz.portao.borrow_mut() = Some(portao);

    let emissao = notas::confirmar(
        &c.estado,
        c.empresa,
        formulario(&c),
        comum::esperado(1),
        &validador,
        |_, _| Ok(&sefaz),
    );
    let conferir = async {
        while sefaz.pedidos.borrow().is_empty() {
            tokio::task::yield_now().await;
        }
        let banco = c.estado.sessao().unwrap().banco;
        let gravadas = banco
            .notas(c.empresa, nfe_db::empresas::Ambiente::Homologacao)
            .await
            .unwrap();
        assert_eq!(gravadas.len(), 1);
        assert_eq!(gravadas[0].situacao, Situacao::Enviando);
        assert_eq!(gravadas[0].numero, 1);
        let nfe = banco
            .xml_da_nota(gravadas[0].id, &gravadas[0].chave, TipoXml::Nfe)
            .await
            .unwrap()
            .unwrap();
        let lote = sefaz.pedidos.borrow()[0].1.clone();
        assert!(lote.contains(&nfe[nfe.find("<NFe").unwrap()..]));
        validador.validar(&lote, Esquema::EnviNFe).unwrap();
        let _ = liberar.send(());
    };
    let (nota, ()) = tokio::join!(emissao, conferir);
    assert_eq!(nota.unwrap().situacao, Situacao::Autorizada);
}

/// CA2: com o próximo número mudado de 10 para 15 (9 recusado), a próxima emissão usa o 15.
#[tokio::test]
async fn emissao_usa_o_numero_alterado() {
    let c = cenario("emissao-ca2").await;
    let n = |proximo_numero| nfe_db::numeracao::Numeracao {
        serie: 1,
        proximo_numero,
    };
    cadastros::alterar_numeracao(&c.estado, c.empresa, n(10)).await.unwrap();
    assert!(cadastros::alterar_numeracao(&c.estado, c.empresa, n(9)).await.is_err());
    cadastros::alterar_numeracao(&c.estado, c.empresa, n(15)).await.unwrap();
    let r = notas::preparar(&c.estado, c.empresa, formulario(&c)).await.unwrap();
    assert_eq!(r.numero, 15);
    let sefaz = SefazSimulada::com(vec![Ok(autorizado())]);
    let nota = emitir(&c, &sefaz).await.unwrap();
    assert_eq!(nota.numero, 15);
    assert!(nota.chave[25..34].ends_with("15"), "nNF na chave: {}", nota.chave);
    assert!(sefaz.pedidos.borrow()[0].1.contains("<nNF>15</nNF>"));
    assert_eq!(proximo(&c).await, 16);
}

/// Spec 0004, CA9 e R7: com a SEFAZ respondendo 100, a nota de 3 itens fica autorizada com o total
/// da soma, o procNFe guardado tem os 3 `det` e o detalhe mostra 3 itens.
#[tokio::test]
async fn autorizada_com_tres_itens() {
    let c = cenario("emissao-0004-ca9").await;
    let extras = produtos_extras(&c, 2).await;
    let sefaz = SefazSimulada::com(vec![Ok(autorizado())]);
    let nota = notas::confirmar(
        &c.estado,
        c.empresa,
        tres_linhas(&c, &extras),
        comum::esperado(1),
        &ValidadorAceita,
        |_, _| Ok(&sefaz),
    )
    .await
    .unwrap();
    assert_eq!(nota.situacao, Situacao::Autorizada);
    assert_eq!(nota.valor_total_centavos, 12_633);

    let proc = c
        .estado
        .sessao()
        .unwrap()
        .banco
        .xml_da_nota(nota.id, &nota.chave, TipoXml::ProcNfe)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(proc.matches("<det nItem=").count(), 3);
    for (n, codigo) in [(1, "P1"), (2, "001"), (3, "P2")] {
        assert!(
            proc.contains(&format!(r#"<det nItem="{n}"><prod><cProd>{codigo}</cProd>"#)),
            "{n}"
        );
    }

    let detalhe = notas::detalhe(&c.estado, nota.id).await.unwrap();
    assert_eq!(detalhe.quantidade_itens, Some(3));
    assert_eq!(detalhe.formulario, Some(tres_linhas(&c, &extras)));
    let lista = notas::listar(&c.estado, c.empresa, None).await.unwrap();
    assert_eq!(lista[0].valor_total_centavos, 12_633);
}

/// Spec 0004, restrição de desempenho e limite: 990 linhas são montadas, assinadas e enviadas.
#[tokio::test]
async fn emite_com_990_linhas() {
    let mut c = cenario("emissao-0004-990").await;
    // O limite é da montagem, assinatura e envio; o DANFE de dezenas de folhas gravado na pasta
    // das notas (spec 0009) fica fora da medida.
    c.estado.fontes_danfe = || Err(nfe_pdf::ErroFonte::NaoEncontrada("Liberation Sans", "teste".into()));
    let extras = produtos_extras(&c, nfe_xml::MAX_ITENS).await;
    let f = FormularioEmissao {
        itens: extras.iter().map(|&p| linha(p, "1", "1,00")).collect(),
        ..formulario(&c)
    };
    let inicio = std::time::Instant::now();
    let r = notas::preparar(&c.estado, c.empresa, f.clone()).await.unwrap();
    assert_eq!(r.itens.len(), 990);
    assert_eq!(r.valor_total_centavos, 99_000);
    let sefaz = SefazSimulada::com(vec![Ok(autorizado())]);
    let nota = notas::confirmar(&c.estado, c.empresa, f, comum::esperado(1), &ValidadorAceita, |_, _| {
        Ok(&sefaz)
    })
    .await
    .unwrap();
    assert_eq!(nota.situacao, Situacao::Autorizada);
    assert_eq!(sefaz.pedidos.borrow()[0].1.matches("<det nItem=").count(), 990);
    assert!(
        inicio.elapsed() < std::time::Duration::from_secs(60),
        "{:?}",
        inicio.elapsed()
    );
}

/// Confere que preparar e confirmar recusam com `mensagem` sem ir à SEFAZ, gravar nem reservar.
async fn recusada_sem_reservar(c: &Cenario, f: &FormularioEmissao, mensagem: &str) {
    let erro = notas::preparar(&c.estado, c.empresa, f.clone()).await.unwrap_err();
    assert_eq!(erro, mensagem);
    let antes = notas::listar(&c.estado, c.empresa, None).await.unwrap().len();
    let numero = proximo(c).await;
    let sefaz = SefazSimulada::com(vec![Ok(autorizado())]);
    let erro = notas::confirmar(
        &c.estado,
        c.empresa,
        f.clone(),
        comum::esperado(numero),
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap_err();
    assert_eq!(erro, mensagem);
    assert!(sefaz.pedidos.borrow().is_empty());
    assert_eq!(notas::listar(&c.estado, c.empresa, None).await.unwrap().len(), antes);
    assert_eq!(proximo(c).await, numero);
}

/// Uma nota rejeitada do cenário (número 1), para os testes de reenvio.
async fn rejeitada(c: &Cenario, f: &FormularioEmissao) -> nfe_db::notas::Nota {
    let sefaz = SefazSimulada::com(vec![Ok(ret_envi_rejeicao("225", "Rejeicao: Falha no Schema XML"))]);
    let nota = notas::confirmar(
        &c.estado,
        c.empresa,
        f.clone(),
        comum::esperado(proximo(c).await),
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap()
    .valor;
    assert_eq!(nota.situacao, Situacao::Rejeitada);
    nota
}

/// Confere que o reenvio da `nota` recusa com `mensagem` sem ir à SEFAZ nem gravar tentativa.
async fn reenvio_recusado(c: &Cenario, nota: &nfe_db::notas::Nota, f: &FormularioEmissao, mensagem: &str) {
    let sefaz = SefazSimulada::default();
    let numero = proximo(c).await;
    let erro = notas::reenviar(
        &c.estado,
        c.empresa,
        nota.id,
        f.clone(),
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap_err();
    assert_eq!(erro, mensagem);
    assert!(sefaz.pedidos.borrow().is_empty());
    assert_eq!(notas::detalhe(&c.estado, nota.id).await.unwrap().tentativas.len(), 1);
    assert_eq!(proximo(c).await, numero);
}

/// Spec 0013, CA6: o emitente passou do CRT 1 para o 3 e o produto não tem CST do ICMS: a nota é
/// recusada com a linha e o código do produto, sem reservar número.
#[tokio::test]
async fn ca6_produto_sem_cst_nada_reserva() {
    let c = cenario("emissao-0013-ca6").await;
    mudar_crt(&c, 3).await;
    recusada_sem_reservar(
        &c,
        &formulario(&c),
        "linha 1: complete a tributação do produto 001 no cadastro",
    )
    .await;
    // Completo o produto, a nota sai.
    regime_normal(&c).await;
    assert!(notas::preparar(&c.estado, c.empresa, formulario(&c)).await.is_ok());
}

/// Spec 0013, CA11: item de CSOSN 101 sem o `pCredSN` do emitente é recusado sem reservar; com ele,
/// a nota sai com o crédito.
#[tokio::test]
async fn ca11_sem_pcredsn_nada_reserva() {
    use emissor_nfe::emissao::montagem::SEM_CREDITO_DO_SIMPLES;
    let c = cenario("emissao-0013-ca11").await;
    let f = nfe_db::produtos::FormularioProduto {
        csosn: Some("101".into()),
        ..formulario_produto()
    };
    cadastros::salvar_produto(&c.estado, c.empresa, Some(c.produto), f)
        .await
        .unwrap();
    recusada_sem_reservar(&c, &formulario(&c), SEM_CREDITO_DO_SIMPLES).await;

    let com_credito = nfe_db::empresas::FormularioEmpresa {
        credito_icms_simples: Some("1,25".into()),
        ..formulario_empresa()
    };
    emissor_nfe::servicos::empresas::salvar(&c.estado, Some(c.empresa), com_credito)
        .await
        .unwrap();
    let r = notas::preparar(&c.estado, c.empresa, formulario(&c)).await.unwrap();
    // Recém-informado: sem o aviso de conferir o percentual.
    assert!(r.avisos.is_empty(), "{:?}", r.avisos);
    let nota = emitir(&c, &SefazSimulada::com(vec![Ok(autorizado())])).await.unwrap();
    assert_eq!(nota.situacao, Situacao::Autorizada);
}

/// Spec 0013, CA17: no Simples, o produto com IBS/CBS 200 é recusado com a linha; com 410, a nota
/// sai.
#[tokio::test]
async fn ca17_simples_com_cst_200_recusado() {
    let c = cenario("emissao-0013-ca17").await;
    let produto = |cst: &str, class_trib: &str, reducao: Option<&str>| nfe_db::produtos::FormularioProduto {
        cst_ibs_cbs: Some(cst.into()),
        c_class_trib: Some(class_trib.into()),
        reducao_aliquota_ibs_cbs: reducao.map(Into::into),
        ..formulario_produto()
    };
    cadastros::salvar_produto(
        &c.estado,
        c.empresa,
        Some(c.produto),
        produto("200", "200003", Some("60")),
    )
    .await
    .unwrap();
    recusada_sem_reservar(
        &c,
        &formulario(&c),
        "linha 1: o produto 001 tem IBS/CBS com CST 200 (alíquota reduzida), que o app ainda não emite no Simples \
         Nacional",
    )
    .await;

    cadastros::salvar_produto(&c.estado, c.empresa, Some(c.produto), produto("410", "410001", None))
        .await
        .unwrap();
    let sefaz = SefazSimulada::com(vec![Ok(autorizado())]);
    let nota = emitir(&c, &sefaz).await.unwrap();
    assert_eq!(nota.situacao, Situacao::Autorizada);
    let lote = sefaz.pedido(0);
    assert!(lote.contains("<IBSCBS><CST>410</CST><cClassTrib>410001</cClassTrib></IBSCBS>"));
    assert!(lote.contains("<vBCIBSCBS>0.00</vBCIBSCBS>"));
}

/// Spec 0013, CA18: com CRT 2 ou 4, revisar, confirmar e reenviar são recusados com a mensagem de
/// R13, sem reservar.
#[tokio::test]
async fn ca18_crt_2_e_4_recusados() {
    use emissor_nfe::emissao::montagem::CRT_SEM_EMISSAO;
    let c = cenario("emissao-0013-ca18").await;
    let f = formulario(&c);
    let nota = rejeitada(&c, &f).await;
    for crt in [2, 4] {
        mudar_crt(&c, crt).await;
        recusada_sem_reservar(&c, &f, CRT_SEM_EMISSAO).await;
        reenvio_recusado(&c, &nota, &f, CRT_SEM_EMISSAO).await;
    }
}

/// Spec 0013, CA20: CRT 3 para consumidor final não contribuinte de MG é recusado nos três caminhos;
/// com contribuinte de MG, com destinatário de SP ou com CRT 1, a nota sai.
#[tokio::test]
async fn ca20_difal_recusado_no_crt3() {
    use emissor_nfe::emissao::montagem::SEM_DIFAL;
    let c = cenario("emissao-0013-ca20").await;
    let nao_contribuinte = destinatario_mg(&c, 9).await;
    let para = |destinatario_id: i64, consumidor_final: bool| FormularioEmissao {
        destinatario_id,
        consumidor_final,
        ..formulario(&c)
    };
    // Com CRT 1 a nota sai: o roteiro de homologação confere o cStat (R20).
    let mg = para(nao_contribuinte, true);
    let nota = rejeitada(&c, &mg).await;

    regime_normal(&c).await;
    recusada_sem_reservar(&c, &mg, SEM_DIFAL).await;
    reenvio_recusado(&c, &nota, &mg, SEM_DIFAL).await;

    let contribuinte = destinatario_mg(&c, 1).await;
    let r = notas::preparar(&c.estado, c.empresa, para(contribuinte, false))
        .await
        .unwrap();
    assert_eq!(r.valor_total_centavos, 10_000);
    assert!(
        notas::preparar(&c.estado, c.empresa, para(c.destinatario, true))
            .await
            .is_ok()
    );
}

/// Spec 0013, CA19 (Homologação): o Regime Normal sai com as regras de 2027 em 13/12/2026, com o
/// ICMS do produto e o regime regular do IBS/CBS.
#[tokio::test]
async fn regime_normal_em_homologacao_em_2026() {
    use chrono::{DateTime, Utc};
    let c = cenario("emissao-0013-ca19").await;
    regime_normal(&c).await;
    let agora = DateTime::parse_from_rfc3339("2026-12-13T10:00:00-03:00")
        .unwrap()
        .with_timezone(&Utc);
    notas::preparar_em(&c.estado, c.empresa, formulario(&c), agora)
        .await
        .unwrap();
    let sefaz = SefazSimulada::com(vec![Ok(autorizado())]);
    let nota = emitir(&c, &sefaz).await.unwrap();
    assert_eq!(nota.situacao, Situacao::Autorizada);
    let lote = sefaz.pedido(0);
    assert!(lote.contains("<CRT>3</CRT>"));
    assert!(lote.contains("<ICMS00><orig>0</orig><CST>00</CST><modBC>3</modBC><vBC>100.00</vBC>"));
    assert!(lote.contains("<gIBSCBS><vBC>82.00</vBC>"));
    assert!(!lote.contains("gTribSN") && !lote.contains("cAtivSN"));
}

/// Spec 0013, CA13 (montagem): o produto de 18% para MG sai com 12%, e o CFOP interestadual.
#[tokio::test]
async fn aliquota_interestadual_na_nota() {
    let c = cenario("emissao-0013-ca13").await;
    regime_normal(&c).await;
    let mg = destinatario_mg(&c, 1).await;
    let f = FormularioEmissao {
        destinatario_id: mg,
        consumidor_final: false,
        ..formulario(&c)
    };
    let sefaz = SefazSimulada::com(vec![Ok(autorizado())]);
    let nota = notas::confirmar(
        &c.estado,
        c.empresa,
        f,
        comum::esperado(1),
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap()
    .valor;
    assert_eq!(nota.situacao, Situacao::Autorizada);
    let lote = sefaz.pedido(0);
    assert!(lote.contains("<idDest>2</idDest>"));
    assert!(lote.contains("<CFOP>6102</CFOP>"));
    assert!(lote.contains("<pICMS>12.0000</pICMS><vICMS>12.00</vICMS>"));
}

/// O formulário do cenário para `destinatario_id`, com o CFOP `cfop` na linha. O destinatário do
/// cenário é não contribuinte (consumidor final); os outros, contribuintes.
fn com_cfop(c: &Cenario, destinatario_id: i64, cfop: Option<&str>) -> FormularioEmissao {
    let mut f = formulario(c);
    f.destinatario_id = destinatario_id;
    f.consumidor_final = destinatario_id == c.destinatario;
    f.itens[0].cfop = cfop.map(Into::into);
    f
}

/// Confirma `f` com a SEFAZ que autoriza e devolve o lote enviado.
async fn lote_autorizado(c: &Cenario, f: FormularioEmissao) -> String {
    let sefaz = SefazSimulada::com(vec![Ok(autorizado())]);
    let nota = notas::confirmar(
        &c.estado,
        c.empresa,
        f,
        comum::esperado(proximo(c).await),
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap()
    .valor;
    assert_eq!(nota.situacao, Situacao::Autorizada);
    sefaz.pedido(0)
}

/// Spec 0013, CA8: para MG, a linha sem CFOP sai com o interestadual do produto (6102) e `idDest`
/// 2; com 6108, sai 6108; com 5102, a linha é recusada sem reservar; para SP, 5102 e `idDest` 1.
#[tokio::test]
async fn ca8_cfop_pelo_destino() {
    let c = cenario("emissao-0013-ca8").await;
    let mg = destinatario_mg(&c, 1).await;

    let lote = lote_autorizado(&c, com_cfop(&c, mg, None)).await;
    assert!(lote.contains("<idDest>2</idDest>") && lote.contains("<CFOP>6102</CFOP>"));
    let lote = lote_autorizado(&c, com_cfop(&c, mg, Some("6108"))).await;
    assert!(lote.contains("<idDest>2</idDest>") && lote.contains("<CFOP>6108</CFOP>"));

    recusada_sem_reservar(&c, &com_cfop(&c, mg, Some("5102")), "linha 1: CFOP: começa com 6").await;
    let mut duas = com_cfop(&c, c.destinatario, Some("5102"));
    duas.itens.push(LinhaEmissao {
        cfop: Some("6102".into()),
        ..linha(produtos_extras(&c, 1).await[0], "1", "1,00")
    });
    recusada_sem_reservar(&c, &duas, "linha 2: CFOP: começa com 5").await;

    let lote = lote_autorizado(&c, com_cfop(&c, c.destinatario, Some("5102"))).await;
    assert!(lote.contains("<idDest>1</idDest>") && lote.contains("<CFOP>5102</CFOP>"));
}

/// Spec 0013, CA23: a rejeitada com o CFOP da linha trocado é reenviada com o CFOP guardado, mesmo
/// com o produto mudado depois.
#[tokio::test]
async fn ca23_reenvio_com_o_cfop_guardado() {
    let c = cenario("emissao-0013-ca23").await;
    let mg = destinatario_mg(&c, 1).await;
    let nota = rejeitada(&c, &com_cfop(&c, mg, Some("6108"))).await;
    let guardado = notas::detalhe(&c.estado, nota.id).await.unwrap().formulario.unwrap();
    assert_eq!(guardado.itens[0].cfop.as_deref(), Some("6108"));

    let mudado = nfe_db::produtos::FormularioProduto {
        cfop_interestadual: Some("6949".into()),
        ..formulario_produto()
    };
    cadastros::salvar_produto(&c.estado, c.empresa, Some(c.produto), mudado)
        .await
        .unwrap();
    let sefaz = SefazSimulada::com(vec![Ok(autorizado())]);
    let reenviada = notas::reenviar(
        &c.estado,
        c.empresa,
        nota.id,
        guardado,
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap()
    .valor;
    assert_eq!(reenviada.situacao, Situacao::Autorizada);
    assert!(sefaz.pedido(0).contains("<CFOP>6108</CFOP>"));
}

/// Spec 0013, CA21: a revisão do Regime Normal mostra o CFOP, o CST e o ICMS do item, e a base e o
/// ICMS totais, sem o texto fixo do CSOSN 102.
#[tokio::test]
async fn ca21_revisao_do_regime_normal() {
    let c = cenario("emissao-0013-ca21").await;
    regime_normal(&c).await;
    let r = notas::preparar(&c.estado, c.empresa, formulario(&c)).await.unwrap();
    let item = &r.itens[0];
    assert_eq!((item.cfop.as_str(), item.situacao.as_str()), ("5102", "CST 00"));
    assert_eq!(item.icms, ["base R$ 100,00", "ICMS 18%: R$ 18,00"]);
    assert_eq!((r.icms_base_centavos, r.icms_centavos), (10_000, 1_800));
    assert_eq!(r.tributos[0], "ICMS: base R$ 100,00; valor R$ 18,00");
    assert!(
        !r.tributos.iter().any(|t| t.contains("CSOSN 102") || t.contains("CFOP")),
        "{:?}",
        r.tributos
    );

    // No Simples, o item mostra o CSOSN e não tem ICMS próprio.
    mudar_crt(&c, 1).await;
    let r = notas::preparar(&c.estado, c.empresa, formulario(&c)).await.unwrap();
    assert_eq!(r.itens[0].situacao, "CSOSN 102");
    assert!(r.itens[0].icms.is_empty());
    assert_eq!(
        (r.icms_base_centavos, r.icms_centavos, r.credito_sn_centavos),
        (0, 0, 0)
    );
}

/// Spec 0013, R5 (revisão): o produto de CST 40 que perdeu o `cBenef` numa edição com CRT 1 é
/// recusado na emissão do CRT 3, sem reservar.
#[tokio::test]
async fn cbenef_apagado_com_outro_crt_recusado() {
    let c = cenario("emissao-0013-cbenef").await;
    mudar_crt(&c, 3).await;
    let cst40 = |c_benef: Option<&str>| nfe_db::produtos::FormularioProduto {
        cst_icms: Some("40".into()),
        c_benef: c_benef.map(Into::into),
        ..formulario_produto()
    };
    cadastros::salvar_produto(&c.estado, c.empresa, Some(c.produto), cst40(Some("SEM CBENEF")))
        .await
        .unwrap();
    assert!(notas::preparar(&c.estado, c.empresa, formulario(&c)).await.is_ok());

    // Com CRT 1 o cBenef é opcional: a edição o apaga.
    mudar_crt(&c, 1).await;
    cadastros::salvar_produto(&c.estado, c.empresa, Some(c.produto), cst40(None))
        .await
        .unwrap();
    mudar_crt(&c, 3).await;
    recusada_sem_reservar(
        &c,
        &formulario(&c),
        "linha 1: complete a tributação do produto 001 no cadastro",
    )
    .await;
}

/// Spec 0013, R21 (revisão): o item com base do IBS/CBS zerada pelo ICMS de 100% não é contado
/// como imune; só o de CST 410.
#[tokio::test]
async fn imune_so_pelo_cst_410() {
    let c = cenario("emissao-0013-imune").await;
    mudar_crt(&c, 3).await;
    let f = nfe_db::produtos::FormularioProduto {
        cst_icms: Some("00".into()),
        aliquota_icms: Some("100".into()),
        ..formulario_produto()
    };
    cadastros::salvar_produto(&c.estado, c.empresa, Some(c.produto), f)
        .await
        .unwrap();
    let r = notas::preparar(&c.estado, c.empresa, formulario(&c)).await.unwrap();
    assert_eq!(r.icms_centavos, 10_000);
    assert!(!r.tributos.iter().any(|t| t.contains("410")), "{:?}", r.tributos);
}

/// O formulário do cenário com as informações complementares.
fn com_informacoes(c: &Cenario, texto: &str) -> FormularioEmissao {
    FormularioEmissao {
        informacoes_complementares: texto.into(),
        ..formulario(c)
    }
}

/// O `infCpl` do lote enviado, sem as tags.
fn inf_cpl(lote: &str) -> &str {
    let inicio = lote.find("<infCpl>").unwrap() + "<infCpl>".len();
    &lote[inicio..lote.find("</infCpl>").unwrap()]
}

/// Spec 0014, CA6: o texto normalizado de 4.501 caracteres é recusado em revisar, em confirmar e no
/// reenvio, com o tamanho, e a numeração não anda; o de 4.500 com acentos é montado.
#[tokio::test]
async fn ca6_informacoes_longas_recusadas_sem_reservar() {
    let c = cenario("emissao-0014-ca6").await;
    let limite = format!("{}Ação5", "Ação ".repeat(899));
    let longo = com_informacoes(&c, &format!("{limite}x"));
    let mensagem = "informacoesComplementares: o texto tem 4.501 caracteres; o limite é 4.500";
    recusada_sem_reservar(&c, &longo, mensagem).await;
    // R3: o reenvio da rejeitada também recusa, sem tentativa nova nem número reservado.
    let nota = rejeitada(&c, &com_informacoes(&c, "Pedido 1")).await;
    reenvio_recusado(&c, &nota, &longo, mensagem).await;
    // As quebras das pontas saem antes de contar.
    let r = notas::preparar(&c.estado, c.empresa, com_informacoes(&c, &format!("\r\n{limite}\n")))
        .await
        .unwrap();
    assert!(r.informacoes_complementares.unwrap().ends_with(&format!("; {limite}")));
}

/// Spec 0014, CA7: aspas curvas e euro são recusados com o caractere, sem reservar número.
#[tokio::test]
async fn ca7_informacoes_com_caractere_fora_do_leiaute() {
    let c = cenario("emissao-0014-ca7").await;
    for (texto, caractere) in [("Produto \u{201C}premium\u{201D}", "\u{201C}"), ("Frete 10 €", "€")] {
        recusada_sem_reservar(
            &c,
            &com_informacoes(&c, texto),
            &format!(
                "informacoesComplementares: o caractere \"{caractere}\" não é aceito pela NF-e; troque-o e revise de novo"
            ),
        )
        .await;
    }
}

/// Spec 0014, CA10 e CA1: a revisão devolve o `infCpl` igual ao do XML enviado; no Regime Normal sem
/// texto, a revisão não tem `infCpl` e o XML não tem `infAdic`.
#[tokio::test]
async fn ca10_revisao_com_o_inf_cpl_do_xml() {
    let c = cenario("emissao-0014-ca10").await;
    let f = com_informacoes(&c, "Pedido 123\r\nEntrega & frete <CIF>");
    let r = notas::preparar(&c.estado, c.empresa, f.clone()).await.unwrap();
    let esperado = format!(
        "{}; Pedido 123 Entrega & frete <CIF>",
        nfe_xml::nfe::MENCAO_SIMPLES_NACIONAL
    );
    assert_eq!(r.informacoes_complementares.as_deref(), Some(esperado.as_str()));
    let lote = lote_autorizado(&c, f).await;
    assert_eq!(
        inf_cpl(&lote),
        esperado.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
    );

    regime_normal(&c).await;
    let r = notas::preparar(&c.estado, c.empresa, formulario(&c)).await.unwrap();
    assert_eq!(r.informacoes_complementares, None);
    assert!(!lote_autorizado(&c, formulario(&c)).await.contains("<infAdic>"));
    // CA3: CRT 3 com texto, só o texto.
    let r = notas::preparar(&c.estado, c.empresa, com_informacoes(&c, "Contrato 7"))
        .await
        .unwrap();
    assert_eq!(r.informacoes_complementares.as_deref(), Some("Contrato 7"));
}

/// Spec 0014, CA9 e R6: a rejeitada guarda o texto no formulário, e o reenvio sai com o texto do
/// formulário enviado.
#[tokio::test]
async fn ca9_reenvio_com_o_texto_do_formulario() {
    let c = cenario("emissao-0014-ca9").await;
    let nota = rejeitada(&c, &com_informacoes(&c, "Pedido 1")).await;
    let mut guardado = notas::detalhe(&c.estado, nota.id).await.unwrap().formulario.unwrap();
    assert_eq!(guardado.informacoes_complementares, "Pedido 1");
    guardado.informacoes_complementares = "Pedido 2".into();
    let sefaz = SefazSimulada::com(vec![Ok(autorizado())]);
    let reenviada = notas::reenviar(
        &c.estado,
        c.empresa,
        nota.id,
        guardado,
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap()
    .valor;
    assert_eq!(reenviada.situacao, Situacao::Autorizada);
    let lote = sefaz.pedido(0);
    assert!(inf_cpl(&lote).ends_with("; Pedido 2"), "{lote}");
    assert!(!lote.contains("Pedido 1"));
}

/// Spec 0014, CA11 e R7: depois de uma rejeitada e de uma autorizada com texto, nenhum registro da
/// auditoria leva o texto.
#[tokio::test]
async fn ca11_auditoria_sem_o_texto() {
    let c = cenario("emissao-0014-ca11").await;
    let texto = "Conta 12345-6 agencia 0001 segredo do cliente";
    rejeitada(&c, &com_informacoes(&c, texto)).await;
    lote_autorizado(&c, com_informacoes(&c, texto)).await;
    let auditoria = c.estado.sessao().unwrap().banco.clone().auditoria(100).await.unwrap();
    assert!(auditoria.iter().any(|(_, acao, _, _)| acao == "nfe_enviada"));
    for (_, acao, _, detalhe) in &auditoria {
        assert!(!acao.contains("12345") && !detalhe.as_deref().unwrap_or("").contains("12345"));
    }
}

/// Liga ou desliga a dispensa do Simples (spec 0015) com o IBS do Simples em 0,6% (diferente do
/// cenário, para gravar `momento` como a data da mudança), ou sem as alíquotas.
async fn dispensa(c: &Cenario, ligada: bool, com_aliquotas: bool, momento: &str) {
    use chrono::{DateTime, Utc};
    let f = nfe_db::empresas::FormularioEmpresa {
        dispensa_ibs_cbs_simples: ligada,
        ..formulario_empresa()
    };
    let f = if com_aliquotas {
        nfe_db::empresas::FormularioEmpresa {
            aliquota_ibs_simples: Some("0,6".into()),
            ..f
        }
    } else {
        nfe_db::empresas::FormularioEmpresa {
            aliquota_ibs_simples: None,
            aliquota_cbs_simples: None,
            ..f
        }
    };
    let nova = nfe_db::empresas::NovaEmpresa::de_formulario(f).unwrap();
    let momento = DateTime::parse_from_rfc3339(momento).unwrap().with_timezone(&Utc);
    let banco = c.estado.sessao().unwrap().banco.clone();
    banco.atualizar_empresa_em(c.empresa, &nova, momento).await.unwrap();
}

/// 15/12/2026, na dispensa do Simples no app (spec 0015).
const EM_DEZEMBRO: &str = "2026-12-15T13:00:00Z";

fn em(texto: &str) -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::parse_from_rfc3339(texto)
        .unwrap()
        .with_timezone(&chrono::Utc)
}

/// Revisa e confirma em Homologação no instante dado; devolve a revisão e o lote enviado.
async fn emitir_em(c: &Cenario, momento: &str) -> (emissor_nfe::emissao::montagem::Revisao, String) {
    let r = notas::preparar_em(&c.estado, c.empresa, formulario(c), em(momento))
        .await
        .unwrap();
    let sefaz = SefazSimulada::com(vec![Ok(autorizado())]);
    let nota = notas::confirmar_em(
        &c.estado,
        c.empresa,
        formulario(c),
        comum::esperado(r.numero),
        em(momento),
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap()
    .valor;
    assert_eq!(nota.situacao, Situacao::Autorizada);
    (r, sefaz.pedido(0))
}

/// Spec 0015, CA3 e CA7: em Homologação, em 15/12/2026, com a opção ligada a nota sai sem o
/// grupo e a revisão diz que o IBS/CBS não foi informado, sem o aviso de alíquota antiga; com a
/// opção desligada, sai com o `gTribSN` e o aviso, como antes.
#[tokio::test]
async fn ca3_dispensa_em_homologacao() {
    use emissor_nfe::emissao::montagem::IBS_CBS_NAO_INFORMADO;
    let c = cenario("emissao-0015-ca3").await;
    // Alíquotas de novembro: numa nota de dezembro com o grupo, a revisão avisa.
    dispensa(&c, true, true, "2026-11-10T12:00:00Z").await;

    let (r, lote) = emitir_em(&c, EM_DEZEMBRO).await;
    assert!(
        r.tributos.contains(&IBS_CBS_NAO_INFORMADO.to_owned()),
        "{:?}",
        r.tributos
    );
    assert!(
        !r.tributos
            .iter()
            .any(|t| t.starts_with("IBS no") || t.starts_with("CBS")),
        "{:?}",
        r.tributos
    );
    assert!(r.avisos.is_empty(), "{:?}", r.avisos);
    assert!(!r.ibs_cbs_informado);
    assert_eq!((r.ibs_centavos, r.cbs_centavos), (0, 0));
    assert!(!lote.contains("IBSCBS") && !lote.contains("cAtivSN") && !lote.contains("gTribSN"));
    assert!(lote.contains("<CRT>1</CRT>") && lote.contains("<tpAmb>2</tpAmb>"));

    dispensa(&c, false, true, "2026-11-10T12:00:00Z").await;
    let (r, lote) = emitir_em(&c, EM_DEZEMBRO).await;
    assert!(r.ibs_cbs_informado);
    assert!(
        r.tributos.contains(&"CBS no Simples (3,25%): R$ 3,25".to_owned()),
        "{:?}",
        r.tributos
    );
    assert_eq!(r.avisos.len(), 1, "{:?}", r.avisos);
    assert!(lote.contains("<gTribSN>") && lote.contains("<cAtivSN>01</cAtivSN>"));
}

/// Spec 0015, CA6: com a opção ligada, o emitente sem as alíquotas efetivas e o produto de CST 200
/// emitem; com a opção desligada, a nota é recusada como antes.
#[tokio::test]
async fn ca6_dispensa_sem_aliquotas_e_com_cst_200() {
    use emissor_nfe::emissao::montagem::SEM_ALIQUOTAS_DO_SIMPLES;
    let c = cenario("emissao-0015-ca6").await;
    dispensa(&c, true, false, EM_DEZEMBRO).await;
    let cst_200 = nfe_db::produtos::FormularioProduto {
        cst_ibs_cbs: Some("200".into()),
        c_class_trib: Some("200003".into()),
        reducao_aliquota_ibs_cbs: Some("60".into()),
        ..formulario_produto()
    };
    cadastros::salvar_produto(&c.estado, c.empresa, Some(c.produto), cst_200)
        .await
        .unwrap();
    let (_, lote) = emitir_em(&c, EM_DEZEMBRO).await;
    assert!(!lote.contains("IBSCBS") && !lote.contains("200003"));

    dispensa(&c, false, false, EM_DEZEMBRO).await;
    let erro = notas::preparar_em(&c.estado, c.empresa, formulario(&c), em(EM_DEZEMBRO))
        .await
        .unwrap_err();
    assert_eq!(
        erro,
        "linha 1: o produto 001 tem IBS/CBS com CST 200 (alíquota reduzida), que o app ainda não emite no Simples \
         Nacional"
    );
    cadastros::salvar_produto(&c.estado, c.empresa, Some(c.produto), formulario_produto())
        .await
        .unwrap();
    let erro = notas::preparar_em(&c.estado, c.empresa, formulario(&c), em(EM_DEZEMBRO))
        .await
        .unwrap_err();
    assert_eq!(erro, SEM_ALIQUOTAS_DO_SIMPLES);
}

/// O formulário do cenário com duas linhas (o produto do cenário e um extra) e estes textos.
async fn com_textos(c: &Cenario, primeiro: &str, segundo: &str) -> FormularioEmissao {
    let extra = produtos_extras(c, 1).await[0];
    FormularioEmissao {
        itens: vec![
            LinhaEmissao {
                informacoes_adicionais: primeiro.into(),
                ..linha(c.produto, "2", "50,00")
            },
            LinhaEmissao {
                informacoes_adicionais: segundo.into(),
                ..linha(extra, "1", "1,00")
            },
        ],
        ..formulario(c)
    }
}

/// Os `infAdProd` do lote, um por `det`, sem as tags (`None` no item sem a tag).
fn inf_ad_prod(lote: &str) -> Vec<Option<String>> {
    lote.split("<det nItem=")
        .skip(1)
        .map(|det| {
            let det = &det[..det.find("</det>").unwrap()];
            let inicio = det.find("<infAdProd>")? + "<infAdProd>".len();
            Some(det[inicio..det.find("</infAdProd>").unwrap()].to_owned())
        })
        .collect()
}

/// Spec 0018, CA4: o texto da linha é normalizado na montagem; só espaços e quebras dão linha sem
/// texto.
#[tokio::test]
async fn ca4_texto_da_linha_normalizado() {
    let c = cenario("emissao-0018-ca4").await;
    let f = com_textos(&c, "  Placa\r\nABC\t1234  ", " \n \t ").await;
    let r = notas::preparar(&c.estado, c.empresa, f.clone()).await.unwrap();
    let textos: Vec<_> = r.itens.iter().map(|it| it.informacoes_adicionais.clone()).collect();
    assert_eq!(textos, [Some("Placa ABC 1234".to_owned()), None]);
    let lote = lote_autorizado(&c, f).await;
    assert_eq!(inf_ad_prod(&lote), [Some("Placa ABC 1234".to_owned()), None]);
}

/// Spec 0018, CA5: o texto normalizado de 501 caracteres na linha 2 é recusado em revisar, em
/// confirmar e no reenvio, com a linha e o tamanho, e a numeração não anda; o de 500 com acentos é
/// montado.
#[tokio::test]
async fn ca5_inf_ad_prod_longo_na_linha_2_sem_reservar() {
    let c = cenario("emissao-0018-ca5").await;
    let limite = format!("{}Placa", "Ação ".repeat(99));
    let longo = com_textos(&c, "Placa 1", &format!("{limite}x")).await;
    let mensagem = "linha 2: informações adicionais: o texto tem 501 caracteres; o limite é 500";
    recusada_sem_reservar(&c, &longo, mensagem).await;
    let nota = rejeitada(&c, &formulario(&c)).await;
    reenvio_recusado(&c, &nota, &longo, mensagem).await;
    let f = FormularioEmissao {
        itens: longo
            .itens
            .iter()
            .map(|l| LinhaEmissao {
                informacoes_adicionais: format!("\r\n{limite} "),
                ..l.clone()
            })
            .collect(),
        ..longo.clone()
    };
    let r = notas::preparar(&c.estado, c.empresa, f).await.unwrap();
    assert_eq!(r.itens[1].informacoes_adicionais.as_deref(), Some(limite.as_str()));
}

/// Spec 0018, CA6: aspas curvas e euro são recusados com a linha e o caractere, sem reservar
/// número.
#[tokio::test]
async fn ca6_inf_ad_prod_com_caractere_fora_do_leiaute() {
    let c = cenario("emissao-0018-ca6").await;
    let base = com_textos(&c, "", "").await;
    for (texto, caractere) in [("Placa \u{201C}ABC\u{201D}", "\u{201C}"), ("Frete 10 €", "€")] {
        let mut f = base.clone();
        f.itens[0].informacoes_adicionais = texto.into();
        recusada_sem_reservar(
            &c,
            &f,
            &format!(
                "linha 1: informações adicionais: o caractere \"{caractere}\" não é aceito pela NF-e; troque-o e \
                 revise de novo"
            ),
        )
        .await;
    }
}

/// Spec 0018, CA8, R2 e R9: a rejeitada guarda o texto de cada linha no formulário, e o reenvio sai
/// com o texto do formulário, mesmo com o cadastro do produto mudado depois.
#[tokio::test]
async fn ca8_reenvio_com_o_texto_do_formulario() {
    let c = cenario("emissao-0018-ca8").await;
    let nota = rejeitada(&c, &com_textos(&c, "VEICULO PLACA CNR 2E38", "").await).await;
    cadastros::salvar_produto(
        &c.estado,
        c.empresa,
        Some(c.produto),
        nfe_db::produtos::FormularioProduto {
            informacoes_adicionais: Some("Texto novo do cadastro".into()),
            ..formulario_produto()
        },
    )
    .await
    .unwrap();
    let guardado = notas::detalhe(&c.estado, nota.id).await.unwrap().formulario.unwrap();
    let textos: Vec<_> = guardado
        .itens
        .iter()
        .map(|l| l.informacoes_adicionais.as_str())
        .collect();
    assert_eq!(textos, ["VEICULO PLACA CNR 2E38", ""]);
    let sefaz = SefazSimulada::com(vec![Ok(autorizado())]);
    let reenviada = notas::reenviar(
        &c.estado,
        c.empresa,
        nota.id,
        guardado,
        &ValidadorAceita,
        sefaz.cliente(),
    )
    .await
    .unwrap()
    .valor;
    assert_eq!(reenviada.situacao, Situacao::Autorizada);
    let lote = sefaz.pedido(0);
    assert_eq!(inf_ad_prod(&lote), [Some("VEICULO PLACA CNR 2E38".to_owned()), None]);
    assert!(!lote.contains("Texto novo do cadastro"));
}

/// Spec 0018, CA9 e CA1: a revisão devolve, em cada item, o texto igual ao `infAdProd` do XML
/// enviado; o item sem texto vem sem ele e o XML não tem a tag.
#[tokio::test]
async fn ca9_revisao_com_o_inf_ad_prod_do_xml() {
    let c = cenario("emissao-0018-ca9").await;
    let f = com_textos(&c, "Placa & frete <CIF>", "").await;
    let r = notas::preparar(&c.estado, c.empresa, f.clone()).await.unwrap();
    assert_eq!(
        r.itens[0].informacoes_adicionais.as_deref(),
        Some("Placa & frete <CIF>")
    );
    assert_eq!(r.itens[1].informacoes_adicionais, None);
    let lote = lote_autorizado(&c, f).await;
    assert_eq!(
        inf_ad_prod(&lote),
        [Some("Placa &amp; frete &lt;CIF&gt;".to_owned()), None]
    );
    // Sem texto em nenhuma linha, nenhum item tem a tag.
    assert!(!lote_autorizado(&c, formulario(&c)).await.contains("infAdProd"));
}

/// Spec 0018, CA11 e R10: depois de uma rejeitada e de uma autorizada com texto nos itens, nenhum
/// registro da auditoria leva o texto.
#[tokio::test]
async fn ca11_auditoria_sem_o_texto_dos_itens() {
    let c = cenario("emissao-0018-ca11").await;
    let f = com_textos(&c, "Placa XYZ9K87 do cliente", "Pedido 98765").await;
    rejeitada(&c, &f).await;
    lote_autorizado(&c, f).await;
    let auditoria = c.estado.sessao().unwrap().banco.clone().auditoria(100).await.unwrap();
    assert!(auditoria.iter().any(|(_, acao, _, _)| acao == "nfe_enviada"));
    for (_, acao, _, detalhe) in &auditoria {
        for segredo in ["XYZ9K87", "98765"] {
            assert!(!acao.contains(segredo) && !detalhe.as_deref().unwrap_or("").contains(segredo));
        }
    }
}
