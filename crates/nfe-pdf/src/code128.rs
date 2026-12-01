//! Código de barras CODE-128 subconjunto C (pares de dígitos), usado no DANFE para a chave de
//! acesso (spec 0001, R13). Sem dependência: a tabela de padrões é a da ISO/IEC 15417.
//!
//! Cada símbolo tem 3 barras e 3 espaços alternados, com larguras de 1 a 4 módulos somando 11; o
//! stop tem 7 elementos (13 módulos). Símbolos: start C (105), um valor 00–99 por par de dígitos,
//! checksum (start + Σ valor × posição, módulo 103) e stop.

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
const START_C: usize = 105;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroCodigoBarras {
    #[error("o subconjunto C só codifica uma quantidade par de dígitos (recebido {0:?})")]
    Entrada(String),
    #[error("padrão de barras inválido na posição {0}")]
    Padrao(usize),
    #[error("start, checksum ou stop não conferem")]
    Estrutura,
}

fn larguras(padrao: &str) -> impl Iterator<Item = u8> + '_ {
    padrao.bytes().map(|b| b - b'0')
}

/// Larguras em módulos, alternando barra e espaço, começando por barra (sem zonas de silêncio).
pub fn codificar(digitos: &str) -> Result<Vec<u8>, ErroCodigoBarras> {
    if digitos.is_empty() || !digitos.len().is_multiple_of(2) || !digitos.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ErroCodigoBarras::Entrada(digitos.to_string()));
    }
    let valores: Vec<usize> = digitos
        .as_bytes()
        .chunks(2)
        .map(|p| usize::from(p[0] - b'0') * 10 + usize::from(p[1] - b'0'))
        .collect();
    let checksum = valores
        .iter()
        .enumerate()
        .fold(START_C, |soma, (i, v)| soma + v * (i + 1))
        % 103;
    let mut saida = Vec::with_capacity((valores.len() + 2) * 6 + 7);
    saida.extend(larguras(PADROES[START_C]));
    for v in valores {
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
    if start != START_C || checksum != calculado || dados.iter().any(|&v| v > 99) {
        return Err(ErroCodigoBarras::Estrutura);
    }
    Ok(dados.iter().map(|v| format!("{v:02}")).collect())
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
    fn recusa_entrada_impar_ou_nao_numerica() {
        assert!(codificar("123").is_err());
        assert!(codificar("12AB").is_err());
        assert!(codificar("").is_err());
    }
}
