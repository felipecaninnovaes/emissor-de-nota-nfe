//! Apoio comum aos testes de integração do `nfe-db`.
#![allow(dead_code)]

use nfe_db::Banco;
use nfe_db::destinatarios::FormularioDestinatario;
use nfe_db::empresas::{FormularioEmpresa, NovaEmpresa};
use nfe_db::produtos::FormularioProduto;

pub fn formulario_empresa(cnpj: &str) -> FormularioEmpresa {
    FormularioEmpresa {
        cnpj: cnpj.into(),
        razao_social: "EMPRESA TESTE LTDA".into(),
        nome_fantasia: None,
        logradouro: "Rua das Flores".into(),
        numero: "100".into(),
        complemento: None,
        bairro: "Centro".into(),
        codigo_municipio: "3550308".into(),
        uf: "SP".into(),
        cep: "01310-100".into(),
        telefone: None,
        email: None,
        ie: "110.042.490.114".into(),
        crt: 1,
        aliquota_ibs_simples: None,
        aliquota_cbs_simples: None,
        ..Default::default()
    }
}

/// Banco em memória com dois emitentes; devolve os ids.
pub async fn banco_com_empresas() -> (Banco, i64, i64) {
    let banco = Banco::em_memoria().await.unwrap();
    let mut ids = Vec::new();
    for cnpj in ["11.222.333/0001-81", "12.ABC.345/01DE-35"] {
        let e = banco
            .cadastrar_empresa(&NovaEmpresa::de_formulario(formulario_empresa(cnpj)).unwrap())
            .await
            .unwrap();
        ids.push(e.id);
    }
    (banco, ids[0], ids[1])
}

pub fn formulario_destinatario() -> FormularioDestinatario {
    FormularioDestinatario {
        documento: "529.982.247-25".into(),
        nome: "Maria & Filhos <Teste>".into(),
        ind_ie_dest: 9,
        ie: None,
        email: Some("maria@exemplo.com.br".into()),
        telefone: None,
        logradouro: "Avenida Paulista".into(),
        numero: "1000".into(),
        complemento: Some("Sala 1".into()),
        bairro: "Bela Vista".into(),
        codigo_municipio: "3550308".into(),
        uf: "SP".into(),
        cep: "01310-100".into(),
    }
}

pub fn formulario_produto() -> FormularioProduto {
    FormularioProduto {
        codigo: "001".into(),
        descricao: "Camiseta de algodão".into(),
        ncm: "6109.10.00".into(),
        unidade: "UN".into(),
        preco: "49,90".into(),
        ..Default::default()
    }
}
