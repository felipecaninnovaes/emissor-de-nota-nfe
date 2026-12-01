//! Tipos e regras de domínio da NF-e modelo 55, sem E/S.

mod chave;
mod documento;
mod tipos;

pub use chave::{CamposChave, ChaveAcesso, ChaveInvalida, CodigoNumerico, MODELO_NFE, TP_EMIS_NORMAL, gerar_cnf};
pub use documento::{Cnpj, Cpf, DocumentoInvalido};
pub use tipos::{FaixaInutilizacao, Justificativa, NumeroNf, Serie, Uf, ValorInvalido, texto_tstring_valido};

#[cfg(test)]
mod tests {
    #[test]
    fn workspace_compila() {
        assert_eq!(env!("CARGO_PKG_NAME"), "nfe-core");
    }
}
