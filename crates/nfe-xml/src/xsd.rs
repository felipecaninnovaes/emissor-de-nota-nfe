//! Validação dos XML no XSD oficial antes de qualquer envio (spec 0001, R7).
//!
//! Não há validador XSD maduro em Rust puro; o [`Xmllint`] chama o `xmllint` (libxml2) como
//! processo, com argumentos em vetor (sem shell) e o XML pela entrada padrão, sem arquivo
//! temporário. O trait [`ValidadorXsd`] deixa os testes da CLI trocarem o validador.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Schema raiz de cada documento que a CLI envia ou grava.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Esquema {
    NFe,
    EnviNFe,
    ConsStatServ,
    ConsSitNFe,
    ConsReciNFe,
    InutNFe,
    EnvEventoCancelamento,
    ProcNFe,
    ProcEventoCancelamento,
    ProcInutNFe,
    EnvEventoCartaCorrecao,
    ProcEventoCartaCorrecao,
}

impl Esquema {
    /// Caminho relativo à pasta `xsd/` do repositório.
    pub fn caminho(self) -> &'static str {
        match self {
            Esquema::NFe => "nfe-v4.00/nfe_v4.00.xsd",
            Esquema::EnviNFe => "nfe-v4.00/enviNFe_v4.00.xsd",
            Esquema::ConsStatServ => "nfe-v4.00/consStatServ_v4.00.xsd",
            Esquema::ConsSitNFe => "nfe-v4.00/consSitNFe_v4.00.xsd",
            Esquema::ConsReciNFe => "nfe-v4.00/consReciNFe_v4.00.xsd",
            Esquema::InutNFe => "nfe-v4.00/inutNFe_v4.00.xsd",
            Esquema::EnvEventoCancelamento => "evento-cancelamento-v1.00/envEventoCancNFe_v1.00.xsd",
            Esquema::ProcNFe => "nfe-v4.00/procNFe_v4.00.xsd",
            Esquema::ProcEventoCancelamento => "evento-cancelamento-v1.00/procEventoCancNFe_v1.00.xsd",
            Esquema::ProcInutNFe => "nfe-v4.00/procInutNFe_v4.00.xsd",
            Esquema::EnvEventoCartaCorrecao => "evento-cce-v1.00/envCCe_v1.00.xsd",
            Esquema::ProcEventoCartaCorrecao => "evento-cce-v1.00/procCCeNFe_v1.00.xsd",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ErroXsd {
    #[error(
        "não foi possível executar o xmllint ({programa}): {detalhe}. Instale o xmllint (libxml2) e deixe-o no PATH \
         — no Windows, por exemplo, `choco install xsltproc` ou o pacote libxml2 do MSYS2"
    )]
    XmllintAusente { programa: String, detalhe: String },
    #[error("schema não encontrado: {0}")]
    SchemaAusente(PathBuf),
    #[error("o XML não passa no schema {esquema}:\n{mensagens}")]
    Invalido { esquema: &'static str, mensagens: String },
}

/// Valida um XML no schema oficial; erro quer dizer "não envie".
pub trait ValidadorXsd {
    fn validar(&self, xml: &str, esquema: Esquema) -> Result<(), ErroXsd>;
}

/// Validador que chama o `xmllint`.
#[derive(Debug, Clone)]
pub struct Xmllint {
    programa: PathBuf,
    pasta_xsd: PathBuf,
}

impl Xmllint {
    pub fn new(programa: impl Into<PathBuf>, pasta_xsd: impl Into<PathBuf>) -> Self {
        Self {
            programa: programa.into(),
            pasta_xsd: pasta_xsd.into(),
        }
    }

    /// `xmllint` do PATH e a pasta `xsd/` deste repositório.
    pub fn padrao() -> Self {
        Self::new("xmllint", pasta_xsd_do_repositorio())
    }
}

/// No Windows, um app sem console (o instalado) que abre um programa de console faz aparecer uma
/// janela preta a cada validação; `CREATE_NO_WINDOW` evita (spec 0017, R4).
#[cfg(windows)]
fn sem_janela(comando: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    comando.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn sem_janela(_comando: &mut Command) {}

/// Pasta `xsd/` na raiz do repositório (resolvida em tempo de compilação).
pub fn pasta_xsd_do_repositorio() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../xsd")
}

impl ValidadorXsd for Xmllint {
    fn validar(&self, xml: &str, esquema: Esquema) -> Result<(), ErroXsd> {
        let schema = self.pasta_xsd.join(esquema.caminho());
        if !schema.is_file() {
            return Err(ErroXsd::SchemaAusente(schema));
        }
        let ausente = |e: std::io::Error| ErroXsd::XmllintAusente {
            programa: self.programa.display().to_string(),
            detalhe: e.to_string(),
        };
        let mut comando = Command::new(&self.programa);
        sem_janela(&mut comando);
        let mut filho = comando
            .arg("--noout")
            .arg("--nonet")
            .arg("--schema")
            .arg(&schema)
            .arg("-")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(ausente)?;
        filho
            .stdin
            .take()
            .expect("stdin configurado como pipe")
            .write_all(xml.as_bytes())
            .map_err(ausente)?;
        let saida = filho.wait_with_output().map_err(ausente)?;
        if saida.status.success() {
            return Ok(());
        }
        let mensagens = String::from_utf8_lossy(&saida.stderr)
            .lines()
            .filter(|l| !l.trim_end().ends_with("fails to validate"))
            .map(|l| l.strip_prefix("-:").unwrap_or(l).trim())
            .collect::<Vec<_>>()
            .join("\n");
        Err(ErroXsd::Invalido {
            esquema: esquema.caminho(),
            mensagens,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS_VALIDO: &str = r#"<?xml version="1.0" encoding="UTF-8"?><consStatServ xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00"><tpAmb>2</tpAmb><cUF>35</cUF><xServ>STATUS</xServ></consStatServ>"#;

    #[test]
    fn todos_os_schemas_estao_versionados() {
        for e in [
            Esquema::NFe,
            Esquema::EnviNFe,
            Esquema::ConsStatServ,
            Esquema::ConsSitNFe,
            Esquema::ConsReciNFe,
            Esquema::InutNFe,
            Esquema::EnvEventoCancelamento,
            Esquema::ProcNFe,
            Esquema::ProcEventoCancelamento,
            Esquema::ProcInutNFe,
            Esquema::EnvEventoCartaCorrecao,
            Esquema::ProcEventoCartaCorrecao,
        ] {
            assert!(
                pasta_xsd_do_repositorio().join(e.caminho()).is_file(),
                "{}",
                e.caminho()
            );
        }
    }

    #[test]
    fn sem_xmllint_o_erro_orienta_a_instalar() {
        let v = Xmllint::new("xmllint-que-nao-existe", pasta_xsd_do_repositorio());
        let erro = v.validar(STATUS_VALIDO, Esquema::ConsStatServ).unwrap_err();
        assert!(matches!(erro, ErroXsd::XmllintAusente { .. }), "{erro}");
        assert!(erro.to_string().contains("Instale o xmllint"));
    }

    #[test]
    #[ignore = "requer xmllint no PATH"]
    fn xmllint_aceita_xml_valido() {
        Xmllint::padrao().validar(STATUS_VALIDO, Esquema::ConsStatServ).unwrap();
    }

    #[test]
    #[ignore = "requer xmllint no PATH"]
    fn xmllint_recusa_obrigatorio_ausente() {
        let sem_cuf = STATUS_VALIDO.replace("<cUF>35</cUF>", "");
        let erro = Xmllint::padrao().validar(&sem_cuf, Esquema::ConsStatServ).unwrap_err();
        match erro {
            ErroXsd::Invalido { mensagens, .. } => assert!(mensagens.contains("xServ"), "{mensagens}"),
            outro => panic!("esperava Invalido, veio {outro}"),
        }
    }
}
