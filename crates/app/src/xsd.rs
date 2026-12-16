//! XSD oficiais da NF-e embutidos no binário (spec 0003, Restrições). Na validação, são extraídos
//! para a pasta de dados e o `xmllint` valida contra eles, como na Fase 0. No Windows, o instalador
//! leva um `xmllint.exe` ao lado do executável (spec 0017, ADR 0014); sem ele, vale o do PATH.

use std::path::{Path, PathBuf};

use nfe_xml::Xmllint;

macro_rules! xsd {
    ($pasta:literal: $($nome:literal),* $(,)?) => {
        &[$(($nome, include_bytes!(concat!("../../../xsd/", $pasta, "/", $nome)))),*]
    };
}

/// Todos os arquivos de `xsd/nfe-v4.00/` (os schemas raiz importam os de tipos).
pub const ARQUIVOS: &[(&str, &[u8])] = xsd![
    "nfe-v4.00":
    "consReciNFe_v4.00.xsd",
    "consSitNFe_v4.00.xsd",
    "consStatServ_v4.00.xsd",
    "DFeTiposBasicos_v1.00.xsd",
    "enviNFe_v4.00.xsd",
    "inutNFe_v4.00.xsd",
    "leiauteConsSitNFe_v4.00.xsd",
    "leiauteConsStatServ_v4.00.xsd",
    "leiauteInutNFe_v4.00.xsd",
    "leiauteNFe_v4.00.xsd",
    "nfe_v4.00.xsd",
    "procInutNFe_v4.00.xsd",
    "procNFe_v4.00.xsd",
    "retConsReciNFe_v4.00.xsd",
    "retConsSitNFe_v4.00.xsd",
    "retConsStatServ_v4.00.xsd",
    "retEnviNFe_v4.00.xsd",
    "retInutNFe_v4.00.xsd",
    "tiposBasico_v4.00.xsd",
    "xmldsig-core-schema_v1.01.xsd",
];

/// Todos os arquivos de `xsd/evento-cancelamento-v1.00/`, para o evento 110111 (spec 0005, R3).
pub const ARQUIVOS_EVENTO: &[(&str, &[u8])] = xsd![
    "evento-cancelamento-v1.00":
    "e110111_v1.00.xsd",
    "envEventoCancNFe_v1.00.xsd",
    "eventoCancNFe_v1.00.xsd",
    "leiauteEventoCancNFe_v1.00.xsd",
    "procEventoCancNFe_v1.00.xsd",
    "retEnvEventoCancNFe_v1.00.xsd",
    "tiposBasico_v1.03.xsd",
    "xmldsig-core-schema_v1.01.xsd",
];

/// Todos os arquivos de `xsd/evento-cce-v1.00/`, para a carta de correção 110110 (spec 0006, R3).
pub const ARQUIVOS_EVENTO_CCE: &[(&str, &[u8])] = xsd![
    "evento-cce-v1.00":
    "CCe_v1.00.xsd",
    "e110110_v1.00.xsd",
    "envCCe_v1.00.xsd",
    "leiauteCCe_v1.00.xsd",
    "procCCeNFe_v1.00.xsd",
    "retEnvCCe_v1.00.xsd",
    "tiposBasico_v1.03.xsd",
    "xmldsig-core-schema_v1.01.xsd",
];

/// Arquivos de uma subpasta de `xsd/`: nome e conteúdo.
type Tabela = &'static [(&'static str, &'static [u8])];

/// Cada subpasta de `xsd/` e a sua tabela.
const PASTAS: &[(&str, Tabela)] = &[
    ("nfe-v4.00", ARQUIVOS),
    ("evento-cancelamento-v1.00", ARQUIVOS_EVENTO),
    ("evento-cce-v1.00", ARQUIVOS_EVENTO_CCE),
];

/// Grava os XSD em `raiz/nfe-v4.00/`, `raiz/evento-cancelamento-v1.00/` e `raiz/evento-cce-v1.00/`
/// e devolve `raiz`, a pasta que o [`Xmllint`] espera.
pub fn extrair(raiz: &Path) -> std::io::Result<PathBuf> {
    for (subpasta, tabela) in PASTAS {
        let pasta = raiz.join(subpasta);
        std::fs::create_dir_all(&pasta)?;
        for (nome, conteudo) in *tabela {
            let caminho = pasta.join(nome);
            // Reescreve só o que difere: outro processo do app pode estar validando com a mesma pasta.
            if std::fs::read(&caminho).ok().as_deref() != Some(*conteudo) {
                std::fs::write(&caminho, conteudo)?;
            }
        }
    }
    Ok(raiz.to_path_buf())
}

/// Nome do `xmllint` que o instalador do Windows põe ao lado de `emissor-nfe.exe`.
const XMLLINT_EMBUTIDO: &str = "xmllint.exe";

/// O `xmllint` a usar: no Windows, o que está em `pasta_exe` (a pasta de instalação, que o usuário
/// comum não altera), se existir; senão, o do PATH (desenvolvimento, macOS e Linux).
pub fn programa_xmllint(pasta_exe: Option<&Path>) -> PathBuf {
    if cfg!(windows)
        && let Some(embutido) = pasta_exe.map(|p| p.join(XMLLINT_EMBUTIDO))
        && embutido.is_file()
    {
        return embutido;
    }
    PathBuf::from("xmllint")
}

/// Validador com o `xmllint` de [`programa_xmllint`] e os XSD embutidos, extraídos em `dados/xsd/`.
/// A pasta de dados é do usuário; a temporária do sistema é compartilhada (no Linux, `/tmp`) e
/// outro usuário poderia criá-la antes com symlinks ou XSD trocados. `extrair` só regrava o que difere.
pub fn validador(dados: &Path) -> Result<Xmllint, String> {
    let pasta = extrair(&dados.join("xsd")).map_err(|e| format!("não foi possível preparar os XSD da NF-e: {e}"))?;
    let exe = std::env::current_exe().ok();
    let programa = programa_xmllint(exe.as_deref().and_then(Path::parent));
    Ok(Xmllint::new(programa, pasta))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfe_xml::{Esquema, ValidadorXsd};

    /// Cada tabela cobre todos os `.xsd` da sua pasta do repositório, e nada a mais.
    #[test]
    fn cobre_todos_os_xsd_da_pasta() {
        for (subpasta, tabela) in PASTAS {
            let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../xsd").join(subpasta);
            let mut na_pasta: Vec<String> = std::fs::read_dir(pasta)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".xsd"))
                .collect();
            let mut embutidos: Vec<String> = tabela.iter().map(|(n, _)| n.to_string()).collect();
            na_pasta.sort();
            embutidos.sort();
            assert_eq!(embutidos, na_pasta, "{subpasta}");
        }
        assert_eq!(PASTAS.len(), 3);
    }

    #[test]
    fn extrai_os_schemas_raiz() {
        let raiz = std::env::temp_dir().join(format!("emissor-nfe-xsd-teste-{}", std::process::id()));
        let pasta = extrair(&raiz).unwrap();
        for esquema in [
            Esquema::EnviNFe,
            Esquema::ConsSitNFe,
            Esquema::ConsReciNFe,
            Esquema::ProcNFe,
            Esquema::EnvEventoCancelamento,
            Esquema::ProcEventoCancelamento,
            Esquema::EnvEventoCartaCorrecao,
            Esquema::ProcEventoCartaCorrecao,
        ] {
            assert!(pasta.join(esquema.caminho()).is_file(), "{esquema:?}");
        }
        // Extrair de novo não falha.
        extrair(&raiz).unwrap();
        let _ = std::fs::remove_dir_all(&raiz);
    }

    /// Os XSD vão para a pasta de dados do usuário, nunca para a pasta temporária compartilhada,
    /// onde outro usuário da máquina poderia criar a pasta antes, com symlinks ou XSD trocados.
    #[test]
    fn extrai_na_pasta_de_dados() {
        let dados = std::env::temp_dir().join(format!("emissor-nfe-xsd-dados-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dados);
        std::fs::create_dir_all(&dados).unwrap();
        validador(&dados).unwrap();
        assert!(dados.join("xsd/nfe-v4.00/enviNFe_v4.00.xsd").is_file());
        let _ = std::fs::remove_dir_all(&dados);
    }

    /// Spec 0017, CA1 e CA2: o `xmllint.exe` ao lado do executável vale só no Windows.
    #[test]
    fn usa_o_xmllint_ao_lado_do_executavel() {
        let pasta = std::env::temp_dir().join(format!("emissor-nfe-xmllint-exe-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        std::fs::write(pasta.join(XMLLINT_EMBUTIDO), b"").unwrap();
        let esperado = if cfg!(windows) {
            pasta.join(XMLLINT_EMBUTIDO)
        } else {
            PathBuf::from("xmllint")
        };
        assert_eq!(programa_xmllint(Some(&pasta)), esperado);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    /// Spec 0017, CA1: sem o `xmllint.exe` ao lado (desenvolvimento), vale o do PATH.
    #[test]
    fn sem_xmllint_ao_lado_usa_o_do_path() {
        let pasta = std::env::temp_dir().join(format!("emissor-nfe-xmllint-sem-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        assert_eq!(programa_xmllint(Some(&pasta)), PathBuf::from("xmllint"));
        assert_eq!(programa_xmllint(None), PathBuf::from("xmllint"));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    #[ignore = "requer xmllint no PATH"]
    fn valida_com_os_xsd_embutidos() {
        let nfe = nfe_xml::gerar_nfe(&nfe_xml::nfe::dados_de_exemplo()).unwrap();
        let pfx = include_bytes!("../../nfe-cert/tests/fixtures/teste-ecnpj-aes.pfx");
        let cert = nfe_cert::CertificadoA1::carregar(pfx, "1234").unwrap();
        let lote = nfe_xml::lote_nfe(&nfe.assinar(&cert).unwrap(), 1);
        let dados = std::env::temp_dir().join(format!("emissor-nfe-xsd-valida-{}", std::process::id()));
        std::fs::create_dir_all(&dados).unwrap();
        validador(&dados).unwrap().validar(&lote, Esquema::EnviNFe).unwrap();
    }
}
