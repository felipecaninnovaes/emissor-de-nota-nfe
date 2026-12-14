//! Busca e paginação de destinatários e produtos (spec 0010, R1, R2, R3, R5, R8; CA1 a CA6).

mod comum;

use std::time::{Duration, Instant};

use comum::{banco_com_empresas, formulario_destinatario, formulario_produto};
use nfe_db::Banco;
use nfe_db::busca::LIMITE_BUSCA;
use nfe_db::destinatarios::{Destinatario, FormularioDestinatario, NovoDestinatario};
use nfe_db::produtos::{FormularioProduto, NovoProduto, Produto};

async fn destinatario(banco: &Banco, empresa: i64, documento: &str, nome: &str) -> Destinatario {
    let f = FormularioDestinatario {
        documento: documento.into(),
        nome: nome.into(),
        ..formulario_destinatario()
    };
    banco
        .cadastrar_destinatario(empresa, &NovoDestinatario::de_formulario(f).unwrap())
        .await
        .unwrap()
}

async fn produto(banco: &Banco, empresa: i64, codigo: &str, descricao: &str) -> Produto {
    let f = FormularioProduto {
        codigo: codigo.into(),
        descricao: descricao.into(),
        ..formulario_produto()
    };
    banco
        .cadastrar_produto(
            empresa,
            &NovoProduto::de_formulario(f, nfe_core::Crt::SimplesNacional).unwrap(),
        )
        .await
        .unwrap()
}

/// CPF válido a partir de 9 dígitos.
fn cpf(base: u64) -> String {
    let mut d: Vec<u32> = format!("{base:09}").chars().map(|c| c.to_digit(10).unwrap()).collect();
    for tamanho in [9, 10] {
        let soma: u32 = d
            .iter()
            .take(tamanho)
            .enumerate()
            .map(|(i, x)| x * (tamanho as u32 + 1 - i as u32))
            .sum();
        let resto = soma * 10 % 11;
        d.push(if resto == 10 { 0 } else { resto });
    }
    d.iter().map(u32::to_string).collect()
}

fn nomes(lista: &[Destinatario]) -> Vec<&str> {
    lista.iter().map(|d| d.nome.as_str()).collect()
}

fn codigos(lista: &[Produto]) -> Vec<&str> {
    lista.iter().map(|p| p.codigo.as_str()).collect()
}

#[test]
fn gerador_de_cpf_confere() {
    assert_eq!(cpf(529_982_247), "52998224725");
    assert_eq!(cpf(123_456_789), "12345678909");
}

/// CA1: nome sem acento e sem diferenciar maiúsculas; documento só pelo começo.
#[tokio::test]
async fn ca1_busca_de_destinatario_por_nome_e_documento() {
    let (banco, emitente, _) = banco_com_empresas().await;
    destinatario(&banco, emitente, "123.456.789-09", "Maria Souza").await;
    destinatario(&banco, emitente, "12.345.678/0001-95", "José Ávila ME").await;
    let busca = async |termo: &str| {
        let lista = banco.buscar_destinatarios(emitente, termo, LIMITE_BUSCA).await.unwrap();
        nomes(&lista).into_iter().map(String::from).collect::<Vec<_>>()
    };
    for termo in ["avila", "ÁVILA", "12.345.678/0001", "1234567800"] {
        assert_eq!(busca(termo).await, ["José Ávila ME"], "termo {termo:?}");
    }
    for termo in ["souza", "123.456.789"] {
        assert_eq!(busca(termo).await, ["Maria Souza"], "termo {termo:?}");
    }
    assert_eq!(busca("12345").await, ["José Ávila ME", "Maria Souza"]);
    assert!(busca("45678").await.is_empty());
    assert_eq!(busca("").await, ["José Ávila ME", "Maria Souza"]);
    // Só pontuação não casa por documento, e nenhum nome a contém.
    assert!(busca("./-").await.is_empty());
}

/// CA2: CNPJ alfanumérico.
#[tokio::test]
async fn ca2_cnpj_alfanumerico() {
    let (banco, emitente, _) = banco_com_empresas().await;
    destinatario(&banco, emitente, "12.ABC.345/01DE-35", "Alfa Numérico SA").await;
    let lista = banco
        .buscar_destinatarios(emitente, "12abc", LIMITE_BUSCA)
        .await
        .unwrap();
    assert_eq!(nomes(&lista), ["Alfa Numérico SA"]);
}

/// CA3: código pelo começo, descrição em qualquer parte, sem acento nem maiúsculas.
#[tokio::test]
async fn ca3_busca_de_produto_por_codigo_e_descricao() {
    let (banco, emitente, _) = banco_com_empresas().await;
    produto(&banco, emitente, "P-001", "Parafuso sextavado").await;
    produto(&banco, emitente, "A10", "Arruela de pressão").await;
    for (termo, esperado) in [("p-0", "P-001"), ("pressao", "A10"), ("PARAF", "P-001"), ("a1", "A10")] {
        let lista = banco.buscar_produtos(emitente, termo, LIMITE_BUSCA).await.unwrap();
        assert_eq!(codigos(&lista), [esperado], "termo {termo:?}");
    }
    let todos = banco.buscar_produtos(emitente, "", LIMITE_BUSCA).await.unwrap();
    assert_eq!(codigos(&todos), ["A10", "P-001"]);
}

/// CA4: a busca da emissão devolve só ativos, até 20, na ordem de R1 e R2.
#[tokio::test]
async fn ca4_busca_da_emissao_so_ativos_ate_20() {
    let (banco, emitente, _) = banco_com_empresas().await;
    for i in 0..35u64 {
        let d = destinatario(&banco, emitente, &cpf(100_000_000 + i), &format!("Cliente {i:02}")).await;
        let p = produto(&banco, emitente, &format!("C{i:02}"), &format!("Produto {i:02}")).await;
        // Os 5 primeiros desativados: casariam com o termo e viriam primeiro na ordem.
        if i < 5 {
            banco.desativar_destinatario(d.id).await.unwrap();
            banco.desativar_produto(p.id).await.unwrap();
        }
    }
    let ds = banco.buscar_destinatarios(emitente, "", LIMITE_BUSCA).await.unwrap();
    assert_eq!(ds.len(), 20);
    assert!(ds.iter().all(|d| d.ativo));
    assert_eq!(ds[0].nome, "Cliente 05");
    assert_eq!(ds[19].nome, "Cliente 24");
    assert!(
        banco
            .buscar_destinatarios(emitente, "Cliente 00", 20)
            .await
            .unwrap()
            .is_empty()
    );

    let ps = banco.buscar_produtos(emitente, "", LIMITE_BUSCA).await.unwrap();
    assert_eq!(ps.len(), 20);
    assert!(ps.iter().all(|p| p.ativo));
    assert_eq!((ps[0].codigo.as_str(), ps[19].codigo.as_str()), ("C05", "C24"));
    assert!(banco.buscar_produtos(emitente, "C00", 20).await.unwrap().is_empty());
}

/// CA5: só os do emitente escolhido.
#[tokio::test]
async fn ca5_so_do_emitente() {
    let (banco, emitente, outro) = banco_com_empresas().await;
    let d = destinatario(&banco, emitente, "123.456.789-09", "Maria Souza").await;
    destinatario(&banco, outro, "123.456.789-09", "Maria Souza").await;
    let p = produto(&banco, emitente, "P-001", "Parafuso").await;
    produto(&banco, outro, "P-001", "Parafuso").await;
    assert_eq!(
        banco.buscar_destinatarios(emitente, "maria", 20).await.unwrap(),
        vec![d]
    );
    assert_eq!(
        banco.buscar_produtos(emitente, "paraf", 20).await.unwrap(),
        vec![p.clone()]
    );
    let pagina = banco.listar_produtos(outro, "", true, 0, 25).await.unwrap();
    assert!(pagina.itens.iter().all(|x| x.empresa_id == outro) && pagina.total == 1);
    assert_eq!(banco.produtos_por_id(outro, &[p.id]).await.unwrap(), vec![]);
}

/// CA6: páginas de 25, com e sem desativados, com termo e além da última.
#[tokio::test]
async fn ca6_paginacao() {
    let (banco, emitente, _) = banco_com_empresas().await;
    for i in 0..60u64 {
        let d = destinatario(&banco, emitente, &cpf(200_000_000 + i), &format!("Nome {i:02}")).await;
        let p = produto(&banco, emitente, &format!("K{i:02}"), &format!("Item {i:02}")).await;
        if i % 6 == 0 {
            banco.desativar_destinatario(d.id).await.unwrap();
            banco.desativar_produto(p.id).await.unwrap();
        }
    }
    let ativos: Vec<String> = (0..60).filter(|i| i % 6 != 0).map(|i| format!("Nome {i:02}")).collect();

    let pagina = banco.listar_destinatarios(emitente, "", false, 1, 25).await.unwrap();
    assert_eq!(pagina.total, 50);
    assert_eq!(nomes(&pagina.itens), ativos[25..50]);
    assert_eq!(
        banco
            .listar_destinatarios(emitente, "", true, 0, 25)
            .await
            .unwrap()
            .total,
        60
    );
    // "nome 5" casa com Nome 50 a 59; sem o 54, desativado, ficam 9.
    let com_termo = banco
        .listar_destinatarios(emitente, "nome 5", false, 0, 25)
        .await
        .unwrap();
    assert_eq!((com_termo.itens.len(), com_termo.total), (9, 9));
    let alem = banco.listar_destinatarios(emitente, "", false, 5, 25).await.unwrap();
    assert!(alem.itens.is_empty());
    assert_eq!(alem.total, 50);

    let produtos = banco.listar_produtos(emitente, "", false, 1, 25).await.unwrap();
    assert_eq!(produtos.total, 50);
    assert_eq!(produtos.itens[0].codigo, "K31");
    assert_eq!(
        banco.listar_produtos(emitente, "", true, 0, 25).await.unwrap().total,
        60
    );
    let k1 = banco.listar_produtos(emitente, "k1", false, 0, 25).await.unwrap();
    assert_eq!((k1.itens.len(), k1.total), (8, 8));
    let alem = banco.listar_produtos(emitente, "", false, 2, 25).await.unwrap();
    assert!(alem.itens.is_empty());
    assert_eq!(alem.total, 50);
}

/// R7: o reenvio acha os produtos da nota, inclusive desativados.
#[tokio::test]
async fn produtos_por_id_inclui_desativados() {
    let (banco, emitente, _) = banco_com_empresas().await;
    let a = produto(&banco, emitente, "A", "Um").await;
    let b = produto(&banco, emitente, "B", "Dois").await;
    banco.desativar_produto(b.id).await.unwrap();
    let achados = banco
        .produtos_por_id(emitente, &[b.id, a.id, b.id, 9999])
        .await
        .unwrap();
    assert_eq!(codigos(&achados), ["A", "B"]);
    assert!(!achados[1].ativo);
}

/// Restrição de desempenho: menos de 200 ms com 5.000 destinatários no emitente.
#[tokio::test]
async fn busca_com_5000_destinatarios_em_menos_de_200_ms() {
    let (banco, emitente, _) = banco_com_empresas().await;
    for i in 0..5000u64 {
        destinatario(
            &banco,
            emitente,
            &cpf(300_000_000 + i),
            &format!("Cliente Número {i:04}"),
        )
        .await;
    }
    let limite = Duration::from_millis(200);
    let inicio = Instant::now();
    let achados = banco
        .buscar_destinatarios(emitente, "numero 4999", LIMITE_BUSCA)
        .await
        .unwrap();
    let tempo = inicio.elapsed();
    assert_eq!(nomes(&achados), ["Cliente Número 4999"]);
    assert!(tempo < limite, "a busca levou {tempo:?}");

    let inicio = Instant::now();
    let pagina = banco
        .listar_destinatarios(emitente, "cliente", false, 199, 25)
        .await
        .unwrap();
    let tempo = inicio.elapsed();
    assert_eq!((pagina.itens.len(), pagina.total), (25, 5000));
    assert!(tempo < limite, "a página levou {tempo:?}");
}
