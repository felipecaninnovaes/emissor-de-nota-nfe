//! Emissão da NF-e no app (spec 0003; ADR 0009): a montagem da nota a partir dos cadastros e o
//! desfecho de cada retorno da SEFAZ (e do cancelamento, spec 0005, e da carta de correção, spec
//! 0006). O serviço que grava e envia fica em `servicos::notas` (e `servicos::cancelamento` e
//! `servicos::carta_correcao`).

pub mod barreira;
pub mod cancelamento;
pub mod carta_correcao;
pub mod desfecho;
pub mod montagem;
pub mod regras;
