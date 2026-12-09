//! DANFE simples em PDF a partir do `nfeProc` (spec 0001, R13).

pub mod code128;
pub mod danfe;
pub mod fontes;
pub mod formato;
mod leitura;

pub use danfe::{DadosDanfe, ErroPdf, ItemDanfe, gerar_danfe, gerar_danfe_cancelada};
pub use fontes::{ErroFonte, Fonte, Fontes};
