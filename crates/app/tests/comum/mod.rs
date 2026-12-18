//! Apoio comum aos testes da emissão no app (spec 0003): estado com cofre aberto, emitente com
//! certificado, cadastros e uma SEFAZ simulada.
#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;

use emissor_nfe::Estado;
use emissor_nfe::emissao::montagem::LinhaEmissao;
use emissor_nfe::servicos::{arquivamento, cadastros, certificados, cofre, empresas};
use nfe_cert::CertificadoA1;
use nfe_db::destinatarios::FormularioDestinatario;
use nfe_db::empresas::Ambiente;
use nfe_db::empresas::FormularioEmpresa;
use nfe_db::produtos::FormularioProduto;
use nfe_db::responsavel::FormularioResponsavel;
use nfe_sefaz::{ErroSefaz, Sefaz, Servico};
use nfe_xml::{ErroXsd, Esquema, ValidadorXsd};

pub const SENHA: &str = "café com notas fiscais";
pub const CSRT: &str = "G8063VRTNDMO886SFNK5LDUDEI24XJ22YIPO";
/// Senha do certificado autoassinado de `crates/nfe-cert/tests/fixtures/`.
pub const SENHA_PFX: &str = "1234";

/// A senha do .pfx como valor próprio: os dígitos não podem estar colados a outra letra ou dígito.
/// Dentro de um número ou de um hexadecimal maior (a chave de acesso, com o cNF sorteado, o
/// thumbprint ou os microssegundos do horário) eles são outro valor, e a busca simples falhava de
/// vez em quando por isso.
pub fn contem_senha_pfx(texto: &str) -> bool {
    let colado = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    texto
        .match_indices(SENHA_PFX)
        .any(|(i, s)| !colado(texto[..i].chars().next_back()) && !colado(texto[i + s.len()..].chars().next()))
}

/// Devolve as respostas na ordem e guarda os pedidos.
#[derive(Default)]
pub struct SefazSimulada {
    pub respostas: RefCell<VecDeque<Result<String, ErroSefaz>>>,
    pub pedidos: RefCell<Vec<(Servico, String)>>,
    /// Segura a resposta até o teste liberar (concorrência).
    pub portao: RefCell<Option<tokio::sync::oneshot::Receiver<()>>>,
    /// Chave da última NF-e enviada (ou, sem NF-e, a do primeiro `<chNFe>` pedido); troca `{CHAVE}`
    /// nas respostas (o cNF é aleatório).
    pub chave: RefCell<Option<String>>,
    /// Ambientes pedidos ao cliente por [`SefazSimulada::cliente`], na ordem (spec 0008).
    pub ambientes: RefCell<Vec<Ambiente>>,
}

impl SefazSimulada {
    pub fn com(respostas: Vec<Result<String, ErroSefaz>>) -> Self {
        Self {
            respostas: RefCell::new(respostas.into()),
            ..Default::default()
        }
    }

    pub fn servicos(&self) -> Vec<Servico> {
        self.pedidos.borrow().iter().map(|(s, _)| *s).collect()
    }

    /// O cliente que os serviços pedem: grava o ambiente e devolve esta SEFAZ.
    pub fn cliente<'a>(&'a self) -> impl FnOnce(&CertificadoA1, Ambiente) -> Result<&'a SefazSimulada, String> + 'a {
        move |_, ambiente| {
            self.ambientes.borrow_mut().push(ambiente);
            Ok(self)
        }
    }

    /// O pedido `i` enviado.
    pub fn pedido(&self, i: usize) -> String {
        self.pedidos.borrow()[i].1.clone()
    }
}

impl Sefaz for &SefazSimulada {
    async fn enviar(&self, servico: Servico, pedido: &str) -> Result<String, ErroSefaz> {
        self.pedidos.borrow_mut().push((servico, pedido.to_string()));
        if let Some(i) = pedido.find("Id=\"NFe") {
            *self.chave.borrow_mut() = Some(pedido[i + 7..i + 51].to_owned());
        } else if let Some(i) = pedido.find("<chNFe>")
            && self.chave.borrow().is_none()
        {
            // Evento ou consulta sem NF-e enviada antes por esta SEFAZ (spec 0005).
            *self.chave.borrow_mut() = Some(pedido[i + 7..i + 51].to_owned());
        }
        let portao = self.portao.borrow_mut().take();
        if let Some(p) = portao {
            let _ = p.await;
        }
        let resposta = self
            .respostas
            .borrow_mut()
            .pop_front()
            .expect("SEFAZ simulada sem resposta");
        let chave = self.chave.borrow().clone().unwrap_or_default();
        resposta.map(|r| r.replace("{CHAVE}", &chave))
    }
}

/// Validador que aceita tudo (o XSD de verdade fica nos testes `#[ignore]` com `xmllint`).
pub struct ValidadorAceita;

impl ValidadorXsd for ValidadorAceita {
    fn validar(&self, _xml: &str, _esquema: Esquema) -> Result<(), ErroXsd> {
        Ok(())
    }
}

/// Validador que recusa a NF-e (CA11).
pub struct ValidadorRecusa;

impl ValidadorXsd for ValidadorRecusa {
    fn validar(&self, _xml: &str, esquema: Esquema) -> Result<(), ErroXsd> {
        Err(ErroXsd::Invalido {
            esquema: esquema.caminho(),
            mensagens: "elemento inesperado".into(),
        })
    }
}

pub fn pfx_de_teste() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../nfe-cert/tests/fixtures/teste-ecnpj-aes.pfx")
}

pub async fn estado_aberto(nome: &str) -> Estado {
    let dir = std::env::temp_dir().join(format!("emissor-nfe-app-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let estado = Estado::novo(dir);
    cofre::criar(&estado, SENHA.into()).await.unwrap();
    usar_pasta_temporaria(&estado).await;
    estado
}

/// Spec 0009: a pasta das notas de todo teste fica na pasta temporária dele ([`raiz_notas`]),
/// nunca na pasta Documentos de quem roda os testes. Chamar logo depois de criar o cofre.
pub async fn usar_pasta_temporaria(estado: &Estado) {
    estado
        .sessao()
        .unwrap()
        .banco
        .definir_configuracao(arquivamento::CHAVE_PASTA, raiz_notas(estado).to_str().unwrap())
        .await
        .unwrap();
}

/// A pasta raiz das notas do teste (spec 0009).
pub fn raiz_notas(estado: &Estado) -> PathBuf {
    estado.dados.join("notas")
}

pub fn formulario_empresa() -> FormularioEmpresa {
    FormularioEmpresa {
        cnpj: "11222333000181".into(),
        razao_social: "EMPRESA TESTE LTDA".into(),
        logradouro: "Rua das Flores".into(),
        numero: "100".into(),
        bairro: "Centro".into(),
        codigo_municipio: "3550308".into(),
        uf: "SP".into(),
        cep: "01310100".into(),
        ie: "110042490114".into(),
        crt: 1,
        // Spec 0012: em homologação a nota sai com as regras de 2027, que exigem as duas.
        aliquota_ibs_simples: Some("0,5".into()),
        aliquota_cbs_simples: Some("3,25".into()),
        ..Default::default()
    }
}

pub fn formulario_responsavel() -> FormularioResponsavel {
    FormularioResponsavel {
        cnpj: "11222333000181".into(),
        contato: "Fulano de Tal".into(),
        email: "suporte@exemplo.com.br".into(),
        fone: "1130000000".into(),
        id_csrt: Some("01".into()),
        csrt: Some(CSRT.into()),
    }
}

pub fn formulario_destinatario() -> FormularioDestinatario {
    FormularioDestinatario {
        documento: "529.982.247-25".into(),
        nome: "Maria & Filhos <Teste>".into(),
        ind_ie_dest: 9,
        logradouro: "Avenida Paulista".into(),
        numero: "1000".into(),
        bairro: "Bela Vista".into(),
        codigo_municipio: "3550308".into(),
        uf: "SP".into(),
        cep: "01310-100".into(),
        ..Default::default()
    }
}

pub fn formulario_produto() -> FormularioProduto {
    FormularioProduto {
        codigo: "001".into(),
        descricao: "Camiseta de algodão".into(),
        ncm: "61091000".into(),
        unidade: "UN".into(),
        preco: "50,00".into(),
        ..Default::default()
    }
}

/// Passa o emitente do cenário para o CRT dado (spec 0013), com o resto do cadastro igual.
pub async fn mudar_crt(c: &Cenario, crt: u8) {
    let f = FormularioEmpresa {
        crt,
        ..formulario_empresa()
    };
    empresas::salvar(&c.estado, Some(c.empresa), f).await.unwrap();
}

/// Emitente do Regime Normal (CRT 3) e o produto do cenário com CST 00 e alíquota interna de 18%.
pub async fn regime_normal(c: &Cenario) {
    mudar_crt(c, 3).await;
    let f = FormularioProduto {
        cst_icms: Some("00".into()),
        aliquota_icms: Some("18".into()),
        ..formulario_produto()
    };
    cadastros::salvar_produto(&c.estado, c.empresa, Some(c.produto), f)
        .await
        .unwrap();
}

/// Cadastra um destinatário de Belo Horizonte (MG): com `ind_ie_dest` 1, uma empresa com a IE de
/// MG; senão, uma pessoa (CPF).
pub async fn destinatario_mg(c: &Cenario, ind_ie_dest: u8) -> i64 {
    let f = FormularioDestinatario {
        documento: if ind_ie_dest == 1 {
            "11.444.777/0001-61".into()
        } else {
            "111.444.777-35".into()
        },
        nome: "Cliente de Minas".into(),
        ind_ie_dest,
        ie: (ind_ie_dest == 1).then(|| "0623079040081".into()),
        codigo_municipio: "3106200".into(),
        uf: "MG".into(),
        cep: "30130-000".into(),
        ..formulario_destinatario()
    };
    cadastros::salvar_destinatario(&c.estado, c.empresa, None, f)
        .await
        .unwrap()
        .id
}

/// Ids do que a emissão precisa.
pub struct Cenario {
    pub estado: Estado,
    pub empresa: i64,
    pub destinatario: i64,
    pub produto: i64,
}

/// Emitente com certificado ativo, responsável técnico, um destinatário e um produto.
pub async fn cenario(nome: &str) -> Cenario {
    cenario_com(nome, true, true).await
}

pub async fn cenario_com(nome: &str, com_certificado: bool, com_responsavel: bool) -> Cenario {
    let estado = estado_aberto(nome).await;
    let empresa = empresas::salvar(&estado, None, formulario_empresa()).await.unwrap().id;
    if com_certificado {
        let arquivo = certificados::registrar_arquivo(&estado, pfx_de_teste());
        certificados::importar(&estado, empresa, arquivo.id, "1234".into())
            .await
            .unwrap();
    }
    if com_responsavel {
        cadastros::salvar_responsavel_tecnico(&estado, formulario_responsavel())
            .await
            .unwrap();
    }
    let destinatario = cadastros::salvar_destinatario(&estado, empresa, None, formulario_destinatario())
        .await
        .unwrap()
        .id;
    let produto = cadastros::salvar_produto(&estado, empresa, None, formulario_produto())
        .await
        .unwrap()
        .id;
    Cenario {
        estado,
        empresa,
        destinatario,
        produto,
    }
}

/// Uma linha de item da emissão.
pub fn linha(produto_id: i64, quantidade: &str, preco_unitario: &str) -> LinhaEmissao {
    LinhaEmissao {
        produto_id,
        quantidade: quantidade.into(),
        preco_unitario: preco_unitario.into(),
        cfop: None,
        informacoes_adicionais: String::new(),
    }
}

/// Cadastra `n` produtos a mais no emitente do cenário (códigos `P1`…`Pn`, R$ 1,00) e devolve os ids.
pub async fn produtos_extras(c: &Cenario, n: usize) -> Vec<i64> {
    let mut ids = Vec::with_capacity(n);
    for i in 1..=n {
        let f = FormularioProduto {
            codigo: format!("P{i}"),
            descricao: format!("Produto {i}"),
            preco: "1,00".into(),
            ..formulario_produto()
        };
        ids.push(
            cadastros::salvar_produto(&c.estado, c.empresa, None, f)
                .await
                .unwrap()
                .id,
        );
    }
    ids
}

/// O que a revisão mostrou, para `confirmar`: homologação, série 1 e o número dado.
pub fn esperado(numero: u32) -> emissor_nfe::emissao::montagem::Esperado {
    emissor_nfe::emissao::montagem::Esperado {
        ambiente: nfe_db::empresas::Ambiente::Homologacao,
        serie: 1,
        numero,
    }
}
