//! ACs raiz ICP-Brasil embutidas no app, só para validar o certificado do servidor da SEFAZ, somadas
//! ao repositório do sistema (spec 0002, R9; ADR 0008). Origem e SHA-256 em `raizes/ORIGEM.md`.

/// Uma raiz embutida: o arquivo como baixado do ITI e o SHA-256 dele registrado em `ORIGEM.md`.
pub struct Raiz {
    pub arquivo: &'static str,
    pub pem: &'static [u8],
    pub sha256: &'static str,
}

pub const RAIZES: [Raiz; 3] = [
    Raiz {
        arquivo: "ICP-Brasilv5.crt",
        pem: include_bytes!("../raizes/ICP-Brasilv5.crt"),
        sha256: "5bd85f219695dabe6cf3d4bd713d9bd8e41b2323194022acf1acd658daef148a",
    },
    Raiz {
        arquivo: "ICP-Brasilv10.crt",
        pem: include_bytes!("../raizes/ICP-Brasilv10.crt"),
        sha256: "3b3ef39649ba13e10a99bc042cfc112723d8e0503326174f15ab89941a0f33e0",
    },
    Raiz {
        arquivo: "ICP-Brasilv11.crt",
        pem: include_bytes!("../raizes/ICP-Brasilv11.crt"),
        sha256: "1437394beb7eb04180a94c480319f432dc27ca9d6ebc036b73f10e2a17a7d7d8",
    },
];

/// As raízes em PEM, no formato que o `ClienteSefaz` recebe (`raizes_extras`).
pub fn todas() -> Vec<Vec<u8>> {
    RAIZES.iter().map(|r| r.pem.to_vec()).collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use sha2::{Digest, Sha256};

    const ORIGEM: &str = include_str!("../raizes/ORIGEM.md");

    /// CA12: cada arquivo tem o SHA-256 registrado (no código e no `ORIGEM.md`) e carrega como
    /// certificado; o cliente da SEFAZ é montado com todas elas sem erro.
    #[test]
    fn sha256_e_carga() {
        for raiz in &RAIZES {
            let calculado = hex(&Sha256::digest(raiz.pem));
            assert_eq!(
                calculado, raiz.sha256,
                "{} mudou sem atualizar o registro",
                raiz.arquivo
            );
            assert!(
                ORIGEM.contains(&format!("`{}` | ", raiz.arquivo)) && ORIGEM.contains(raiz.sha256),
                "{} sem registro em ORIGEM.md",
                raiz.arquivo
            );
            assert!(!String::from_utf8_lossy(raiz.pem).contains("PRIVATE"));
            reqwest::Certificate::from_pem(raiz.pem).unwrap_or_else(|e| panic!("{}: {e}", raiz.arquivo));
        }
        let pfx = include_bytes!("../../nfe-cert/tests/fixtures/teste-ecnpj-aes.pfx");
        let certificado = nfe_cert::CertificadoA1::carregar(pfx, "1234").unwrap();
        nfe_sefaz::ClienteSefaz::novo(&certificado, &todas(), nfe_sefaz::Ambiente::Homologacao)
            .expect("cliente com as raízes embutidas");
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }
}
