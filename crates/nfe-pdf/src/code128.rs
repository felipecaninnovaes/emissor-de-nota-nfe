//! Código de barras CODE-128 usado no DANFE para a chave de acesso (spec 0001, R13). Sem
//! dependência: a tabela de padrões é a da ISO/IEC 15417.
//!
//! Cada símbolo tem 3 barras e 3 espaços alternados, com larguras de 1 a 4 módulos somando 11; o
//! stop tem 7 elementos (13 módulos). Símbolos: start, um valor por dado, checksum (start + Σ valor ×
//! posição, módulo 103) e stop.
//!
//! Chave só com dígitos (a de hoje) vai inteira no subconjunto C (start 105, um valor 00–99 por par
//! de dígitos), o mais compacto. Chave com CNPJ alfanumérico (NT 2025.001) mistura os conjuntos:
//! sequências de 4 ou mais dígitos em C, o resto em B (valor = código ASCII − 32), trocando com
//! `Code B` (100) e `Code C` (99). Só em B a chave inteira teria módulos estreitos demais para a
//! caixa do DANFE.

/// Larguras (barra, espaço, barra, espaço, barra, espaço) dos valores 0 a 105.
const PADROES: [&str; 106] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212", "221213", "221312",
    "231212", "112232", "122132", "122231", "113222", "123122", "123221", "223211", "221132", "221231", "213212",
    "223112", "312131", "311222", "321122", "321221", "312212", "322112", "322211", "212123", "212321", "232121",
    "111323", "131123", "131321", "112313", "132113", "132311", "211313", "231113", "231311", "112133", "112331",
    "132131", "113123", "113321", "133121", "313121", "211331", "231131", "213113", "213311", "213131", "311123",
    "311321", "331121", "312113", "312311", "332111", "314111", "221411", "431111", "111224", "111422", "121124",
    "121421", "141122", "141221", "112214", "112412", "122114", "122411", "142112", "142211", "241211", "221114",
    "413111", "241112", "134111", "111242", "121142", "121241", "114212", "124112", "124211", "411212", "421112",
    "421211", "212141", "214121", "412121", "111143", "111341", "131141", "114113", "114311", "411113", "411311",
    "113141", "114131", "311141", "411131", "211412", "211214", "211232",
];
const STOP: &str = "2331112";
const START_B: usize = 104;
const START_C: usize = 105;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroCodigoBarras {
    #[error("o código de barras só codifica ASCII visível (recebido {0:?})")]
    Entrada(String),
    #[error("padrão de barras inválido na posição {0}")]
    Padrao(usize),
    #[error("start, checksum ou stop não conferem")]
    Estrutura,
}

fn larguras(padrao: &str) -> impl Iterator<Item = u8> + '_ {
    padrao.bytes().map(|b| b - b'0')
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Conjunto {
    B,
    C,
}

const CODE_C: usize = 99;
const CODE_B: usize = 100;

/// Valores dos símbolos (start incluído, sem checksum nem stop).
fn simbolos(texto: &str) -> Vec<usize> {
    let bytes = texto.as_bytes();
    let tudo_c = bytes.len().is_multiple_of(2) && bytes.iter().all(u8::is_ascii_digit);
    let mut valores = Vec::with_capacity(bytes.len() + 4);
    let mut atual: Option<Conjunto> = None;
    let mut usar = |valores: &mut Vec<usize>, alvo: Conjunto| {
        match (atual, alvo) {
            (None, Conjunto::B) => valores.push(START_B),
            (None, Conjunto::C) => valores.push(START_C),
            (Some(Conjunto::B), Conjunto::C) => valores.push(CODE_C),
            (Some(Conjunto::C), Conjunto::B) => valores.push(CODE_B),
            _ => {}
        }
        atual = Some(alvo);
    };
    let mut i = 0;
    while i < bytes.len() {
        let mut seq = bytes[i..].iter().take_while(|b| b.is_ascii_digit()).count();
        if tudo_c || seq >= 4 {
            if seq % 2 == 1 {
                usar(&mut valores, Conjunto::B);
                valores.push(usize::from(bytes[i] - 32));
                i += 1;
                seq -= 1;
            }
            usar(&mut valores, Conjunto::C);
            for par in bytes[i..i + seq].chunks(2) {
                valores.push(usize::from(par[0] - b'0') * 10 + usize::from(par[1] - b'0'));
            }
            i += seq;
        } else {
            usar(&mut valores, Conjunto::B);
            valores.push(usize::from(bytes[i] - 32));
            i += 1;
        }
    }
    valores
}

/// Larguras em módulos, alternando barra e espaço, começando por barra (sem zonas de silêncio).
/// Aceita ASCII visível (32–126); dígitos vão em pares no subconjunto C sempre que compensa.
pub fn codificar(texto: &str) -> Result<Vec<u8>, ErroCodigoBarras> {
    if texto.is_empty() || !texto.bytes().all(|b| (32..=126).contains(&b)) {
        return Err(ErroCodigoBarras::Entrada(texto.to_string()));
    }
    let valores = simbolos(texto);
    let checksum = valores
        .iter()
        .enumerate()
        .skip(1)
        .fold(valores[0], |soma, (i, v)| soma + v * i)
        % 103;
    let mut saida = Vec::with_capacity((valores.len() + 1) * 6 + 7);
    for &v in &valores {
        saida.extend(larguras(PADROES[v]));
    }
    saida.extend(larguras(PADROES[checksum]));
    saida.extend(larguras(STOP));
    Ok(saida)
}

/// Lê de volta as larguras geradas por [`codificar`], conferindo start, checksum e stop.
pub fn decodificar(barras: &[u8]) -> Result<String, ErroCodigoBarras> {
    if barras.len() < 6 * 2 + 7 || !(barras.len() - 7).is_multiple_of(6) {
        return Err(ErroCodigoBarras::Estrutura);
    }
    let (simbolos, stop) = barras.split_at(barras.len() - 7);
    if !stop.iter().copied().eq(larguras(STOP)) {
        return Err(ErroCodigoBarras::Estrutura);
    }
    let valores = simbolos
        .chunks(6)
        .enumerate()
        .map(|(i, s)| {
            PADROES
                .iter()
                .position(|p| larguras(p).eq(s.iter().copied()))
                .ok_or(ErroCodigoBarras::Padrao(i))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (&start, resto) = valores.split_first().ok_or(ErroCodigoBarras::Estrutura)?;
    let (&checksum, dados) = resto.split_last().ok_or(ErroCodigoBarras::Estrutura)?;
    let calculado = dados.iter().enumerate().fold(start, |s, (i, v)| s + v * (i + 1)) % 103;
    if checksum != calculado {
        return Err(ErroCodigoBarras::Estrutura);
    }
    let mut conjunto = match start {
        START_B => Conjunto::B,
        START_C => Conjunto::C,
        _ => return Err(ErroCodigoBarras::Estrutura),
    };
    let mut texto = String::new();
    for &v in dados {
        match (conjunto, v) {
            (Conjunto::C, 0..=99) => texto.push_str(&format!("{v:02}")),
            (Conjunto::C, CODE_B) => conjunto = Conjunto::B,
            (Conjunto::B, CODE_C) => conjunto = Conjunto::C,
            (Conjunto::B, 0..=94) => texto.push(char::from(v as u8 + 32)),
            _ => return Err(ErroCodigoBarras::Estrutura),
        }
    }
    Ok(texto)
}

/// Total de módulos.
pub fn modulos(barras: &[u8]) -> u32 {
    barras.iter().map(|&b| u32::from(b)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabela_coerente() {
        for (i, p) in PADROES.iter().enumerate() {
            assert_eq!(p.len(), 6, "{i}");
            assert_eq!(larguras(p).map(u32::from).sum::<u32>(), 11, "{i}");
            assert!(larguras(p).all(|w| (1..=4).contains(&w)), "{i}");
            // As barras (posições pares) somam número par de módulos em todo símbolo do CODE-128.
            assert_eq!(larguras(p).step_by(2).map(u32::from).sum::<u32>() % 2, 0, "{i}");
        }
        let mut unicos = PADROES.to_vec();
        unicos.sort_unstable();
        unicos.dedup();
        assert_eq!(unicos.len(), 106);
        assert_eq!(larguras(STOP).map(u32::from).sum::<u32>(), 13);
    }

    #[test]
    fn exemplo_calculado_a_mao() {
        // "00": start C (105) "211232", valor 0 "212222", checksum (105 + 0×1) mod 103 = 2 "222221", stop.
        let esperado: Vec<u8> = "211232212222222221233111 2"
            .replace(' ', "")
            .bytes()
            .map(|b| b - b'0')
            .collect();
        assert_eq!(codificar("00").unwrap(), esperado);
    }

    #[test]
    fn decodifica_chave() {
        let chave = "35261211222333000181550010000001231123456780";
        let barras = codificar(chave).unwrap();
        // 22 pares + start + checksum = 24 símbolos de 11 módulos, mais o stop de 13.
        assert_eq!(modulos(&barras), 24 * 11 + 13);
        assert_eq!(decodificar(&barras).unwrap(), chave);
        let mut adulterado = barras.clone();
        adulterado.swap(6, 7);
        assert!(decodificar(&adulterado).is_err());
    }

    #[test]
    fn chave_com_cnpj_alfanumerico_mistura_b_e_c() {
        let chave = "35261212ABC34501DE35550010000001231123456780";
        let barras = codificar(chave).unwrap();
        assert_eq!(decodificar(&barras).unwrap(), chave);
        // Começa em C (8 dígitos) e cabe nos 7,5 cm do DANFE com módulo de pelo menos 0,19 mm.
        assert_eq!(barras[..6], *larguras(PADROES[START_C]).collect::<Vec<_>>());
        assert!(7.5 / modulos(&barras) as f32 >= 0.019, "{} módulos", modulos(&barras));
        // Quantidade ímpar de dígitos e texto só com letras também voltam iguais.
        for t in ["123", "ABC", "A1234B", "12345"] {
            assert_eq!(decodificar(&codificar(t).unwrap()).unwrap(), t);
        }
    }

    #[test]
    fn recusa_vazio_ou_fora_do_ascii_visivel() {
        assert!(codificar("").is_err());
        assert!(
            codificar(
                "12
4"
            )
            .is_err()
        );
        assert!(codificar("çã").is_err());
    }
}
