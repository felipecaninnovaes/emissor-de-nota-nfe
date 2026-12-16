//! Notas no app: "Copiar" no detalhe e busca por termo e mês (spec 0016, R1, R2, R7 e R8; CA1 a
//! CA3 e CA5 a CA9). As notas entram direto pelo banco, com a data de emissão escolhida.

mod comum;

use comum::*;
use emissor_nfe::emissao::montagem::FormularioEmissao;
use emissor_nfe::servicos::{cofre, empresas, notas};
use nfe_db::Banco;
use nfe_db::empresas::Ambiente;
use nfe_db::notas::{DadosTentativa, Desfecho};
use nfe_db::numeracao::Numeracao;

/// Chave de teste de 44 dígitos que termina com `n`.
fn chave(n: u32) -> String {
    format!("352612112223330001815500100000{n:014}")
}

fn autorizada(chave: &str) -> Desfecho {
    Desfecho::Autorizada {
        chave: chave.into(),
        protocolo: "135260000000001".into(),
        c_stat: 100,
        x_motivo: "Autorizado o uso da NF-e".into(),
        proc_nfe: "<nfeProc/>".into(),
    }
}

fn rejeitada(reenviavel: bool) -> Desfecho {
    Desfecho::Rejeitada {
        c_stat: Some(225),
        x_motivo: "Rejeição: Falha no Schema XML".into(),
        reenviavel,
        falha: None,
    }
}

/// O que a nota grava, além do desfecho.
struct Gravacao<'a> {
    nome: &'a str,
    chave: String,
    emitida_em: &'a str,
    formulario: String,
}

impl Gravacao<'_> {
    fn nova(nome: &str, chave: String) -> Gravacao<'_> {
        Gravacao {
            nome,
            chave,
            emitida_em: "2026-12-04T10:00:00-03:00",
            formulario: "{}".into(),
        }
    }
}

/// Reserva o próximo número do emitente no ambiente e registra o desfecho (sem desfecho, a nota
/// fica "enviando"). Devolve o id da nota.
async fn gravar(banco: &Banco, empresa: i64, ambiente: Ambiente, g: &Gravacao<'_>, desfecho: Option<Desfecho>) -> i64 {
    let n = banco.numeracao(empresa, ambiente).await.unwrap();
    let (nota_id, tentativa) = banco
        .reservar_numero(
            empresa,
            ambiente,
            n.serie,
            n.proximo_numero,
            &DadosTentativa {
                chave: &g.chave,
                nfe_assinada: "<NFe/>",
                destinatario_nome: g.nome,
                valor_total_centavos: 10_000,
                emitida_em: g.emitida_em,
                formulario: &g.formulario,
            },
        )
        .await
        .unwrap();
    if let Some(d) = desfecho {
        banco
            .registrar_desfecho(nota_id, tentativa, &[], &d, "nfe_enviada")
            .await
            .unwrap();
    }
    nota_id
}

fn formulario_completo(c: &Cenario, outro_produto: i64) -> FormularioEmissao {
    let mut segunda = linha(outro_produto, "3,5", "12,3456");
    segunda.cfop = Some("5405".into());
    let mut primeira = linha(c.produto, "2", "50,00");
    primeira.cfop = Some("5102".into());
    FormularioEmissao {
        destinatario_id: c.destinatario,
        itens: vec![primeira, segunda],
        natureza_operacao: "Venda de mercadoria".into(),
        forma_pagamento: "03".into(),
        consumidor_final: false,
        informacoes_complementares: "Pedido 123, entrega na portaria".into(),
    }
}

fn numeros(lista: &[nfe_db::notas::Nota]) -> Vec<u32> {
    lista.iter().map(|n| n.numero).collect()
}

/// CA1: "Copiar" na autorizada, cancelada, denegada e rejeitada sem reenvio; não na rejeitada com
/// reenvio, na incerta, na enviando nem com o formulário ilegível.
#[tokio::test]
async fn ca1_pode_copiar_por_situacao() {
    let c = cenario("notas-ca1").await;
    let banco = c.estado.sessao().unwrap().banco;
    let json = serde_json::to_string(&formulario_completo(&c, c.produto)).unwrap();
    let h = Ambiente::Homologacao;
    let mut casos = Vec::new();
    let com = |i: u32| Gravacao {
        formulario: json.clone(),
        ..Gravacao::nova("Cliente", chave(i))
    };

    let id = gravar(&banco, c.empresa, h, &com(1), Some(autorizada(&chave(1)))).await;
    casos.push(("autorizada", id, true));

    let id = gravar(&banco, c.empresa, h, &com(2), Some(autorizada(&chave(2)))).await;
    let pedido = banco
        .registrar_pedido_cancelamento(id, "Venda desfeita pelo cliente", "<evento/>")
        .await
        .unwrap();
    banco
        .registrar_desfecho_cancelamento(
            pedido,
            &[],
            &nfe_db::cancelamentos::DesfechoCancelamento::Registrado {
                c_stat: 135,
                x_motivo: "Evento registrado".into(),
                n_prot: "135260000000002".into(),
                dh_reg_evento: None,
                proc_evento: "<procEventoNFe/>".into(),
            },
            "nfe_cancelada",
        )
        .await
        .unwrap();
    casos.push(("cancelada", id, true));

    let denegada = Desfecho::Denegada {
        chave: chave(3),
        protocolo: "135260000000003".into(),
        c_stat: 302,
        x_motivo: "Uso Denegado".into(),
        proc_nfe: "<nfeProc/>".into(),
    };
    let id = gravar(&banco, c.empresa, h, &com(3), Some(denegada)).await;
    casos.push(("denegada", id, true));

    let id = gravar(&banco, c.empresa, h, &com(4), Some(rejeitada(false))).await;
    casos.push(("rejeitada sem reenvio", id, true));

    let id = gravar(&banco, c.empresa, h, &com(5), Some(rejeitada(true))).await;
    casos.push(("rejeitada com reenvio", id, false));

    let ilegivel = Gravacao {
        formulario: "{\"destinatario\":".into(),
        ..Gravacao::nova("Cliente", chave(6))
    };
    let id = gravar(&banco, c.empresa, h, &ilegivel, Some(autorizada(&chave(6)))).await;
    casos.push(("autorizada com formulário ilegível", id, false));

    // Por último: a enviando impede outra reserva. A incerta tem o próprio teste.
    let id = gravar(&banco, c.empresa, h, &com(7), None).await;
    casos.push(("enviando", id, false));

    for (nome, id, esperado) in casos {
        let d = notas::detalhe(&c.estado, id).await.unwrap();
        assert_eq!(d.pode_copiar, esperado, "{nome}");
    }
    cofre::bloquear(&c.estado).await.unwrap();
}

/// CA1 (incerta): enquanto incerta, a nota não oferece "Copiar".
#[tokio::test]
async fn ca1_incerta_nao_copia() {
    let c = cenario("notas-ca1-incerta").await;
    let banco = c.estado.sessao().unwrap().banco;
    let g = Gravacao {
        formulario: serde_json::to_string(&formulario_completo(&c, c.produto)).unwrap(),
        ..Gravacao::nova("Cliente", chave(1))
    };
    let incerta = Desfecho::Incerta {
        c_stat: None,
        x_motivo: "sem resposta".into(),
        falha: Some("timeout".into()),
    };
    let id = gravar(&banco, c.empresa, Ambiente::Homologacao, &g, Some(incerta)).await;
    assert!(!notas::detalhe(&c.estado, id).await.unwrap().pode_copiar);
    cofre::bloquear(&c.estado).await.unwrap();
}

/// CA2: o detalhe devolve exatamente o formulário guardado, com as duas linhas, natureza,
/// pagamento, consumidor final e informações complementares.
#[tokio::test]
async fn ca2_formulario_da_copia() {
    let c = cenario("notas-ca2").await;
    let banco = c.estado.sessao().unwrap().banco;
    let outro = produtos_extras(&c, 1).await[0];
    let formulario = formulario_completo(&c, outro);
    let g = Gravacao {
        formulario: serde_json::to_string(&formulario).unwrap(),
        ..Gravacao::nova("Cliente", chave(1))
    };
    let id = gravar(
        &banco,
        c.empresa,
        Ambiente::Homologacao,
        &g,
        Some(autorizada(&chave(1))),
    )
    .await;
    let d = notas::detalhe(&c.estado, id).await.unwrap();
    assert!(d.pode_copiar);
    assert_eq!(d.formulario, Some(formulario));
    cofre::bloquear(&c.estado).await.unwrap();
}

/// CA3: formulário de antes das specs 0013 e 0014 (sem CFOP nas linhas e sem informações
/// complementares) vem com o CFOP ausente e o texto vazio, sem erro.
#[tokio::test]
async fn ca3_formulario_antigo() {
    let c = cenario("notas-ca3").await;
    let banco = c.estado.sessao().unwrap().banco;
    let antigo = format!(
        r#"{{"destinatarioId":{},"itens":[{{"produtoId":{},"quantidade":"2","precoUnitario":"50,00"}}],"naturezaOperacao":"Venda","formaPagamento":"17","consumidorFinal":true}}"#,
        c.destinatario, c.produto
    );
    let g = Gravacao {
        formulario: antigo,
        ..Gravacao::nova("Cliente", chave(1))
    };
    let id = gravar(
        &banco,
        c.empresa,
        Ambiente::Homologacao,
        &g,
        Some(autorizada(&chave(1))),
    )
    .await;
    let d = notas::detalhe(&c.estado, id).await.unwrap();
    assert!(d.pode_copiar);
    let f = d.formulario.unwrap();
    assert_eq!(f.itens.len(), 1);
    assert_eq!(f.itens[0].cfop, None);
    assert_eq!(f.informacoes_complementares, "");
    // Na tela, o CFOP ausente não vai no JSON: a linha cai no CFOP do produto.
    let json = serde_json::to_value(&f).unwrap();
    assert!(json["itens"][0].get("cfop").is_none());
    assert_eq!(json["informacoesComplementares"], "");
    cofre::bloquear(&c.estado).await.unwrap();
}

/// CA5: nome sem acento e sem diferenciar maiúsculas, número exato (zeros à esquerda ignorados) e
/// chave, também com espaços a cada 4 dígitos; termo vazio devolve todas.
#[tokio::test]
async fn ca5_busca_por_nome_numero_e_chave() {
    let c = cenario("notas-ca5").await;
    let banco = c.estado.sessao().unwrap().banco;
    let h = Ambiente::Homologacao;
    // Numeração a partir de 12: a do José é a 12, a da Maria, a 120.
    banco
        .alterar_numeracao(
            c.empresa,
            h,
            Numeracao {
                serie: 1,
                proximo_numero: 12,
            },
        )
        .await
        .unwrap();
    let k1 = chave(12);
    let jose = gravar(
        &banco,
        c.empresa,
        h,
        &Gravacao::nova("José Ávila ME", k1.clone()),
        Some(autorizada(&k1)),
    )
    .await;
    banco
        .alterar_numeracao(
            c.empresa,
            h,
            Numeracao {
                serie: 1,
                proximo_numero: 120,
            },
        )
        .await
        .unwrap();
    let k2 = chave(120);
    let maria = gravar(
        &banco,
        c.empresa,
        h,
        &Gravacao::nova("Maria Souza", k2.clone()),
        Some(autorizada(&k2)),
    )
    .await;
    let ids = |lista: Vec<nfe_db::notas::Nota>| lista.iter().map(|n| n.id).collect::<Vec<_>>();
    let espacada: String = k1
        .as_bytes()
        .chunks(4)
        .map(|c| std::str::from_utf8(c).unwrap())
        .collect::<Vec<_>>()
        .join(" ");
    for (termo, esperado) in [
        ("avila", vec![jose]),
        ("ÁVILA", vec![jose]),
        ("souza", vec![maria]),
        ("12", vec![jose]),
        ("012", vec![jose]),
        ("120", vec![maria]),
        (k1.as_str(), vec![jose]),
        (espacada.as_str(), vec![jose]),
        ("", vec![maria, jose]),
    ] {
        let achadas = notas::buscar(&c.estado, c.empresa, Some(h), termo, None).await.unwrap();
        assert_eq!(ids(achadas), esperado, "{termo:?}");
    }
    cofre::bloquear(&c.estado).await.unwrap();
}

/// CA6: a chave da primeira tentativa de uma rejeitada reenviada ainda acha a nota.
#[tokio::test]
async fn ca6_chave_de_tentativa_anterior() {
    let c = cenario("notas-ca6").await;
    let banco = c.estado.sessao().unwrap().banco;
    let h = Ambiente::Homologacao;
    let primeira = chave(1);
    let id = gravar(
        &banco,
        c.empresa,
        h,
        &Gravacao::nova("Cliente", primeira.clone()),
        Some(rejeitada(true)),
    )
    .await;
    let segunda = chave(2);
    let tentativa = banco
        .nova_tentativa(
            id,
            &DadosTentativa {
                chave: &segunda,
                nfe_assinada: "<NFe/>",
                destinatario_nome: "Cliente",
                valor_total_centavos: 10_000,
                emitida_em: "2026-12-04T11:00:00-03:00",
                formulario: "{}",
            },
        )
        .await
        .unwrap();
    banco
        .registrar_desfecho(id, tentativa, &[], &autorizada(&segunda), "nfe_enviada")
        .await
        .unwrap();
    assert_eq!(banco.nota(id).await.unwrap().chave, segunda);
    for termo in [&primeira, &segunda] {
        let achadas = notas::buscar(&c.estado, c.empresa, Some(h), termo, None).await.unwrap();
        assert_eq!(achadas.iter().map(|n| n.id).collect::<Vec<_>>(), [id], "{termo}");
    }
    cofre::bloquear(&c.estado).await.unwrap();
}

/// CA7: 10 ou mais dígitos que não são 44 não casam por número nem por chave, só por nome.
#[tokio::test]
async fn ca7_digitos_demais() {
    let c = cenario("notas-ca7").await;
    let banco = c.estado.sessao().unwrap().banco;
    let h = Ambiente::Homologacao;
    let k = chave(1);
    gravar(
        &banco,
        c.empresa,
        h,
        &Gravacao::nova("Cliente", k.clone()),
        Some(autorizada(&k)),
    )
    .await;
    let k = chave(2);
    gravar(
        &banco,
        c.empresa,
        h,
        &Gravacao::nova("Loja 0000000001", k.clone()),
        Some(autorizada(&k)),
    )
    .await;
    for (termo, esperado) in [
        ("0000000001", vec![2]),
        (&chave(1)[..43], vec![]),
        (&format!("{}0", chave(1)), vec![]),
    ] {
        let achadas = notas::buscar(&c.estado, c.empresa, Some(h), termo, None).await.unwrap();
        assert_eq!(numeros(&achadas), esperado, "{termo}");
    }
    cofre::bloquear(&c.estado).await.unwrap();
}

/// CA8: os meses de Produção e de Homologação, em Brasília (31/10 23h30 é outubro), e o filtro do mês.
#[tokio::test]
async fn ca8_meses_em_brasilia() {
    let c = cenario("notas-ca8").await;
    let banco = c.estado.sessao().unwrap().banco;
    let k = chave(9);
    let homologacao = Gravacao {
        emitida_em: "2026-09-10T10:00:00-03:00",
        ..Gravacao::nova("Teste", k.clone())
    };
    gravar(
        &banco,
        c.empresa,
        Ambiente::Homologacao,
        &homologacao,
        Some(autorizada(&k)),
    )
    .await;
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
    // 31/10 às 23h30 em Brasília, gravado no fuso de uma máquina em UTC.
    for (i, emitida_em) in [
        "2026-11-01T02:30:00+00:00",
        "2026-11-05T09:00:00-03:00",
        "2026-12-01T08:00:00-03:00",
    ]
    .into_iter()
    .enumerate()
    {
        let k = chave(i as u32 + 1);
        let g = Gravacao {
            emitida_em,
            ..Gravacao::nova("Cliente", k.clone())
        };
        gravar(&banco, c.empresa, Ambiente::Producao, &g, Some(autorizada(&k))).await;
    }
    let valores = |meses: Vec<nfe_db::busca::Mes>| meses.iter().map(|m| m.valor()).collect::<Vec<_>>();
    assert_eq!(
        valores(
            notas::meses(&c.estado, c.empresa, Some(Ambiente::Producao))
                .await
                .unwrap()
        ),
        ["2026-12", "2026-11", "2026-10"]
    );
    // Sem ambiente, o atual do emitente (Produção).
    assert_eq!(notas::meses(&c.estado, c.empresa, None).await.unwrap().len(), 3);
    assert_eq!(
        valores(
            notas::meses(&c.estado, c.empresa, Some(Ambiente::Homologacao))
                .await
                .unwrap()
        ),
        ["2026-09"]
    );
    let novembro = notas::buscar(&c.estado, c.empresa, Some(Ambiente::Producao), "", Some("2026-11"))
        .await
        .unwrap();
    assert_eq!(numeros(&novembro), [2]);
    let outubro = notas::buscar(&c.estado, c.empresa, Some(Ambiente::Producao), "", Some("2026-10"))
        .await
        .unwrap();
    assert_eq!(numeros(&outubro), [1]);
    // Mês vazio é "Todos"; mês fora do formato é recusado.
    assert_eq!(
        notas::buscar(&c.estado, c.empresa, Some(Ambiente::Producao), "", Some(""))
            .await
            .unwrap()
            .len(),
        3
    );
    let erro = notas::buscar(&c.estado, c.empresa, None, "", Some("2026-13"))
        .await
        .unwrap_err();
    assert!(erro.contains("mês inválido"), "{erro}");
    cofre::bloquear(&c.estado).await.unwrap();
}

/// CA9: com dois emitentes e destinatários de mesmo nome, a busca de um não traz as notas do outro.
#[tokio::test]
async fn ca9_so_o_emitente() {
    let c = cenario("notas-ca9").await;
    let banco = c.estado.sessao().unwrap().banco;
    let outro = empresas::salvar(
        &c.estado,
        None,
        nfe_db::empresas::FormularioEmpresa {
            cnpj: "12.ABC.345/01DE-35".into(),
            ..formulario_empresa()
        },
    )
    .await
    .unwrap()
    .id;
    let h = Ambiente::Homologacao;
    let k = chave(1);
    let deste = gravar(
        &banco,
        c.empresa,
        h,
        &Gravacao::nova("Mercado Central", k.clone()),
        Some(autorizada(&k)),
    )
    .await;
    let k = chave(2);
    let daquele = gravar(
        &banco,
        outro,
        h,
        &Gravacao::nova("Mercado Central", k.clone()),
        Some(autorizada(&k)),
    )
    .await;
    let ids = |l: Vec<nfe_db::notas::Nota>| l.iter().map(|n| n.id).collect::<Vec<_>>();
    assert_eq!(
        ids(notas::buscar(&c.estado, c.empresa, Some(h), "mercado", None)
            .await
            .unwrap()),
        [deste]
    );
    assert_eq!(
        ids(notas::buscar(&c.estado, outro, Some(h), "mercado", None).await.unwrap()),
        [daquele]
    );
    // A chave de uma nota do outro emitente não traz nada aqui.
    assert!(
        notas::buscar(&c.estado, c.empresa, Some(h), &chave(2), None)
            .await
            .unwrap()
            .is_empty()
    );
    cofre::bloquear(&c.estado).await.unwrap();
}
