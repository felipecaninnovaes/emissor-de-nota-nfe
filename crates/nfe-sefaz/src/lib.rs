//! Comunicação SOAP 1.2 com mTLS com os web services da SEFAZ-SP, em homologação (spec 0001, R8)
//! ou em Produção (spec 0008, R7). O ambiente é escolhido ao criar o [`ClienteSefaz`]; a CLI só
//! cria clientes de homologação.
//!
//! O cliente segue o do Emissor de NFS-e (`nfse-nacional`, ADR 0004): identidade PKCS#12 do
//! e-CNPJ A1, TLS 1.2 ou mais, sem redirecionamentos, timeouts de 15 s/90 s e teto de resposta.
//!
//! Regra de idempotência (R12): no envio da NF-e, [`ErroSefaz::Incerto`] quer dizer que a nota
//! pode ter sido autorizada; consulte pela chave antes de qualquer novo envio.

use std::time::Duration;

use nfe_cert::CertificadoA1;
pub use nfe_core::Ambiente;
use roxmltree::Document;

const NS_SOAP12: &str = "http://www.w3.org/2003/05/soap-envelope";
const NS_WSDL: &str = "http://www.portalfiscal.inf.br/nfe/wsdl/";
const BASE_HOMOLOGACAO_SP: &str = "https://homologacao.nfe.fazenda.sp.gov.br/ws/";
/// Produção da SEFAZ-SP, conferida na "Relação de Serviços Web" do Portal da NF-e em 2026-12-10.
const BASE_PRODUCAO_SP: &str = "https://nfe.fazenda.sp.gov.br/ws/";

/// Teto da resposta: os retornos têm poucos KB; sem teto, uma resposta adulterada esgotaria a memória.
const TETO_RESPOSTA: usize = 10 * 1024 * 1024;

/// Web services usados na Fase 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Servico {
    StatusServico,
    Autorizacao,
    RetAutorizacao,
    ConsultaProtocolo,
    RecepcaoEvento,
    Inutilizacao,
}

impl Servico {
    pub const TODOS: [Servico; 6] = [
        Servico::StatusServico,
        Servico::Autorizacao,
        Servico::RetAutorizacao,
        Servico::ConsultaProtocolo,
        Servico::RecepcaoEvento,
        Servico::Inutilizacao,
    ];

    /// Nome do serviço no WSDL (também o fim do namespace de `nfeDadosMsg`).
    pub fn nome(self) -> &'static str {
        match self {
            Servico::StatusServico => "NFeStatusServico4",
            Servico::Autorizacao => "NFeAutorizacao4",
            Servico::RetAutorizacao => "NFeRetAutorizacao4",
            Servico::ConsultaProtocolo => "NFeConsultaProtocolo4",
            Servico::RecepcaoEvento => "NFeRecepcaoEvento4",
            Servico::Inutilizacao => "NFeInutilizacao4",
        }
    }

    /// Operação do WSDL (vai no `action` do Content-Type).
    fn operacao(self) -> &'static str {
        match self {
            Servico::StatusServico => "nfeStatusServicoNF",
            Servico::Autorizacao => "nfeAutorizacaoLote",
            Servico::RetAutorizacao => "nfeRetAutorizacaoLote",
            Servico::ConsultaProtocolo => "nfeConsultaNF",
            Servico::RecepcaoEvento => "nfeRecepcaoEvento",
            Servico::Inutilizacao => "nfeInutilizacaoNF",
        }
    }

    /// Caminho do serviço, igual em homologação e em Produção na SEFAZ-SP.
    fn caminho_sp(self) -> &'static str {
        match self {
            Servico::StatusServico => "nfestatusservico4.asmx",
            Servico::Autorizacao => "nfeautorizacao4.asmx",
            Servico::RetAutorizacao => "nferetautorizacao4.asmx",
            Servico::ConsultaProtocolo => "nfeconsultaprotocolo4.asmx",
            Servico::RecepcaoEvento => "nferecepcaoevento4.asmx",
            Servico::Inutilizacao => "nfeinutilizacao4.asmx",
        }
    }

    /// Endereço do serviço na SEFAZ-SP, no ambiente dado.
    pub fn url_sp(self, ambiente: Ambiente) -> String {
        format!("{}{}", base_sp(ambiente), self.caminho_sp())
    }

    fn content_type(self) -> String {
        format!(
            "application/soap+xml; charset=utf-8; action=\"{NS_WSDL}{}/{}\"",
            self.nome(),
            self.operacao()
        )
    }
}

fn base_sp(ambiente: Ambiente) -> &'static str {
    match ambiente {
        Ambiente::Homologacao => BASE_HOMOLOGACAO_SP,
        Ambiente::Producao => BASE_PRODUCAO_SP,
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ErroSefaz {
    #[error("certificado não aceito para mTLS: {0}")]
    Identidade(String),
    #[error("raiz ICP-Brasil extra inválida: {0}")]
    Raiz(String),
    /// A requisição não chegou à SEFAZ (DNS, conexão, handshake TLS). Pode reenviar.
    #[error("sem conexão com a SEFAZ: {0}")]
    SemConexao(String),
    /// A requisição pode ter sido processada (timeout, conexão caiu no meio, resposta truncada).
    /// No envio da NF-e: **não reenviar sem consultar pela chave.**
    #[error("resposta não recebida; situação incerta: {0}")]
    Incerto(String),
    #[error("SOAP Fault da SEFAZ: {0}")]
    SoapFault(String),
    #[error("HTTP {status} inesperado: {inicio}")]
    Http { status: u16, inicio: String },
    #[error("resposta da SEFAZ ilegível: {0}")]
    Formato(String),
}

impl ErroSefaz {
    /// O pedido pode ter sido processado pela SEFAZ.
    pub fn incerto(&self) -> bool {
        !matches!(
            self,
            ErroSefaz::Identidade(_) | ErroSefaz::Raiz(_) | ErroSefaz::SemConexao(_)
        )
    }
}

/// Envio de um pedido a um web service; devolve o XML do retorno (o filho de `nfeResultMsg`).
/// Os testes da CLI trocam por uma SEFAZ simulada.
#[allow(async_fn_in_trait)]
pub trait Sefaz {
    async fn enviar(&self, servico: Servico, pedido: &str) -> Result<String, ErroSefaz>;
}

/// Envelope SOAP 1.2 com o pedido dentro de `nfeDadosMsg`. O pedido é XML gerado por `nfe-xml`;
/// a declaração XML dele é descartada.
pub fn envelope_soap12(servico: Servico, pedido: &str) -> String {
    let corpo = match pedido.strip_prefix("<?xml") {
        Some(resto) => resto.split_once("?>").map_or(pedido, |(_, depois)| depois),
        None => pedido,
    };
    let mut s = String::with_capacity(corpo.len() + 384);
    s.push_str(r#"<?xml version="1.0" encoding="utf-8"?><soap12:Envelope xmlns:soap12=""#);
    s.push_str(NS_SOAP12);
    s.push_str(r#""><soap12:Body><nfeDadosMsg xmlns=""#);
    s.push_str(NS_WSDL);
    s.push_str(servico.nome());
    s.push_str(r#"">"#);
    s.push_str(corpo);
    s.push_str("</nfeDadosMsg></soap12:Body></soap12:Envelope>");
    s
}

/// Tira do envelope SOAP o retorno (primeiro elemento dentro de `nfeResultMsg`), byte a byte.
pub fn extrair_retorno(resposta: &str) -> Result<String, ErroSefaz> {
    let doc = Document::parse(resposta).map_err(|e| ErroSefaz::Formato(e.to_string()))?;
    if let Some(fault) = doc
        .descendants()
        .find(|n| n.tag_name().namespace() == Some(NS_SOAP12) && n.tag_name().name() == "Fault")
    {
        let razao = fault
            .descendants()
            .find(|n| n.tag_name().name() == "Text")
            .and_then(|n| n.text())
            .unwrap_or("sem descrição");
        return Err(ErroSefaz::SoapFault(razao.trim().to_string()));
    }
    let resultado = doc
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "nfeResultMsg")
        .ok_or_else(|| ErroSefaz::Formato("resposta sem nfeResultMsg".into()))?;
    let retorno = resultado
        .children()
        .find(|n| n.is_element())
        .ok_or_else(|| ErroSefaz::Formato("nfeResultMsg vazio".into()))?;
    Ok(resposta[retorno.range()].to_string())
}

/// Cliente HTTPS com mTLS para a SEFAZ-SP, preso a um ambiente.
pub struct ClienteSefaz {
    http: reqwest::Client,
    ambiente: Ambiente,
}

impl ClienteSefaz {
    /// `raizes_extras`: certificados PEM de raízes/intermediárias ICP-Brasil que o repositório do
    /// sistema não tenha (os servidores da SEFAZ-SP usam a cadeia ICP-Brasil). `ambiente` decide
    /// a que endereços os pedidos vão.
    pub fn novo(certificado: &CertificadoA1, raizes_extras: &[Vec<u8>], ambiente: Ambiente) -> Result<Self, ErroSefaz> {
        let (pfx, senha) = certificado.pkcs12();
        let identidade =
            reqwest::Identity::from_pkcs12_der(pfx, senha).map_err(|e| ErroSefaz::Identidade(e.to_string()))?;
        let mut construtor = reqwest::Client::builder()
            .tls_backend_native()
            .identity(identidade)
            // Um redirecionamento reenviaria o pedido assinado (e apresentaria o certificado) a
            // outro host; os web services não redirecionam, então 3xx vira erro.
            .redirect(reqwest::redirect::Policy::none())
            .min_tls_version(reqwest::tls::Version::TLS_1_2)
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(90))
            .user_agent(concat!("nfe-poc/", env!("CARGO_PKG_VERSION")));
        for pem in raizes_extras {
            let raiz = reqwest::Certificate::from_pem(pem).map_err(|e| ErroSefaz::Raiz(e.to_string()))?;
            construtor = construtor.add_root_certificate(raiz);
        }
        let http = construtor.build().map_err(|e| ErroSefaz::Identidade(e.to_string()))?;
        Ok(Self { http, ambiente })
    }
}

/// Erro antes de a resposta chegar: só é "sem conexão" se a conexão nem foi estabelecida.
fn classificar(e: reqwest::Error) -> ErroSefaz {
    if e.is_connect() && !e.is_timeout() {
        ErroSefaz::SemConexao(e.to_string())
    } else {
        ErroSefaz::Incerto(e.to_string())
    }
}

impl Sefaz for ClienteSefaz {
    async fn enviar(&self, servico: Servico, pedido: &str) -> Result<String, ErroSefaz> {
        let url = servico.url_sp(self.ambiente);
        debug_assert!(url.starts_with(base_sp(self.ambiente)));
        let mut resposta = self
            .http
            .post(url)
            .header(reqwest::header::CONTENT_TYPE, servico.content_type())
            .body(envelope_soap12(servico, pedido))
            .send()
            .await
            .map_err(classificar)?;
        let status = resposta.status();
        // Falha ao ler o corpo depois do status: a SEFAZ já recebeu o pedido, então é incerto.
        let mut corpo = Vec::new();
        while let Some(pedaco) = resposta.chunk().await.map_err(|e| ErroSefaz::Incerto(e.to_string()))? {
            if corpo.len() + pedaco.len() > TETO_RESPOSTA {
                return Err(ErroSefaz::Incerto("resposta passa de 10 MiB".into()));
            }
            corpo.extend_from_slice(&pedaco);
        }
        let texto = String::from_utf8_lossy(&corpo);
        // SOAP 1.2 devolve Fault com HTTP 500: tenta ler o envelope antes de olhar o status.
        match extrair_retorno(&texto) {
            Ok(retorno) if status.is_success() => Ok(retorno),
            Err(ErroSefaz::SoapFault(f)) => Err(ErroSefaz::SoapFault(f)),
            _ if !status.is_success() => Err(ErroSefaz::Http {
                status: status.as_u16(),
                inicio: texto.chars().take(200).collect(),
            }),
            outro => outro,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_soap12() {
        let pedido = r#"<?xml version="1.0" encoding="UTF-8"?><consStatServ xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00"><tpAmb>2</tpAmb></consStatServ>"#;
        let env = super::envelope_soap12(Servico::StatusServico, pedido);
        assert_eq!(
            env,
            concat!(
                r#"<?xml version="1.0" encoding="utf-8"?><soap12:Envelope xmlns:soap12="http://www.w3.org/2003/05/soap-envelope">"#,
                r#"<soap12:Body><nfeDadosMsg xmlns="http://www.portalfiscal.inf.br/nfe/wsdl/NFeStatusServico4">"#,
                r#"<consStatServ xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00"><tpAmb>2</tpAmb></consStatServ>"#,
                "</nfeDadosMsg></soap12:Body></soap12:Envelope>"
            )
        );
        Document::parse(&env).unwrap();
        assert_eq!(
            Servico::Autorizacao.content_type(),
            r#"application/soap+xml; charset=utf-8; action="http://www.portalfiscal.inf.br/nfe/wsdl/NFeAutorizacao4/nfeAutorizacaoLote""#
        );
    }

    #[test]
    fn urls_de_homologacao_inalteradas() {
        let esperadas = [
            (
                Servico::StatusServico,
                "https://homologacao.nfe.fazenda.sp.gov.br/ws/nfestatusservico4.asmx",
            ),
            (
                Servico::Autorizacao,
                "https://homologacao.nfe.fazenda.sp.gov.br/ws/nfeautorizacao4.asmx",
            ),
            (
                Servico::RetAutorizacao,
                "https://homologacao.nfe.fazenda.sp.gov.br/ws/nferetautorizacao4.asmx",
            ),
            (
                Servico::ConsultaProtocolo,
                "https://homologacao.nfe.fazenda.sp.gov.br/ws/nfeconsultaprotocolo4.asmx",
            ),
            (
                Servico::RecepcaoEvento,
                "https://homologacao.nfe.fazenda.sp.gov.br/ws/nferecepcaoevento4.asmx",
            ),
            (
                Servico::Inutilizacao,
                "https://homologacao.nfe.fazenda.sp.gov.br/ws/nfeinutilizacao4.asmx",
            ),
        ];
        for (s, url) in esperadas {
            assert_eq!(s.url_sp(Ambiente::Homologacao), url);
        }
    }

    /// CA11: tabela de Produção da SEFAZ-SP no Portal da NF-e. Só compara texto; nada se conecta.
    #[test]
    fn urls_de_producao_sp() {
        let esperadas = [
            (
                Servico::StatusServico,
                "https://nfe.fazenda.sp.gov.br/ws/nfestatusservico4.asmx",
            ),
            (
                Servico::Autorizacao,
                "https://nfe.fazenda.sp.gov.br/ws/nfeautorizacao4.asmx",
            ),
            (
                Servico::RetAutorizacao,
                "https://nfe.fazenda.sp.gov.br/ws/nferetautorizacao4.asmx",
            ),
            (
                Servico::ConsultaProtocolo,
                "https://nfe.fazenda.sp.gov.br/ws/nfeconsultaprotocolo4.asmx",
            ),
            (
                Servico::RecepcaoEvento,
                "https://nfe.fazenda.sp.gov.br/ws/nferecepcaoevento4.asmx",
            ),
            (
                Servico::Inutilizacao,
                "https://nfe.fazenda.sp.gov.br/ws/nfeinutilizacao4.asmx",
            ),
        ];
        for (s, url) in esperadas {
            assert_eq!(s.url_sp(Ambiente::Producao), url);
            assert!(
                url.to_ascii_lowercase()
                    .ends_with(&format!("{}.asmx", s.nome().to_ascii_lowercase()))
            );
        }
    }

    #[test]
    fn extrai_corpo() {
        let ret = r#"<retConsStatServ xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00"><cStat>107</cStat></retConsStatServ>"#;
        let resposta = format!(
            r#"<?xml version="1.0" encoding="utf-8"?><soap:Envelope xmlns:soap="http://www.w3.org/2003/05/soap-envelope"><soap:Body><nfeResultMsg xmlns="http://www.portalfiscal.inf.br/nfe/wsdl/NFeStatusServico4">{ret}</nfeResultMsg></soap:Body></soap:Envelope>"#
        );
        assert_eq!(extrair_retorno(&resposta).unwrap(), ret);
        assert!(matches!(extrair_retorno("<html>"), Err(ErroSefaz::Formato(_))));
        assert!(matches!(
            extrair_retorno(
                r#"<soap:Envelope xmlns:soap="http://www.w3.org/2003/05/soap-envelope"><soap:Body/></soap:Envelope>"#
            ),
            Err(ErroSefaz::Formato(_))
        ));
    }

    #[test]
    fn soap_fault() {
        let resposta = r#"<soap:Envelope xmlns:soap="http://www.w3.org/2003/05/soap-envelope"><soap:Body><soap:Fault><soap:Code><soap:Value>soap:Receiver</soap:Value></soap:Code><soap:Reason><soap:Text xml:lang="pt">Servidor indisponivel</soap:Text></soap:Reason></soap:Fault></soap:Body></soap:Envelope>"#;
        match extrair_retorno(resposta) {
            Err(ErroSefaz::SoapFault(t)) => assert_eq!(t, "Servidor indisponivel"),
            outro => panic!("{outro:?}"),
        }
    }

    #[test]
    fn incerto_so_quando_pode_ter_chegado() {
        assert!(!ErroSefaz::SemConexao("dns".into()).incerto());
        assert!(ErroSefaz::Incerto("timeout".into()).incerto());
        assert!(
            ErroSefaz::Http {
                status: 502,
                inicio: String::new()
            }
            .incerto()
        );
    }

    #[test]
    fn identidade_mtls_a_partir_do_pfx() {
        let pfx = include_bytes!("../../nfe-cert/tests/fixtures/teste-ecnpj-legacy.pfx");
        let cert = CertificadoA1::carregar(pfx, "1234").unwrap();
        // Só monta o cliente (SChannel no Windows); não faz requisição.
        ClienteSefaz::novo(&cert, &[], Ambiente::Homologacao).unwrap();
        assert!(matches!(
            ClienteSefaz::novo(&cert, &[b"nao e pem".to_vec()], Ambiente::Homologacao),
            Err(ErroSefaz::Raiz(_))
        ));
    }
}
