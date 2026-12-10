//! "Status da SEFAZ" com SEFAZ simulada, sem janela (spec 0002, R10, CA11).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;

use emissor_nfe::servicos::{certificados, cofre, empresas, status};
use emissor_nfe::{COFRE_BLOQUEADO, Estado};
use nfe_db::empresas::FormularioEmpresa;
use nfe_sefaz::{ErroSefaz, Sefaz, Servico};
use nfe_xml::retornos::exemplos::ret_status;

/// Devolve as respostas na ordem e guarda os pedidos (padrão de `nfe-poc/tests/comum`).
#[derive(Default)]
struct SefazSimulada {
    respostas: RefCell<VecDeque<Result<String, ErroSefaz>>>,
    pedidos: RefCell<Vec<(Servico, String)>>,
    /// Segura a resposta até o teste liberar (para a consulta concorrente).
    portao: RefCell<Option<tokio::sync::oneshot::Receiver<()>>>,
}

impl SefazSimulada {
    fn com(respostas: Vec<Result<String, ErroSefaz>>) -> Self {
        Self {
            respostas: RefCell::new(respostas.into()),
            ..Default::default()
        }
    }
}

impl Sefaz for &SefazSimulada {
    async fn enviar(&self, servico: Servico, pedido: &str) -> Result<String, ErroSefaz> {
        self.pedidos.borrow_mut().push((servico, pedido.to_string()));
        let portao = self.portao.borrow_mut().take();
        if let Some(p) = portao {
            let _ = p.await;
        }
        self.respostas
            .borrow_mut()
            .pop_front()
            .expect("SEFAZ simulada sem resposta")
    }
}

fn pfx_de_teste() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../nfe-cert/tests/fixtures/teste-ecnpj-aes.pfx")
}

async fn estado_com_empresa(nome: &str, com_certificado: bool) -> (Estado, i64) {
    let dir = std::env::temp_dir().join(format!("emissor-nfe-app-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let estado = Estado::novo(dir);
    cofre::criar(&estado, "café com notas fiscais".into()).await.unwrap();
    let id = empresas::salvar(
        &estado,
        None,
        FormularioEmpresa {
            cnpj: "11222333000181".into(),
            razao_social: "EMPRESA TESTE LTDA".into(),
            logradouro: "Rua das Flores".into(),
            numero: "100".into(),
            bairro: "Centro".into(),
            codigo_municipio: "3550308".into(),
            municipio: "São Paulo".into(),
            uf: "SP".into(),
            cep: "01310100".into(),
            ie: "110042490114".into(),
            crt: 1,
            ..Default::default()
        },
    )
    .await
    .unwrap()
    .id;
    if com_certificado {
        let arquivo = certificados::registrar_arquivo(&estado, pfx_de_teste());
        certificados::importar(&estado, id, arquivo.id, "1234".into())
            .await
            .unwrap();
    }
    (estado, id)
}

async fn ultima_auditoria(estado: &Estado) -> (String, Option<String>) {
    let (_, acao, _, detalhe) = estado.sessao().unwrap().banco.auditoria(1).await.unwrap().remove(0);
    (acao, detalhe)
}

/// CA11: 107, `xMotivo` e `tMed`; a auditoria registra a consulta sem XML.
#[tokio::test]
async fn ca11_status_107() {
    let (estado, id) = estado_com_empresa("status-107", true).await;
    let sefaz = SefazSimulada::com(vec![Ok(ret_status("107", "Servico em Operacao"))]);
    let r = status::consultar(&estado, id, |_, _| Ok(&sefaz)).await.unwrap();
    assert_eq!(r.c_stat, 107);
    assert_eq!(r.x_motivo, "Servico em Operacao");
    assert_eq!(r.t_med.as_deref(), Some("1"));

    let (servico, pedido) = sefaz.pedidos.borrow()[0].clone();
    assert_eq!(servico, Servico::StatusServico);
    assert!(pedido.contains("<tpAmb>2</tpAmb>") && pedido.contains("<cUF>35</cUF>"));

    let (acao, detalhe) = ultima_auditoria(&estado).await;
    assert_eq!(acao, "status_consultado");
    let detalhe = detalhe.unwrap();
    assert_eq!(detalhe, "ambiente homologacao; cStat 107; tMed 1");
    assert!(!detalhe.contains('<'));
    cofre::bloquear(&estado).await.unwrap();
}

#[tokio::test]
async fn consumo_indevido_656_traz_a_orientacao() {
    let (estado, id) = estado_com_empresa("status-656", true).await;
    let sefaz = SefazSimulada::com(vec![Ok(ret_status("656", "Rejeicao: Consumo Indevido"))]);
    let r = status::consultar(&estado, id, |_, _| Ok(&sefaz)).await.unwrap();
    assert_eq!(r.c_stat, 656);
    assert!(r.orientacao.unwrap().contains("1 hora"));
    cofre::bloquear(&estado).await.unwrap();
}

#[tokio::test]
async fn falha_de_conexao_tem_mensagem_e_so_a_auditoria_grava() {
    let (estado, id) = estado_com_empresa("status-falha", true).await;
    let sefaz = SefazSimulada::com(vec![Err(ErroSefaz::SoapFault(
        "<soap:Fault>detalhe</soap:Fault>".into(),
    ))]);
    let erro = status::consultar(&estado, id, |_, _| Ok(&sefaz)).await.unwrap_err();
    assert!(erro.contains("SOAP Fault"), "{erro}");
    let (acao, detalhe) = ultima_auditoria(&estado).await;
    assert_eq!(acao, "status_consultado");
    assert_eq!(detalhe.as_deref(), Some("ambiente homologacao; falha: SOAP Fault"));
    cofre::bloquear(&estado).await.unwrap();
}

#[tokio::test]
async fn sem_certificado_ativo_diz_por_que() {
    let (estado, id) = estado_com_empresa("status-sem-cert", false).await;
    let sefaz = SefazSimulada::default();
    let erro = status::consultar(&estado, id, |_, _| Ok(&sefaz)).await.unwrap_err();
    assert!(erro.contains("sem certificado ativo"), "{erro}");
    assert!(sefaz.pedidos.borrow().is_empty());
    cofre::bloquear(&estado).await.unwrap();
}

/// Consultas repetidas: enquanto uma está em andamento, a segunda é recusada.
#[tokio::test]
async fn consulta_concorrente_recusada() {
    let (estado, id) = estado_com_empresa("status-dupla", true).await;
    let (liberar, portao) = tokio::sync::oneshot::channel();
    let sefaz = SefazSimulada::com(vec![Ok(ret_status("107", "Servico em Operacao"))]);
    *sefaz.portao.borrow_mut() = Some(portao);

    let primeira = status::consultar(&estado, id, |_, _| Ok(&sefaz));
    let segunda = async {
        // Deixa a primeira chegar à SEFAZ antes.
        tokio::task::yield_now().await;
        while sefaz.pedidos.borrow().is_empty() {
            tokio::task::yield_now().await;
        }
        let r = status::consultar(&estado, id, |_, _| Ok(&sefaz)).await;
        let _ = liberar.send(());
        r
    };
    let (r1, r2) = tokio::join!(primeira, segunda);
    assert_eq!(r1.unwrap().c_stat, 107);
    assert!(r2.unwrap_err().contains("em andamento"));
    // Terminada a primeira, uma nova consulta volta a ser aceita.
    let outra = SefazSimulada::com(vec![Ok(ret_status("107", "Servico em Operacao"))]);
    assert!(status::consultar(&estado, id, |_, _| Ok(&outra)).await.is_ok());
    cofre::bloquear(&estado).await.unwrap();
}

#[tokio::test]
async fn bloqueado_responde_cofre_bloqueado() {
    let (estado, id) = estado_com_empresa("status-bloq", true).await;
    cofre::bloquear(&estado).await.unwrap();
    let sefaz = SefazSimulada::default();
    assert_eq!(
        status::consultar(&estado, id, |_, _| Ok(&sefaz)).await.err().as_deref(),
        Some(COFRE_BLOQUEADO)
    );
}

/// Resposta que não é `retConsStatServ`: mensagem para o usuário e a consulta auditada (R11).
#[tokio::test]
async fn resposta_ilegivel_tambem_e_auditada() {
    let (estado, id) = estado_com_empresa("status-ilegivel", true).await;
    let sefaz = SefazSimulada::com(vec![Ok("<html>manutencao</html>".into())]);
    let erro = status::consultar(&estado, id, |_, _| Ok(&sefaz)).await.unwrap_err();
    assert!(erro.contains("ilegível"), "{erro}");
    let (acao, detalhe) = ultima_auditoria(&estado).await;
    assert_eq!(acao, "status_consultado");
    assert_eq!(
        detalhe.as_deref(),
        Some("ambiente homologacao; falha: resposta ilegível")
    );
    cofre::bloquear(&estado).await.unwrap();
}

/// Certificado ativo vencido: recusa antes de ir à SEFAZ, com a orientação de importar o novo.
#[tokio::test]
async fn certificado_ativo_vencido_nao_consulta() {
    let (estado, id) = estado_com_empresa("status-vencido", true).await;
    let vence = empresas::detalhe(&estado, id).await.unwrap().certificados[0].valido_ate;
    let sefaz = SefazSimulada::default();
    let erro = status::consultar_em(&estado, id, vence + chrono::Duration::days(1), |_, _| Ok(&sefaz))
        .await
        .unwrap_err();
    assert!(erro.contains("vencido"), "{erro}");
    assert!(sefaz.pedidos.borrow().is_empty());
    cofre::bloquear(&estado).await.unwrap();
}

/// Bloquear com uma consulta em andamento fecharia o banco antes da auditoria dela: é recusado
/// até a consulta terminar, e a consulta chega à auditoria (R4, R11).
#[tokio::test]
async fn bloquear_espera_a_consulta_em_andamento() {
    let (estado, id) = estado_com_empresa("status-bloquear", true).await;
    let (liberar, portao) = tokio::sync::oneshot::channel();
    let sefaz = SefazSimulada::com(vec![Ok(ret_status("107", "Servico em Operacao"))]);
    *sefaz.portao.borrow_mut() = Some(portao);

    let consulta = status::consultar(&estado, id, |_, _| Ok(&sefaz));
    let bloqueio = async {
        while sefaz.pedidos.borrow().is_empty() {
            tokio::task::yield_now().await;
        }
        let r = cofre::bloquear(&estado).await;
        let _ = liberar.send(());
        r
    };
    let (r1, r2) = tokio::join!(consulta, bloqueio);
    assert_eq!(r1.unwrap().c_stat, 107);
    assert!(r2.unwrap_err().contains("consulta de status"));
    assert!(estado.aberto());
    let (acao, detalhe) = ultima_auditoria(&estado).await;
    assert_eq!(acao, "status_consultado");
    assert_eq!(detalhe.as_deref(), Some("ambiente homologacao; cStat 107; tMed 1"));
    cofre::bloquear(&estado).await.unwrap();
    assert!(!estado.aberto());
}
