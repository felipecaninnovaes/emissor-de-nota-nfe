//! CA12 (R12): timeout, 204 ou 539 depois do envio levam a uma consulta pela chave; nunca a reenvio.

mod comum;

use comum::*;
use nfe_poc::Ambiente;
use nfe_poc::emitir::{ResultadoEmissao, emitir};
use nfe_sefaz::{ErroSefaz, Servico};
use nfe_xml::nfe::dados_de_exemplo;
use nfe_xml::retornos::exemplos::*;

const CHAVE: &str = "35261211222333000181550010000001231123456780";

async fn rodar(
    nome: &str,
    respostas: Vec<Result<String, ErroSefaz>>,
) -> (SefazSimulada, nfe_poc::Saida, ResultadoEmissao, String) {
    let sefaz = SefazSimulada::com(respostas);
    let saida = saida_temporaria(nome);
    let amb = Ambiente {
        sefaz: &sefaz,
        validador: &ValidadorAceita,
        saida: &saida,
        agora: agora(),
    };
    let mut out = Vec::new();
    let r = emitir(&amb, &dados_de_exemplo(), &certificado(), false, &mut out)
        .await
        .unwrap();
    (sefaz, saida, r, String::from_utf8(out).unwrap())
}

fn autorizada() -> String {
    let prot = prot_nfe(CHAVE, "100", "Autorizado o uso da NF-e", Some("135260000000001"));
    ret_cons_sit(CHAVE, "100", "Autorizado o uso da NF-e", &prot)
}

#[tokio::test]
async fn timeout() {
    let (sefaz, saida, r, out) = rodar(
        "timeout",
        vec![Err(ErroSefaz::Incerto("operation timed out".into())), Ok(autorizada())],
    )
    .await;
    assert_eq!(sefaz.servicos(), [Servico::Autorizacao, Servico::ConsultaProtocolo]);
    assert!(matches!(r, ResultadoEmissao::Autorizada { .. }), "{out}");
    assert!(saida.existe(&format!("{CHAVE}-procNFe.xml")));
}

#[tokio::test]
async fn timeout_e_nota_inexistente_nao_reenvia() {
    let (sefaz, saida, r, out) = rodar(
        "timeout-217",
        vec![
            Err(ErroSefaz::Incerto("connection reset".into())),
            Ok(ret_cons_sit(
                CHAVE,
                "217",
                "Rejeicao: NF-e nao consta na base de dados da SEFAZ",
                "",
            )),
        ],
    )
    .await;
    assert_eq!(sefaz.servicos(), [Servico::Autorizacao, Servico::ConsultaProtocolo]);
    assert_eq!(r, ResultadoEmissao::Incerta);
    assert!(out.contains("a CLI não reenvia"), "{out}");
    assert!(!saida.existe(&format!("{CHAVE}-procNFe.xml")));
}

#[tokio::test]
async fn duplicidade_204() {
    let prot = prot_nfe(CHAVE, "204", "Rejeicao: Duplicidade de NF-e", None);
    let (sefaz, saida, r, _) = rodar("dup204", vec![Ok(ret_envi_protocolo(&prot)), Ok(autorizada())]).await;
    assert_eq!(sefaz.servicos(), [Servico::Autorizacao, Servico::ConsultaProtocolo]);
    assert!(matches!(r, ResultadoEmissao::Autorizada { .. }));
    assert!(saida.existe(&format!("{CHAVE}-procNFe.xml")));
}

#[tokio::test]
async fn duplicidade_539() {
    let prot = prot_nfe(
        CHAVE,
        "539",
        "Rejeicao: Duplicidade de NF-e com diferenca na Chave de Acesso",
        None,
    );
    let (sefaz, _, r, out) = rodar(
        "dup539",
        vec![
            Ok(ret_envi_protocolo(&prot)),
            Ok(ret_cons_sit(
                CHAVE,
                "217",
                "Rejeicao: NF-e nao consta na base de dados da SEFAZ",
                "",
            )),
        ],
    )
    .await;
    assert_eq!(sefaz.servicos(), [Servico::Autorizacao, Servico::ConsultaProtocolo]);
    assert_eq!(r, ResultadoEmissao::Rejeitada { c_stat: 539 });
    assert!(out.contains("já foi usado por outra chave"), "{out}");
    assert!(!out.contains("continua livre"), "{out}");
}

#[tokio::test]
async fn sem_conexao_nao_consulta_nem_reenvia() {
    let sefaz = SefazSimulada::com(vec![Err(ErroSefaz::SemConexao("dns".into()))]);
    let saida = saida_temporaria("semconexao");
    let amb = Ambiente {
        sefaz: &sefaz,
        validador: &ValidadorAceita,
        saida: &saida,
        agora: agora(),
    };
    let erro = emitir(&amb, &dados_de_exemplo(), &certificado(), false, &mut Vec::new())
        .await
        .unwrap_err();
    assert!(format!("{erro:#}").contains("não chegou à SEFAZ"));
    assert_eq!(sefaz.servicos(), [Servico::Autorizacao]);
}

/// Outra chave válida com a mesma série e número (cNF diferente), como a da nota já autorizada.
fn outra_chave() -> String {
    let base = format!("{}87654321", &CHAVE[..35]);
    (0..=9)
        .map(|dv| format!("{base}{dv}"))
        .find(|c| nfe_core::ChaveAcesso::parse(c).is_ok())
        .unwrap()
}

#[tokio::test]
async fn retorno_ilegivel_depois_do_envio_reconcilia_pela_chave() {
    let (sefaz, saida, r, out) = rodar(
        "ilegivel",
        vec![Ok("<html>Erro interno</html>".into()), Ok(autorizada())],
    )
    .await;
    assert_eq!(sefaz.servicos(), [Servico::Autorizacao, Servico::ConsultaProtocolo]);
    assert!(matches!(r, ResultadoEmissao::Autorizada { .. }), "{out}");
    assert!(out.contains("ilegível"), "{out}");
    assert!(saida.existe(&format!("{CHAVE}-procNFe.xml")));
}

#[tokio::test]
async fn retorno_ilegivel_do_recibo_nao_reenvia() {
    let (sefaz, _, r, out) = rodar(
        "recibo-ilegivel",
        vec![Ok(ret_envi_recibo("351000000000001")), Ok("nada".into())],
    )
    .await;
    assert_eq!(sefaz.servicos(), [Servico::Autorizacao, Servico::RetAutorizacao]);
    assert!(matches!(r, ResultadoEmissao::EmProcessamento { .. }), "{out}");
    assert!(out.contains("NÃO reenvie"), "{out}");
}

#[tokio::test]
async fn duplicidade_539_consulta_a_chave_ja_autorizada() {
    let outra = outra_chave();
    let prot = prot_nfe(
        CHAVE,
        "539",
        &format!("Rejeicao: Duplicidade de NF-e com diferenca na Chave de Acesso [chNFe:{outra}]"),
        None,
    );
    let prot_outra = prot_nfe(&outra, "100", "Autorizado o uso da NF-e", Some("135260000000009"));
    let (sefaz, _, r, out) = rodar(
        "dup539-outra",
        vec![
            Ok(ret_envi_protocolo(&prot)),
            Ok(ret_cons_sit(&outra, "100", "Autorizado o uso da NF-e", &prot_outra)),
        ],
    )
    .await;
    assert_eq!(sefaz.servicos(), [Servico::Autorizacao, Servico::ConsultaProtocolo]);
    assert!(sefaz.chamadas.borrow()[1].1.contains(&outra));
    assert_eq!(r, ResultadoEmissao::Rejeitada { c_stat: 539 });
    assert!(out.contains(&format!("já foi usado pela NF-e {outra}")), "{out}");
    assert!(!out.contains("continua livre"), "{out}");
    assert!(!out.contains("--forcar"), "{out}");
}

#[tokio::test]
async fn denegada_consome_o_numero_e_grava_o_proc() {
    let prot = prot_nfe(
        CHAVE,
        "302",
        "Uso Denegado: Irregularidade fiscal do destinatario",
        Some("135260000000010"),
    );
    let (sefaz, saida, r, out) = rodar("denegada", vec![Ok(ret_envi_protocolo(&prot))]).await;
    assert_eq!(sefaz.servicos(), [Servico::Autorizacao]);
    assert_eq!(
        r,
        ResultadoEmissao::Denegada {
            c_stat: 302,
            n_prot: Some("135260000000010".into())
        }
    );
    assert!(saida.existe(&format!("{CHAVE}-procNFe.xml")));
    assert!(out.contains("número foi consumido"), "{out}");
    assert!(!out.contains("--forcar"), "{out}");
}

#[tokio::test]
async fn timeout_e_nota_denegada_informa_numero_consumido() {
    let prot = prot_nfe(
        CHAVE,
        "301",
        "Uso Denegado: Irregularidade fiscal do emitente",
        Some("135260000000011"),
    );
    let (sefaz, saida, r, out) = rodar(
        "timeout-denegada",
        vec![
            Err(ErroSefaz::Incerto("operation timed out".into())),
            Ok(ret_cons_sit(
                CHAVE,
                "301",
                "Uso Denegado: Irregularidade fiscal do emitente",
                &prot,
            )),
        ],
    )
    .await;
    assert_eq!(sefaz.servicos(), [Servico::Autorizacao, Servico::ConsultaProtocolo]);
    assert_eq!(
        r,
        ResultadoEmissao::Denegada {
            c_stat: 301,
            n_prot: Some("135260000000011".into())
        }
    );
    assert!(!r.concluida());
    assert!(saida.existe(&format!("{CHAVE}-procNFe.xml")));
    assert!(out.contains("número foi consumido"), "{out}");
    assert!(!out.contains("não aparece autorizada"), "{out}");
}
