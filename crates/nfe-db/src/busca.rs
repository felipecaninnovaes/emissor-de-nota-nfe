//! Busca e paginação de destinatários e produtos (spec 0010, R1, R2 e R8).
//!
//! O filtro roda em Rust, sobre os cadastros do emitente: o `LIKE … COLLATE NOCASE` do SQLite não
//! ignora acento. Com 5.000 cadastros, filtrar e paginar em memória custa poucos milissegundos.

use serde::Serialize;

use nfe_core::sem_acento_minusculo;

use crate::destinatarios::Destinatario;
use crate::produtos::Produto;

/// Quantos resultados a busca da emissão devolve (R3, R5).
pub const LIMITE_BUSCA: usize = 20;

/// Termo digitado, já nas duas formas em que é comparado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Termo {
    /// Sem acento e em minúsculas, para nome, descrição e código.
    texto: String,
    /// Só letras e números ASCII, em maiúsculas, para CPF/CNPJ (inclusive o alfanumérico).
    documento: String,
}

impl Termo {
    pub fn novo(termo: &str) -> Self {
        let termo = termo.trim();
        Self {
            texto: sem_acento_minusculo(termo),
            documento: termo
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .map(|c| c.to_ascii_uppercase())
                .collect(),
        }
    }

    fn vazio(&self) -> bool {
        self.texto.is_empty()
    }

    /// R1: o nome contém o termo (sem acento e sem diferenciar maiúsculas) ou o documento começa
    /// com ele. Termo sem letras nem números ("./-") não casa por documento.
    pub fn casa_destinatario(&self, d: &Destinatario) -> bool {
        self.vazio()
            || sem_acento_minusculo(&d.nome).contains(&self.texto)
            || (!self.documento.is_empty() && d.documento.starts_with(&self.documento))
    }

    /// R2: o código começa com o termo ou a descrição o contém, sem diferenciar maiúsculas.
    pub fn casa_produto(&self, p: &Produto) -> bool {
        self.vazio()
            || sem_acento_minusculo(&p.codigo).starts_with(&self.texto)
            || sem_acento_minusculo(&p.descricao).contains(&self.texto)
    }
}

/// R1: em ordem de nome, sem acento e sem diferenciar maiúsculas ("Ávila" antes de "Bruno").
pub fn ordenar_destinatarios(lista: &mut [Destinatario]) {
    lista.sort_by_cached_key(|d| (sem_acento_minusculo(&d.nome), d.id));
}

/// R2: em ordem de código, sem diferenciar maiúsculas.
pub fn ordenar_produtos(lista: &mut [Produto]) {
    lista.sort_by_cached_key(|p| (sem_acento_minusculo(&p.codigo), p.id));
}

/// Uma página da lista e o total de itens que casam com o filtro (R8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pagina<T> {
    pub itens: Vec<T>,
    pub total: usize,
}

/// Fatia a lista; a página conta de 0. Página além da última vem vazia, com o total certo.
pub fn paginar<T>(lista: Vec<T>, pagina: usize, por_pagina: usize) -> Pagina<T> {
    let por_pagina = por_pagina.max(1);
    let total = lista.len();
    let itens = lista
        .into_iter()
        .skip(pagina.saturating_mul(por_pagina))
        .take(por_pagina)
        .collect();
    Pagina { itens, total }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paginar_conta_de_zero_e_guarda_o_total() {
        let lista: Vec<u32> = (1..=60).collect();
        assert_eq!(paginar(lista.clone(), 1, 25).itens, (26..=50).collect::<Vec<_>>());
        assert_eq!(paginar(lista.clone(), 2, 25).itens.len(), 10);
        let alem = paginar(lista.clone(), 9, 25);
        assert!(alem.itens.is_empty());
        assert_eq!(alem.total, 60);
        assert_eq!(paginar(lista, usize::MAX, 0).total, 60);
    }

    #[test]
    fn termo_guarda_texto_e_documento() {
        let t = Termo::novo("  12.abc/Ávila ");
        assert_eq!(t.texto, "12.abc/avila");
        assert_eq!(t.documento, "12ABCVILA");
        assert!(Termo::novo("   ").vazio());
        assert_eq!(Termo::novo("./-").documento, "");
    }
}
