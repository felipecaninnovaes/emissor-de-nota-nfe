//! Prova de conceito da NF-e em homologação da SEFAZ-SP (spec 0001).
//!
//! O binário (`main.rs`) só lê argumentos, configuração e senha e monta os clientes reais; as
//! operações ficam aqui, sobre os traits `Sefaz` e `ValidadorXsd`, para os testes usarem uma
//! SEFAZ simulada.

pub mod certificado;
pub mod config;
pub mod danfe;
pub mod emitir;
pub mod eventos;
pub mod mensagens;
pub mod operacoes;
pub mod saida;

pub use operacoes::Ambiente;
pub use saida::Saida;
