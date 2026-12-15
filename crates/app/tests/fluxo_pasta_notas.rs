//! Spec 0009, CA17 (R13): nos fluxos de CA11 (raiz em que não se pode escrever), CA12 ("Gravar as
//! que faltam") e CA14 (troca da raiz), a auditoria e o log da pasta das notas identificam a nota
//! por ambiente, série, número e chave, com o motivo da falha, e não guardam XML nem o nome ou o
//! documento do destinatário. Arquivo próprio porque o log (`registro::iniciar`) é global no
//! processo.

mod comum;

use std::time::Duration;

use comum::*;
use emissor_nfe::emissao::montagem::FormularioEmissao;
use emissor_nfe::servicos::{arquivamento, cadastros, certificados, cofre, empresas, notas};
use emissor_nfe::{Estado, registro};
use nfe_db::notas::{Nota, Situacao};
use nfe_xml::retornos::exemplos::*;

const SENHA_PFX: &str = "1234";
/// Ações de auditoria da pasta das notas.
const ACOES: [&str; 3] = [
    "pasta_notas_alterada",
    "nfe_gravacao_na_pasta_falhou",
    "notas_gravadas_na_pasta",
];

/// A nota emitida e o aviso da pasta das notas, se houve.
struct Emitida {
    nota: Nota,
    aviso: Option<String>,
}

/// Emite uma nota denegada (sem DANFE, para o fluxo não depender das fontes do sistema).
async fn emitir(estado: &Estado, empresa: i64, f: FormularioEmissao) -> Emitida {
    let n = cadastros::numeracao(estado, empresa).await.unwrap().proximo_numero;
    let prot = prot_nfe(
        "{CHAVE}",
        "302",
        "Uso Denegado: Irregularidade fiscal do destinatario",
        Some("135260000000001"),
    );
    let sefaz = SefazSimulada::com(vec![Ok(ret_envi_protocolo(&prot))]);
    let r = notas::confirmar(estado, empresa, f, comum::esperado(n), &ValidadorAceita, |_, _| {
        Ok(&sefaz)
    })
    .await
    .unwrap();
    assert_eq!(r.situacao, Situacao::Denegada);
    Emitida {
        aviso: r.aviso_pasta.clone(),
        nota: r.valor,
    }
}

fn procnfe(raiz: &std::path::Path, nota: &Nota) -> bool {
    let nome = format!("{}-procNFe.xml", nota.chave);
    walk(raiz)
        .iter()
        .any(|p| p.file_name().is_some_and(|n| n == nome.as_str()))
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut v = Vec::new();
    let Ok(ler) = std::fs::read_dir(dir) else {
        return v;
    };
    for e in ler.flatten() {
        if e.path().is_dir() {
            v.extend(walk(&e.path()));
        } else {
            v.push(e.path());
        }
    }
    v
}

#[tokio::test]
async fn pasta_das_notas_sem_xml_nem_destinatario_em_auditoria_ou_log() {
    let dir = std::env::temp_dir().join(format!("emissor-nfe-app-fluxo-pasta-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    registro::iniciar(&dir);
    let estado = Estado::novo(dir.clone());
    cofre::criar(&estado, SENHA.into()).await.unwrap();
    comum::usar_pasta_temporaria(&estado).await;
    let raiz_a = comum::raiz_notas(&estado);

    let empresa = empresas::salvar(&estado, None, formulario_empresa()).await.unwrap().id;
    let arquivo = certificados::registrar_arquivo(&estado, pfx_de_teste());
    certificados::importar(&estado, empresa, arquivo.id, SENHA_PFX.into())
        .await
        .unwrap();
    cadastros::salvar_responsavel_tecnico(&estado, formulario_responsavel())
        .await
        .unwrap();
    let dest = formulario_destinatario();
    let (dest_nome, dest_doc) = (dest.nome.clone(), dest.documento.clone());
    let destinatario = cadastros::salvar_destinatario(&estado, empresa, None, dest)
        .await
        .unwrap()
        .id;
    let produto = cadastros::salvar_produto(&estado, empresa, None, formulario_produto())
        .await
        .unwrap()
        .id;
    let f = || FormularioEmissao {
        destinatario_id: destinatario,
        itens: vec![linha(produto, "2", "50,00")],
        natureza_operacao: "Venda de mercadoria".into(),
        forma_pagamento: "17".into(),
        consumidor_final: true,
        informacoes_complementares: String::new(),
    };

    // CA14: a nota 1 vai para a raiz A; trocada a raiz, a nota 2 vai para a B e a 1 fica na A.
    let n1 = emitir(&estado, empresa, f()).await;
    assert_eq!(n1.aviso, None);
    let raiz_b = dir.join("notas-b");
    std::fs::create_dir_all(&raiz_b).unwrap();
    arquivamento::definir(&estado, &raiz_b).await.unwrap();
    let n2 = emitir(&estado, empresa, f()).await;
    assert!(procnfe(&raiz_a, &n1.nota) && procnfe(&raiz_b, &n2.nota));
    assert!(!procnfe(&raiz_b, &n1.nota));

    // CA11: com a raiz num arquivo, a nota 3 fica denegada e o retorno traz o aviso.
    let arquivo_raiz = dir.join("raiz-arquivo");
    std::fs::write(&arquivo_raiz, b"x").unwrap();
    estado
        .sessao()
        .unwrap()
        .banco
        .definir_configuracao(arquivamento::CHAVE_PASTA, arquivo_raiz.to_str().unwrap())
        .await
        .unwrap();
    let n3 = emitir(&estado, empresa, f()).await;
    assert!(n3.aviso.is_some());

    // CA12: de volta à B, "Gravar as que faltam" grava a 1 e a 3 e acha a 2 completa.
    arquivamento::definir(&estado, &raiz_b).await.unwrap();
    let r = arquivamento::gravar_as_que_faltam(&estado, empresa).await.unwrap();
    assert_eq!((r.gravadas, r.completas), (2, 1), "{r:?}");
    for n in [&n1.nota, &n2.nota, &n3.nota] {
        assert!(procnfe(&raiz_b, n));
    }

    cofre::bloquear(&estado).await.unwrap();
    cofre::abrir(&estado, SENHA.into()).await.unwrap();

    // Auditoria.
    let auditoria = estado.sessao().unwrap().banco.auditoria(500).await.unwrap();
    let da_pasta: Vec<(String, String)> = auditoria
        .iter()
        .filter(|(_, acao, _, _)| ACOES.contains(&acao.as_str()))
        .map(|(_, acao, _, detalhe)| (acao.clone(), detalhe.clone().unwrap_or_default()))
        .collect();
    let contar = |acao: &str| da_pasta.iter().filter(|(a, _)| a == acao).count();
    // A raiz temporária e a raiz num arquivo vão direto ao banco; as duas idas à B, pelo serviço.
    assert_eq!(contar("pasta_notas_alterada"), 2, "{da_pasta:?}");
    assert_eq!(contar("nfe_gravacao_na_pasta_falhou"), 1, "{da_pasta:?}");
    assert_eq!(contar("notas_gravadas_na_pasta"), 1, "{da_pasta:?}");
    let (_, falha) = da_pasta
        .iter()
        .find(|(a, _)| a == "nfe_gravacao_na_pasta_falhou")
        .unwrap();
    let n3 = &n3.nota;
    for trecho in [
        "ambiente homologacao".to_owned(),
        format!("série {}", n3.serie),
        format!("número {}", n3.numero),
        format!("chave {}", n3.chave),
        arquivo_raiz.display().to_string(),
    ] {
        assert!(falha.contains(&trecho), "sem {trecho:?} na auditoria: {falha}");
    }
    let detalhes: String = da_pasta.iter().map(|(a, d)| format!("{a} {d}\n")).collect();
    assert!(detalhes.contains("gravadas 2, já completas 1"), "{detalhes}");
    assert!(
        detalhes.contains("os arquivos já gravados ficam onde estão"),
        "{detalhes}"
    );
    assert!(!detalhes.contains('<'), "XML na auditoria:\n{detalhes}");

    // Log.
    let mut log = String::new();
    for _ in 0..100 {
        log = registro::ultimas_linhas(&dir, 20_000);
        if log.matches("cofre aberto").count() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let linhas: Vec<&str> = log.lines().filter(|l| l.contains("pasta das notas")).collect();
    let gravadas: Vec<&&str> = linhas
        .iter()
        .filter(|l| l.contains("NF-e gravada na pasta das notas"))
        .collect();
    assert_eq!(gravadas.len(), 4, "log incompleto:\n{log}");
    for n in [&n1.nota, &n2.nota, n3] {
        assert!(
            gravadas.iter().any(|l| l.contains(&format!("chave={}", n.chave))
                && l.contains(&format!("serie={}", n.serie))
                && l.contains(&format!("numero={}", n.numero))
                && (l.contains("ambiente=\"homologacao\"") || l.contains("ambiente=homologacao"))),
            "log sem a nota {}:\n{log}",
            n.numero
        );
    }
    let falhou = linhas
        .iter()
        .find(|l| l.contains("NF-e não gravada por completo"))
        .unwrap_or_else(|| panic!("sem a falha no log:\n{log}"));
    assert!(
        falhou.contains(&format!("chave={}", n3.chave)) && falhou.contains("motivo="),
        "{falhou}"
    );
    assert!(linhas.iter().any(|l| l.contains("pasta das notas alterada")), "{log}");
    assert!(linhas.iter().any(|l| l.contains("gravar as que faltam")), "{log}");

    let doc = dest_doc.replace(['.', '-'], "");
    for (nome, texto) in [("auditoria", detalhes.as_str()), ("log", &linhas.join("\n"))] {
        for marca in [
            "<NFe",
            "<nfeProc",
            "<?xml",
            "<infNFe",
            dest_nome.as_str(),
            dest_doc.as_str(),
            &doc,
        ] {
            assert!(!texto.contains(marca), "{marca} no {nome}:\n{texto}");
        }
    }
    cofre::bloquear(&estado).await.unwrap();
}
