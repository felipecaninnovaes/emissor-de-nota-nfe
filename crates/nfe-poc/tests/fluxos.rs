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
