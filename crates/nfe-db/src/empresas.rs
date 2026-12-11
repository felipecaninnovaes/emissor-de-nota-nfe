//! Empresas emitentes. Segue `nfse-db/src/empresas.rs` do Emissor de NFS-e (ADR 0007), com os
//! campos do emitente da NF-e (IE, CRT, endereço com código IBGE) e sem exclusão: a empresa só é
//! desativada e reativada (spec 0002, R5).

use serde::{Deserialize, Serialize};
use sqlx::Row;
use sqlx::sqlite::SqliteRow;

use nfe_core::municipios::municipio_oficial;
use nfe_core::{
    Cep, Cnpj, CodigoMunicipio, Crt, ErroCadastro, InscricaoEstadual, Uf, texto_tstring_valido, uf_do_emitente,
};

use crate::{Banco, ErroBanco, Resultado, agora, auditar_em};

/// Ambiente de emissão (spec 0008): o tipo é o do `nfe-core`, guardado como texto.
pub use nfe_core::Ambiente;

/// Lê o ambiente guardado no banco.
pub(crate) fn ambiente_de(texto: &str) -> Resultado<Ambiente> {
    Ambiente::de(texto).ok_or_else(|| ErroBanco::DadoInvalido(format!("ambiente {texto:?}")))
}

/// Ambiente atual do emitente, dentro da transação.
pub(crate) async fn ambiente_do_emitente(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    empresa_id: i64,
) -> Resultado<Ambiente> {
    let r = sqlx::query("SELECT ambiente FROM empresa WHERE id = ?")
        .bind(empresa_id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(ErroBanco::NaoEncontrado("empresa"))?;
    ambiente_de(&r.get::<String, _>(0))
}

/// Endereço do emitente (`enderEmit`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Endereco {
    pub logradouro: String,
    pub numero: String,
    pub complemento: Option<String>,
    pub bairro: String,
    pub codigo_municipio: CodigoMunicipio,
    pub municipio: String,
    pub uf: Uf,
    pub cep: Cep,
}

/// O que a interface manda, em texto, antes de validar.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormularioEmpresa {
    pub cnpj: String,
    pub razao_social: String,
    pub nome_fantasia: Option<String>,
    pub logradouro: String,
    pub numero: String,
    pub complemento: Option<String>,
    pub bairro: String,
    /// Só o código: o nome gravado é o oficial da tabela do IBGE (spec 0011, R4).
    pub codigo_municipio: String,
    pub uf: String,
    pub cep: String,
    pub telefone: Option<String>,
    pub email: Option<String>,
    pub ie: String,
    pub crt: u8,
}

/// Dados de uma empresa já validados, prontos para gravar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NovaEmpresa {
    pub cnpj: Cnpj,
    pub razao_social: String,
    pub nome_fantasia: Option<String>,
    pub endereco: Endereco,
    pub telefone: Option<String>,
    pub email: Option<String>,
    pub ie: InscricaoEstadual,
    pub crt: Crt,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Empresa {
    pub id: i64,
    pub cnpj: Cnpj,
    pub razao_social: String,
    pub nome_fantasia: Option<String>,
    pub endereco: Endereco,
    pub telefone: Option<String>,
    pub email: Option<String>,
    pub ie: InscricaoEstadual,
    pub crt: Crt,
    pub ambiente: Ambiente,
    pub ativa: bool,
}

pub(crate) fn erro(campo: &'static str, motivo: impl Into<String>) -> ErroCadastro {
    ErroCadastro {
        campo,
        motivo: motivo.into(),
    }
}

/// Texto obrigatório do leiaute (`TString`), de `min` a 60 caracteres, sem espaços nas pontas.
pub(crate) fn texto(campo: &'static str, valor: &str, min: usize) -> Result<String, ErroCadastro> {
    texto_ate(campo, valor, min, 60)
}

/// Como [`texto`], com o máximo do campo no leiaute.
pub(crate) fn texto_ate(campo: &'static str, valor: &str, min: usize, max: usize) -> Result<String, ErroCadastro> {
    let valor = valor.trim();
    let n = valor.chars().count();
    if n == 0 {
        return Err(erro(campo, "obrigatório"));
    }
    if n < min || n > max {
        return Err(erro(campo, format!("de {min} a {max} caracteres")));
    }
    if !texto_tstring_valido(valor) {
        return Err(erro(campo, "tem caractere não aceito pela NF-e"));
    }
    Ok(valor.to_owned())
}

/// Texto opcional: vazio vira `None`.
pub(crate) fn texto_opcional(campo: &'static str, valor: Option<&str>) -> Result<Option<String>, ErroCadastro> {
    match valor.map(str::trim).filter(|v| !v.is_empty()) {
        Some(v) => texto(campo, v, 1).map(Some),
        None => Ok(None),
    }
}

pub(crate) fn telefone(valor: Option<&str>) -> Result<Option<String>, ErroCadastro> {
    let Some(valor) = valor.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    let digitos: String = valor
        .chars()
        .filter(|c| !matches!(c, '(' | ')' | '-' | ' ' | '+'))
        .collect();
    if !(6..=14).contains(&digitos.len()) || !digitos.bytes().all(|b| b.is_ascii_digit()) {
        return Err(erro("telefone", "de 6 a 14 dígitos, com DDD"));
    }
    Ok(Some(digitos))
}

pub(crate) fn email(valor: Option<&str>) -> Result<Option<String>, ErroCadastro> {
    let Some(valor) = valor.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    let valido = valor.len() <= 60
        && !valor.contains(char::is_whitespace)
        && valor
            .split_once('@')
            .is_some_and(|(usuario, dominio)| !usuario.is_empty() && dominio.contains('.') && !dominio.contains('@'));
    if !valido {
        return Err(erro("e-mail", "endereço inválido"));
    }
    Ok(Some(valor.to_owned()))
}

impl NovaEmpresa {
    /// Valida o formulário campo a campo; o erro diz qual campo e por quê.
    pub fn de_formulario(f: FormularioEmpresa) -> Result<Self, ErroCadastro> {
        let cnpj = Cnpj::parse(&f.cnpj).map_err(|e| erro("CNPJ", e.to_string()))?;
        let uf = uf_do_emitente(&f.uf)?;
        let (codigo_municipio, municipio) = municipio_oficial(&f.codigo_municipio, uf)?;
        Ok(Self {
            cnpj,
            razao_social: texto("razão social", &f.razao_social, 2)?,
            nome_fantasia: texto_opcional("nome fantasia", f.nome_fantasia.as_deref())?,
            endereco: Endereco {
                logradouro: texto("logradouro", &f.logradouro, 2)?,
                numero: texto("número", &f.numero, 1)?,
                complemento: texto_opcional("complemento", f.complemento.as_deref())?,
                bairro: texto("bairro", &f.bairro, 2)?,
                codigo_municipio,
                municipio: municipio.nome.to_owned(),
                uf,
                cep: Cep::parse(&f.cep)?,
            },
            telefone: telefone(f.telefone.as_deref())?,
            email: email(f.email.as_deref())?,
            ie: InscricaoEstadual::parse_sp(&f.ie)?,
            crt: Crt::parse(f.crt)?,
        })
    }
}

const SELECT_EMPRESA: &str = "SELECT e.id, p.documento, p.nome, p.nome_fantasia, p.logradouro, p.numero,
    p.complemento, p.bairro, p.codigo_municipio, p.municipio, p.uf, p.cep, p.telefone, p.email, e.ie, e.crt,
    e.ambiente, e.ativa FROM empresa e JOIN pessoa p ON p.id = e.pessoa_id";

pub(crate) fn invalido(campo: &str, e: impl std::fmt::Display) -> ErroBanco {
    ErroBanco::DadoInvalido(format!("{campo}: {e}"))
}

fn empresa_de(r: &SqliteRow) -> Resultado<Empresa> {
    let documento: String = r.get(1);
    let uf = Uf::parse(&r.get::<String, _>(10)).map_err(|e| invalido("uf", e))?;
    Ok(Empresa {
        id: r.get(0),
        cnpj: Cnpj::parse(&documento).map_err(|e| invalido("CNPJ", e))?,
        razao_social: r.get(2),
        nome_fantasia: r.get(3),
        endereco: Endereco {
            logradouro: r.get(4),
            numero: r.get(5),
            complemento: r.get(6),
            bairro: r.get(7),
            codigo_municipio: CodigoMunicipio::parse(&r.get::<String, _>(8), uf)
                .map_err(|e| invalido("município", e))?,
            municipio: r.get(9),
            uf,
            cep: Cep::parse(&r.get::<String, _>(11)).map_err(|e| invalido("cep", e))?,
        },
        telefone: r.get(12),
        email: r.get(13),
        ie: InscricaoEstadual::parse_sp(&r.get::<String, _>(14)).map_err(|e| invalido("ie", e))?,
        crt: Crt::parse(r.get(15)).map_err(|e| invalido("crt", e))?,
        ambiente: ambiente_de(&r.get::<String, _>(16))?,
        ativa: r.get(17),
    })
}

/// Grava os dados públicos da pessoa (o CNPJ não muda) e devolve o id dela.
async fn gravar_pessoa(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>, nova: &NovaEmpresa) -> Resultado<i64> {
    let e = &nova.endereco;
    Ok(sqlx::query(
        "INSERT INTO pessoa (tipo, documento, nome, nome_fantasia, logradouro, numero, complemento, bairro,
             codigo_municipio, municipio, uf, cep, telefone, email, atualizado_em)
         VALUES ('cnpj', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (documento) DO UPDATE SET nome = excluded.nome, nome_fantasia = excluded.nome_fantasia,
             logradouro = excluded.logradouro, numero = excluded.numero, complemento = excluded.complemento,
             bairro = excluded.bairro, codigo_municipio = excluded.codigo_municipio, municipio = excluded.municipio,
             uf = excluded.uf, cep = excluded.cep, telefone = excluded.telefone, email = excluded.email,
             atualizado_em = excluded.atualizado_em
         RETURNING id",
    )
    .bind(nova.cnpj.as_str())
    .bind(&nova.razao_social)
    .bind(&nova.nome_fantasia)
    .bind(&e.logradouro)
    .bind(&e.numero)
    .bind(&e.complemento)
    .bind(&e.bairro)
    .bind(e.codigo_municipio.as_str())
    .bind(&e.municipio)
    .bind(e.uf.sigla())
    .bind(e.cep.as_str())
    .bind(&nova.telefone)
    .bind(&nova.email)
    .bind(agora())
    .fetch_one(&mut **tx)
    .await?
    .get(0))
}

impl Banco {
    /// Cadastra uma empresa nova. CNPJ já cadastrado (ativo ou desativado) é recusado com o id do
    /// cadastro existente, para a interface oferecer editar ou reativar.
    pub async fn cadastrar_empresa(&self, nova: &NovaEmpresa) -> Resultado<Empresa> {
        let mut tx = self.transacao().await?;
        let existente = sqlx::query(
            "SELECT e.id, e.ativa FROM empresa e JOIN pessoa p ON p.id = e.pessoa_id WHERE p.documento = ?",
        )
        .bind(nova.cnpj.as_str())
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(linha) = existente {
            return Err(ErroBanco::EmpresaJaCadastrada {
                id: linha.get(0),
                cnpj: nova.cnpj.to_string(),
                ativa: linha.get(1),
            });
        }
        let pessoa_id = gravar_pessoa(&mut tx, nova).await?;
        let id: i64 = sqlx::query(
            "INSERT INTO empresa (pessoa_id, ie, crt, ambiente, criado_em) VALUES (?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(pessoa_id)
        .bind(nova.ie.as_str())
        .bind(nova.crt.codigo())
        .bind(Ambiente::Homologacao.texto())
        .bind(agora())
        .fetch_one(&mut *tx)
        .await?
        .get(0);
        auditar_em(&mut tx, "empresa_cadastrada", id, nova.cnpj.as_str()).await?;
        tx.commit().await?;
        self.empresa(id).await
    }

    pub async fn empresa(&self, id: i64) -> Resultado<Empresa> {
        let linha = sqlx::query(&format!("{SELECT_EMPRESA} WHERE e.id = ?"))
            .bind(id)
            .fetch_optional(self.pool())
            .await?
            .ok_or(ErroBanco::NaoEncontrado("empresa"))?;
        empresa_de(&linha)
    }

    /// Empresas em ordem de razão social; as desativadas só com `incluir_desativadas`.
    pub async fn empresas(&self, incluir_desativadas: bool) -> Resultado<Vec<Empresa>> {
        let filtro = if incluir_desativadas { "" } else { "WHERE e.ativa = 1" };
        sqlx::query(&format!("{SELECT_EMPRESA} {filtro} ORDER BY p.nome, e.id"))
            .fetch_all(self.pool())
            .await?
            .iter()
            .map(empresa_de)
            .collect()
    }

    /// Atualiza os dados cadastrais. O CNPJ não muda: o certificado e as notas são dele.
    pub async fn atualizar_empresa(&self, id: i64, dados: &NovaEmpresa) -> Resultado<Empresa> {
        let atual = self.empresa(id).await?;
        if atual.cnpj != dados.cnpj {
            return Err(ErroBanco::Regra(
                "o CNPJ não pode ser alterado; cadastre a outra empresa".into(),
            ));
        }
        let mut tx = self.transacao().await?;
        gravar_pessoa(&mut tx, dados).await?;
        sqlx::query("UPDATE empresa SET ie = ?, crt = ? WHERE id = ?")
            .bind(dados.ie.as_str())
            .bind(dados.crt.codigo())
            .bind(id)
            .execute(&mut *tx)
            .await?;
        auditar_em(&mut tx, "empresa_atualizada", id, "dados cadastrais").await?;
        tx.commit().await?;
        self.empresa(id).await
    }

    /// Tira a empresa da lista de ativas; o cadastro fica no banco (nunca é apagado).
    pub async fn desativar_empresa(&self, id: i64) -> Resultado<()> {
        self.definir_ativa(id, false, "empresa_desativada").await
    }

    pub async fn reativar_empresa(&self, id: i64) -> Resultado<()> {
        self.definir_ativa(id, true, "empresa_reativada").await
    }

    async fn definir_ativa(&self, id: i64, ativa: bool, acao: &str) -> Resultado<()> {
        let mut tx = self.transacao().await?;
        let alteradas = sqlx::query("UPDATE empresa SET ativa = ? WHERE id = ?")
            .bind(ativa)
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if alteradas == 0 {
            return Err(ErroBanco::NaoEncontrado("empresa"));
        }
        auditar_em(&mut tx, acao, id, "").await?;
        tx.commit().await?;
        Ok(())
    }
}
