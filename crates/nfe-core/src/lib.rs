//! Tipos e regras de domínio da NF-e modelo 55, sem E/S.

mod documento;
mod tipos;

pub use documento::{Cnpj, Cpf, DocumentoInvalido};
pub use tipos::{FaixaInutilizacao, Justificativa, NumeroNf, Serie, Uf, ValorInvalido, texto_tstring_valido};

#[cfg(test)]
mod tests {
    #[test]
    fn workspace_compila() {
        assert_eq!(env!("CARGO_PKG_NAME"), "nfe-core");
    }
}
