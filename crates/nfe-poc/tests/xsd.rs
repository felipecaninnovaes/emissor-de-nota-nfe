//! CA8 (R7): XML que fere o XSD é recusado antes de qualquer requisição, com a mensagem do validador.

mod comum;

use comum::*;
use nfe_poc::emitir::emitir;
use nfe_poc::{Ambiente, operacoes};
use nfe_xml::nfe::dados_de_exemplo;
use nfe_xml::{ErroXsd, Esquema, ValidadorXsd, Xmllint};

struct ValidadorRecusa;

impl ValidadorXsd for ValidadorRecusa {
    fn validar(&self, _: &str, esquema: Esquema) -> Result<(), ErroXsd> {
        Err(ErroXsd::Invalido {
            esquema: esquema.caminho(),
            mensagens: "Element 'natOp': [facet 'maxLength'] mensagem do validador".into(),
        })
    }
}

#[tokio::test]
async fn recusa_antes_de_enviar() {
    let sefaz = SefazSimulada::default();
    let saida = saida_temporaria("xsd-recusa");
    let amb = Ambiente {
        sefaz: &sefaz,
        validador: &ValidadorRecusa,
        saida: &saida,
        agora: agora(),
    };
    let erro = emitir(&amb, &dados_de_exemplo(), &certificado(), false, &mut Vec::new())
        .await
        .unwrap_err();
    let texto = format!("{erro:#}");
    assert!(texto.contains("recusada antes do envio"), "{texto}");
    assert!(texto.contains("mensagem do validador"), "{texto}");
    assert!(sefaz.chamadas.borrow().is_empty());
    assert!(saida.nomes().is_empty(), "nada deve ser gravado: {:?}", saida.nomes());

    // O mesmo vale para os demais pedidos.
    assert!(operacoes::status(&amb, &mut Vec::new()).await.is_err());
    assert!(sefaz.chamadas.borrow().is_empty());
}

#[tokio::test]
#[ignore = "requer xmllint no PATH"]
async fn xmllint_recusa_natop_longo_demais() {
    let mut dados = dados_de_exemplo();
    // Passa na checagem de caracteres, mas fere o maxLength 60 do XSD.
    dados.natureza_operacao = "Venda ".repeat(12);
    let sefaz = SefazSimulada::default();
    let saida = saida_temporaria("xsd-xmllint");
    let validador = Xmllint::padrao();
    let amb = Ambiente {
        sefaz: &sefaz,
        validador: &validador,
        saida: &saida,
        agora: agora(),
    };
    let erro = emitir(&amb, &dados, &certificado(), false, &mut Vec::new())
        .await
        .unwrap_err();
    let texto = format!("{erro:#}");
    assert!(texto.contains("natOp"), "{texto}");
    assert!(sefaz.chamadas.borrow().is_empty());
}
