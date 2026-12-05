//! XSD oficiais da NF-e embutidos no binário (spec 0003, Restrições). Na validação, são extraídos
//! para uma pasta temporária e o `xmllint` do PATH valida contra eles, como na Fase 0.

use std::path::{Path, PathBuf};

use nfe_xml::Xmllint;

macro_rules! xsd {
    ($($nome:literal),* $(,)?) => {
        &[$(($nome, include_bytes!(concat!("../../../xsd/nfe-v4.00/", $nome)))),*]
    };
}

/// Todos os arquivos de `xsd/nfe-v4.00/` (os schemas raiz importam os de tipos).
pub const ARQUIVOS: &[(&str, &[u8])] = xsd![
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

/// Grava os XSD em `raiz/nfe-v4.00/` e devolve `raiz`, a pasta que o [`Xmllint`] espera.
pub fn extrair(raiz: &Path) -> std::io::Result<PathBuf> {
    let pasta = raiz.join("nfe-v4.00");
    std::fs::create_dir_all(&pasta)?;
    for (nome, conteudo) in ARQUIVOS {
        let caminho = pasta.join(nome);
        // Reescreve só o que difere: outro processo do app pode estar validando com a mesma pasta.
        if std::fs::read(&caminho).ok().as_deref() != Some(*conteudo) {
            std::fs::write(&caminho, conteudo)?;
        }
    }
    Ok(raiz.to_path_buf())
}

/// Validador com o `xmllint` do PATH e os XSD embutidos, extraídos em `dados/xsd/`. A pasta de
/// dados é do usuário; a temporária do sistema é compartilhada (no Linux, `/tmp`) e outro usuário
/// poderia criá-la antes com symlinks ou XSD trocados. `extrair` só regrava o que difere.
pub fn validador(dados: &Path) -> Result<Xmllint, String> {
    let pasta = extrair(&dados.join("xsd")).map_err(|e| format!("não foi possível preparar os XSD da NF-e: {e}"))?;
    Ok(Xmllint::new("xmllint", pasta))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfe_xml::{Esquema, ValidadorXsd};

    /// A tabela cobre todos os `.xsd` da pasta do repositório, e nada a mais.
    #[test]
    fn cobre_todos_os_xsd_da_pasta() {
        let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../xsd/nfe-v4.00");
        let mut na_pasta: Vec<String> = std::fs::read_dir(pasta)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".xsd"))
            .collect();
        let mut embutidos: Vec<String> = ARQUIVOS.iter().map(|(n, _)| n.to_string()).collect();
        na_pasta.sort();
        embutidos.sort();
        assert_eq!(embutidos, na_pasta);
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
