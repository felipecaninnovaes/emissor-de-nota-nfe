//! Emissão da NF-e no app (spec 0003; ADR 0009): a montagem da nota a partir dos cadastros e o
//! desfecho de cada retorno da SEFAZ (e do cancelamento, spec 0005). O serviço que grava e envia
//! fica em `servicos::notas` (e `servicos::cancelamento`).

pub mod cancelamento;
pub mod desfecho;
pub mod montagem;
