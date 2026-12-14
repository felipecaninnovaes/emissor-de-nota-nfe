//! Tributação do produto (spec 0013): origem da mercadoria, CFOP, CSOSN, CST do ICMS, código de
//! benefício fiscal (`cBenef`), CST do IBS/CBS e `cClassTrib`.
//!
//! O app confere a forma e a coerência dos códigos (dígitos, prefixos, CST × campos), não se são os
//! certos para o produto: isso é da contabilidade (spec 0013, Restrições).

use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::cadastro::{ErroCadastro, decimal_e4_com_zero, erro};

/// Enum de códigos de uma lista fechada do leiaute, com a descrição de cada um, o campo dos erros e
/// serde pelo código (como `AtividadeSimples`).
macro_rules! lista_de_codigos {
    (
        $(#[$meta:meta])*
        $nome:ident, campo = $campo:literal {
            $($(#[$vmeta:meta])* $variante:ident = $codigo:literal, $descricao:literal;)+
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub enum $nome {
            $($(#[$vmeta])* $variante,)+
        }

        impl $nome {
            /// Nome do campo nos erros (a interface põe a mensagem junto dele).
            pub const CAMPO: &'static str = $campo;
            pub const TODAS: &'static [Self] = &[$(Self::$variante),+];

            pub fn codigo(self) -> &'static str {
                match self {
                    $(Self::$variante => $codigo,)+
                }
            }

            pub fn descricao(self) -> &'static str {
                match self {
                    $(Self::$variante => $descricao,)+
                }
            }
        }

        impl FromStr for $nome {
            type Err = ErroCadastro;
            fn from_str(codigo: &str) -> Result<Self, Self::Err> {
                let codigo = codigo.trim();
                Self::TODAS.iter().copied().find(|c| c.codigo() == codigo).ok_or_else(|| {
                    let lista: Vec<&str> = Self::TODAS.iter().map(|c| c.codigo()).collect();
                    erro($campo, format!("escolha um da lista ({})", lista.join(", ")))
                })
            }
        }

        impl TryFrom<String> for $nome {
            type Error = ErroCadastro;
            fn try_from(codigo: String) -> Result<Self, Self::Error> {
                codigo.parse()
            }
        }

        impl From<$nome> for String {
            fn from(c: $nome) -> String {
                c.codigo().to_owned()
            }
        }
    };
}

lista_de_codigos! {
    /// Origem da mercadoria (`orig`; spec 0013, R1). Padrão: 0.
    #[derive(Default)]
    Origem, campo = "origem" {
        #[default]
        Nacional = "0", "Nacional, exceto as indicadas nos códigos 3, 4, 5 e 8";
        EstrangeiraImportacaoDireta = "1", "Estrangeira, importação direta, exceto a indicada no código 6";
        EstrangeiraMercadoInterno = "2", "Estrangeira, adquirida no mercado interno, exceto a indicada no código 7";
        NacionalImportacaoAte70 = "3",
            "Nacional, com conteúdo de importação superior a 40% e inferior ou igual a 70%";
        NacionalProcessoBasico = "4", "Nacional, produzida conforme os processos produtivos básicos (PPB)";
        NacionalImportacaoAte40 = "5", "Nacional, com conteúdo de importação inferior ou igual a 40%";
        EstrangeiraDiretaSemSimilar = "6",
            "Estrangeira, importação direta, sem similar nacional, constante em lista da CAMEX e gás natural";
        EstrangeiraInternoSemSimilar = "7",
            "Estrangeira, adquirida no mercado interno, sem similar nacional, constante em lista da CAMEX e gás \
             natural";
        NacionalImportacaoAcima70 = "8", "Nacional, com conteúdo de importação superior a 70%";
    }
}

impl Origem {
    /// Origens com a alíquota interestadual de 4% (Resolução do Senado 13/2012; spec 0013, R16).
    pub fn importada_4_por_cento(self) -> bool {
        matches!(
            self,
            Self::EstrangeiraImportacaoDireta
                | Self::EstrangeiraMercadoInterno
                | Self::NacionalImportacaoAte70
                | Self::NacionalImportacaoAcima70
        )
    }
}

lista_de_codigos! {
    /// CSOSN do ICMS no Simples Nacional (CRT 1; spec 0013, R3). Sem ST: 201, 202, 203, 500 e 900
    /// ficam de fora.
    Csosn, campo = "CSOSN" {
        ComCredito = "101", "Tributada pelo Simples Nacional com permissão de crédito";
        SemCredito = "102", "Tributada pelo Simples Nacional sem permissão de crédito";
        IsencaoFaixa = "103", "Isenção do ICMS no Simples Nacional para faixa de receita bruta";
        Imune = "300", "Imune";
        NaoTributada = "400", "Não tributada pelo Simples Nacional";
    }
}

/// Se um campo do produto é pedido pelo CST do ICMS (spec 0013, R4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Exigencia {
    Obrigatorio,
    Opcional,
    /// O campo não é gravado.
    NaoUsa,
}

lista_de_codigos! {
    /// CST do ICMS no Regime Normal (CRT 3; spec 0013, R4). Sem ST: 10, 30, 60 e 70 ficam de fora.
    CstIcms, campo = "CST do ICMS" {
        Integral = "00", "Tributada integralmente";
        ReducaoBase = "20", "Com redução de base de cálculo";
        Isenta = "40", "Isenta";
        NaoTributada = "41", "Não tributada";
        Suspensao = "50", "Suspensão";
        Diferimento = "51", "Diferimento";
        Outras = "90", "Outras";
    }
}

impl CstIcms {
    /// Alíquota interna do ICMS (`pICMS`).
    pub fn aliquota(self) -> Exigencia {
        match self {
            Self::Integral | Self::ReducaoBase | Self::Diferimento => Exigencia::Obrigatorio,
            Self::Outras => Exigencia::Opcional,
            Self::Isenta | Self::NaoTributada | Self::Suspensao => Exigencia::NaoUsa,
        }
    }

    /// Percentual de redução da base (`pRedBC`).
    pub fn reducao(self) -> Exigencia {
        match self {
            Self::ReducaoBase => Exigencia::Obrigatorio,
            Self::Diferimento | Self::Outras => Exigencia::Opcional,
            _ => Exigencia::NaoUsa,
        }
    }

    /// Percentual diferido (`pDif`).
    pub fn diferimento(self) -> Exigencia {
        match self {
            Self::Diferimento => Exigencia::Obrigatorio,
            _ => Exigencia::NaoUsa,
        }
    }

    /// O código de benefício fiscal (`cBenef`) é obrigatório (spec 0013, R5).
    pub fn exige_cbenef(self) -> bool {
        !matches!(self, Self::Integral)
    }
}

lista_de_codigos! {
    /// CST do IBS/CBS aceito pelo app (spec 0013, R6). Padrão: 000.
    #[derive(Default)]
    CstIbsCbs, campo = "CST do IBS/CBS" {
        #[default]
        Integral = "000", "Tributação integral";
        AliquotaReduzida = "200", "Alíquota reduzida";
        Imunidade = "410", "Imunidade e não incidência";
    }
}

impl CstIbsCbs {
    /// Pede a redução da alíquota (`pRedAliq`).
    pub fn exige_reducao(self) -> bool {
        self == Self::AliquotaReduzida
    }
}

/// CFOP com 4 dígitos (spec 0013, R2 e R11).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Cfop(String);

impl Cfop {
    /// CFOP de 4 dígitos que começa com `prefixo` (5 dentro da UF, 6 fora). Erro no `campo`.
    pub fn parse(campo: &'static str, entrada: &str, prefixo: char) -> Result<Self, ErroCadastro> {
        let t = entrada.trim();
        if t.len() != 4 || !t.chars().all(|c| c.is_ascii_digit()) {
            return Err(erro(campo, "são 4 dígitos"));
        }
        if !t.starts_with(prefixo) {
            return Err(erro(campo, format!("começa com {prefixo}")));
        }
        Ok(Self(t.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Código de benefício fiscal (`cBenef`): 8 ou 10 caracteres visíveis, sem espaço, ou o texto
/// `SEM CBENEF` (padrão do XSD; spec 0013, R5).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CodigoBeneficio(String);

impl CodigoBeneficio {
    pub const CAMPO: &'static str = "cBenef";
    pub const SEM_CBENEF: &'static str = "SEM CBENEF";

    pub fn parse(entrada: &str) -> Result<Self, ErroCadastro> {
        let t = entrada.trim();
        if t.eq_ignore_ascii_case(Self::SEM_CBENEF) {
            return Ok(Self(Self::SEM_CBENEF.into()));
        }
        // `[!-ÿ]`: de U+0021 a U+00FF, o que deixa de fora o espaço e os controles.
        let validos = t.chars().all(|c| ('!'..='\u{ff}').contains(&c));
        let n = t.chars().count();
        if !validos || !(n == 8 || n == 10) {
            return Err(erro(Self::CAMPO, "8 ou 10 caracteres sem espaço, ou SEM CBENEF"));
        }
        Ok(Self(t.to_owned()))
    }

    /// Vazio é `None`.
    pub fn opcional(entrada: Option<&str>) -> Result<Option<Self>, ErroCadastro> {
        match entrada.map(str::trim).filter(|s| !s.is_empty()) {
            None => Ok(None),
            Some(t) => Self::parse(t).map(Some),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// `cClassTrib`: 6 dígitos que começam pelos 3 do CST do IBS/CBS (spec 0013, R6).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ClassTrib(String);

impl ClassTrib {
    pub const CAMPO: &'static str = "cClassTrib";

    pub fn parse(entrada: &str, cst: CstIbsCbs) -> Result<Self, ErroCadastro> {
        let t = entrada.trim();
        if t.len() != 6 || !t.chars().all(|c| c.is_ascii_digit()) {
            return Err(erro(Self::CAMPO, "são 6 dígitos"));
        }
        if !t.starts_with(cst.codigo()) {
            return Err(erro(
                Self::CAMPO,
                format!("começa pelos 3 dígitos do CST ({})", cst.codigo()),
            ));
        }
        Ok(Self(t.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Redução de alíquota em %, maior que 0 e menor que 100, até 4 casas, em décimos de milésimo de
/// ponto percentual (`pRedAliq`; spec 0013, R6).
pub fn reducao_e4(campo: &'static str, entrada: &str) -> Result<u32, ErroCadastro> {
    if entrada.trim().is_empty() {
        return Err(erro(campo, "obrigatório"));
    }
    let valor = decimal_e4_com_zero(campo, entrada, 4)?;
    if valor == 0 || valor >= 100 * 10_000 {
        return Err(erro(campo, "maior que 0 e menor que 100"));
    }
    // Menor que 1.000.000: cabe em `u32`.
    u32::try_from(valor).map_err(|_| erro(campo, "maior que 0 e menor que 100"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec 0013, CA2.
    #[test]
    fn cfop_com_prefixo_do_destino() {
        let interno = |t| Cfop::parse("CFOP dentro de SP", t, '5');
        let fora = |t| Cfop::parse("CFOP para fora de SP", t, '6');
        assert_eq!(interno("5405").unwrap().as_str(), "5405");
        assert_eq!(interno(" 5102 ").unwrap().as_str(), "5102");
        assert_eq!(fora("6405").unwrap().as_str(), "6405");
        for ruim in ["6102", "510", "51a2", "51020", ""] {
            assert_eq!(interno(ruim).unwrap_err().campo, "CFOP dentro de SP", "{ruim:?}");
        }
        let e = fora("5102").unwrap_err();
        assert_eq!(e.campo, "CFOP para fora de SP");
        assert!(e.motivo.contains("começa com 6"), "{e}");
    }

    /// Spec 0013, CA4.
    #[test]
    fn cbenef_8_ou_10_ou_sem_cbenef() {
        for bom in ["SP123456", "SP12345678", "SEM CBENEF"] {
            assert_eq!(CodigoBeneficio::parse(bom).unwrap().as_str(), bom);
        }
        assert_eq!(CodigoBeneficio::parse("sem cbenef").unwrap().as_str(), "SEM CBENEF");
        for ruim in ["SP1234", "SP 123456", "SP1234567", "SP123456789012", "SP12345\u{100}"] {
            assert_eq!(CodigoBeneficio::parse(ruim).unwrap_err().campo, "cBenef", "{ruim:?}");
        }
        assert_eq!(CodigoBeneficio::opcional(None).unwrap(), None);
        assert_eq!(CodigoBeneficio::opcional(Some("  ")).unwrap(), None);
        assert!(CodigoBeneficio::opcional(Some("SP1234")).is_err());
    }

    /// Spec 0013, CA5 (prefixo do `cClassTrib`).
    #[test]
    fn class_trib_comeca_pelo_cst() {
        assert_eq!(
            ClassTrib::parse("000001", CstIbsCbs::Integral).unwrap().as_str(),
            "000001"
        );
        assert!(ClassTrib::parse("410001", CstIbsCbs::Imunidade).is_ok());
        assert!(ClassTrib::parse("200003", CstIbsCbs::AliquotaReduzida).is_ok());
        let e = ClassTrib::parse("000001", CstIbsCbs::AliquotaReduzida).unwrap_err();
        assert_eq!(e.campo, "cClassTrib");
        assert!(e.motivo.contains("200"), "{e}");
        for ruim in ["00001", "0000011", "00000a"] {
            assert_eq!(
                ClassTrib::parse(ruim, CstIbsCbs::Integral).unwrap_err().campo,
                "cClassTrib"
            );
        }
    }

    /// Spec 0013, CA5 (`pRedAliq` de 0 e 100 recusados).
    #[test]
    fn reducao_maior_que_0_e_menor_que_100() {
        let r = |t| reducao_e4("redução", t);
        assert_eq!(r("60").unwrap(), 600_000);
        assert_eq!(r("0,0001").unwrap(), 1);
        assert_eq!(r("99,9999").unwrap(), 999_999);
        for ruim in ["0", "100", "", "-1", "101", "1,23456"] {
            assert_eq!(r(ruim).unwrap_err().campo, "redução", "{ruim:?}");
        }
    }

    /// Spec 0013, R4 e R5: os campos que cada CST pede.
    #[test]
    fn cst_icms_exige_campos() {
        use Exigencia::*;
        let tabela = [
            ("00", Obrigatorio, NaoUsa, NaoUsa, false),
            ("20", Obrigatorio, Obrigatorio, NaoUsa, true),
            ("40", NaoUsa, NaoUsa, NaoUsa, true),
            ("41", NaoUsa, NaoUsa, NaoUsa, true),
            ("50", NaoUsa, NaoUsa, NaoUsa, true),
            ("51", Obrigatorio, Opcional, Obrigatorio, true),
            ("90", Opcional, Opcional, NaoUsa, true),
        ];
        assert_eq!(tabela.len(), CstIcms::TODAS.len());
        for (codigo, aliquota, reducao, diferimento, cbenef) in tabela {
            let cst: CstIcms = codigo.parse().unwrap();
            assert_eq!(
                (cst.aliquota(), cst.reducao(), cst.diferimento(), cst.exige_cbenef()),
                (aliquota, reducao, diferimento, cbenef),
                "{codigo}"
            );
        }
    }

    /// Spec 0013, R1, R3, R4 e R6: só os códigos da lista, com o campo no erro.
    #[test]
    fn listas_so_com_os_codigos() {
        assert_eq!(Origem::default().codigo(), "0");
        assert_eq!(Origem::TODAS.len(), 9);
        assert_eq!("8".parse::<Origem>().unwrap(), Origem::NacionalImportacaoAcima70);
        assert_eq!("9".parse::<Origem>().unwrap_err().campo, "origem");
        let csosn: Vec<_> = Csosn::TODAS.iter().map(|c| c.codigo()).collect();
        assert_eq!(csosn, ["101", "102", "103", "300", "400"]);
        for ruim in ["500", "201", "900", ""] {
            assert_eq!(ruim.parse::<Csosn>().unwrap_err().campo, "CSOSN", "{ruim:?}");
        }
        for ruim in ["10", "60", "0"] {
            assert_eq!(ruim.parse::<CstIcms>().unwrap_err().campo, "CST do ICMS", "{ruim:?}");
        }
        assert_eq!(CstIbsCbs::default().codigo(), "000");
        assert_eq!("011".parse::<CstIbsCbs>().unwrap_err().campo, "CST do IBS/CBS");
        assert!(CstIbsCbs::AliquotaReduzida.exige_reducao());
        assert!(!CstIbsCbs::Imunidade.exige_reducao());
        assert_eq!(serde_json::to_string(&Csosn::ComCredito).unwrap(), "\"101\"");
        assert!(serde_json::from_str::<CstIcms>("\"10\"").is_err());
        let importadas: Vec<_> = Origem::TODAS
            .iter()
            .filter(|o| o.importada_4_por_cento())
            .map(|o| o.codigo())
            .collect();
        assert_eq!(importadas, ["1", "2", "3", "8"]);
    }
}
