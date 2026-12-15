//! XML da NF-e modelo 55: geração da NF-e, dos pedidos, do evento e da inutilização,
//! canonicalização (C14N), assinatura XMLDSIG, validação no XSD e leitura dos retornos.
//!
//! `c14n.rs`, `assinatura.rs` e `escrita.rs` vêm do Emissor de NFS-e (ADR 0004).

pub mod assinatura;
pub mod c14n;
mod escrita;
pub mod nfe;
pub mod pedidos;
pub mod proc;
pub mod retornos;

pub mod xsd;

pub use assinatura::{Assinante, ErroAssinatura, assinar, verificar};
pub use nfe::{
    AliquotasIbsCbs, ClassificacaoIbsCbs, Csrt, DadosNfe, Destinatario, DocumentoDestinatario, Emitente, Endereco,
    IbsCbsSimples, IcmsItem, Item, MAX_INFORMACOES_COMPLEMENTARES, MAX_ITENS, NfeGerada, NfeInvalida,
    ResponsavelTecnico, TributacaoIbsCbs, Valores, ValoresItem, calcular_valores, frase_do_credito_simples, gerar_nfe,
    texto_inf_cpl,
};
pub use pedidos::{
    DESC_EVENTO_CARTA_CORRECAO, DocumentoAssinado, ErroPedido, PedidoCancelamento, PedidoCartaCorrecao,
    PedidoInutilizacao, PedidoInvalido, TP_EVENTO_CANCELAMENTO, TP_EVENTO_CARTA_CORRECAO, X_COND_USO,
    gerar_evento_cancelamento, gerar_evento_carta_correcao, gerar_inutilizacao, lote_evento, lote_nfe,
    pedido_consulta_protocolo, pedido_consulta_recibo, pedido_status,
};
pub use proc::{ErroProc, montar_nfe_proc, montar_proc_evento, montar_proc_inutilizacao};
pub use retornos::{
    ErroRetorno, Protocolo, RetEvento, RetornoAutorizacao, RetornoConsultaProtocolo, RetornoConsultaRecibo,
    RetornoEvento, RetornoInutilizacao, RetornoStatus, Situacao, eventos_da_consulta, ler_autorizacao,
    ler_consulta_protocolo, ler_consulta_recibo, ler_evento, ler_inutilizacao, ler_proc_nfe, ler_status,
};
pub use xsd::{ErroXsd, Esquema, ValidadorXsd, Xmllint};
