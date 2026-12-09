//! Valores, documentos e datas do XML no formato do DANFE (spec 0007, R9).
//!
//! Funções puras sobre o texto do `procNFe`. Nada é deduzido: campo vazio sai vazio, e um valor
//! fora do formato esperado sai como está no XML, para não esconder nem inventar informação.

/// Número decimal do XML com vírgula e ponto de milhar, nas casas do XML: `"1234.56"` →
/// `"1.234,56"`, `"2.0000"` → `"2,0000"`.
pub fn decimal(v: &str) -> String {
    let (inteiro, fracao) = v.split_once('.').unwrap_or((v, ""));
    let so_digitos = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if inteiro.is_empty() || !so_digitos(inteiro) || !so_digitos(fracao) {
        return v.to_owned();
    }
    let mut saida = milhar(inteiro);
    if v.contains('.') {
        saida.push(',');
        saida.push_str(fracao);
    }
    saida
}

/// Agrupa os dígitos de 3 em 3 com ponto.
fn milhar(digitos: &str) -> String {
    let n = digitos.len();
    let mut saida = String::with_capacity(n + n / 3);
    for (i, c) in digitos.chars().enumerate() {
        if i > 0 && (n - i).is_multiple_of(3) {
            saida.push('.');
        }
        saida.push(c);
    }
    saida
}

/// Alíquota com as casas do XML, sem zeros à direita depois da 2ª casa: `"0.1000"` → `"0,10%"`,
/// `"17.1234"` → `"17,1234%"`, `"12"` → `"12,00%"`.
pub fn aliquota(v: &str) -> String {
    if v.is_empty() {
        return String::new();
    }
    let (inteiro, fracao) = v.split_once('.').unwrap_or((v, ""));
    if inteiro.is_empty() || !format!("{inteiro}{fracao}").bytes().all(|b| b.is_ascii_digit()) {
        return v.to_owned();
    }
    let mut fracao = fracao.trim_end_matches('0').to_owned();
    while fracao.len() < 2 {
        fracao.push('0');
    }
    let numero = decimal(&format!("{inteiro}.{fracao}"));
    format!("{numero}%")
}

/// Aplica `mascara` (`#` = um caractere de `v`) se `v` tem o tamanho da máscara e só caracteres
/// aceitos por `aceito`; senão devolve `v` como está.
fn mascarar(v: &str, mascara: &str, aceito: impl Fn(u8) -> bool) -> String {
    let posicoes = mascara.bytes().filter(|&b| b == b'#').count();
    if v.len() != posicoes || !v.bytes().all(aceito) {
        return v.to_owned();
    }
    let mut chars = v.chars();
    mascara
        .chars()
        .map(|m| if m == '#' { chars.next().unwrap_or(m) } else { m })
        .collect()
}

/// CNPJ, numérico ou alfanumérico: `"11222333000181"` → `"11.222.333/0001-81"`.
pub fn cnpj(v: &str) -> String {
    mascarar(v, "##.###.###/####-##", |b| {
        b.is_ascii_digit() || b.is_ascii_uppercase()
    })
}

/// CPF: `"12345678909"` → `"123.456.789-09"`.
pub fn cpf(v: &str) -> String {
    mascarar(v, "###.###.###-##", |b| b.is_ascii_digit())
}

/// CNPJ (14 caracteres) ou CPF (11 dígitos), pelo tamanho.
pub fn documento(v: &str) -> String {
    if v.len() == 11 { cpf(v) } else { cnpj(v) }
}

/// CEP: `"01001000"` → `"01001-000"`.
pub fn cep(v: &str) -> String {
    mascarar(v, "#####-###", |b| b.is_ascii_digit())
}

/// Telefone com DDD: 10 dígitos → `"(11) 3000-0000"`, 11 dígitos → `"(11) 93000-0000"`.
pub fn fone(v: &str) -> String {
    let digito = |b: u8| b.is_ascii_digit();
    match v.len() {
        10 => mascarar(v, "(##) ####-####", digito),
        11 => mascarar(v, "(##) #####-####", digito),
        _ => v.to_owned(),
    }
}

/// Número da NF-e com 9 dígitos em grupos de 3: `"123"` → `"000.000.123"`.
pub fn numero_nf(v: &str) -> String {
    if v.is_empty() || v.len() > 9 || !v.bytes().all(|b| b.is_ascii_digit()) {
        return v.to_owned();
    }
    milhar(&format!("{v:0>9}"))
}

/// Série com 3 dígitos: `"1"` → `"001"`.
pub fn serie(v: &str) -> String {
    if v.is_empty() || v.len() > 3 || !v.bytes().all(|b| b.is_ascii_digit()) {
        return v.to_owned();
    }
    format!("{v:0>3}")
}

/// Data e hora do XML (`AAAA-MM-DDThh:mm:ss±hh:mm`), se estiver nesse formato.
fn data_hora(iso: &str) -> Option<(&str, &str, &str, &str)> {
    let b = iso.as_bytes();
    let digitos = |r: std::ops::Range<usize>| b.get(r).is_some_and(|s| s.iter().all(u8::is_ascii_digit));
    let ok = b.len() >= 19
        && digitos(0..4)
        && b[4] == b'-'
        && digitos(5..7)
        && b[7] == b'-'
        && digitos(8..10)
        && b[10] == b'T'
        && digitos(11..13)
        && b[13] == b':'
        && digitos(14..16)
        && b[16] == b':'
        && digitos(17..19);
    ok.then(|| (&iso[0..4], &iso[5..7], &iso[8..10], &iso[11..19]))
}

/// Data no fuso do próprio XML: `"2026-12-01T10:00:00-03:00"` → `"01/12/2026"`.
pub fn data(iso: &str) -> String {
    data_hora(iso).map_or_else(String::new, |(a, m, d, _)| format!("{d}/{m}/{a}"))
}

/// Hora no fuso do próprio XML: `"2026-12-01T10:00:00-03:00"` → `"10:00:00"`.
pub fn hora(iso: &str) -> String {
    data_hora(iso).map_or_else(String::new, |(_, _, _, h)| h.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_com_milhar_e_casas_do_xml() {
        assert_eq!(decimal("1234.56"), "1.234,56");
        assert_eq!(decimal("0.10"), "0,10");
        assert_eq!(decimal("100.00"), "100,00");
        assert_eq!(decimal("1234567890123.45"), "1.234.567.890.123,45");
        assert_eq!(decimal("2.0000"), "2,0000");
        assert_eq!(decimal("12.3456"), "12,3456");
        assert_eq!(decimal("1000"), "1.000");
        assert_eq!(decimal(""), "");
        // Fora do formato: sai como está, sem inventar.
        assert_eq!(decimal("abc"), "abc");
        assert_eq!(decimal(".5"), ".5");
    }

    #[test]
    fn aliquota_sem_zeros_a_direita_depois_da_segunda_casa() {
        assert_eq!(aliquota("0.1000"), "0,10%");
        assert_eq!(aliquota("0.9000"), "0,90%");
        assert_eq!(aliquota("0.0000"), "0,00%");
        assert_eq!(aliquota("17.1234"), "17,1234%");
        assert_eq!(aliquota("12.5000"), "12,50%");
        assert_eq!(aliquota("12"), "12,00%");
        assert_eq!(aliquota("0.05"), "0,05%");
        assert_eq!(aliquota(""), "");
        assert_eq!(aliquota("abc"), "abc");
    }

    /// Spec 0007, CA11 (formato): o CNPJ alfanumérico sai com a mesma máscara.
    #[test]
    fn documentos() {
        assert_eq!(cnpj("11222333000181"), "11.222.333/0001-81");
        assert_eq!(cnpj("12ABC34501DE35"), "12.ABC.345/01DE-35");
        assert_eq!(cpf("12345678909"), "123.456.789-09");
        assert_eq!(documento("12ABC34501DE35"), "12.ABC.345/01DE-35");
        assert_eq!(documento("12345678909"), "123.456.789-09");
        assert_eq!(documento(""), "");
        // Tamanho ou caractere inesperado: cru.
        assert_eq!(cnpj("1122233300018"), "1122233300018");
        assert_eq!(cnpj("12abc34501de35"), "12abc34501de35");
        assert_eq!(cpf("1234567890A"), "1234567890A");
    }

    #[test]
    fn cep_e_fone() {
        assert_eq!(cep("01001000"), "01001-000");
        assert_eq!(cep("0100100"), "0100100");
        assert_eq!(fone("1130000000"), "(11) 3000-0000");
        assert_eq!(fone("11930000000"), "(11) 93000-0000");
        assert_eq!(fone("300000"), "300000");
        assert_eq!(fone(""), "");
    }

    #[test]
    fn numero_e_serie() {
        assert_eq!(numero_nf("123"), "000.000.123");
        assert_eq!(numero_nf("999999999"), "999.999.999");
        assert_eq!(numero_nf("1"), "000.000.001");
        assert_eq!(numero_nf(""), "");
        assert_eq!(serie("1"), "001");
        assert_eq!(serie("999"), "999");
        assert_eq!(serie(""), "");
    }

    #[test]
    fn data_e_hora_no_fuso_do_xml() {
        assert_eq!(data("2026-12-01T10:00:00-03:00"), "01/12/2026");
        assert_eq!(hora("2026-12-01T10:00:00-03:00"), "10:00:00");
        assert_eq!(hora("2026-12-01T23:59:58-02:00"), "23:59:58");
        assert_eq!(data(""), "");
        assert_eq!(hora("2026-12-01"), "");
        assert_eq!(data("01/12/2026"), "");
    }
}
