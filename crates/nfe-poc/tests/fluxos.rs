//! Fluxos da CLI contra a SEFAZ simulada (CA9–CA11, CA13).

mod comum;

use comum::*;
use nfe_core::ChaveAcesso;
use nfe_poc::{Ambiente, operacoes};
use nfe_sefaz::Servico;
use nfe_xml::retornos::exemplos::*;

const CHAVE: &str = "35261211222333000181550010000001231123456780";

#[tokio::test]
async fn status_107() {
    let sefaz = SefazSimulada::com(vec![Ok(ret_status("107", "Servico em Operacao"))]);
    let saida = saida_temporaria("status");
    let amb = Ambiente {
        sefaz: &sefaz,
        validador: &ValidadorAceita,
        saida: &saida,
        agora: agora(),
    };
    let mut out = Vec::new();
    let r = operacoes::status(&amb, &mut out).await.unwrap();
    assert_eq!(r.situacao.c_stat, 107);
    assert_eq!(sefaz.servicos(), [Servico::StatusServico]);
    let texto = String::from_utf8(out).unwrap();
    assert!(texto.contains("cStat 107 — Servico em Operacao"), "{texto}");
    assert!(saida.existe("status-20261201T100000-ped.xml"));
    assert!(
        saida
            .ler("status-20261201T100000-ret.xml")
            .unwrap()
            .contains("<cStat>107</cStat>")
    );
}

#[tokio::test]
async fn consultar_grava_ret_e_imprime_protocolo() {
    let prot = prot_nfe(CHAVE, "100", "Autorizado o uso da NF-e", Some("135260000000001"));
    let sefaz = SefazSimulada::com(vec![Ok(ret_cons_sit(CHAVE, "100", "Autorizado o uso da NF-e", &prot))]);
    let saida = saida_temporaria("consultar");
    let amb = Ambiente {
        sefaz: &sefaz,
        validador: &ValidadorAceita,
        saida: &saida,
        agora: agora(),
    };
    let mut out = Vec::new();
    let chave = ChaveAcesso::parse(CHAVE).unwrap();
    operacoes::consultar(&amb, &chave, &mut out).await.unwrap();
    let texto = String::from_utf8(out).unwrap();
    assert!(texto.contains("Protocolo: 135260000000001"), "{texto}");
    // Sem a NF-e enviada na pasta, não há como montar o procNFe.
    assert!(texto.contains("não está na pasta de saída"), "{texto}");
    assert!(saida.existe(&format!("{CHAVE}-consulta-ret.xml")));
}

mod emissao {
    use super::*;
    use nfe_core::{NumeroNf, Serie};
    use nfe_poc::emitir::{ResultadoEmissao, emitir};
    use nfe_xml::nfe::dados_de_exemplo;

    fn prot_100() -> String {
        prot_nfe(CHAVE, "100", "Autorizado o uso da NF-e", Some("135260000000001"))
    }

    async fn emitir_com(
        sefaz: &SefazSimulada,
        saida: &nfe_poc::Saida,
        forcar: bool,
    ) -> (anyhow::Result<ResultadoEmissao>, String) {
        let amb = Ambiente {
            sefaz,
            validador: &ValidadorAceita,
            saida,
            agora: agora(),
        };
        let mut out = Vec::new();
        let r = emitir(&amb, &dados_de_exemplo(), &certificado(), forcar, &mut out).await;
        (r, String::from_utf8(out).unwrap())
    }

    #[tokio::test]
    async fn emitir_100() {
        let sefaz = SefazSimulada::com(vec![Ok(em_soap_retorno(&ret_envi_protocolo(&prot_100())))]);
        let saida = saida_temporaria("emitir100");
        let (r, out) = emitir_com(&sefaz, &saida, false).await;
        assert_eq!(
            r.unwrap(),
            ResultadoEmissao::Autorizada {
                n_prot: Some("135260000000001".into())
            }
        );
        assert_eq!(sefaz.servicos(), [Servico::Autorizacao]);
        assert!(out.contains("Protocolo: 135260000000001"), "{out}");
        let nfe = saida.ler(&format!("{CHAVE}-nfe.xml")).unwrap();
        let proc = saida.ler(&format!("{CHAVE}-procNFe.xml")).unwrap();
        assert!(proc.contains(nfe.split_once("?>").unwrap().1));
        assert!(proc.contains(&prot_100()));
        nfe_xml::verificar(&proc).unwrap();
        // O lote enviado é o que foi gravado (NF-e dentro do enviNFe).
        let (_, lote) = &sefaz.chamadas.borrow()[0];
        assert!(lote.contains(nfe.split_once("?>").unwrap().1));
    }

    #[tokio::test]
    async fn emitir_103_consulta_recibo() {
        let sefaz = SefazSimulada::com(vec![
            Ok(ret_envi_recibo("351000000000001")),
            Ok(ret_cons_reci(&prot_100())),
        ]);
        let saida = saida_temporaria("emitir103");
        let (r, _) = emitir_com(&sefaz, &saida, false).await;
        assert!(matches!(r.unwrap(), ResultadoEmissao::Autorizada { .. }));
        assert_eq!(sefaz.servicos(), [Servico::Autorizacao, Servico::RetAutorizacao]);
        assert!(sefaz.chamadas.borrow()[1].1.contains("<nRec>351000000000001</nRec>"));
        assert!(saida.existe(&format!("{CHAVE}-procNFe.xml")));
    }

    #[tokio::test]
    async fn emitir_103_em_processamento_nao_insiste() {
        let sefaz = SefazSimulada::com(vec![
            Ok(ret_envi_recibo("351000000000001")),
            Ok(ret_cons_reci("").replace(
                "<cStat>104</cStat><xMotivo>Lote processado",
                "<cStat>105</cStat><xMotivo>Lote em processamento",
            )),
        ]);
        let saida = saida_temporaria("emitir105");
        let (r, out) = emitir_com(&sefaz, &saida, false).await;
        assert!(matches!(r.unwrap(), ResultadoEmissao::EmProcessamento { .. }), "{out}");
        assert_eq!(sefaz.servicos(), [Servico::Autorizacao, Servico::RetAutorizacao]);
    }

    #[tokio::test]
    async fn emitir_rejeitada() {
        let prot = prot_nfe(CHAVE, "233", "Rejeicao: IE do destinatario nao cadastrada", None);
        let sefaz = SefazSimulada::com(vec![Ok(ret_envi_protocolo(&prot))]);
        let saida = saida_temporaria("emitir233");
        let (r, out) = emitir_com(&sefaz, &saida, false).await;
        assert_eq!(r.unwrap(), ResultadoEmissao::Rejeitada { c_stat: 233 });
        assert!(
            out.contains("cStat 233 — Rejeicao: IE do destinatario nao cadastrada"),
            "{out}"
        );
        assert!(!saida.existe(&format!("{CHAVE}-procNFe.xml")));
        assert_eq!(sefaz.servicos(), [Servico::Autorizacao]);
    }

    #[tokio::test]
    async fn recusa_repetir_serie_e_numero_sem_forcar() {
        let sefaz = SefazSimulada::com(vec![Ok(ret_envi_protocolo(&prot_100()))]);
        let saida = saida_temporaria("repetir");
        emitir_com(&sefaz, &saida, false).await.0.unwrap();
        // Outro cNF dá outra chave, mas a série e o número são os mesmos.
        let amb = Ambiente {
            sefaz: &sefaz,
            validador: &ValidadorAceita,
            saida: &saida,
            agora: agora(),
        };
        let mut dados = dados_de_exemplo();
        dados.cnf = nfe_core::CodigoNumerico::new(87_654_321).unwrap();
        assert_eq!(dados.serie, Serie::new(1).unwrap());
        assert_eq!(dados.numero, NumeroNf::new(123).unwrap());
        let erro = emitir(&amb, &dados, &certificado(), false, &mut Vec::new())
            .await
            .unwrap_err();
        assert!(format!("{erro:#}").contains("--forcar"));
        assert_eq!(sefaz.servicos(), [Servico::Autorizacao]);
    }

    fn em_soap_retorno(corpo: &str) -> String {
        // O cliente real já entrega o retorno sem o envelope; aqui só garante que o leitor aceita os dois.
        em_soap(corpo)
    }
}

mod eventos {
    use super::*;
    use nfe_core::{Cnpj, FaixaInutilizacao, Justificativa, NumeroNf, Serie};
    use nfe_poc::eventos::{Cancelamento, Inutilizacao, cancelar, inutilizar};

    fn cancelamento(protocolo: Option<&str>) -> Cancelamento {
        Cancelamento {
            chave: ChaveAcesso::parse(CHAVE).unwrap(),
            cnpj: Cnpj::parse("11222333000181").unwrap(),
            protocolo: protocolo.map(str::to_string),
            justificativa: Justificativa::new("Nota emitida em teste de homologacao").unwrap(),
            sequencia: 1,
        }
    }

    #[tokio::test]
    async fn cancelar_135() {
        let sefaz = SefazSimulada::com(vec![Ok(ret_evento(
            CHAVE,
            "135",
            "Evento registrado e vinculado a NF-e",
            Some("135260000000002"),
        ))]);
        let saida = saida_temporaria("cancelar135");
        let amb = Ambiente {
            sefaz: &sefaz,
            validador: &ValidadorAceita,
            saida: &saida,
            agora: agora(),
        };
        let mut out = Vec::new();
        let s = cancelar(&amb, &cancelamento(Some("135260000000001")), &certificado(), &mut out)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(s.c_stat, 135);
        assert_eq!(sefaz.servicos(), [Servico::RecepcaoEvento]);
        let enviado = &sefaz.chamadas.borrow()[0].1;
        assert!(enviado.contains("<envEvento ") && enviado.contains("<nProt>135260000000001</nProt>"));
        assert!(saida.existe(&format!("{CHAVE}-110111-01-evento.xml")));
        assert!(saida.existe(&format!("{CHAVE}-110111-01-ret.xml")));
        let proc = saida.ler(&format!("{CHAVE}-110111-01-procEvento.xml")).unwrap();
        nfe_xml::verificar(&proc).unwrap();
        assert!(String::from_utf8(out).unwrap().contains("Protocolo: 135260000000002"));
    }

    #[tokio::test]
    async fn cancelar_573_nao_e_falha_da_cli() {
        let sefaz = SefazSimulada::com(vec![Ok(ret_evento(
            CHAVE,
            "573",
            "Rejeicao: Duplicidade de evento",
            None,
        ))]);
        let saida = saida_temporaria("cancelar573");
        let amb = Ambiente {
            sefaz: &sefaz,
            validador: &ValidadorAceita,
            saida: &saida,
            agora: agora(),
        };
        let mut out = Vec::new();
        let s = cancelar(&amb, &cancelamento(Some("135260000000001")), &certificado(), &mut out)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(s.c_stat, 573);
        assert!(!saida.existe(&format!("{CHAVE}-110111-01-procEvento.xml")));
        assert!(String::from_utf8(out).unwrap().contains("cStat 573"));
    }

    #[tokio::test]
    async fn repetir_o_cancelamento_nao_sobrescreve_a_tentativa_anterior() {
        let sefaz = SefazSimulada::com(vec![
            Ok(ret_evento(CHAVE, "573", "Rejeicao: Duplicidade de evento", None)),
            Ok(ret_evento(CHAVE, "135", "Evento registrado", Some("135260000000002"))),
        ]);
        let saida = saida_temporaria("cancelar-repetido");
        let amb = Ambiente {
            sefaz: &sefaz,
            validador: &ValidadorAceita,
            saida: &saida,
            agora: agora(),
        };
        let c = cancelamento(Some("135260000000001"));
        for _ in 0..2 {
            cancelar(&amb, &c, &certificado(), &mut Vec::new()).await.unwrap();
        }
        let primeiro = saida.ler(&format!("{CHAVE}-110111-01-ret.xml")).unwrap();
        let segundo = saida.ler(&format!("{CHAVE}-110111-01-2-ret.xml")).unwrap();
        assert!(primeiro.contains("573") && segundo.contains("135"));
        assert!(saida.existe(&format!("{CHAVE}-110111-01-evento.xml")));
        assert!(saida.existe(&format!("{CHAVE}-110111-01-2-evento.xml")));
        assert!(saida.existe(&format!("{CHAVE}-110111-01-procEvento.xml")));
    }

    #[tokio::test]
    async fn cancelar_le_o_protocolo_do_proc_nfe() {
        let prot = prot_nfe(CHAVE, "100", "Autorizado o uso da NF-e", Some("135260000000009"));
        let saida = saida_temporaria("cancelar-proc");
        saida
            .gravar(
                &format!("{CHAVE}-procNFe.xml"),
                &format!(r#"<nfeProc xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00"><NFe/>{prot}</nfeProc>"#),
            )
            .unwrap();
        let sefaz = SefazSimulada::com(vec![Ok(ret_evento(CHAVE, "135", "ok", Some("135260000000002")))]);
        let amb = Ambiente {
            sefaz: &sefaz,
            validador: &ValidadorAceita,
            saida: &saida,
            agora: agora(),
        };
        cancelar(&amb, &cancelamento(None), &certificado(), &mut Vec::new())
            .await
            .unwrap();
        assert!(sefaz.chamadas.borrow()[0].1.contains("<nProt>135260000000009</nProt>"));
    }

    #[tokio::test]
    async fn inutilizar_102() {
        let sefaz = SefazSimulada::com(vec![Ok(ret_inut(
            "102",
            "Inutilizacao de numero homologado",
            Some("135260000000003"),
        ))]);
        let saida = saida_temporaria("inutilizar");
        let amb = Ambiente {
            sefaz: &sefaz,
            validador: &ValidadorAceita,
            saida: &saida,
            agora: agora(),
        };
        let n = |v| NumeroNf::new(v).unwrap();
        let i = Inutilizacao {
            cnpj: Cnpj::parse("11222333000181").unwrap(),
            serie: Serie::new(1).unwrap(),
            faixa: FaixaInutilizacao::new(n(124), n(125)).unwrap(),
            justificativa: Justificativa::new("Numeracao pulada em teste de homologacao").unwrap(),
        };
        let s = inutilizar(&amb, &i, &certificado(), &mut Vec::new())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(s.c_stat, 102);
        assert_eq!(sefaz.servicos(), [Servico::Inutilizacao]);
        assert!(saida.existe("inut-1-124-125-ped.xml"));
        assert!(saida.existe("inut-1-124-125-ret.xml"));
        nfe_xml::verificar(&saida.ler("inut-1-124-125.xml").unwrap()).unwrap();
    }
}

mod danfe {
    use super::*;
    use nfe_poc::emitir::emitir;
    use nfe_xml::nfe::dados_de_exemplo;

    #[tokio::test]
    async fn danfe_a_partir_do_proc_emitido() {
        let prot = prot_nfe(CHAVE, "100", "Autorizado o uso da NF-e", Some("135260000000001"));
        let sefaz = SefazSimulada::com(vec![Ok(ret_envi_protocolo(&prot))]);
        let saida = saida_temporaria("danfe");
        let amb = Ambiente {
            sefaz: &sefaz,
            validador: &ValidadorAceita,
            saida: &saida,
            agora: agora(),
        };
        emitir(&amb, &dados_de_exemplo(), &certificado(), false, &mut Vec::new())
            .await
            .unwrap();
        let fontes = match nfe_pdf::Fontes::do_sistema() {
            Ok(f) => f,
            // Fora do Windows as fontes podem faltar; no Windows têm de existir.
            Err(e) if !cfg!(windows) => {
                eprintln!("teste pulado: {e}");
                return;
            }
            Err(e) => panic!("{e}"),
        };
        let caminho =
            nfe_poc::danfe::danfe(&saida, &ChaveAcesso::parse(CHAVE).unwrap(), &fontes, &mut Vec::new()).unwrap();
        assert!(std::fs::read(caminho).unwrap().starts_with(b"%PDF-"));
    }
}
