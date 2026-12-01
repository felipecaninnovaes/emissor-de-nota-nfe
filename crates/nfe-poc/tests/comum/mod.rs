//! SEFAZ simulada, validadores e leitor de senha para os testes da CLI.
#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;

use chrono::{DateTime, FixedOffset};
use nfe_cert::CertificadoA1;
use nfe_poc::Saida;
use nfe_poc::certificado::LeitorSenha;
use nfe_sefaz::{ErroSefaz, Sefaz, Servico};
use nfe_xml::{ErroXsd, Esquema, ValidadorXsd};
use zeroize::Zeroizing;

pub const PFX: &[u8] = include_bytes!("../../../nfe-cert/tests/fixtures/teste-ecnpj-aes.pfx");

pub fn certificado() -> CertificadoA1 {
    CertificadoA1::carregar(PFX, "1234").unwrap()
}

pub fn agora() -> DateTime<FixedOffset> {
    DateTime::parse_from_rfc3339("2026-12-01T10:00:00-03:00").unwrap()
}

/// Devolve as respostas na ordem e registra os pedidos recebidos.
#[derive(Default)]
pub struct SefazSimulada {
    respostas: RefCell<VecDeque<Result<String, ErroSefaz>>>,
    pub chamadas: RefCell<Vec<(Servico, String)>>,
}

impl SefazSimulada {
    pub fn com(respostas: Vec<Result<String, ErroSefaz>>) -> Self {
        Self {
            respostas: RefCell::new(respostas.into()),
            chamadas: RefCell::default(),
        }
    }

    pub fn servicos(&self) -> Vec<Servico> {
        self.chamadas.borrow().iter().map(|(s, _)| *s).collect()
    }
}

impl Sefaz for SefazSimulada {
    async fn enviar(&self, servico: Servico, pedido: &str) -> Result<String, ErroSefaz> {
        self.chamadas.borrow_mut().push((servico, pedido.to_string()));
        self.respostas
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| panic!("SEFAZ simulada sem resposta para {servico:?}"))
    }
}

/// Aceita tudo (o XSD real é testado em nfe-xml e nos testes ignorados).
pub struct ValidadorAceita;

impl ValidadorXsd for ValidadorAceita {
    fn validar(&self, _: &str, _: Esquema) -> Result<(), ErroXsd> {
        Ok(())
    }
}

pub struct LeitorFixo(pub &'static str);

impl LeitorSenha for LeitorFixo {
    fn ler(&self, _: &str) -> std::io::Result<Zeroizing<String>> {
        Ok(Zeroizing::new(self.0.to_string()))
    }
}

/// Pasta de saída nova e vazia em temp.
pub fn saida_temporaria(nome: &str) -> Saida {
    let p: PathBuf = std::env::temp_dir().join(format!("nfe-poc-testes-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    Saida::new(p)
}
