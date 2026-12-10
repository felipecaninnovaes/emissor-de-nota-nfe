//! Notas no banco: reserva, tentativas, desfecho e nota interrompida (spec 0003, R2, R7 a R11;
//! CA3; ADR 0009).

mod comum;

use comum::banco_com_empresas;
use nfe_db::empresas::Ambiente;
use nfe_db::notas::{DadosTentativa, Desfecho, Situacao, TipoXml};
use nfe_db::numeracao::Numeracao;
use nfe_db::{Banco, ErroBanco};

const CHAVE_1: &str = "35261211222333000181550010000000011000000011";
const CHAVE_2: &str = "35261211222333000181550010000000011000000022";

fn dados(chave: &'static str) -> DadosTentativa<'static> {
    DadosTentativa {
        chave,
        nfe_assinada: "<NFe>assinada</NFe>",
        destinatario_nome: "Cliente",
        valor_total_centavos: 10_000,
        emitida_em: "2026-12-04T10:00:00-03:00",
        formulario: "{}",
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

async fn reservar_primeira(banco: &Banco, empresa: i64) -> (i64, i64) {
    banco
        .reservar_numero(empresa, Ambiente::Homologacao, 1, 1, &dados(CHAVE_1))
        .await
        .unwrap()
}

#[tokio::test]
async fn reserva_grava_a_nfe_e_avanca_o_numero() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let (nota_id, _) = reservar_primeira(&banco, empresa).await;
    let nota = banco.nota(nota_id).await.unwrap();
    assert_eq!((nota.serie, nota.numero, nota.situacao), (1, 1, Situacao::Enviando));
    assert_eq!(
        banco
            .xml_da_nota(nota_id, CHAVE_1, TipoXml::Nfe)
            .await
            .unwrap()
            .as_deref(),
        Some("<NFe>assinada</NFe>")
    );
    assert_eq!(
        banco
            .numeracao(empresa, Ambiente::Homologacao)
            .await
            .unwrap()
            .proximo_numero,
        2
    );
}

#[tokio::test]
async fn numero_esperado_divergente_nao_grava() {
    let (banco, empresa, _) = banco_com_empresas().await;
    banco
        .alterar_numeracao(
            empresa,
            Ambiente::Homologacao,
            Numeracao {
                serie: 1,
                proximo_numero: 5,
            },
        )
        .await
        .unwrap();
    let erro = banco
        .reservar_numero(empresa, Ambiente::Homologacao, 1, 1, &dados(CHAVE_1))
        .await
        .unwrap_err();
    assert!(erro.to_string().contains("numeração mudou"), "{erro}");
    assert!(banco.notas(empresa, Ambiente::Homologacao).await.unwrap().is_empty());
    assert_eq!(
        banco
            .numeracao(empresa, Ambiente::Homologacao)
            .await
            .unwrap()
            .proximo_numero,
        5
    );
}

/// CA3: com nota gravada, a série não muda (o próximo número ainda pode subir).
#[tokio::test]
async fn ca3_serie_bloqueada_com_nota() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let (nota, tentativa) = reservar_primeira(&banco, empresa).await;
    banco
        .registrar_desfecho(nota, tentativa, &[], &rejeitada(true), "nfe_enviada")
        .await
        .unwrap();
    let erro = banco
        .alterar_numeracao(
            empresa,
            Ambiente::Homologacao,
            Numeracao {
                serie: 2,
                proximo_numero: 2,
            },
        )
        .await
        .unwrap_err();
    assert!(erro.to_string().contains("série não pode mudar"), "{erro}");
    banco
        .alterar_numeracao(
            empresa,
            Ambiente::Homologacao,
            Numeracao {
                serie: 1,
                proximo_numero: 9,
            },
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn pendente_impede_nova_reserva() {
    let (banco, empresa, outra) = banco_com_empresas().await;
    let (nota, tentativa) = reservar_primeira(&banco, empresa).await;
    // Em envio.
    assert!(matches!(
        banco.reservar_numero(empresa, Ambiente::Homologacao, 1, 2, &dados(CHAVE_2)).await,
        Err(ErroBanco::Regra(m)) if m.contains("Consultar na SEFAZ")
    ));
    let incerta = Desfecho::Incerta {
        c_stat: None,
        x_motivo: "sem resposta".into(),
        falha: Some("incerto".into()),
    };
    banco
        .registrar_desfecho(nota, tentativa, &[], &incerta, "nfe_enviada")
        .await
        .unwrap();
    assert!(
        banco
            .reservar_numero(empresa, Ambiente::Homologacao, 1, 2, &dados(CHAVE_2))
            .await
            .is_err()
    );
    assert_eq!(banco.nota_pendente(empresa).await.unwrap().unwrap().id, nota);
    // Outro emitente segue emitindo.
    assert!(banco.nota_pendente(outra).await.unwrap().is_none());
}

/// R9: rejeitada reenviável ganha tentativa nova com o mesmo número; o histórico guarda as duas.
#[tokio::test]
async fn reenvio_da_rejeitada_com_o_mesmo_numero() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let (nota, primeira) = reservar_primeira(&banco, empresa).await;
    banco
        .registrar_desfecho(
            nota,
            primeira,
            &[(TipoXml::AutorizacaoRet, "<ret/>")],
            &rejeitada(true),
            "nfe_enviada",
        )
        .await
        .unwrap();
    let segunda = banco.nova_tentativa(nota, &dados(CHAVE_2)).await.unwrap();
    let em_envio = banco.nota(nota).await.unwrap();
    assert_eq!((em_envio.situacao, em_envio.numero), (Situacao::Enviando, 1));
    assert_eq!(em_envio.chave, CHAVE_2);
    assert_eq!(
        banco
            .numeracao(empresa, Ambiente::Homologacao)
            .await
            .unwrap()
            .proximo_numero,
        2
    );
    // Só a rejeitada reenviável é reenviada.
    assert!(banco.nova_tentativa(nota, &dados(CHAVE_2)).await.is_err());

    let autorizada = banco
        .registrar_desfecho(
            nota,
            segunda,
            &[],
            &Desfecho::Autorizada {
                chave: CHAVE_2.into(),
                protocolo: "135260000000001".into(),
                c_stat: 100,
                x_motivo: "Autorizado o uso da NF-e".into(),
                proc_nfe: "<nfeProc/>".into(),
            },
            "nfe_enviada",
        )
        .await
        .unwrap();
    assert_eq!(autorizada.situacao, Situacao::Autorizada);
    assert_eq!(autorizada.protocolo.as_deref(), Some("135260000000001"));
    let historico = banco.tentativas(nota).await.unwrap();
    assert_eq!(historico.len(), 2);
    assert_eq!((historico[0].c_stat, historico[1].c_stat), (Some(225), Some(100)));
    assert_eq!(
        banco
            .xml_da_nota(nota, CHAVE_2, TipoXml::ProcNfe)
            .await
            .unwrap()
            .as_deref(),
        Some("<nfeProc/>")
    );
    let auditoria = banco.auditoria(1).await.unwrap();
    assert_eq!(auditoria[0].1, "nfe_enviada");
    let detalhe = auditoria[0].3.clone().unwrap();
    assert!(detalhe.contains("cStat 100") && detalhe.contains(CHAVE_2), "{detalhe}");
    assert!(!detalhe.contains('<'), "nada de XML na auditoria");
}

/// 539 resolvida pela primeira tentativa: o proc vai para ela e a nota fica com a chave dela.
#[tokio::test]
async fn autorizacao_de_tentativa_anterior() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let (nota, primeira) = reservar_primeira(&banco, empresa).await;
    banco
        .registrar_desfecho(nota, primeira, &[], &rejeitada(true), "nfe_enviada")
        .await
        .unwrap();
    let segunda = banco.nova_tentativa(nota, &dados(CHAVE_2)).await.unwrap();
    let autorizada = banco
        .registrar_desfecho(
            nota,
            segunda,
            &[(TipoXml::ConsultaRet, "<retConsSitNFe/>")],
            &Desfecho::Autorizada {
                chave: CHAVE_1.into(),
                protocolo: "1".into(),
                c_stat: 100,
                x_motivo: "ok".into(),
                proc_nfe: "<nfeProc/>".into(),
            },
            "nfe_consultada",
        )
        .await
        .unwrap();
    assert_eq!(autorizada.chave, CHAVE_1);
    assert!(
        banco
            .xml_da_nota(nota, CHAVE_1, TipoXml::ProcNfe)
            .await
            .unwrap()
            .is_some()
    );
    // Chave alheia não é aceita como autorizada desta nota.
    assert!(
        banco
            .registrar_desfecho(
                nota,
                segunda,
                &[],
                &Desfecho::Autorizada {
                    chave: "35261299999999000191550010000000011000000033".into(),
                    protocolo: "1".into(),
                    c_stat: 100,
                    x_motivo: "ok".into(),
                    proc_nfe: "<nfeProc/>".into(),
                },
                "nfe_consultada",
            )
            .await
            .is_err()
    );
}

#[tokio::test]
async fn rejeitada_sem_reenvio_nao_aceita_tentativa() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let (nota, tentativa) = reservar_primeira(&banco, empresa).await;
    banco
        .registrar_desfecho(nota, tentativa, &[], &rejeitada(false), "nfe_consultada")
        .await
        .unwrap();
    assert!(banco.nova_tentativa(nota, &dados(CHAVE_2)).await.is_err());
    // E não bloqueia a próxima emissão.
    banco
        .reservar_numero(empresa, Ambiente::Homologacao, 1, 2, &dados(CHAVE_2))
        .await
        .unwrap();
}

#[tokio::test]
async fn envio_interrompido_vira_incerta() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let (nota, _) = reservar_primeira(&banco, empresa).await;
    assert_eq!(banco.marcar_envios_interrompidos().await.unwrap(), 1);
    assert_eq!(banco.nota(nota).await.unwrap().situacao, Situacao::Incerta);
    assert_eq!(banco.marcar_envios_interrompidos().await.unwrap(), 0);
    assert_eq!(banco.auditoria(1).await.unwrap()[0].1, "nfe_envio_interrompido");
}

#[tokio::test]
async fn lista_da_mais_recente_para_a_mais_antiga() {
    let (banco, empresa, _) = banco_com_empresas().await;
    let (n1, t1) = reservar_primeira(&banco, empresa).await;
    banco
        .registrar_desfecho(n1, t1, &[], &rejeitada(false), "nfe_enviada")
        .await
        .unwrap();
    let (n2, _) = banco
        .reservar_numero(empresa, Ambiente::Homologacao, 1, 2, &dados(CHAVE_2))
        .await
        .unwrap();
    let ids: Vec<_> = banco
        .notas(empresa, Ambiente::Homologacao)
        .await
        .unwrap()
        .iter()
        .map(|n| n.id)
        .collect();
    assert_eq!(ids, [n2, n1]);
}
