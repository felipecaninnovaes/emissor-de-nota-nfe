//! Leitor do CSV de produtos exportado pelo Bling (spec 0020, R3, R4). Recebe os bytes já lidos do
//! disco e devolve as linhas da prévia, com o de-para feito, ou o motivo da recusa do arquivo
//! inteiro. Não valida o produto: isso é da conferência do `nfe-db`, com a regra do diálogo.

use std::fmt;

use nfe_core::normalizar_texto_livre;
use nfe_db::importacao::LinhaImportacao;

/// Teto do arquivo lido do disco (R3), conferido antes de ler.
pub const TAMANHO_MAXIMO: u64 = 10 * 1024 * 1024;
/// Teto de linhas de dados (R3), para a grade não travar a janela.
pub const MAXIMO_LINHAS: usize = 10_000;

const CODIGO: &str = "Código";
const DESCRICAO: &str = "Descrição";
const UNIDADE: &str = "Unidade";
const NCM: &str = "NCM";
const PRECO: &str = "Preço";
const ORIGEM: &str = "Origem";
const SITUACAO: &str = "Situação";
const INFORMACOES_ADICIONAIS: &str = "Informações Adicionais";

/// Por que o arquivo inteiro foi recusado (R3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroArquivo {
    GrandeDemais,
    LinhasDemais,
    NaoUtf8,
    FaltaColuna(&'static str),
    ColunaRepetida(&'static str),
    CamposDiferentes {
        linha: usize,
        achados: usize,
        esperados: usize,
    },
    AspasSemFechar(usize),
    SemLinhas,
}

impl fmt::Display for ErroArquivo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::GrandeDemais => write!(f, "o arquivo passa de 10 MB; divida-o em partes"),
            Self::LinhasDemais => write!(f, "o arquivo passa de 10.000 linhas de produtos; divida-o em partes"),
            Self::NaoUtf8 => write!(f, "o arquivo não está em UTF-8; exporte de novo do Bling em UTF-8"),
            Self::FaltaColuna(c) => write!(f, "falta a coluna \"{c}\" no cabeçalho"),
            Self::ColunaRepetida(c) => write!(f, "a coluna \"{c}\" aparece mais de uma vez no cabeçalho"),
            Self::CamposDiferentes {
                linha,
                achados,
                esperados,
            } => write!(f, "linha {linha}: tem {achados} campos, e o cabeçalho tem {esperados}"),
            Self::AspasSemFechar(linha) => write!(f, "linha {linha}: aspas abertas sem fechar"),
            Self::SemLinhas => write!(f, "o arquivo não tem nenhuma linha de produto"),
        }
    }
}

/// Um registro do CSV e a linha do arquivo onde ele começa (o cabeçalho é a linha 1).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Registro {
    linha: usize,
    campos: Vec<String>,
}

impl Registro {
    fn em_branco(&self) -> bool {
        self.campos.len() == 1 && self.campos[0].trim().is_empty()
    }
}

/// Os registros do texto: `;` separa os campos; entre aspas, `""` é uma aspa e a quebra de linha
/// faz parte do campo. Aceita CRLF e LF. As linhas em branco do fim são descartadas.
fn registros(texto: &str) -> Result<Vec<Registro>, ErroArquivo> {
    let mut lista = Vec::new();
    let mut campos = Vec::new();
    let mut campo = String::new();
    let mut em_aspas = false;
    let mut linha = 1;
    let mut inicio = 1;
    let mut chars = texto.chars().peekable();
    while let Some(c) = chars.next() {
        if em_aspas {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    campo.push('"');
                }
                '"' => em_aspas = false,
                '\n' => {
                    linha += 1;
                    campo.push(c);
                }
                _ => campo.push(c),
            }
            continue;
        }
        match c {
            '"' if campo.is_empty() => em_aspas = true,
            ';' => campos.push(std::mem::take(&mut campo)),
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' => {
                campos.push(std::mem::take(&mut campo));
                lista.push(Registro {
                    linha: inicio,
                    campos: std::mem::take(&mut campos),
                });
                linha += 1;
                inicio = linha;
            }
            _ => campo.push(c),
        }
    }
    if em_aspas {
        return Err(ErroArquivo::AspasSemFechar(inicio));
    }
    if !campo.is_empty() || !campos.is_empty() {
        campos.push(campo);
        lista.push(Registro { linha: inicio, campos });
    }
    while lista.last().is_some_and(Registro::em_branco) {
        lista.pop();
    }
    Ok(lista)
}

/// Posição das colunas pelo nome, sem os espaços das pontas e sem diferenciar maiúsculas.
struct Colunas<'a> {
    cabecalho: &'a [String],
}

impl Colunas<'_> {
    fn achar(&self, nome: &'static str) -> Result<Option<usize>, ErroArquivo> {
        let alvo = nome.to_lowercase();
        let mut achadas = self
            .cabecalho
            .iter()
            .enumerate()
            .filter(|(_, c)| c.trim().to_lowercase() == alvo)
            .map(|(i, _)| i);
        let primeira = achadas.next();
        if primeira.is_some() && achadas.next().is_some() {
            return Err(ErroArquivo::ColunaRepetida(nome));
        }
        Ok(primeira)
    }

    fn obrigatoria(&self, nome: &'static str) -> Result<usize, ErroArquivo> {
        self.achar(nome)?.ok_or(ErroArquivo::FaltaColuna(nome))
    }
}

/// Preço do Bling: com vírgula, os pontos são de milhar (`1.234,56` → `1234,56`).
fn preco(texto: &str) -> String {
    let texto = texto.trim();
    if texto.contains(',') {
        texto.replace('.', "")
    } else {
        texto.to_owned()
    }
}

/// As linhas do CSV do Bling, com o de-para de R4, ou a recusa do arquivo inteiro (R3).
pub fn ler(bytes: &[u8]) -> Result<Vec<LinhaImportacao>, ErroArquivo> {
    if bytes.len() as u64 > TAMANHO_MAXIMO {
        return Err(ErroArquivo::GrandeDemais);
    }
    let texto = std::str::from_utf8(bytes).map_err(|_| ErroArquivo::NaoUtf8)?;
    let texto = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    let mut registros = registros(texto)?.into_iter();
    let cabecalho = registros.next().ok_or(ErroArquivo::SemLinhas)?.campos;
    let dados: Vec<Registro> = registros.collect();
    if dados.len() > MAXIMO_LINHAS {
        return Err(ErroArquivo::LinhasDemais);
    }
    let colunas = Colunas { cabecalho: &cabecalho };
    let codigo = colunas.obrigatoria(CODIGO)?;
    let descricao = colunas.obrigatoria(DESCRICAO)?;
    let unidade = colunas.obrigatoria(UNIDADE)?;
    let ncm = colunas.obrigatoria(NCM)?;
    let preco_col = colunas.obrigatoria(PRECO)?;
    let origem = colunas.achar(ORIGEM)?;
    let situacao = colunas.achar(SITUACAO)?;
    let informacoes = colunas.achar(INFORMACOES_ADICIONAIS)?;
    if dados.is_empty() {
        return Err(ErroArquivo::SemLinhas);
    }
    dados
        .into_iter()
        .map(|r| {
            if r.campos.len() != cabecalho.len() {
                return Err(ErroArquivo::CamposDiferentes {
                    linha: r.linha,
                    achados: r.campos.len(),
                    esperados: cabecalho.len(),
                });
            }
            let opcional = |i: Option<usize>| i.map_or("", |i| r.campos[i].as_str());
            let origem = opcional(origem).trim();
            Ok(LinhaImportacao {
                linha: r.linha,
                importar: true,
                codigo: r.campos[codigo].trim().to_owned(),
                descricao: r.campos[descricao].trim().to_owned(),
                unidade: r.campos[unidade].trim().to_owned(),
                ncm: r.campos[ncm].clone(),
                preco: preco(&r.campos[preco_col]),
                origem: if origem.is_empty() { "0" } else { origem }.to_owned(),
                ativo: !opcional(situacao).trim().eq_ignore_ascii_case("inativo"),
                informacoes_adicionais: normalizar_texto_livre(opcional(informacoes)),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SINTETICO: &[u8] = include_bytes!("../tests/fixtures/produtos-bling.csv");

    fn texto_sintetico() -> &'static str {
        std::str::from_utf8(SINTETICO).unwrap()
    }

    /// Serializa como o Bling: todo campo entre aspas, com `""` dentro.
    fn csv(registros: &[Vec<String>], fim: &str) -> String {
        registros
            .iter()
            .map(|r| {
                r.iter()
                    .map(|c| format!("\"{}\"", c.replace('"', "\"\"")))
                    .collect::<Vec<_>>()
                    .join(";")
            })
            .map(|l| l + fim)
            .collect()
    }

    fn sem_coluna(nome: &str) -> String {
        let mut rs: Vec<Vec<String>> = registros(texto_sintetico().trim_start_matches('\u{feff}'))
            .unwrap()
            .into_iter()
            .map(|r| r.campos)
            .collect();
        let i = rs[0].iter().position(|c| c == nome).unwrap();
        for r in &mut rs {
            r.remove(i);
        }
        csv(&rs, "\r\n")
    }

    /// CA1: o CSV sintético (59 colunas, BOM, CRLF) vira os produtos com o de-para de R4.
    #[test]
    fn ca1_csv_sintetico() {
        assert!(SINTETICO.starts_with("\u{feff}".as_bytes()));
        assert!(texto_sintetico().contains("\r\n"));
        let cabecalho = registros(texto_sintetico()).unwrap().remove(0).campos;
        assert_eq!(cabecalho.len(), 59);

        let linhas = ler(SINTETICO).unwrap();
        assert_eq!(linhas.iter().map(|l| l.linha).collect::<Vec<_>>(), [2, 3, 4, 5, 6]);
        assert!(linhas.iter().all(|l| l.importar));

        let rele = &linhas[0];
        assert_eq!(rele.codigo, "7");
        assert_eq!(rele.descricao, "Relé auxiliar 12V");
        assert_eq!(rele.unidade, "PÇ");
        assert_eq!(nfe_core::Ncm::parse(&rele.ncm).unwrap().as_str(), "85122022");
        assert_eq!((rele.preco.as_str(), rele.origem.as_str()), ("45,90", "0"));
        assert!(rele.ativo);
        assert_eq!(rele.informacoes_adicionais, "");

        assert_eq!(linhas[1].codigo, "");
        assert_eq!(linhas[1].origem, "0", "a origem vazia vira 0");

        let bateria = &linhas[2];
        assert_eq!(bateria.preco, "1234,56");
        assert_eq!(nfe_core::decimal_e4("preço", &bateria.preco, 4).unwrap(), 12_345_600);
        assert_eq!(bateria.origem, "2");
        assert_eq!(bateria.informacoes_adicionais, "Garantia de 12 meses");

        assert_eq!(linhas[3].preco, "0,00");
        assert!(!linhas[4].ativo, "o produto inativo vem desativado");
    }

    /// CA2: colunas em outra ordem, LF, sem BOM e um campo com `""` e quebra de linha dão os
    /// mesmos produtos de CA1 nas mesmas linhas.
    #[test]
    fn ca2_ordem_lf_sem_bom_e_aspas() {
        let mut rs: Vec<Vec<String>> = registros(texto_sintetico().trim_start_matches('\u{feff}'))
            .unwrap()
            .into_iter()
            .map(|r| r.campos.into_iter().rev().collect())
            .collect();
        let complementar = rs[0].iter().position(|c| c == "Descrição Complementar").unwrap();
        // Na última linha, para a quebra não mudar o número das outras.
        let ultima = rs.len() - 1;
        rs[ultima][complementar] = "Farol \"antigo\"\nda linha velha".into();
        let variante = csv(&rs, "\n");
        assert!(!variante.contains('\r') && !variante.starts_with('\u{feff}'));

        assert_eq!(ler(variante.as_bytes()).unwrap(), ler(SINTETICO).unwrap());
        let crus = registros(&variante).unwrap();
        assert_eq!(crus[ultima].campos[complementar], "Farol \"antigo\"\nda linha velha");
        assert_eq!(crus[ultima].linha, 6);
    }

    /// CA3: sem a coluna NCM, o arquivo é recusado com o nome dela.
    #[test]
    fn ca3_sem_coluna_ncm() {
        let e = ler(sem_coluna("NCM").as_bytes()).unwrap_err();
        assert_eq!(e.to_string(), "falta a coluna \"NCM\" no cabeçalho");
    }

    /// CA3: Windows-1252 não é UTF-8.
    #[test]
    fn ca3_windows_1252() {
        let bytes = b"\"C\xf3digo\";\"Descri\xe7\xe3o\";\"Unidade\";\"NCM\";\"Pre\xe7o\"\r\n\"1\";\"Rel\xe9\";\"P\xc7\";\"85122022\";\"10,00\"\r\n";
        assert_eq!(ler(bytes).unwrap_err(), ErroArquivo::NaoUtf8);
        assert!(ler(bytes).unwrap_err().to_string().contains("UTF-8"));
    }

    /// CA3: a linha com campos a menos é recusada com o número dela.
    #[test]
    fn ca3_campos_a_menos_com_o_numero_da_linha() {
        let texto = "Código;Descrição;Unidade;NCM;Preço\n1;A;UN;85122022;1,00\n2;B;UN;85122022\n";
        let e = ler(texto.as_bytes()).unwrap_err();
        assert_eq!(
            e,
            ErroArquivo::CamposDiferentes {
                linha: 3,
                achados: 4,
                esperados: 5
            }
        );
        assert!(e.to_string().starts_with("linha 3:"));
    }

    /// CA3: só o cabeçalho, ou nada, é arquivo sem linhas.
    #[test]
    fn ca3_so_cabecalho() {
        assert_eq!(
            ler("Código;Descrição;Unidade;NCM;Preço\r\n".as_bytes()).unwrap_err(),
            ErroArquivo::SemLinhas
        );
        assert_eq!(ler(b"").unwrap_err(), ErroArquivo::SemLinhas);
    }

    /// CA3: acima de 10.000 linhas de dados, o arquivo é recusado com o limite.
    #[test]
    fn ca3_acima_de_10000_linhas() {
        let mut texto = String::from("Código;Descrição;Unidade;NCM;Preço\n");
        for i in 0..MAXIMO_LINHAS {
            texto.push_str(&format!("{i};A;UN;85122022;1,00\n"));
        }
        assert_eq!(ler(texto.as_bytes()).unwrap().len(), MAXIMO_LINHAS);
        texto.push_str("x;A;UN;85122022;1,00\n");
        let e = ler(texto.as_bytes()).unwrap_err();
        assert_eq!(e, ErroArquivo::LinhasDemais);
        assert!(e.to_string().contains("10.000"));
    }

    /// R3: acima de 10 MB, recusado antes de olhar o conteúdo.
    #[test]
    fn acima_de_10_mb() {
        let grande = vec![b' '; TAMANHO_MAXIMO as usize + 1];
        assert_eq!(ler(&grande).unwrap_err(), ErroArquivo::GrandeDemais);
    }

    /// Casos de borda: a coluna obrigatória repetida recusa o arquivo, com o nome dela.
    #[test]
    fn coluna_obrigatoria_repetida() {
        let texto = "Código;Descrição;Unidade;NCM;Preço;código\n1;A;UN;85122022;1,00;2\n";
        assert_eq!(
            ler(texto.as_bytes()).unwrap_err().to_string(),
            "a coluna \"Código\" aparece mais de uma vez no cabeçalho"
        );
    }

    /// Casos de borda: a coluna desconhecida é ignorada; as opcionais podem faltar; o nome não
    /// diferencia maiúsculas nem os espaços das pontas.
    #[test]
    fn coluna_desconhecida_ignorada() {
        let texto = "Estoque; código ;DESCRIÇÃO;Unidade;NCM;Preço\n5;1;A;UN;85122022;1,00\n";
        let linhas = ler(texto.as_bytes()).unwrap();
        assert_eq!(linhas[0].codigo, "1");
        assert_eq!((linhas[0].origem.as_str(), linhas[0].ativo), ("0", true));
    }

    /// Casos de borda: a linha em branco do fim é ignorada; a do meio conta como campos a menos.
    #[test]
    fn linha_em_branco_no_fim_ignorada_e_no_meio_recusada() {
        let fim = "Código;Descrição;Unidade;NCM;Preço\r\n1;A;UN;85122022;1,00\r\n\r\n\r\n";
        assert_eq!(ler(fim.as_bytes()).unwrap().len(), 1);
        let meio = "Código;Descrição;Unidade;NCM;Preço\n1;A;UN;85122022;1,00\n\n2;B;UN;85122022;1,00\n";
        assert_eq!(
            ler(meio.as_bytes()).unwrap_err(),
            ErroArquivo::CamposDiferentes {
                linha: 3,
                achados: 1,
                esperados: 5
            }
        );
    }

    /// Sem a quebra no fim do arquivo, a última linha entra; aspas sem fechar recusam.
    #[test]
    fn ultima_linha_sem_quebra_e_aspas_sem_fechar() {
        let texto = "Código;Descrição;Unidade;NCM;Preço\n1;A;UN;85122022;1,00";
        assert_eq!(ler(texto.as_bytes()).unwrap().len(), 1);
        let aberto = "Código;Descrição;Unidade;NCM;Preço\n1;\"A;UN;85122022;1,00\n";
        assert_eq!(ler(aberto.as_bytes()).unwrap_err(), ErroArquivo::AspasSemFechar(2));
    }

    /// R4: o preço sem vírgula fica como veio; a situação não diferencia maiúsculas.
    #[test]
    fn preco_sem_virgula_e_situacao() {
        assert_eq!(preco(" 12.5 "), "12.5");
        let texto =
            "Código;Descrição;Unidade;NCM;Preço;Situação\n1;A;UN;85122022;1,00;INATIVO\n2;B;UN;85122022;1,00;\n";
        let linhas = ler(texto.as_bytes()).unwrap();
        assert!(!linhas[0].ativo);
        assert!(linhas[1].ativo, "a situação vazia é ativo");
    }
}
