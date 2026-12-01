//! XML da NF-e modelo 55: geração da NF-e, dos pedidos, do evento e da inutilização,
//! canonicalização (C14N), assinatura XMLDSIG, validação no XSD e leitura dos retornos.
//!
//! `c14n.rs`, `assinatura.rs` e `escrita.rs` vêm do Emissor de NFS-e (ADR 0004).

pub mod assinatura;
pub mod c14n;
// Usado pela montagem da NF-e e dos pedidos (T9 e T10 da spec 0001).
#[allow(dead_code)]
mod escrita;

pub mod xsd;

pub use assinatura::{Assinante, ErroAssinatura, assinar, verificar};
pub use xsd::{ErroXsd, Esquema, ValidadorXsd, Xmllint};
