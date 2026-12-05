//! Responsável técnico (`infRespTec`): configuração única do app, que vale para todos os
//! emitentes (spec 0003, R1). O CSRT fica no banco cifrado e nunca sai na auditoria nem na
//! interface: a interface só sabe se ele existe.

use serde::{Deserialize, Serialize};
use sqlx::Row;

use nfe_core::{Cnpj, ErroCadastro};

use crate::empresas::{email, erro, invalido, telefone, texto};
use crate::{Banco, ErroBanco, Resultado, agora, auditar_opcional_em};

/// O que a interface manda. Com `id_csrt` e `csrt` vazios, não há CSRT. Com `id_csrt` preenchido
/// e `csrt` vazio, mantém o CSRT já gravado (a interface nunca recebe o código de volta).
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormularioResponsavel {
    pub cnpj: String,
    pub contato: String,
    pub email: String,
    pub fone: String,
    pub id_csrt: Option<String>,
    pub csrt: Option<String>,
}

/// Código de Segurança do Responsável Técnico.
#[derive(Clone, PartialEq, Eq)]
pub struct Csrt {
    /// `idCSRT` (2 dígitos).
    pub id: String,
    pub codigo: String,
}

impl std::fmt::Debug for Csrt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Csrt").field("id", &self.id).finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponsavelTecnico {
    pub cnpj: Cnpj,
    pub contato: String,
    pub email: String,
    pub fone: String,
    pub csrt: Option<Csrt>,
}

/// O que a interface vê: sem o código do CSRT.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumoResponsavel {
    pub cnpj: String,
    pub contato: String,
    pub email: String,
    pub fone: String,
    pub id_csrt: Option<String>,
    pub tem_csrt: bool,
}

impl ResponsavelTecnico {
    pub fn resumo(&self) -> ResumoResponsavel {
        ResumoResponsavel {
            cnpj: self.cnpj.as_str().to_owned(),
            contato: self.contato.clone(),
            email: self.email.clone(),
            fone: self.fone.clone(),
            id_csrt: self.csrt.as_ref().map(|c| c.id.clone()),
            tem_csrt: self.csrt.is_some(),
        }
    }
}

fn id_csrt(valor: &str) -> Result<String, ErroCadastro> {
    let v = valor.trim();
    if v.len() == 2 && v.bytes().all(|b| b.is_ascii_digit()) {
        Ok(v.to_owned())
    } else {
        Err(erro("idCSRT", "são 2 dígitos (ex.: 01)"))
    }
}

fn codigo_csrt(valor: &str) -> Result<String, ErroCadastro> {
    let v = valor.trim();
    if (16..=36).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_alphanumeric()) {
        Ok(v.to_owned())
    } else {
        Err(erro("CSRT", "de 16 a 36 letras e números"))
    }
}

/// Valida o formulário. `atual` é o CSRT já gravado, mantido quando o código vem vazio.
pub fn validar(f: &FormularioResponsavel, atual: Option<&Csrt>) -> Result<ResponsavelTecnico, ErroCadastro> {
    let cnpj = Cnpj::parse(&f.cnpj).map_err(|e| erro("CNPJ", e.to_string()))?;
    let email = email(Some(&f.email))?.ok_or_else(|| erro("e-mail", "obrigatório"))?;
    if email.len() < 6 {
        return Err(erro("e-mail", "endereço inválido"));
    }
    let fone = telefone(Some(&f.fone))?.ok_or_else(|| erro("telefone", "obrigatório"))?;
    let vazio = |v: &Option<String>| v.as_deref().map(str::trim).is_none_or(str::is_empty);
    let csrt = match (vazio(&f.id_csrt), vazio(&f.csrt)) {
        (true, true) => None,
        (true, false) => return Err(erro("idCSRT", "informe junto com o CSRT")),
        (false, true) => {
            let id = id_csrt(f.id_csrt.as_deref().unwrap_or_default())?;
            let atual = atual.ok_or_else(|| erro("CSRT", "informe o código junto com o idCSRT"))?;
            Some(Csrt {
                id,
                codigo: atual.codigo.clone(),
            })
        }
        (false, false) => Some(Csrt {
            id: id_csrt(f.id_csrt.as_deref().unwrap_or_default())?,
            codigo: codigo_csrt(f.csrt.as_deref().unwrap_or_default())?,
        }),
    };
    Ok(ResponsavelTecnico {
        cnpj,
        contato: texto("contato", &f.contato, 2)?,
        email,
        fone,
        csrt,
    })
}

impl Banco {
    /// O responsável técnico configurado, se houver.
    pub async fn responsavel_tecnico(&self) -> Resultado<Option<ResponsavelTecnico>> {
        let Some(r) =
            sqlx::query("SELECT cnpj, contato, email, fone, id_csrt, csrt FROM responsavel_tecnico WHERE id = 1")
                .fetch_optional(self.pool())
                .await?
        else {
            return Ok(None);
        };
        let id: Option<String> = r.get(4);
        let codigo: Option<String> = r.get(5);
        Ok(Some(ResponsavelTecnico {
            cnpj: Cnpj::parse(&r.get::<String, _>(0)).map_err(|e| invalido("CNPJ do responsável técnico", e))?,
            contato: r.get(1),
            email: r.get(2),
            fone: r.get(3),
            csrt: id.zip(codigo).map(|(id, codigo)| Csrt { id, codigo }),
        }))
    }

    /// Valida e grava o responsável técnico. A auditoria registra só o CNPJ e se há CSRT.
    pub async fn salvar_responsavel_tecnico(&self, f: &FormularioResponsavel) -> Resultado<ResponsavelTecnico> {
        let atual = self.responsavel_tecnico().await?.and_then(|r| r.csrt);
        let r = validar(f, atual.as_ref()).map_err(ErroBanco::Cadastro)?;
        let mut tx = self.transacao().await?;
        sqlx::query(
            "INSERT INTO responsavel_tecnico (id, cnpj, contato, email, fone, id_csrt, csrt, atualizado_em)
             VALUES (1, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET cnpj = excluded.cnpj, contato = excluded.contato,
                 email = excluded.email, fone = excluded.fone, id_csrt = excluded.id_csrt,
                 csrt = excluded.csrt, atualizado_em = excluded.atualizado_em",
        )
        .bind(r.cnpj.as_str())
        .bind(&r.contato)
        .bind(&r.email)
        .bind(&r.fone)
        .bind(r.csrt.as_ref().map(|c| c.id.as_str()))
        .bind(r.csrt.as_ref().map(|c| c.codigo.as_str()))
        .bind(agora())
        .execute(&mut *tx)
        .await?;
        let detalhe = format!(
            "CNPJ {}; CSRT {}",
            r.cnpj.as_str(),
            if r.csrt.is_some() { "configurado" } else { "ausente" }
        );
        auditar_opcional_em(&mut tx, "responsavel_tecnico_alterado", None, &detalhe).await?;
        tx.commit().await?;
        Ok(r)
    }
}
