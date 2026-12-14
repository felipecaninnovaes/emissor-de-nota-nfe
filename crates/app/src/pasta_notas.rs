//! Pasta das notas (spec 0009, ADR 0012): onde ficam o XML e o DANFE de cada nota, e a gravação
//! que nunca deixa arquivo pela metade nem sobrescreve um XML.
//!
//! Adaptado (não copiado) de `nfse-emissor/src/arquivo.rs` do Emissor de NFS-e: lá o `rename`
//! sobrescreve o destino; aqui um XML diferente na pasta é conflito e fica intacto (R6).

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use nfe_core::Ambiente;

/// Subpasta das notas de Homologação, para não se misturarem com as reais (R2).
pub const PASTA_HOMOLOGACAO: &str = "Homologação";

/// Tamanho máximo do nome da pasta do emitente, em caracteres (R2).
pub const LIMITE_NOME: usize = 80;

/// Texto válido como nome de pasta no Windows: cada `<>:"/\|?*` ou caractere de controle vira
/// espaço, espaços repetidos viram um e não sobra espaço nas pontas.
pub fn nome_seguro(texto: &str) -> String {
    texto
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// `<RAZÃO SOCIAL - CNPJ>` com até [`LIMITE_NOME`] caracteres. Quem é cortado é a razão social,
/// nunca o CNPJ; cortada, ela não termina em ponto nem espaço (R2, CA3).
pub fn nome_pasta_emitente(razao_social: &str, cnpj: &str) -> String {
    let cnpj = nome_seguro(cnpj);
    let sufixo = format!(" - {cnpj}");
    let cabe = LIMITE_NOME.saturating_sub(sufixo.chars().count());
    let razao = nome_seguro(razao_social);
    let razao = if razao.chars().count() > cabe {
        let cortada: String = razao.chars().take(cabe).collect();
        cortada.trim_end_matches(['.', ' ']).to_owned()
    } else {
        razao
    };
    if razao.is_empty() {
        cnpj
    } else {
        format!("{razao}{sufixo}")
    }
}

/// Pasta do emitente no ambiente: `<raiz>\<RAZÃO - CNPJ>` ou `<raiz>\Homologação\<RAZÃO - CNPJ>`.
pub fn pasta_emitente(raiz: &Path, ambiente: Ambiente, razao_social: &str, cnpj: &str) -> PathBuf {
    let base = match ambiente {
        Ambiente::Producao => raiz.to_path_buf(),
        Ambiente::Homologacao => raiz.join(PASTA_HOMOLOGACAO),
    };
    base.join(nome_pasta_emitente(razao_social, cnpj))
}

/// Pasta do mês de emissão da nota (o `AAMM` da chave): `<pasta do emitente>\<AAAA-MM>`.
pub fn pasta_mes(raiz: &Path, ambiente: Ambiente, razao_social: &str, cnpj: &str, (ano, mes): (i32, u32)) -> PathBuf {
    pasta_emitente(raiz, ambiente, razao_social, cnpj).join(format!("{ano:04}-{mes:02}"))
}

/// Nome da pasta padrão das notas em `Documents`: `NF-e` ou, no build de desenvolvimento
/// ([`crate::pasta_dados::DESENVOLVIMENTO`]), `NF-e-dev`, para as notas de teste não se
/// misturarem com as do app instalado.
pub fn nome_pasta_padrao(desenvolvimento: bool) -> &'static str {
    if desenvolvimento { "NF-e-dev" } else { "NF-e" }
}

/// Pasta padrão: `Documents\<nome_pasta_padrao>` na pasta do usuário (`USERPROFILE` ou, sem
/// ela, `HOME`). Não é gravada no banco: um banco copiado de outra máquina usa a pasta da
/// máquina local (R1).
pub fn pasta_padrao_de(
    userprofile: Option<OsString>,
    home: Option<OsString>,
    desenvolvimento: bool,
) -> Option<PathBuf> {
    [userprofile, home]
        .into_iter()
        .flatten()
        .find(|p| !p.is_empty())
        .map(|base| {
            PathBuf::from(base)
                .join("Documents")
                .join(nome_pasta_padrao(desenvolvimento))
        })
}

/// [`pasta_padrao_de`] com as variáveis de ambiente e o build desta execução.
pub fn pasta_padrao() -> Option<PathBuf> {
    pasta_padrao_de(
        std::env::var_os("USERPROFILE"),
        std::env::var_os("HOME"),
        crate::pasta_dados::DESENVOLVIMENTO,
    )
}

/// O que aconteceu com um arquivo na pasta das notas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gravacao {
    /// Escrito agora.
    Gravado,
    /// Já estava lá (XML com o mesmo conteúdo, ou DANFE que não precisava ser refeito).
    JaExistia,
    /// Há um XML com o mesmo nome e outro conteúdo: ficou intacto (R6).
    Conflito,
}

/// Distingue os temporários de duas gravações ao mesmo tempo no mesmo processo.
static CONTADOR: AtomicU64 = AtomicU64::new(0);

/// Grava num temporário na mesma pasta, com `sync`, e renomeia no fim: o destino nunca fica pela
/// metade. Cria as pastas que faltam. Em erro, apaga o próprio temporário e só ele (R5).
pub fn gravar_atomico(caminho: &Path, conteudo: &[u8]) -> io::Result<()> {
    let pasta = caminho
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "caminho sem pasta"))?;
    std::fs::create_dir_all(pasta)?;
    let mut nome = caminho.file_name().unwrap_or_default().to_os_string();
    nome.push(format!(
        ".{}-{}.gravando",
        std::process::id(),
        CONTADOR.fetch_add(1, Ordering::Relaxed)
    ));
    let temporario = caminho.with_file_name(nome);
    let resultado = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporario)?;
        f.write_all(conteudo)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&temporario, caminho)
    })();
    if resultado.is_err() {
        // O erro que importa é o da gravação; se nem o temporário sai, não há o que fazer além
        // de devolver aquele erro.
        let _ = std::fs::remove_file(&temporario);
    }
    resultado
}

/// Grava um XML que nunca é sobrescrito: igual ao que já está na pasta conta como gravado;
/// diferente é conflito e fica intacto (R6).
pub fn gravar_xml(caminho: &Path, conteudo: &[u8]) -> io::Result<Gravacao> {
    match std::fs::read(caminho) {
        Ok(atual) if atual == conteudo => return Ok(Gravacao::JaExistia),
        Ok(_) => return Ok(Gravacao::Conflito),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    gravar_atomico(caminho, conteudo)?;
    Ok(Gravacao::Gravado)
}

/// Grava o DANFE se ainda não existe ou, com `substituir`, sempre (a nota passou a cancelada).
/// `gerar` só roda quando o arquivo vai mesmo ser escrito: o DANFE custa CPU.
pub fn gravar_danfe(
    caminho: &Path,
    gerar: impl FnOnce() -> Result<Vec<u8>, String>,
    substituir: bool,
) -> Result<Gravacao, String> {
    if !substituir && caminho.exists() {
        return Ok(Gravacao::JaExistia);
    }
    let pdf = gerar()?;
    gravar_atomico(caminho, &pdf).map_err(|e| e.to_string())?;
    Ok(Gravacao::Gravado)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta_temp(nome: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("emissor-nfe-pasta-notas-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn nomes(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    /// CA1: a pasta padrão é `Documents\NF-e` na pasta do usuário.
    #[test]
    fn pasta_padrao_na_pasta_do_usuario() {
        let base = PathBuf::from("C:/Users/fulano");
        assert_eq!(
            pasta_padrao_de(Some(base.clone().into()), Some("/home/outro".into()), false),
            Some(base.join("Documents").join("NF-e"))
        );
        assert_eq!(
            pasta_padrao_de(None, Some("/home/fulano".into()), false),
            Some(PathBuf::from("/home/fulano").join("Documents").join("NF-e"))
        );
        assert_eq!(
            pasta_padrao_de(Some("".into()), Some("/home/fulano".into()), false),
            Some(PathBuf::from("/home/fulano").join("Documents").join("NF-e"))
        );
        assert_eq!(pasta_padrao_de(None, None, false), None);
    }

    /// No build de desenvolvimento a pasta padrão é `Documents\NF-e-dev`.
    #[test]
    fn pasta_padrao_de_desenvolvimento() {
        let base = PathBuf::from("C:/Users/fulano");
        assert_eq!(
            pasta_padrao_de(Some(base.clone().into()), None, true),
            Some(base.join("Documents").join("NF-e-dev"))
        );
        assert_eq!(pasta_padrao_de(None, None, true), None);
    }

    /// CA2: nome limpo para o Windows, CNPJ sem pontuação, `Homologação\` só em homologação.
    #[test]
    fn pasta_do_mes_por_ambiente() {
        let raiz = Path::new("R");
        let razao = "ACME Ind. / Com.: Ltda.";
        assert_eq!(
            nome_pasta_emitente(razao, "12345678000195"),
            "ACME Ind. Com. Ltda. - 12345678000195"
        );
        assert_eq!(
            pasta_mes(raiz, Ambiente::Producao, razao, "12345678000195", (2026, 12)),
            raiz.join("ACME Ind. Com. Ltda. - 12345678000195").join("2026-12")
        );
        assert_eq!(
            pasta_mes(raiz, Ambiente::Homologacao, razao, "12345678000195", (2026, 12)),
            raiz.join("Homologação")
                .join("ACME Ind. Com. Ltda. - 12345678000195")
                .join("2026-12")
        );
        assert_eq!(
            pasta_mes(raiz, Ambiente::Producao, razao, "12345678000195", (2027, 1)),
            raiz.join("ACME Ind. Com. Ltda. - 12345678000195").join("2027-01")
        );
    }

    #[test]
    fn nome_sem_caracteres_proibidos_nem_controle() {
        assert_eq!(
            nome_seguro("a<b>c:d\"e/f\\g|h?i*j\tk\u{1}l  m "),
            "a b c d e f g h i j k l m"
        );
        assert_eq!(nome_seguro("Ação & Cia"), "Ação & Cia");
        assert_eq!(nome_pasta_emitente("  ", "12345678000195"), "12345678000195");
    }

    /// CA3: razão de 100 caracteres terminando em ponto: até 80 no total, a razão cortada não
    /// termina em ponto nem espaço e o CNPJ fica inteiro no fim. Aqui o corte (63 caracteres)
    /// cai logo depois de " .", que sai.
    #[test]
    fn razao_longa_e_cortada_sem_cortar_o_cnpj() {
        let inicio = "Comercio de Pecas e Acessorios para Veiculos Automotores ABCD";
        assert_eq!(inicio.chars().count(), 61);
        let razao = format!("{inicio} .{}.", "X".repeat(36));
        assert_eq!(razao.chars().count(), 100);
        let nome = nome_pasta_emitente(&razao, "12345678000195");
        assert_eq!(nome, format!("{inicio} - 12345678000195"));
        assert!(nome.chars().count() <= LIMITE_NOME, "{nome}");
    }

    /// Uma razão que cabe inteira mantém o ponto do fim (ele não está no fim do nome).
    #[test]
    fn razao_que_cabe_nao_perde_o_ponto() {
        assert_eq!(
            nome_pasta_emitente("Bar Ltda.", "12345678000195"),
            "Bar Ltda. - 12345678000195"
        );
    }

    #[test]
    fn grava_criando_as_pastas_sem_deixar_temporario() {
        let dir = pasta_temp("cria");
        let caminho = dir.join("a").join("b").join("x.xml");
        assert_eq!(gravar_xml(&caminho, b"<x/>").unwrap(), Gravacao::Gravado);
        assert_eq!(std::fs::read(&caminho).unwrap(), b"<x/>");
        assert_eq!(nomes(&dir.join("a").join("b")), ["x.xml"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// CA9: uma gravação que falha no fim (o destino é uma pasta, o `rename` falha) não deixa
    /// temporário nem arquivo pela metade, e não toca no temporário de outra gravação.
    #[test]
    fn falha_no_meio_nao_deixa_temporario() {
        let dir = pasta_temp("falha");
        std::fs::create_dir(dir.join("x.xml")).unwrap();
        let de_outra = dir.join("y.xml.1-0.gravando");
        std::fs::write(&de_outra, b"outra").unwrap();
        assert!(gravar_atomico(&dir.join("x.xml"), b"<x/>").is_err());
        assert_eq!(nomes(&dir), ["x.xml", "y.xml.1-0.gravando"]);
        assert!(dir.join("x.xml").is_dir());
        assert_eq!(std::fs::read(&de_outra).unwrap(), b"outra");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// CA10: XML igual conta como gravado sem reescrever; diferente fica intacto.
    #[test]
    fn xml_nunca_e_sobrescrito() {
        let dir = pasta_temp("conflito");
        let caminho = dir.join("x.xml");
        std::fs::write(&caminho, b"<x/>").unwrap();
        let antes = std::fs::metadata(&caminho).unwrap().modified().unwrap();
        assert_eq!(gravar_xml(&caminho, b"<x/>").unwrap(), Gravacao::JaExistia);
        assert_eq!(std::fs::metadata(&caminho).unwrap().modified().unwrap(), antes);
        assert_eq!(gravar_xml(&caminho, b"<y/>").unwrap(), Gravacao::Conflito);
        assert_eq!(std::fs::read(&caminho).unwrap(), b"<x/>");
        assert_eq!(nomes(&dir), ["x.xml"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// O DANFE existente só é refeito com `substituir`; sem precisar, nem é gerado.
    #[test]
    fn danfe_so_substituido_quando_pedido() {
        let dir = pasta_temp("danfe");
        let caminho = dir.join("d.pdf");
        assert_eq!(
            gravar_danfe(&caminho, || Ok(b"normal".to_vec()), false),
            Ok(Gravacao::Gravado)
        );
        assert_eq!(
            gravar_danfe(&caminho, || panic!("não deveria gerar"), false),
            Ok(Gravacao::JaExistia)
        );
        assert_eq!(std::fs::read(&caminho).unwrap(), b"normal");
        assert_eq!(
            gravar_danfe(&caminho, || Ok(b"cancelada".to_vec()), true),
            Ok(Gravacao::Gravado)
        );
        assert_eq!(std::fs::read(&caminho).unwrap(), b"cancelada");
        assert_eq!(
            gravar_danfe(&dir.join("e.pdf"), || Err("sem fontes".into()), false),
            Err("sem fontes".into())
        );
        assert_eq!(nomes(&dir), ["d.pdf"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
