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
