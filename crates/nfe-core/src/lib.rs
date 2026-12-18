//! Tipos e regras de domínio da NF-e modelo 55, sem E/S.

mod ambiente;
mod cadastro;
mod chave;
mod documento;
pub mod municipios;
pub mod ncm;
mod texto;
mod tipos;
mod tributacao;

pub use ambiente::Ambiente;
pub use cadastro::{
    AVISO_CRT_SEM_EMISSAO, AtividadeSimples, Cep, CodigoMunicipio, Crt, DocumentoPessoa, ErroCadastro,
    InscricaoEstadual, Ncm, aliquota_e4_opcional, decimal_e4, ie_do_destinatario, uf_do_emitente,
};
pub use chave::{CamposChave, ChaveAcesso, ChaveInvalida, CodigoNumerico, MODELO_NFE, TP_EMIS_NORMAL, gerar_cnf};
pub use documento::{Cnpj, Cpf, DocumentoInvalido};
pub use texto::{
    MAX_INF_AD_PROD, TextoLivreRecusado, nome_do_caractere, normalizar_texto_livre, sem_acento_minusculo, texto_livre,
};
pub use tipos::{
    Correcao, FaixaInutilizacao, Justificativa, NumeroNf, Serie, Uf, ValorInvalido, primeiro_fora_do_tstring,
    texto_tstring_valido,
};
pub use tributacao::{Cfop, ClassTrib, CodigoBeneficio, Csosn, CstIbsCbs, CstIcms, Exigencia, Origem, reducao_e4};

#[cfg(test)]
mod tests {
    #[test]
    fn workspace_compila() {
        assert_eq!(env!("CARGO_PKG_NAME"), "nfe-core");
    }
}
