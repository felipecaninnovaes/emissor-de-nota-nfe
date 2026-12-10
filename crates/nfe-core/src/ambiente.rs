//! Ambiente de autorização da NF-e (`tpAmb`): Produção (1) ou Homologação (2). O ambiente de um
//! emitente é escolhido no app (spec 0008); a CLI só conhece Homologação.

use serde::{Deserialize, Serialize};

/// Ambiente da SEFAZ em que um documento é emitido ou um pedido é feito.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ambiente {
    Homologacao,
    Producao,
}

impl Ambiente {
    /// Valor do `tpAmb` no leiaute: 1 Produção, 2 Homologação.
    pub fn tp_amb(self) -> &'static str {
        match self {
            Self::Producao => "1",
            Self::Homologacao => "2",
        }
    }

    /// Texto guardado no banco e trocado com a interface.
    pub fn texto(self) -> &'static str {
        match self {
            Self::Homologacao => "homologacao",
            Self::Producao => "producao",
        }
    }

    /// Inverso de [`Ambiente::texto`].
    pub fn de(texto: &str) -> Option<Self> {
        match texto {
            "homologacao" => Some(Self::Homologacao),
            "producao" => Some(Self::Producao),
            _ => None,
        }
    }

    /// Nome para mensagens ao usuário.
    pub fn nome(self) -> &'static str {
        match self {
            Self::Homologacao => "Homologação",
            Self::Producao => "Produção",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Ambiente;

    #[test]
    fn tp_amb_do_leiaute() {
        assert_eq!(Ambiente::Producao.tp_amb(), "1");
        assert_eq!(Ambiente::Homologacao.tp_amb(), "2");
    }

    #[test]
    fn texto_e_de_sao_inversos() {
        for a in [Ambiente::Homologacao, Ambiente::Producao] {
            assert_eq!(Ambiente::de(a.texto()), Some(a));
        }
        assert_eq!(Ambiente::de("Producao"), None);
        assert_eq!(Ambiente::de(""), None);
    }

    #[test]
    fn serde_em_minusculas() {
        assert_eq!(serde_json::to_string(&Ambiente::Producao).unwrap(), "\"producao\"");
        assert_eq!(
            serde_json::from_str::<Ambiente>("\"homologacao\"").unwrap(),
            Ambiente::Homologacao
        );
    }
}
