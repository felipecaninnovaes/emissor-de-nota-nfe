//! Campos do cadastro do emitente validados na fronteira: IE, código do município, CEP, CRT e UF.
//!
//! Cada erro diz o campo, para a interface mostrar a mensagem ao lado dele. Nesta fase o emitente
//! só pode ser de SP (spec 0002, R5).

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::Uf;

/// Campo do cadastro recusado e o motivo, já no texto que vai para o usuário.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{campo}: {motivo}")]
pub struct ErroCadastro {
    pub campo: &'static str,
    pub motivo: String,
}

pub(crate) fn erro(campo: &'static str, motivo: impl Into<String>) -> ErroCadastro {
    ErroCadastro {
        campo,
        motivo: motivo.into(),
    }
}

/// Só os dígitos, sem `.`, `-`, `/` e espaços; `None` se sobrar outro caractere.
fn so_digitos(entrada: &str) -> Option<String> {
    let limpo: String = entrada
        .chars()
        .filter(|c| !matches!(c, '.' | '-' | '/' | ' '))
        .collect();
    limpo.chars().all(|c| c.is_ascii_digit()).then_some(limpo)
}

fn digitos(s: &str) -> Vec<u32> {
    s.chars().filter_map(|c| c.to_digit(10)).collect()
}

/// UF do emitente: nesta fase, só SP.
pub fn uf_do_emitente(sigla: &str) -> Result<Uf, ErroCadastro> {
    let uf = Uf::parse(sigla).map_err(|_| erro("UF", format!("{sigla:?} não é uma UF")))?;
    if uf != Uf::Sp {
        return Err(erro("UF", "por enquanto só emitentes de SP são aceitos"));
    }
    Ok(uf)
}

/// Inscrição estadual: a de SP tem 12 dígitos com dois verificadores (algoritmo da SEFAZ-SP), ou
/// `ISENTO`; o formato de produtor rural (`P...`) não vale para pessoa jurídica. A de outra UF é
/// conferida só no formato, de 2 a 14 dígitos ou `ISENTO` (spec 0013, R10).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct InscricaoEstadual(String);

impl InscricaoEstadual {
    pub const ISENTO: &'static str = "ISENTO";

    /// IE de `uf`: a de SP com o dígito verificador, a das outras só no formato.
    pub fn parse(entrada: &str, uf: Uf) -> Result<Self, ErroCadastro> {
        if uf == Uf::Sp {
            Self::parse_sp(entrada)
        } else {
            Self::parse_formato(entrada)
        }
    }

    /// De 2 a 14 dígitos, ou `ISENTO`, sem conferir o verificador da UF.
    pub fn parse_formato(entrada: &str) -> Result<Self, ErroCadastro> {
        if entrada.trim().eq_ignore_ascii_case(Self::ISENTO) {
            return Ok(Self(Self::ISENTO.into()));
        }
        let ie = so_digitos(entrada).ok_or_else(|| erro("IE", "use só números (ou ISENTO)"))?;
        if !(2..=14).contains(&ie.len()) {
            return Err(erro("IE", format!("de 2 a 14 dígitos; vieram {}", ie.len())));
        }
        Ok(Self(ie))
    }

    pub fn parse_sp(entrada: &str) -> Result<Self, ErroCadastro> {
        if entrada.trim().eq_ignore_ascii_case(Self::ISENTO) {
            return Ok(Self(Self::ISENTO.into()));
        }
        let ie = so_digitos(entrada).ok_or_else(|| erro("IE", "use só números (ou ISENTO)"))?;
        if ie.len() != 12 {
            return Err(erro("IE", format!("a IE de SP tem 12 dígitos; vieram {}", ie.len())));
        }
        let d = digitos(&ie);
        let dv = |valores: &[u32], pesos: &[u32]| -> u32 {
            let soma: u32 = valores.iter().zip(pesos).map(|(v, p)| v * p).sum();
            (soma % 11) % 10
        };
        let dv1 = dv(&d[..8], &[1, 3, 4, 5, 6, 7, 8, 10]);
        let dv2 = dv(&d[..11], &[3, 2, 10, 9, 8, 7, 6, 5, 4, 3, 2]);
        if d[8] != dv1 || d[11] != dv2 {
            return Err(erro("IE", "dígito verificador não confere"));
        }
        Ok(Self(ie))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for InscricaoEstadual {
    type Error = ErroCadastro;
    /// Só o formato: a UF, que decide o verificador, não vem junto (a fronteira usa [`Self::parse`]).
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Self::parse_formato(&s)
    }
}

impl From<InscricaoEstadual> for String {
    fn from(ie: InscricaoEstadual) -> String {
        ie.0
    }
}

/// Código IBGE do município (`cMun`): 7 dígitos, os 2 primeiros são o `cUF` e o último é o
/// verificador do IBGE (pesos 1-2 alternados, somando os algarismos de cada produto). Os nove
/// municípios da tabela do IBGE com o verificador fora da regra (de PI, PE, MG, RS e GO) são
/// aceitos pela tabela (spec 0013, R10).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CodigoMunicipio(String);

/// Nome do campo do código do município nos erros (a interface põe a mensagem junto dele).
pub(crate) const CAMPO_MUNICIPIO: &str = "código do município (IBGE)";

impl CodigoMunicipio {
    pub fn parse(entrada: &str, uf: Uf) -> Result<Self, ErroCadastro> {
        const CAMPO: &str = CAMPO_MUNICIPIO;
        let codigo = so_digitos(entrada)
            .filter(|c| c.len() == 7)
            .ok_or_else(|| erro(CAMPO, "são 7 dígitos"))?;
        let d = digitos(&codigo);
        if d[0] * 10 + d[1] != u32::from(uf.codigo()) {
            return Err(erro(CAMPO, format!("não é um município de {uf}")));
        }
        let soma: u32 = d[..6]
            .iter()
            .zip([1, 2, 1, 2, 1, 2])
            .map(|(v, p)| {
                let produto = v * p;
                produto / 10 + produto % 10
            })
            .sum();
        if (10 - soma % 10) % 10 != d[6] && crate::municipios::por_codigo(&codigo).is_none() {
            return Err(erro(CAMPO, "dígito verificador não confere"));
        }
        Ok(Self(codigo))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// CEP com 8 dígitos (aceita `01310-100`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Cep(String);

impl Cep {
    pub fn parse(entrada: &str) -> Result<Self, ErroCadastro> {
        so_digitos(entrada)
            .filter(|c| c.len() == 8)
            .map(Self)
            .ok_or_else(|| erro("CEP", "são 8 dígitos"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Código de regime tributário do emitente (`CRT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub enum Crt {
    SimplesNacional = 1,
    SimplesExcessoSublimite = 2,
    RegimeNormal = 3,
    Mei = 4,
}

impl Crt {
    pub fn parse(codigo: u8) -> Result<Self, ErroCadastro> {
        match codigo {
            1 => Ok(Self::SimplesNacional),
            2 => Ok(Self::SimplesExcessoSublimite),
            3 => Ok(Self::RegimeNormal),
            4 => Ok(Self::Mei),
            _ => Err(erro("CRT", format!("{codigo} não existe; use de 1 a 4"))),
        }
    }

    pub fn codigo(self) -> u8 {
        self as u8
    }

    pub fn descricao(self) -> &'static str {
        match self {
            Self::SimplesNacional => "Simples Nacional",
            Self::SimplesExcessoSublimite => "Simples Nacional, excesso de sublimite de receita bruta",
            Self::RegimeNormal => "Regime Normal",
            Self::Mei => "Simples Nacional, Microempreendedor Individual (MEI)",
        }
    }

    /// O app emite só como Simples Nacional (1) ou Regime Normal (3) (spec 0013, R13).
    pub fn emite(self) -> bool {
        matches!(self, Self::SimplesNacional | Self::RegimeNormal)
    }
}

/// Aviso do cadastro do emitente com CRT 2 ou 4, que não impede de salvar (spec 0013, R13).
pub const AVISO_CRT_SEM_EMISSAO: &str = "o app ainda não emite com este CRT";

impl TryFrom<u8> for Crt {
    type Error = ErroCadastro;
    fn try_from(codigo: u8) -> Result<Self, Self::Error> {
        Self::parse(codigo)
    }
}

impl From<Crt> for u8 {
    fn from(crt: Crt) -> u8 {
        crt.codigo()
    }
}

impl fmt::Display for Crt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} — {}", self.codigo(), self.descricao())
    }
}

/// Código de atividade do Simples Nacional do item (`cAtivSN`, NT 2026.005; spec 0012, R3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum AtividadeSimples {
    /// 01: revenda ou venda de mercadoria industrializada pelo contribuinte (Anexo I).
    #[default]
    Revenda,
    /// 02: demais bens materiais, sem incidência de ICMS (Anexo I).
    DemaisBens,
    /// 03: mercadoria industrializada com incentivo na Zona Franca de Manaus (Anexo II).
    IndustrializadaZfm,
    /// 04: demais bens com industrialização incentivada na Zona Franca de Manaus, sem ICMS (Anexo II).
    DemaisBensZfm,
    /// 90: operação não tributável.
    NaoTributavel,
}

impl AtividadeSimples {
    pub const TODAS: [Self; 5] = [
        Self::Revenda,
        Self::DemaisBens,
        Self::IndustrializadaZfm,
        Self::DemaisBensZfm,
        Self::NaoTributavel,
    ];

    pub fn codigo(self) -> &'static str {
        match self {
            Self::Revenda => "01",
            Self::DemaisBens => "02",
            Self::IndustrializadaZfm => "03",
            Self::DemaisBensZfm => "04",
            Self::NaoTributavel => "90",
        }
    }

    pub fn descricao(self) -> &'static str {
        match self {
            Self::Revenda => "Revenda ou venda de mercadoria industrializada pelo contribuinte (Anexo I)",
            Self::DemaisBens => "Demais bens materiais, sem incidência de ICMS (Anexo I)",
            Self::IndustrializadaZfm => "Mercadoria industrializada com incentivo na Zona Franca de Manaus (Anexo II)",
            Self::DemaisBensZfm => {
                "Demais bens com industrialização incentivada na Zona Franca de Manaus, sem ICMS (Anexo II)"
            }
            Self::NaoTributavel => "Operação não tributável",
        }
    }
}

impl std::str::FromStr for AtividadeSimples {
    type Err = ErroCadastro;
    fn from_str(codigo: &str) -> Result<Self, Self::Err> {
        Self::TODAS
            .into_iter()
            .find(|a| a.codigo() == codigo.trim())
            .ok_or_else(|| erro("atividade no Simples", "escolha 01, 02, 03, 04 ou 90"))
    }
}

impl TryFrom<String> for AtividadeSimples {
    type Error = ErroCadastro;
    fn try_from(codigo: String) -> Result<Self, Self::Error> {
        codigo.parse()
    }
}

impl From<AtividadeSimples> for String {
    fn from(a: AtividadeSimples) -> String {
        a.codigo().to_owned()
    }
}

/// NCM com 8 dígitos (aceita `6109.10.00`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Ncm(String);

impl Ncm {
    pub fn parse(entrada: &str) -> Result<Self, ErroCadastro> {
        so_digitos(entrada)
            .filter(|c| c.len() == 8)
            .map(Self)
            .ok_or_else(|| erro("NCM", "são 8 dígitos"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Documento do destinatário: CNPJ (numérico ou alfanumérico) ou CPF, conforme o tamanho depois de
/// tirar a máscara.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DocumentoPessoa {
    Cnpj(crate::Cnpj),
    Cpf(crate::Cpf),
}

impl DocumentoPessoa {
    pub fn parse(entrada: &str) -> Result<Self, ErroCadastro> {
        const CAMPO: &str = "CPF/CNPJ";
        let limpo: String = entrada
            .chars()
            .filter(|c| !matches!(c, '.' | '-' | '/' | ' '))
            .collect();
        let motivo = |e: crate::DocumentoInvalido| erro(CAMPO, e.to_string());
        match limpo.len() {
            11 => crate::Cpf::parse(&limpo).map(Self::Cpf).map_err(motivo),
            14 => crate::Cnpj::parse(&limpo).map(Self::Cnpj).map_err(motivo),
            n => Err(erro(CAMPO, format!("o CPF tem 11 e o CNPJ 14 caracteres; vieram {n}"))),
        }
    }

    /// `"cpf"` ou `"cnpj"`.
    pub fn tipo(&self) -> &'static str {
        match self {
            Self::Cnpj(_) => "cnpj",
            Self::Cpf(_) => "cpf",
        }
    }

    /// Sem máscara, com letras em maiúsculas.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Cnpj(c) => c.as_str(),
            Self::Cpf(c) => c.as_str(),
        }
    }
}

/// `indIEDest` com a IE do destinatário: 1 exige IE válida da `uf` (a de SP com o verificador);
/// 2 (isento) e 9 (não contribuinte) não aceitam IE. Devolve a IE normalizada, quando houver.
pub fn ie_do_destinatario(
    ind_ie_dest: u8,
    ie: Option<&str>,
    uf: Uf,
) -> Result<Option<InscricaoEstadual>, ErroCadastro> {
    let ie = ie.map(str::trim).filter(|s| !s.is_empty());
    match (ind_ie_dest, ie) {
        (1, None) => Err(erro("IE", "obrigatória para contribuinte do ICMS (indIEDest 1)")),
        (1, Some(ie)) => {
            let ie = InscricaoEstadual::parse(ie, uf)?;
            if ie.as_str() == InscricaoEstadual::ISENTO {
                return Err(erro("IE", "contribuinte isento usa indIEDest 2, sem IE"));
            }
            Ok(Some(ie))
        }
        (2 | 9, None) => Ok(None),
        (2, Some(_)) => Err(erro("IE", "não informe IE para contribuinte isento (indIEDest 2)")),
        (9, Some(_)) => Err(erro("IE", "não informe IE para não contribuinte (indIEDest 9)")),
        (outro, _) => Err(erro("indIEDest", format!("{outro} não existe; use 1, 2 ou 9"))),
    }
}

/// Decimal positivo com vírgula ou ponto e até `casas` casas (no máximo 4), em décimos de
/// milésimo (`"12,5"` → `125000`). Recusa zero, sinal, separador de milhar e casas a mais.
pub fn decimal_e4(campo: &'static str, entrada: &str, casas: usize) -> Result<u64, ErroCadastro> {
    let valor = decimal_e4_com_zero(campo, entrada, casas)?;
    if valor == 0 {
        return Err(erro(campo, "deve ser maior que zero"));
    }
    Ok(valor)
}

/// Alíquota em % com até 4 casas, de 0 a 100, em décimos de milésimo de ponto percentual
/// (`"3,25"` → `32500`). Vazio é `None` (spec 0012, R2).
pub fn aliquota_e4_opcional(campo: &'static str, entrada: &str) -> Result<Option<u32>, ErroCadastro> {
    if entrada.trim().is_empty() {
        return Ok(None);
    }
    let valor = decimal_e4_com_zero(campo, entrada, 4)?;
    if valor > 100 * 10_000 {
        return Err(erro(campo, "de 0 a 100"));
    }
    // Até 1.000.000: cabe em `u32`.
    Ok(Some(u32::try_from(valor).map_err(|_| erro(campo, "de 0 a 100"))?))
}

pub(crate) fn decimal_e4_com_zero(campo: &'static str, entrada: &str, casas: usize) -> Result<u64, ErroCadastro> {
    debug_assert!(casas <= 4);
    let t = entrada.trim().replace(',', ".");
    let (inteira, fracao) = t.split_once('.').unwrap_or((&t, ""));
    if inteira.is_empty() || !inteira.chars().all(|c| c.is_ascii_digit()) || !fracao.chars().all(|c| c.is_ascii_digit())
    {
        return Err(erro(campo, "use só números, com vírgula para as casas decimais"));
    }
    if fracao.len() > casas {
        return Err(erro(campo, format!("no máximo {casas} casas decimais")));
    }
    if inteira.len() > 11 {
        return Err(erro(campo, "valor grande demais"));
    }
    let inteira: u64 = inteira.parse().map_err(|_| erro(campo, "valor grande demais"))?;
    let fracao: u64 = format!("{fracao:0<4}").parse().unwrap_or(0);
    Ok(inteira * 10_000 + fracao)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec 0012, CA7.
    #[test]
    fn aliquota_efetiva_de_0_a_100() {
        let a = |t| aliquota_e4_opcional("alíquota", t);
        assert_eq!(a("").unwrap(), None);
        assert_eq!(a("  ").unwrap(), None);
        assert_eq!(a("0").unwrap(), Some(0));
        assert_eq!(a("100").unwrap(), Some(1_000_000));
        assert_eq!(a("3,25").unwrap(), Some(32_500));
        assert_eq!(a("0.5").unwrap(), Some(5_000));
        assert_eq!(a("12,3456").unwrap(), Some(123_456));
        for ruim in ["-1", "100,0001", "abc", "1,23456", "1.000,5"] {
            assert_eq!(a(ruim).unwrap_err().campo, "alíquota", "{ruim}");
        }
    }

    /// Spec 0012, CA9 (código fora da lista).
    #[test]
    fn atividade_simples_so_da_lista() {
        assert_eq!(AtividadeSimples::default().codigo(), "01");
        for a in AtividadeSimples::TODAS {
            assert_eq!(a.codigo().parse::<AtividadeSimples>().unwrap(), a);
        }
        for ruim in ["05", "", "1", "001"] {
            assert!(ruim.parse::<AtividadeSimples>().is_err(), "{ruim:?}");
        }
        assert_eq!(
            serde_json::to_string(&AtividadeSimples::NaoTributavel).unwrap(),
            "\"90\""
        );
        assert!(serde_json::from_str::<AtividadeSimples>("\"05\"").is_err());
    }

    #[test]
    fn ncm_com_8_digitos() {
        assert_eq!(Ncm::parse("6109.10.00").unwrap().as_str(), "61091000");
        assert_eq!(Ncm::parse("6109100").unwrap_err().campo, "NCM");
        assert_eq!(Ncm::parse("6109100a").unwrap_err().campo, "NCM");
    }

    #[test]
    fn documento_do_destinatario() {
        let cpf = DocumentoPessoa::parse("529.982.247-25").unwrap();
        assert_eq!((cpf.tipo(), cpf.as_str()), ("cpf", "52998224725"));
        let cnpj = DocumentoPessoa::parse("12.abc.345/01de-35").unwrap();
        assert_eq!((cnpj.tipo(), cnpj.as_str()), ("cnpj", "12ABC34501DE35"));
        for doc in ["529.982.247-24", "11222333000182", "123"] {
            assert_eq!(DocumentoPessoa::parse(doc).unwrap_err().campo, "CPF/CNPJ", "{doc}");
        }
    }

    #[test]
    fn regra_do_ind_ie_dest() {
        assert_eq!(
            ie_do_destinatario(1, Some("110.042.490.114"), Uf::Sp)
                .unwrap()
                .unwrap()
                .as_str(),
            "110042490114"
        );
        assert_eq!(ie_do_destinatario(2, None, Uf::Sp).unwrap(), None);
        assert_eq!(ie_do_destinatario(9, Some("  "), Uf::Sp).unwrap(), None);
        for (ind, ie, campo) in [
            (1, None, "IE"),
            (1, Some("ISENTO"), "IE"),
            (1, Some("110042490115"), "IE"),
            (2, Some("110042490114"), "IE"),
            (9, Some("110042490114"), "IE"),
            (3, None, "indIEDest"),
        ] {
            assert_eq!(
                ie_do_destinatario(ind, ie, Uf::Sp).unwrap_err().campo,
                campo,
                "{ind} {ie:?}"
            );
        }
    }

    /// Spec 0013, R10 e CA7: a IE de outra UF é conferida só no formato; a de SP, com o verificador.
    #[test]
    fn ie_por_uf() {
        let mg = Uf::parse("MG").unwrap();
        assert_eq!(
            ie_do_destinatario(1, Some("0623079040081"), mg)
                .unwrap()
                .unwrap()
                .as_str(),
            "0623079040081"
        );
        assert_eq!(
            InscricaoEstadual::parse("062.307.904/0081", mg).unwrap().as_str(),
            "0623079040081"
        );
        assert_eq!(InscricaoEstadual::parse("isento", mg).unwrap().as_str(), "ISENTO");
        for ruim in ["1", "123456789012345", "06230790400A1"] {
            assert_eq!(InscricaoEstadual::parse(ruim, mg).unwrap_err().campo, "IE", "{ruim}");
        }
        // ISENTO continua recusado com indIEDest 1, como hoje.
        assert_eq!(ie_do_destinatario(1, Some("ISENTO"), mg).unwrap_err().campo, "IE");
        // A de SP continua com o verificador.
        assert!(ie_do_destinatario(1, Some("110042490115"), Uf::Sp).is_err());
        assert!(InscricaoEstadual::parse("0623079040081", Uf::Sp).is_err());
    }

    #[test]
    fn decimal_com_ate_4_casas() {
        assert_eq!(decimal_e4("Quantidade", "1", 4).unwrap(), 10_000);
        assert_eq!(decimal_e4("Quantidade", "1,5", 4).unwrap(), 15_000);
        assert_eq!(decimal_e4("Preço", "12.3456", 4).unwrap(), 123_456);
        for (entrada, trecho) in [
            ("0", "maior que zero"),
            ("0,0000", "maior que zero"),
            ("1,23456", "4 casas"),
            ("-1", "só números"),
            ("1.000,00", "só números"),
            ("", "só números"),
            ("123456789012", "grande demais"),
        ] {
            let e = decimal_e4("Preço", entrada, 4).unwrap_err();
            assert!(e.motivo.contains(trecho), "{entrada:?}: {e}");
        }
        assert!(decimal_e4("Preço", "1,234", 2).unwrap_err().motivo.contains("2 casas"));
    }

    #[test]
    fn ie_sp_valida_com_e_sem_mascara() {
        assert_eq!(
            InscricaoEstadual::parse_sp("110.042.490.114").unwrap().as_str(),
            "110042490114"
        );
        assert_eq!(
            InscricaoEstadual::parse_sp("110042490114").unwrap().as_str(),
            "110042490114"
        );
        assert_eq!(InscricaoEstadual::parse_sp("isento").unwrap().as_str(), "ISENTO");
    }

    #[test]
    fn ie_sp_invalida_diz_o_campo() {
        for (ie, trecho) in [
            ("110042490115", "verificador"),
            ("110042491114", "verificador"),
            ("11004249011", "12 dígitos"),
            ("P-01100424.3/002", "só números"),
            ("ABC", "só números"),
        ] {
            let e = InscricaoEstadual::parse_sp(ie).unwrap_err();
            assert_eq!(e.campo, "IE");
            assert!(e.motivo.contains(trecho), "{ie}: {e}");
        }
    }

    #[test]
    fn codigo_do_municipio() {
        assert_eq!(CodigoMunicipio::parse("3550308", Uf::Sp).unwrap().as_str(), "3550308");
        assert!(CodigoMunicipio::parse("3509502", Uf::Sp).is_ok()); // Campinas
        for (codigo, trecho) in [
            ("3550307", "verificador"),
            ("355030", "7 dígitos"),
            ("35503080", "7 dígitos"),
            ("3304557", "SP"), // Rio de Janeiro
            ("35a0308", "7 dígitos"),
        ] {
            let e = CodigoMunicipio::parse(codigo, Uf::Sp).unwrap_err();
            assert!(e.to_string().starts_with("código do município"), "{e}");
            assert!(e.motivo.contains(trecho), "{codigo}: {e}");
        }
    }

    /// Spec 0013, R10: os municípios de outras UFs, inclusive os da tabela com o verificador fora
    /// da regra.
    #[test]
    fn codigo_do_municipio_de_outras_ufs() {
        let uf = |s| Uf::parse(s).unwrap();
        assert!(CodigoMunicipio::parse("3106200", uf("MG")).is_ok()); // Belo Horizonte
        assert!(CodigoMunicipio::parse("2201919", uf("PI")).is_ok()); // Bom Princípio do Piauí
        assert!(CodigoMunicipio::parse("5203939", uf("GO")).is_ok()); // Buriti de Goiás
        assert!(CodigoMunicipio::parse("3106200", Uf::Sp).is_err());
        assert!(CodigoMunicipio::parse("3106201", uf("MG")).is_err());
    }

    #[test]
    fn cep() {
        assert_eq!(Cep::parse("01310-100").unwrap().as_str(), "01310100");
        assert_eq!(Cep::parse("0131010").unwrap_err().campo, "CEP");
        assert_eq!(Cep::parse("01310-10a").unwrap_err().campo, "CEP");
    }

    #[test]
    fn crt_de_1_a_4() {
        assert_eq!(Crt::parse(1).unwrap(), Crt::SimplesNacional);
        assert_eq!(Crt::parse(4).unwrap(), Crt::Mei);
        for c in [0, 5] {
            assert_eq!(Crt::parse(c).unwrap_err().campo, "CRT");
        }
    }

    /// Spec 0013, CA18a: só os CRTs 1 e 3 emitem; 2 e 4 ganham o aviso no cadastro.
    #[test]
    fn so_crt_1_e_3_emitem() {
        let emitem: Vec<u8> = (1..=4).filter(|c| Crt::parse(*c).unwrap().emite()).collect();
        assert_eq!(emitem, [1, 3]);
    }

    #[test]
    fn uf_do_emitente_so_sp() {
        assert_eq!(uf_do_emitente("sp").unwrap(), Uf::Sp);
        assert_eq!(uf_do_emitente("RJ").unwrap_err().campo, "UF");
        assert_eq!(uf_do_emitente("XX").unwrap_err().campo, "UF");
    }
}
