//! Tabela NCM (Nomenclatura Comum do Mercosul) do Siscomex, embutida só com os códigos de 8 dígitos,
//! cada um com a descrição composta dos níveis acima dele (spec 0019, R1, R2 e R4).
//!
//! `dados/ncm.tsv` é gerado pelo exemplo `gerar_ncm` a partir do JSON público do Siscomex. Para
//! atualizar: baixar o JSON (Portal Único Siscomex, classificação fiscal, nomenclatura), rodar
//! `cargo run -p nfe-core --example gerar_ncm -- caminho/ncm.json` e ajustar o total, a data e o ato
//! dos testes. A tabela só informa: `Ncm::parse` continua conferindo só o formato.

use std::sync::OnceLock;

use serde::Serialize;

use crate::texto::normalizar_busca;

const TSV: &str = include_str!("../dados/ncm.tsv");

/// Um código de 8 dígitos da tabela embutida.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItemNcm {
    /// Código com 8 dígitos, sem pontos (ex.: `61091000`).
    pub codigo: &'static str,
    /// Textos da posição, das subposições, do item e do subitem, separados por " › ".
    pub descricao: &'static str,
}

struct Tabela {
    data: &'static str,
    ato: &'static str,
    itens: Vec<ItemNcm>,
    /// Descrição normalizada de cada código para a busca (mesma ordem de `itens`).
    descricoes: Vec<String>,
}

/// A tabela é lida uma vez, na primeira consulta.
fn tabela() -> &'static Tabela {
    static TABELA: OnceLock<Tabela> = OnceLock::new();
    TABELA.get_or_init(|| {
        let (mut data, mut ato) = ("", "");
        let mut itens = Vec::new();
        for linha in TSV.lines().map(|l| l.trim_end_matches('\r')) {
            if let Some(d) = linha.strip_prefix("# data:") {
                data = d.trim();
            } else if let Some(a) = linha.strip_prefix("# ato:") {
                ato = a.trim();
            } else if let Some((codigo, descricao)) = linha.split_once('\t') {
                itens.push(ItemNcm { codigo, descricao });
            }
        }
        let descricoes = itens.iter().map(|i| normalizar_busca(i.descricao)).collect();
        Tabela {
            data,
            ato,
            itens,
            descricoes,
        }
    })
}

/// Data em que a tabela embutida estava vigente no Siscomex (`DD/MM/AAAA`).
pub fn data() -> &'static str {
    tabela().data
}

/// Ato da última atualização da tabela embutida (ex.: `Resolução Gecex nº 948/2026`).
pub fn ato() -> &'static str {
    tabela().ato
}

/// Todos os códigos, em ordem de código.
pub fn itens() -> &'static [ItemNcm] {
    &tabela().itens
}

/// O código de 8 dígitos, sem pontos, na tabela.
pub fn por_codigo(codigo: &str) -> Option<&'static ItemNcm> {
    let itens = itens();
    itens.binary_search_by(|i| i.codigo.cmp(codigo)).ok().map(|p| &itens[p])
}

/// Descrição composta do código de 8 dígitos, sem pontos; `None` fora da tabela.
pub fn descricao(codigo: &str) -> Option<&'static str> {
    por_codigo(codigo).map(|i| i.descricao)
}

/// Busca por código ou descrição, para responder enquanto a pessoa digita. Só dígitos (pontos,
/// hífens e espaços ignorados): códigos que começam com eles. Texto: códigos cuja descrição tem
/// todas as palavras, sem diferenciar acento, maiúscula nem pontuação. Nos dois casos, em ordem de
/// código, até `limite`. Termo vazio ou só pontuação não devolve nada.
pub fn buscar(termo: &str, limite: usize) -> Vec<&'static ItemNcm> {
    let tabela = tabela();
    let termo = termo.trim();
    // só pontuação ("-", ".") não é código: cai no texto, que fica vazio
    if termo.chars().any(|c| c.is_ascii_digit())
        && termo
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == '-' || c == ' ')
    {
        let digitos: String = termo.chars().filter(char::is_ascii_digit).collect();
        let inicio = tabela.itens.partition_point(|i| i.codigo < digitos.as_str());
        return tabela.itens[inicio..]
            .iter()
            .take_while(|i| i.codigo.starts_with(&digitos))
            .take(limite)
            .collect();
    }
    let termo = normalizar_busca(termo);
    let palavras: Vec<&str> = termo.split_whitespace().collect();
    if palavras.is_empty() {
        return Vec::new();
    }
    tabela
        .itens
        .iter()
        .zip(&tabela.descricoes)
        .filter(|(_, descricao)| palavras.iter().all(|p| descricao.contains(p)))
        .map(|(item, _)| item)
        .take(limite)
        .collect()
}

#[cfg(test)]
mod testes {
    use std::time::{Duration, Instant};

    use super::*;

    /// Códigos de 8 dígitos vigentes no JSON de origem (o gerador imprime este número).
    const TOTAL: usize = 10_516;

    /// Uma marcação HTML (`<i>`, `</sup>`): `<`, `/` opcional, letras e `>`. "< 1 kVA" não é.
    fn tem_marcacao(texto: &str) -> bool {
        texto.match_indices('<').any(|(i, _)| {
            let depois = &texto[i + 1..];
            let nome = depois.strip_prefix('/').unwrap_or(depois);
            let letras = nome.bytes().take_while(u8::is_ascii_alphabetic).count();
            letras > 0 && nome.as_bytes().get(letras) == Some(&b'>')
        })
    }

    #[test]
    fn marcacao_e_reconhecida_mesmo_com_menor_que_no_texto() {
        assert!(tem_marcacao("Aves <i>Gallus</i>"));
        assert!(tem_marcacao("potência < 1 kVA <i>x</i>"));
        assert!(tem_marcacao("m</sup>"));
        assert!(!tem_marcacao("potência < 1 kVA e > 0,5 kVA"));
        assert!(!tem_marcacao("a <> b, x<1>"));
    }

    fn codigos(termo: &str) -> Vec<&'static str> {
        buscar(termo, 30).iter().map(|i| i.codigo).collect()
    }

    /// CA1.
    #[test]
    fn tabela_embutida_e_valida() {
        assert_eq!(data(), "18/12/2026");
        assert_eq!(ato(), "Resolução Gecex nº 948/2026");
        let itens = itens();
        assert_eq!(itens.len(), TOTAL);
        for janela in itens.windows(2) {
            assert!(
                janela[0].codigo < janela[1].codigo,
                "códigos fora de ordem ou repetidos: {}",
                janela[1].codigo
            );
        }
        for i in itens {
            assert!(
                i.codigo.len() == 8 && i.codigo.bytes().all(|b| b.is_ascii_digit()),
                "{}",
                i.codigo
            );
            assert!(!i.descricao.is_empty(), "{}", i.codigo);
            assert!(!i.descricao.contains('\t'), "tab em {}", i.codigo);
            assert!(!tem_marcacao(i.descricao), "marcação em {}: {}", i.codigo, i.descricao);
        }
        assert!(por_codigo("61091000").is_some());
        assert!(por_codigo("61091099").is_none());
        assert!(descricao("6109.10.00").is_none(), "por_codigo recebe só os dígitos");
    }

    /// CA3.
    #[test]
    fn descricao_composta_de_61091000() {
        let d = descricao("61091000").unwrap();
        assert!(d.starts_with("Camisetas (T-shirts)"), "{d}");
        assert!(d.ends_with(" › De algodão"), "{d}");
        assert!(!d.contains(". › ") && !d.contains(": › "), "{d}");
        // a subposição de 5 dígitos entra: 0101.2 "- Cavalos:"
        assert_eq!(
            descricao("01012100"),
            Some("Cavalos, asininos e muares, vivos › Cavalos › Reprodutores de raça pura")
        );
    }

    /// CA4.
    #[test]
    fn busca_por_codigo() {
        for termo in ["6109", "6109.10", "61091000", "0101", "01"] {
            let digitos: String = termo.chars().filter(char::is_ascii_digit).collect();
            let achados = codigos(termo);
            assert!(!achados.is_empty(), "{termo}");
            assert!(achados.iter().all(|c| c.starts_with(&digitos)), "{termo}");
            assert!(achados.windows(2).all(|j| j[0] < j[1]), "{termo}");
        }
        assert_eq!(codigos("61091000"), ["61091000"]);
        assert_eq!(codigos("6109.10.00"), ["61091000"]);
        assert_eq!(codigos("6109 10 00"), ["61091000"]);
        assert_eq!(codigos("6109"), ["61091000", "61099000"]);
        assert!(codigos("61091099").is_empty());
        assert!(codigos("610910001").is_empty());
        assert_eq!(codigos("0").len(), 30);
    }

    /// CA5.
    #[test]
    fn busca_por_texto() {
        let sem_acento = codigos("camisetas algodao");
        assert_eq!(sem_acento, codigos("CAMISETAS ALGODÃO"));
        assert!(sem_acento.contains(&"61091000"), "{sem_acento:?}");
        assert!(sem_acento.windows(2).all(|j| j[0] < j[1]));
        for item in buscar("camisetas algodao", 30) {
            let d = normalizar_busca(item.descricao);
            assert!(d.contains("camisetas") && d.contains("algodao"), "{}", item.descricao);
        }
        // pontuação no termo e na descrição é ignorada
        assert!(codigos("t-shirts, de algodão").contains(&"61091000"));
        for termo in ["a", "de", "outros", "0", "8"] {
            assert!(buscar(termo, 30).len() <= 30, "{termo}");
        }
        assert_eq!(buscar("a", 30).len(), 30);
        for termo in ["", "   ", "-", ".", " - ", "..-", "xyzwq"] {
            assert!(buscar(termo, 30).is_empty(), "{termo:?}");
        }
    }

    /// Restrição da spec: cada busca responde em menos de 50 ms depois da carga.
    #[test]
    fn busca_rapida() {
        buscar("a", 30);
        for termo in [
            "a",
            "outros",
            "camisetas algodao",
            "xyzwq",
            "partes de maquinas",
            "61",
            "8",
        ] {
            let inicio = Instant::now();
            buscar(termo, 30);
            let gasto = inicio.elapsed();
            assert!(gasto < Duration::from_millis(50), "{termo}: {gasto:?}");
        }
    }
}
