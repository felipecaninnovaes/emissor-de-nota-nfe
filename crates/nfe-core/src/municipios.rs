//! Municípios do IBGE (código de 7 dígitos, nome oficial e UF), embutidos a partir da DTB (Divisão
//! Territorial Brasileira) de 2025 (spec 0011, R1 e R2).
//!
//! Adaptado de `nfse-core/src/municipios.rs` do Emissor de NFS-e: a busca recebe a UF e só devolve
//! municípios dela. `dados/municipios.tsv` é cópia, byte a byte, do arquivo do Emissor de NFS-e, gerado
//! pelo exemplo `gerar_municipios` de lá a partir da planilha da DTB. Para atualizar: rodar
//! `cargo run -p nfse-core --example gerar_municipios -- caminho/RELATORIO_DTB_BRASIL_AAAA_MUNICIPIOS.xls`
//! no Emissor de NFS-e, copiar o TSV para cá e ajustar os totais e a [`DTB`] dos testes.

use std::sync::OnceLock;

use serde::Serialize;

use crate::cadastro::{CAMPO_MUNICIPIO, erro};
use crate::texto::sem_acento_minusculo;
use crate::{CodigoMunicipio, ErroCadastro, Uf};

const TSV: &str = include_str!("../dados/municipios.tsv");

/// Versão da tabela embutida, como aparece na mensagem de código fora da tabela.
pub const DTB: &str = "DTB 2025";

/// Um município da tabela embutida.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Municipio {
    /// Código IBGE com 7 dígitos (ex.: `3550308`).
    pub codigo: &'static str,
    /// Nome oficial, com acentos e pontuação (ex.: `Embu-Guaçu`).
    pub nome: &'static str,
    /// Sigla da UF (ex.: `SP`).
    pub uf: &'static str,
}

struct Tabela {
    fonte: &'static str,
    itens: Vec<Municipio>,
    /// Nome normalizado de cada município para a busca (mesma ordem de `itens`).
    nomes: Vec<String>,
}

/// A tabela é lida uma vez, na primeira consulta.
fn tabela() -> &'static Tabela {
    static TABELA: OnceLock<Tabela> = OnceLock::new();
    TABELA.get_or_init(|| {
        let mut fonte = "";
        let mut itens = Vec::new();
        for linha in TSV.lines().map(|l| l.trim_end_matches('\r')) {
            if let Some(f) = linha.strip_prefix("# fonte:") {
                fonte = f.trim();
                continue;
            }
            let mut campos = linha.split('\t');
            if let (Some(codigo), Some(nome), Some(uf)) = (campos.next(), campos.next(), campos.next()) {
                itens.push(Municipio { codigo, nome, uf });
            }
        }
        let nomes = itens.iter().map(|m| normalizar(m.nome)).collect();
        Tabela { fonte, itens, nomes }
    })
}

/// Sem acento, minúsculo e com hífen, apóstrofo e outra pontuação como espaço:
/// "Embu-Guaçu" → "embu guacu", "Santa Bárbara d'Oeste" → "santa barbara d oeste".
fn normalizar(texto: &str) -> String {
    let texto: String = sem_acento_minusculo(texto)
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    texto.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Nome do arquivo da DTB de onde a tabela embutida foi gerada (indica a versão).
pub fn fonte() -> &'static str {
    tabela().fonte
}

/// Todos os municípios, em ordem de código.
pub fn itens() -> &'static [Municipio] {
    &tabela().itens
}

pub fn por_codigo(codigo: &str) -> Option<&'static Municipio> {
    let itens = itens();
    itens.binary_search_by(|m| m.codigo.cmp(codigo)).ok().map(|p| &itens[p])
}

/// Busca por nome ou código, só entre os municípios da UF, para responder enquanto a pessoa digita.
/// Só dígitos (pontos, hífens e espaços ignorados): códigos que começam com eles, em ordem de código.
/// Texto: municípios cujo nome tem todas as palavras, sem diferenciar acento, maiúscula nem pontuação,
/// na ordem: nome igual ao termo, nome que começa com ele, palavra que começa com ele e o resto;
/// empate pelo nome. Termo vazio ou só pontuação não devolve nada.
pub fn buscar(termo: &str, uf: Uf, limite: usize) -> Vec<&'static Municipio> {
    let tabela = tabela();
    let sigla = uf.sigla();
    let termo = termo.trim();
    // só pontuação ("-", ".") não é código: cai no texto, que fica vazio
    if termo.chars().any(|c| c.is_ascii_digit())
        && termo
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == '-' || c == ' ')
    {
        let digitos: String = termo.chars().filter(char::is_ascii_digit).collect();
        return tabela
            .itens
            .iter()
            .filter(|m| m.uf == sigla && m.codigo.starts_with(&digitos))
            .take(limite)
            .collect();
    }
    let termo = normalizar(termo);
    let palavras: Vec<&str> = termo.split_whitespace().collect();
    if palavras.is_empty() {
        return Vec::new();
    }
    let mut achados: Vec<(u8, &str, usize)> = Vec::new();
    for (p, (m, nome)) in tabela.itens.iter().zip(&tabela.nomes).enumerate() {
        if m.uf != sigla || !palavras.iter().all(|w| nome.contains(w)) {
            continue;
        }
        let nivel = if *nome == termo {
            0
        } else if nome.starts_with(&termo) {
            1
        } else if nome
            // aqui o nome não começa com o termo: toda ocorrência tem um caractere antes
            .match_indices(termo.as_str())
            .any(|(i, _)| nome.as_bytes()[i - 1] == b' ')
        {
            2
        } else {
            3
        };
        achados.push((nivel, nome, p));
    }
    achados.sort_unstable();
    achados
        .into_iter()
        .take(limite)
        .map(|(_, _, p)| &tabela.itens[p])
        .collect()
}

/// Código do município conferido como hoje (formato, UF e dígito verificador) e, depois, na tabela
/// da UF (spec 0011, R4). Devolve o código e o município da tabela, cujo nome oficial é o gravado.
pub fn municipio_oficial(entrada: &str, uf: Uf) -> Result<(CodigoMunicipio, &'static Municipio), ErroCadastro> {
    let codigo = CodigoMunicipio::parse(entrada, uf)?;
    let municipio = por_codigo(codigo.as_str())
        .filter(|m| m.uf == uf.sigla())
        .ok_or_else(|| erro(CAMPO_MUNICIPIO, format!("município não está na tabela do IBGE ({DTB})")))?;
    Ok((codigo, municipio))
}

#[cfg(test)]
mod testes {
    use std::time::Instant;

    use super::*;

    /// Total de municípios na DTB de origem (o gerador do Emissor de NFS-e imprime este número).
    const TOTAL_DA_DTB: usize = 5571;
    const TOTAL_DE_SP: usize = 645;

    fn codigos(termo: &str) -> Vec<&'static str> {
        buscar(termo, Uf::Sp, 30).iter().map(|m| m.codigo).collect()
    }

    fn nomes(termo: &str) -> Vec<&'static str> {
        buscar(termo, Uf::Sp, 30).iter().map(|m| m.nome).collect()
    }

    /// CA1.
    #[test]
    fn tabela_embutida_e_valida() {
        assert_eq!(fonte(), "RELATORIO_DTB_BRASIL_2025_MUNICIPIOS.xls");
        assert!(fonte().contains(&DTB[4..]), "a DTB da mensagem é a da fonte");
        let itens = itens();
        assert_eq!(itens.len(), TOTAL_DA_DTB);
        assert_eq!(itens.iter().filter(|m| m.uf == "SP").count(), TOTAL_DE_SP);
        for janela in itens.windows(2) {
            assert!(
                janela[0].codigo < janela[1].codigo,
                "códigos fora de ordem ou repetidos: {}",
                janela[1].codigo
            );
        }
        for m in itens {
            assert!(
                m.codigo.len() == 7 && m.codigo.bytes().all(|b| b.is_ascii_digit()),
                "{}",
                m.codigo
            );
            assert!(!m.nome.is_empty(), "{}", m.codigo);
            let uf = Uf::parse(m.uf).unwrap();
            assert_eq!(m.codigo[..2], format!("{:02}", uf.codigo()), "{}", m.codigo);
        }
        let sp = por_codigo("3550308").unwrap();
        assert_eq!((sp.nome, sp.uf), ("São Paulo", "SP"));
        assert!(por_codigo("9999999").is_none());
    }

    /// A tabela é uma conferência a mais: todo código de SP passa na de hoje.
    #[test]
    fn todo_codigo_de_sp_passa_no_digito_verificador() {
        for m in itens().iter().filter(|m| m.uf == "SP") {
            assert!(
                CodigoMunicipio::parse(m.codigo, Uf::Sp).is_ok(),
                "{} {}",
                m.codigo,
                m.nome
            );
        }
    }

    /// CA2.
    #[test]
    fn busca_por_nome_e_por_codigo_em_sp() {
        for termo in ["ribeirao preto", "35.434", "3543402"] {
            assert_eq!(codigos(termo).first(), Some(&"3543402"), "{termo}");
        }
        assert_eq!(nomes("embu guacu").first(), Some(&"Embu-Guaçu"));
        assert_eq!(
            nomes("RIBEIRÃO"),
            [
                "Ribeirão Bonito",
                "Ribeirão Branco",
                "Ribeirão Corrente",
                "Ribeirão do Sul",
                "Ribeirão dos Índios",
                "Ribeirão Grande",
                "Ribeirão Pires",
                "Ribeirão Preto",
            ]
        );
        let por_codigo = buscar("3543", Uf::Sp, 30);
        assert_eq!(por_codigo[0].nome, "Ribeirão Branco");
        assert!(por_codigo.iter().all(|m| m.codigo.starts_with("3543")));
        assert!(por_codigo.windows(2).all(|j| j[0].codigo < j[1].codigo));
        for termo in [
            "ribeirao preto",
            "35.434",
            "3543402",
            "embu guacu",
            "RIBEIRÃO",
            "3543",
            "a",
            "35",
        ] {
            assert!(buscar(termo, Uf::Sp, 30).iter().all(|m| m.uf == "SP"), "{termo}");
        }
    }

    #[test]
    fn ordem_igual_comeca_palavra_e_resto() {
        // "São Paulo" (igual) antes de "São Paulo de …" ou outros que contêm "sao paulo"
        assert_eq!(nomes("sao paulo").first(), Some(&"São Paulo"));
        // a pontuação é ignorada no termo e no nome; o código digitado com pontuação também
        assert_eq!(nomes("santa barbara d'oeste").first(), Some(&"Santa Bárbara d'Oeste"));
        assert_eq!(codigos("35.503-08"), ["3550308"]);
        // palavra que começa com o termo vem antes de quem só o contém no meio
        let embu = nomes("embu");
        assert_eq!(&embu[..2], ["Embu das Artes", "Embu-Guaçu"]);
        assert_eq!(embu.last(), Some(&"Pacaembu"));
    }

    /// CA3.
    #[test]
    fn nada_de_fora_da_uf_nem_termo_vazio() {
        // "Bom Jesus" existe em outras UFs; em SP vêm só os dois de SP
        assert_eq!(nomes("bom jesus"), ["Bom Jesus dos Perdões", "Pirapora do Bom Jesus"]);
        assert!(buscar("bom jesus", Uf::Sp, 30).iter().all(|m| m.uf == "SP"));
        assert!(codigos("5300108").is_empty(), "Brasília não é de SP");
        for termo in ["", "   ", "-", ".", " - ", "..-", "-'", "xyzwq"] {
            assert!(buscar(termo, Uf::Sp, 30).is_empty(), "{termo:?}");
        }
        assert_eq!(buscar("a", Uf::Sp, 30).len(), 30);
        assert_eq!(buscar("35", Uf::Sp, 30).len(), 30);
        assert_eq!(buscar("35", Uf::Sp, 1000).len(), TOTAL_DE_SP);
    }

    /// Restrição da spec: a busca responde em menos de 50 ms depois da carga.
    #[test]
    fn busca_rapida() {
        buscar("a", Uf::Sp, 30);
        let inicio = Instant::now();
        for termo in ["a", "sao", "ribeirao preto", "35", "x"] {
            buscar(termo, Uf::Sp, 30);
        }
        assert!(inicio.elapsed().as_millis() < 50, "{:?}", inicio.elapsed());
    }

    /// CA5 (regra): o dígito verificador é conferido antes; depois, a tabela da UF.
    #[test]
    fn municipio_oficial_confere_a_tabela() {
        let (codigo, m) = municipio_oficial("3550308", Uf::Sp).unwrap();
        assert_eq!((codigo.as_str(), m.nome), ("3550308", "São Paulo"));
        assert_eq!(municipio_oficial("35.503-08", Uf::Sp).unwrap().1.nome, "São Paulo");

        let e = municipio_oficial("3550307", Uf::Sp).unwrap_err();
        assert!(e.motivo.contains("verificador"), "{e}");

        // 3500006: dígito verificador válido, mas nenhum município de SP tem esse código
        assert!(CodigoMunicipio::parse("3500006", Uf::Sp).is_ok());
        let e = municipio_oficial("3500006", Uf::Sp).unwrap_err();
        assert_eq!(
            e.to_string(),
            "código do município (IBGE): município não está na tabela do IBGE (DTB 2025)"
        );

        let e = municipio_oficial("3304557", Uf::Sp).unwrap_err();
        assert!(e.motivo.contains("SP"), "{e}");
    }
}
