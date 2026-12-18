//! Gera `dados/ncm.tsv`, a tabela NCM embutida no `nfe-core`, a partir do JSON da Nomenclatura Comum
//! do Mercosul publicado pelo Siscomex (spec 0019, R2 e R3).
//!
//! Uso: `cargo run -p nfe-core --example gerar_ncm -- caminho/ncm.json [saída.tsv]`. O JSON é o
//! download público do Portal Único Siscomex (classificação fiscal, nomenclatura, "JSON") e não é
//! versionado. Sem a saída, escreve em `crates/nfe-core/dados/ncm.tsv`.
//!
//! O TSV tem a data e o ato da tabela no cabeçalho e uma linha por código de 8 dígitos vigente, com a
//! descrição composta: os textos da posição (4 dígitos), das subposições (5 e 6), do item (7) e do
//! subitem (8), separados por " › ", limpos e sem repetir o texto do nível anterior.

use std::collections::{BTreeMap, HashMap};
use std::process::ExitCode;

use serde_json::Value;

const SAIDA_PADRAO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/dados/ncm.tsv");

/// Separador dos níveis na descrição composta.
const SEPARADOR: &str = " › ";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(entrada) = args.next() else {
        eprintln!("uso: gerar_ncm caminho/ncm.json [saída.tsv]");
        return ExitCode::FAILURE;
    };
    let saida = args.next().unwrap_or_else(|| SAIDA_PADRAO.to_string());
    let resultado = std::fs::read_to_string(&entrada)
        .map_err(|e| format!("{entrada}: {e}"))
        .and_then(|json| gerar_tsv(&json))
        .and_then(|tabela| {
            std::fs::write(&saida, &tabela.tsv).map_err(|e| format!("{saida}: {e}"))?;
            Ok(tabela)
        });
    match resultado {
        Ok(tabela) => {
            println!(
                "{} códigos de 8 dígitos, vigentes em {} ({}), em {saida}",
                tabela.total, tabela.data, tabela.ato
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::FAILURE
        }
    }
}

/// O TSV gerado e o que o cabeçalho diz.
#[derive(Debug)]
struct Tabela {
    tsv: String,
    total: usize,
    data: String,
    ato: String,
}

/// Monta o TSV a partir do JSON do Siscomex. Só entram os códigos de 8 dígitos vigentes na data da
/// tabela; os de 4 a 7 dígitos só dão o texto aos de 8, e o capítulo (2) não entra.
fn gerar_tsv(json: &str) -> Result<Tabela, String> {
    let raiz: Value = serde_json::from_str(json).map_err(|e| format!("JSON inválido: {e}"))?;
    let vigencia = texto(&raiz, "Data_Ultima_Atualizacao_NCM")?;
    let data = vigencia
        .strip_prefix("Vigente em ")
        .filter(|d| data_ordenavel(d).is_some())
        .ok_or_else(|| format!("Data_Ultima_Atualizacao_NCM: esperava \"Vigente em DD/MM/AAAA\", veio {vigencia:?}"))?;
    let hoje = data_ordenavel(data).expect("conferida acima");
    let ato = espacos_simples(texto(&raiz, "Ato")?);
    let nomenclaturas = raiz
        .get("Nomenclaturas")
        .and_then(Value::as_array)
        .ok_or("Nomenclaturas: campo ausente ou não é uma lista")?;

    // Texto limpo de cada código vigente, pelos dígitos.
    let mut niveis: HashMap<String, String> = HashMap::new();
    let mut subitens: BTreeMap<String, String> = BTreeMap::new();
    for item in nomenclaturas {
        let codigo = texto(item, "Codigo")?;
        let digitos: String = codigo.chars().filter(|&c| c != '.').collect();
        if digitos.is_empty() || !digitos.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!("Codigo: {codigo:?} não é um código da NCM"));
        }
        let data_do = |campo: &str| {
            let valor = texto(item, campo)?;
            data_ordenavel(valor).ok_or_else(|| format!("{campo} de {codigo}: esperava DD/MM/AAAA, veio {valor:?}"))
        };
        if !(data_do("Data_Inicio")? <= hoje && hoje <= data_do("Data_Fim")?) {
            continue;
        }
        let descricao = limpar(texto(item, "Descricao")?);
        let repetido = match digitos.len() {
            2 => false,
            8 => subitens.insert(digitos, descricao).is_some(),
            4..=7 => niveis.insert(digitos, descricao).is_some(),
            n => return Err(format!("Codigo: {codigo:?} tem {n} dígitos")),
        };
        if repetido {
            return Err(format!("Codigo: {codigo} aparece duas vezes"));
        }
    }

    let mut tsv = format!("# data: {data}\n# ato: {ato}\n");
    for (codigo, proprio) in &subitens {
        let mut partes: Vec<&str> = Vec::new();
        let acima = [4, 5, 6, 7].into_iter().filter_map(|n| niveis.get(&codigo[..n]));
        for parte in acima.chain([proprio]) {
            if !parte.is_empty() && partes.last() != Some(&parte.as_str()) {
                partes.push(parte);
            }
        }
        tsv.push_str(codigo);
        tsv.push('\t');
        tsv.push_str(&partes.join(SEPARADOR));
        tsv.push('\n');
    }
    Ok(Tabela {
        tsv,
        total: subitens.len(),
        data: data.to_string(),
        ato,
    })
}

fn texto<'a>(objeto: &'a Value, campo: &str) -> Result<&'a str, String> {
    objeto
        .get(campo)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{campo}: campo ausente ou não é texto"))
}

/// `DD/MM/AAAA` como `(AAAA, MM, DD)`, que compara na ordem do calendário.
fn data_ordenavel(data: &str) -> Option<(u32, u32, u32)> {
    let mut partes = data.split('/');
    let (dia, mes, ano) = (partes.next()?, partes.next()?, partes.next()?);
    if partes.next().is_some() || [dia.len(), mes.len(), ano.len()] != [2, 2, 4] {
        return None;
    }
    Some((ano.parse().ok()?, mes.parse().ok()?, dia.parse().ok()?))
}

fn espacos_simples(texto: &str) -> String {
    texto.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Texto de um nível sem a marcação HTML (`<i>`, `<sup>`, `<sub>`), com espaços simples, sem os
/// hifens do começo e sem os dois-pontos e o ponto do fim: "-- Aves da espécie <i>Gallus</i>:" →
/// "Aves da espécie Gallus". Um `<` que não abre uma marcação ("< 1 kVA") fica.
fn limpar(descricao: &str) -> String {
    let mut sem_marcacao = String::with_capacity(descricao.len());
    let mut resto = descricao;
    while let Some(inicio) = resto.find('<') {
        sem_marcacao.push_str(&resto[..inicio]);
        let depois = &resto[inicio + 1..];
        let nome = depois.strip_prefix('/').unwrap_or(depois);
        let letras = nome.bytes().take_while(u8::is_ascii_alphabetic).count();
        if letras > 0 && nome.as_bytes().get(letras) == Some(&b'>') {
            resto = &nome[letras + 1..];
        } else {
            sem_marcacao.push('<');
            resto = depois;
        }
    }
    sem_marcacao.push_str(resto);
    espacos_simples(&sem_marcacao)
        .trim_start_matches(['-', ' '])
        .trim_end_matches([':', '.', ' '])
        .to_string()
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Código, descrição e, se não for o padrão, as datas de início e de fim.
    type Entrada<'a> = (&'a str, &'a str, Option<(&'a str, &'a str)>);

    /// Entrada no formato do Siscomex; sem as datas, a entrada é vigente desde 2022 sem fim.
    fn json(nomenclaturas: &[Entrada]) -> String {
        let itens: Vec<Value> = nomenclaturas
            .iter()
            .map(|(codigo, descricao, datas)| {
                let (inicio, fim) = datas.unwrap_or(("01/04/2022", "31/12/9999"));
                serde_json::json!({
                    "Codigo": codigo,
                    "Descricao": descricao,
                    "Data_Inicio": inicio,
                    "Data_Fim": fim,
                    "Tipo_Ato_Ini": "Res Gecex",
                    "Numero_Ato_Ini": "272",
                    "Ano_Ato_Ini": "2021",
                })
            })
            .collect();
        serde_json::json!({
            "Data_Ultima_Atualizacao_NCM": "Vigente em 18/12/2026",
            "Ato": "Resolução Gecex nº 948/2026",
            "Nomenclaturas": itens,
        })
        .to_string()
    }

    /// CA2.
    #[test]
    fn descricao_composta_so_dos_codigos_de_8_digitos() {
        let entrada = json(&[
            ("01", "Animais vivos.", None),
            ("01.01", "Cavalos, asininos e muares, vivos.", None),
            ("0101.2", "- Cavalos:", None),
            ("0101.21.00", "-- Reprodutores de raça pura", None),
            ("0101.29", "-- Outros:", None),
            ("0101.29.1", "Para  corrida", None),
            // igual ao item: não se repete
            ("0101.29.10", "Para corrida", None),
            // "-- Outros" igual à subposição de 6 dígitos: não se repete
            ("0101.29.90", "-- Outros", None),
            ("01.05", "Aves da espécie <i>Gallus domesticus</i>, vivas.", None),
            // fora da vigência da tabela: extinta e ainda por vir
            (
                "0105.11.00",
                "-- Com peso não superior a 185 g",
                Some(("01/04/2022", "31/12/2025")),
            ),
            ("0105.12.00", "-- Peruas", Some(("01/01/2027", "31/12/9999"))),
            ("0105.13.00", "-- Patos", Some(("18/12/2026", "18/12/2026"))),
            ("28", "Produtos químicos inorgânicos.", None),
            (
                "28.04",
                "Hidrogênio, gases raros e outros elementos não metálicos.",
                None,
            ),
            (
                "2804.10.00",
                "- Hidrogênio (H<sub>2</sub>), a 10<sup>-3</sup> atm",
                None,
            ),
        ]);
        let tabela = gerar_tsv(&entrada).unwrap();
        assert_eq!(
            tabela.tsv,
            "# data: 18/12/2026\n\
             # ato: Resolução Gecex nº 948/2026\n\
             01012100\tCavalos, asininos e muares, vivos › Cavalos › Reprodutores de raça pura\n\
             01012910\tCavalos, asininos e muares, vivos › Cavalos › Outros › Para corrida\n\
             01012990\tCavalos, asininos e muares, vivos › Cavalos › Outros\n\
             01051300\tAves da espécie Gallus domesticus, vivas › Patos\n\
             28041000\tHidrogênio, gases raros e outros elementos não metálicos › Hidrogênio (H2), a 10-3 atm\n"
        );
        assert_eq!(tabela.total, 5);
        assert_eq!(
            (tabela.data.as_str(), tabela.ato.as_str()),
            ("18/12/2026", "Resolução Gecex nº 948/2026")
        );
    }

    #[test]
    fn saida_em_ordem_de_codigo() {
        let entrada = json(&[
            ("61.09", "Camisetas, de malha.", None),
            ("6109.90.00", "- De outras matérias têxteis", None),
            ("6109.10.00", "- De algodão", None),
        ]);
        let tsv = gerar_tsv(&entrada).unwrap().tsv;
        let codigos: Vec<&str> = tsv.lines().filter(|l| !l.starts_with('#')).map(|l| &l[..8]).collect();
        assert_eq!(codigos, ["61091000", "61099000"]);
    }

    #[test]
    fn menor_que_nao_e_marcacao() {
        let entrada = json(&[
            ("85.04", "Transformadores.", None),
            ("8504.10.00", "- De potência < 1 kVA e > 0,5 kVA", None),
        ]);
        assert!(
            gerar_tsv(&entrada)
                .unwrap()
                .tsv
                .contains("Transformadores › De potência < 1 kVA e > 0,5 kVA\n")
        );
    }

    #[test]
    fn erros_dizem_o_campo() {
        let sem_ato = r#"{"Data_Ultima_Atualizacao_NCM":"Vigente em 18/12/2026","Nomenclaturas":[]}"#;
        assert!(gerar_tsv(sem_ato).unwrap_err().contains("Ato"));
        let data_ruim = r#"{"Data_Ultima_Atualizacao_NCM":"18 de dezembro","Ato":"x","Nomenclaturas":[]}"#;
        assert!(
            gerar_tsv(data_ruim)
                .unwrap_err()
                .contains("Data_Ultima_Atualizacao_NCM")
        );
        let codigo_ruim = json(&[("61.0X", "Camisetas", None)]);
        assert!(gerar_tsv(&codigo_ruim).unwrap_err().contains("61.0X"));
        let repetido = json(&[
            ("6109.10.00", "- De algodão", None),
            ("6109.10.00", "- De algodão", None),
        ]);
        assert!(gerar_tsv(&repetido).unwrap_err().contains("6109.10.00"));
        assert!(gerar_tsv("não é json").is_err());
    }
}
