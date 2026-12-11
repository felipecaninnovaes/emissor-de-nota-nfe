//! Certificados A1 das empresas. Segue `nfse-db/src/empresas.rs` do Emissor de NFS-e (ADR 0007):
//! o `.pfx` e a senha vão cifrados pelo cofre, com contexto por registro; há histórico e um só
//! certificado ativo por empresa (spec 0002, R7 e R8).
//!
//! As datas de referência (`agora`) vêm de quem chama, para os testes simularem vencimentos.

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use sqlx::Row;

use nfe_cert::{CertificadoA1, InfoCertificado};
use nfe_core::Cnpj;

use crate::empresas::{Empresa, erro};
use crate::{Banco, Cofre, ErroBanco, Resultado, auditar_em, data_gravada};

/// Com o certificado ativo vencendo nesse prazo (ou já vencido), a empresa aparece com aviso.
pub const DIAS_AVISO_VENCIMENTO: i64 = 30;

/// Contexto (AAD) do cofre para o certificado: amarra o dado cifrado à empresa e ao certificado.
fn contexto_certificado(empresa_id: i64, thumbprint: &str, parte: &str) -> String {
    format!("certificado:{empresa_id}:{thumbprint}:{parte}")
}

fn data(s: &str) -> Resultado<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.with_timezone(&Utc))
        .map_err(|e| ErroBanco::DadoInvalido(format!("data {s:?}: {e}")))
}

/// Confere se o certificado serve para a empresa: mesma raiz de CNPJ, uso para autenticação de
/// cliente (exigido pelo mTLS da SEFAZ) e dentro da validade em `agora`.
pub fn validar_certificado(info: &InfoCertificado, cnpj: &Cnpj, agora: DateTime<Utc>) -> Resultado<()> {
    if !info.pertence_a(cnpj) {
        let do_cert = info.cnpj.as_ref().map_or("sem CNPJ".to_owned(), |c| c.to_string());
        return Err(ErroBanco::Regra(format!(
            "o certificado é de {do_cert}, não da empresa {cnpj} (precisa ter a mesma raiz de CNPJ)"
        )));
    }
    if !info.client_auth {
        return Err(ErroBanco::Regra(
            "o certificado não tem o uso \"autenticação de cliente\"; a SEFAZ vai recusar a conexão".into(),
        ));
    }
    if info.vencido_em(agora) {
        return Err(ErroBanco::Regra(format!(
            "o certificado não está na validade (de {} a {})",
            info.valido_de.format("%d/%m/%Y"),
            info.valido_ate.format("%d/%m/%Y")
        )));
    }
    Ok(())
}

/// Empresa desativada fica congelada: não recebe certificado novo nem troca o ativo.
fn exigir_ativa(empresa: &Empresa) -> Resultado<()> {
    if empresa.ativa {
        Ok(())
    } else {
        Err(ErroBanco::Regra(
            "o emitente está desativado; reative-o para importar ou ativar certificados".into(),
        ))
    }
}

/// Linha do histórico de certificados de uma empresa (sem nada cifrado).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResumoCertificado {
    pub id: i64,
    pub thumbprint: String,
    pub titular: String,
    pub emissor: String,
    pub valido_de: DateTime<Utc>,
    pub valido_ate: DateTime<Utc>,
    pub ativo: bool,
    pub importado_em: String,
}

/// Situação do certificado ativo, para a lista e o detalhe da empresa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SituacaoCertificado {
    pub titular: String,
    pub valido_ate: DateTime<Utc>,
    /// Dias até o vencimento, arredondados para cima (zero ou negativo se já venceu).
    pub dias_para_vencer: i64,
    pub vencido: bool,
    /// Vence em [`DIAS_AVISO_VENCIMENTO`] dias ou menos (ou já venceu).
    pub aviso_vencimento: bool,
}

impl SituacaoCertificado {
    fn em(titular: String, valido_ate: DateTime<Utc>, agora: DateTime<Utc>) -> Self {
        let falta = valido_ate - agora;
        // Dias arredondados para cima: com algumas horas de validade, "vence em 1 dia", nunca "em 0
        // dias". O aviso usa os mesmos dias que a tela mostra: "vence em 30 dias" sempre avisa.
        let dias_para_vencer = (falta.num_seconds() + 86_399).div_euclid(86_400);
        Self {
            titular,
            valido_ate,
            dias_para_vencer,
            vencido: falta < Duration::zero(),
            aviso_vencimento: dias_para_vencer <= DIAS_AVISO_VENCIMENTO,
        }
    }
}

/// Empresa com a situação do certificado ativo, como a lista mostra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EmpresaNaLista {
    #[serde(flatten)]
    pub empresa: Empresa,
    pub certificado: Option<SituacaoCertificado>,
}

fn resumo_de(r: &sqlx::sqlite::SqliteRow) -> Resultado<ResumoCertificado> {
    Ok(ResumoCertificado {
        id: r.get(0),
        thumbprint: r.get(1),
        titular: r.get(2),
        emissor: r.get(3),
        valido_de: data(r.get(4))?,
        valido_ate: data(r.get(5))?,
        ativo: r.get(6),
        importado_em: r.get(7),
    })
}

impl Banco {
    /// Importa o .pfx: confere senha, CNPJ (mesma raiz), autenticação de cliente e validade em
    /// `agora`; guarda cifrado e passa a ser o certificado ativo (o anterior fica no histórico).
    /// Qualquer recusa acontece antes de gravar.
    pub async fn importar_certificado(
        &self,
        cofre: &Cofre,
        empresa_id: i64,
        pfx: &[u8],
        senha: &str,
        agora: DateTime<Utc>,
    ) -> Resultado<InfoCertificado> {
        let empresa = self.empresa(empresa_id).await?;
        exigir_ativa(&empresa)?;
        if senha.is_empty() {
            // Com o campo, para a interface marcar a senha (spec 0010, R15).
            return Err(erro("senha", "informe a senha do certificado").into());
        }
        let cert = CertificadoA1::carregar(pfx, senha).map_err(|_| {
            ErroBanco::from(erro(
                "senha",
                "não foi possível abrir o certificado: a senha está errada ou o arquivo não é um .pfx (PKCS#12)",
            ))
        })?;
        let info = cert.info().clone();
        validar_certificado(&info, &empresa.cnpj, agora)?;

        let pfx_cifrado = cofre.cifrar(pfx, &contexto_certificado(empresa_id, &info.thumbprint, "pfx"))?;
        let senha_cifrada = cofre.cifrar(
            senha.as_bytes(),
            &contexto_certificado(empresa_id, &info.thumbprint, "senha"),
        )?;

        let mut tx = self.transacao().await?;
        sqlx::query("UPDATE certificado SET ativo = 0 WHERE empresa_id = ?")
            .bind(empresa_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO certificado (empresa_id, pfx_cifrado, senha_cifrada, thumbprint, titular, emissor, valido_de,
                 valido_ate, ativo, importado_em)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, 1, ?)
             ON CONFLICT (empresa_id, thumbprint) DO UPDATE SET pfx_cifrado = excluded.pfx_cifrado,
                 senha_cifrada = excluded.senha_cifrada, ativo = 1, importado_em = excluded.importado_em",
        )
        .bind(empresa_id)
        .bind(pfx_cifrado)
        .bind(senha_cifrada)
        .bind(&info.thumbprint)
        .bind(&info.titular)
        .bind(&info.emissor)
        .bind(data_gravada(info.valido_de))
        .bind(data_gravada(info.valido_ate))
        .bind(crate::agora())
        .execute(&mut *tx)
        .await?;
        auditar_em(&mut tx, "certificado_importado", empresa_id, &info.thumbprint).await?;
        tx.commit().await?;
        Ok(info)
    }

    /// Torna ativo um certificado do histórico da empresa. Vencido em `agora` é recusado.
    pub async fn ativar_certificado(
        &self,
        empresa_id: i64,
        certificado_id: i64,
        agora: DateTime<Utc>,
    ) -> Resultado<()> {
        exigir_ativa(&self.empresa(empresa_id).await?)?;
        let mut tx = self.transacao().await?;
        let linha =
            sqlx::query("SELECT thumbprint, valido_de, valido_ate FROM certificado WHERE id = ? AND empresa_id = ?")
                .bind(certificado_id)
                .bind(empresa_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(ErroBanco::NaoEncontrado("certificado da empresa"))?;
        let thumbprint: String = linha.get(0);
        let (de, ate) = (data(linha.get(1))?, data(linha.get(2))?);
        if agora < de || agora > ate {
            return Err(ErroBanco::Regra(format!(
                "o certificado não está na validade (de {} a {}) e não pode ser ativado",
                de.format("%d/%m/%Y"),
                ate.format("%d/%m/%Y")
            )));
        }
        sqlx::query("UPDATE certificado SET ativo = 0 WHERE empresa_id = ?")
            .bind(empresa_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE certificado SET ativo = 1 WHERE id = ?")
            .bind(certificado_id)
            .execute(&mut *tx)
            .await?;
        auditar_em(&mut tx, "certificado_ativado", empresa_id, &thumbprint).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Histórico de certificados da empresa, do mais novo ao mais antigo.
    pub async fn certificados(&self, empresa_id: i64) -> Resultado<Vec<ResumoCertificado>> {
        sqlx::query(
            "SELECT id, thumbprint, titular, emissor, valido_de, valido_ate, ativo, importado_em FROM certificado
             WHERE empresa_id = ? ORDER BY datetime(valido_ate) DESC, id DESC",
        )
        .bind(empresa_id)
        .fetch_all(self.pool())
        .await?
        .iter()
        .map(resumo_de)
        .collect()
    }

    /// Abre o certificado ativo da empresa (decifrado só em memória).
    pub async fn certificado_ativo(&self, cofre: &Cofre, empresa_id: i64) -> Resultado<CertificadoA1> {
        let linha = sqlx::query(
            "SELECT thumbprint, pfx_cifrado, senha_cifrada FROM certificado WHERE empresa_id = ? AND ativo = 1",
        )
        .bind(empresa_id)
        .fetch_optional(self.pool())
        .await?
        .ok_or(ErroBanco::NaoEncontrado("certificado ativo da empresa"))?;
        let thumbprint: String = linha.get(0);
        let pfx = cofre.decifrar(linha.get(1), &contexto_certificado(empresa_id, &thumbprint, "pfx"))?;
        let senha = cofre.decifrar(linha.get(2), &contexto_certificado(empresa_id, &thumbprint, "senha"))?;
        let senha = std::str::from_utf8(&senha).map_err(|_| ErroBanco::DadoInvalido("senha do certificado".into()))?;
        Ok(CertificadoA1::carregar(&pfx, senha)?)
    }

    /// Situação do certificado ativo em `agora` (sem abrir o cofre); `None` se não houver.
    pub async fn situacao_certificado(
        &self,
        empresa_id: i64,
        agora: DateTime<Utc>,
    ) -> Resultado<Option<SituacaoCertificado>> {
        let linha = sqlx::query("SELECT titular, valido_ate FROM certificado WHERE empresa_id = ? AND ativo = 1")
            .bind(empresa_id)
            .fetch_optional(self.pool())
            .await?;
        linha
            .map(|r| Ok(SituacaoCertificado::em(r.get(0), data(r.get(1))?, agora)))
            .transpose()
    }

    /// A lista de empresas com o aviso de vencimento do certificado ativo calculado em `agora`.
    pub async fn lista_de_empresas(
        &self,
        incluir_desativadas: bool,
        agora: DateTime<Utc>,
    ) -> Resultado<Vec<EmpresaNaLista>> {
        let mut lista = Vec::new();
        for empresa in self.empresas(incluir_desativadas).await? {
            let certificado = self.situacao_certificado(empresa.id, agora).await?;
            lista.push(EmpresaNaLista { empresa, certificado });
        }
        Ok(lista)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::empresas::{FormularioEmpresa, NovaEmpresa};

    const PFX: &[u8] = include_bytes!("../../nfe-cert/tests/fixtures/teste-ecnpj-aes.pfx");
    const PFX_LEGADO: &[u8] = include_bytes!("../../nfe-cert/tests/fixtures/teste-ecnpj-legacy.pfx");
    const SENHA: &str = "1234";

    fn nova_empresa(cnpj: &str) -> NovaEmpresa {
        NovaEmpresa::de_formulario(FormularioEmpresa {
            cnpj: cnpj.into(),
            razao_social: "EMPRESA TESTE LTDA".into(),
            logradouro: "Rua das Flores".into(),
            numero: "100".into(),
            bairro: "Centro".into(),
            codigo_municipio: "3550308".into(),
            municipio: "São Paulo".into(),
            uf: "SP".into(),
            cep: "01310100".into(),
            ie: "110042490114".into(),
            crt: 1,
            ..Default::default()
        })
        .unwrap()
    }

    async fn banco_com_empresa(cnpj: &str) -> (Banco, Cofre, i64) {
        let banco = Banco::em_memoria().await.unwrap();
        let cofre = banco.criar_cofre_rapido("senha-mestra").await.unwrap();
        let id = banco.cadastrar_empresa(&nova_empresa(cnpj)).await.unwrap().id;
        (banco, cofre, id)
    }

    fn info() -> InfoCertificado {
        CertificadoA1::carregar(PFX, SENHA).unwrap().info().clone()
    }

    /// Meio da validade do certificado de teste.
    fn dentro_da_validade() -> DateTime<Utc> {
        let i = info();
        i.valido_de + (i.valido_ate - i.valido_de) / 2
    }

    async fn contar(banco: &Banco, tabela: &str) -> i64 {
        sqlx::query(&format!("SELECT count(*) FROM {tabela}"))
            .fetch_one(banco.pool())
            .await
            .unwrap()
            .get(0)
    }

    /// CA7: importado fica ativo, e o banco não guarda o .pfx nem a senha em claro.
    #[tokio::test]
    async fn ca7_importa_e_guarda_cifrado() {
        let (banco, cofre, id) = banco_com_empresa("11222333000181").await;
        let info = banco
            .importar_certificado(&cofre, id, PFX, SENHA, dentro_da_validade())
            .await
            .unwrap();
        assert_eq!(info.cnpj.unwrap().as_str(), "11222333000181");
        let historico = banco.certificados(id).await.unwrap();
        assert_eq!(historico.len(), 1);
        assert!(historico[0].ativo);

        let linha = sqlx::query("SELECT pfx_cifrado, senha_cifrada FROM certificado")
            .fetch_one(banco.pool())
            .await
            .unwrap();
        let (pfx_gravado, senha_gravada): (Vec<u8>, Vec<u8>) = (linha.get(0), linha.get(1));
        assert!(!pfx_gravado.windows(64).any(|w| w == &PFX[100..164]));
        assert!(!senha_gravada.windows(SENHA.len()).any(|w| w == SENHA.as_bytes()));
        // E o ativo abre de volta com o cofre.
        let aberto = banco.certificado_ativo(&cofre, id).await.unwrap();
        assert_eq!(aberto.info().thumbprint, info.thumbprint);
        assert_eq!(banco.auditoria(1).await.unwrap()[0].1, "certificado_importado");
    }

    #[tokio::test]
    async fn importa_pfx_com_cifra_legada() {
        let (banco, cofre, id) = banco_com_empresa("11222333000181").await;
        banco
            .importar_certificado(&cofre, id, PFX_LEGADO, SENHA, dentro_da_validade())
            .await
            .unwrap();
        assert!(banco.certificado_ativo(&cofre, id).await.is_ok());
    }

    /// Banco, cofre, empresa, .pfx, senha, data e trecho esperado da mensagem.
    type Recusa<'a> = (&'a Banco, &'a Cofre, i64, &'a [u8], &'a str, DateTime<Utc>, &'a str);

    /// CA8: outro CNPJ, vencido, senha errada, vazia ou arquivo inválido → recusado e nada gravado.
    #[tokio::test]
    async fn ca8_recusas_nao_gravam_nada() {
        let (banco, cofre, id) = banco_com_empresa("11222333000181").await;
        let (outro_banco, outro_cofre, outra) = banco_com_empresa("12ABC34501DE35").await;
        let depois_de_vencer = info().valido_ate + Duration::days(1);

        let casos: Vec<Recusa> = vec![
            (
                &outro_banco,
                &outro_cofre,
                outra,
                PFX,
                SENHA,
                dentro_da_validade(),
                "não da empresa",
            ),
            (&banco, &cofre, id, PFX, SENHA, depois_de_vencer, "validade"),
            (
                &banco,
                &cofre,
                id,
                PFX,
                "9999",
                dentro_da_validade(),
                "senha está errada",
            ),
            (&banco, &cofre, id, PFX, "", dentro_da_validade(), "informe a senha"),
            (
                &banco,
                &cofre,
                id,
                b"isto nao e um pfx",
                SENHA,
                dentro_da_validade(),
                "PKCS#12",
            ),
        ];
        for (b, c, empresa, pfx, senha, agora, trecho) in casos {
            let erro = b.importar_certificado(c, empresa, pfx, senha, agora).await.unwrap_err();
            assert!(erro.to_string().contains(trecho), "{trecho}: {erro}");
        }
        for b in [&banco, &outro_banco] {
            assert_eq!(contar(b, "certificado").await, 0);
            assert_eq!(b.auditoria(1).await.unwrap()[0].1, "empresa_cadastrada");
        }
    }

    #[test]
    fn ca8_sem_autenticacao_de_cliente() {
        let sem_eku = InfoCertificado {
            client_auth: false,
            ..info()
        };
        let cnpj = Cnpj::parse("11222333000181").unwrap();
        let erro = validar_certificado(&sem_eku, &cnpj, dentro_da_validade()).unwrap_err();
        assert!(erro.to_string().contains("autenticação de cliente"), "{erro}");
        assert!(validar_certificado(&info(), &cnpj, dentro_da_validade()).is_ok());
    }

    /// Outro certificado no histórico, gravado direto (só há um .pfx de teste); `ativar` não decifra.
    async fn inserir_certificado(
        banco: &Banco,
        empresa_id: i64,
        thumbprint: &str,
        de: DateTime<Utc>,
        ate: DateTime<Utc>,
    ) -> i64 {
        sqlx::query(
            "INSERT INTO certificado (empresa_id, pfx_cifrado, senha_cifrada, thumbprint, titular, emissor, valido_de,
                 valido_ate, ativo, importado_em) VALUES (?, x'00', x'00', ?, 'OUTRO', 'AC', ?, ?, 0, ?)
             RETURNING id",
        )
        .bind(empresa_id)
        .bind(thumbprint)
        .bind(data_gravada(de))
        .bind(data_gravada(ate))
        .bind(crate::agora())
        .fetch_one(banco.pool())
        .await
        .unwrap()
        .get(0)
    }

    /// CA9: ativar o segundo deixa o primeiro no histórico, inativo; nunca há dois ativos.
    #[tokio::test]
    async fn ca9_um_ativo_por_empresa() {
        let (banco, cofre, id) = banco_com_empresa("11222333000181").await;
        let agora = dentro_da_validade();
        banco.importar_certificado(&cofre, id, PFX, SENHA, agora).await.unwrap();
        let primeiro = banco.certificados(id).await.unwrap()[0].id;
        let segundo =
            inserir_certificado(&banco, id, "AA", agora - Duration::days(1), agora + Duration::days(400)).await;

        banco.ativar_certificado(id, segundo, agora).await.unwrap();
        let ativos: Vec<i64> = banco
            .certificados(id)
            .await
            .unwrap()
            .into_iter()
            .filter(|c| c.ativo)
            .map(|c| c.id)
            .collect();
        assert_eq!(ativos, vec![segundo]);
        assert_eq!(banco.certificados(id).await.unwrap().len(), 2);
        assert_eq!(banco.auditoria(1).await.unwrap()[0].1, "certificado_ativado");

        banco.ativar_certificado(id, primeiro, agora).await.unwrap();
        assert!(banco.certificado_ativo(&cofre, id).await.is_ok());

        // Vencido não é ativado, e o ativo continua o mesmo.
        let vencido =
            inserir_certificado(&banco, id, "BB", agora - Duration::days(400), agora - Duration::days(1)).await;
        let erro = banco.ativar_certificado(id, vencido, agora).await.unwrap_err();
        assert!(erro.to_string().contains("não pode ser ativado"), "{erro}");
        assert!(banco.certificado_ativo(&cofre, id).await.is_ok());
        // Certificado de outra empresa não é encontrado.
        assert!(matches!(
            banco.ativar_certificado(id + 1, primeiro, agora).await,
            Err(ErroBanco::NaoEncontrado(_))
        ));
    }

    /// CA10: com 30 dias para vencer, a empresa vem com aviso; com 31, não.
    #[tokio::test]
    async fn ca10_aviso_de_vencimento() {
        let (banco, cofre, id) = banco_com_empresa("11222333000181").await;
        banco
            .importar_certificado(&cofre, id, PFX, SENHA, dentro_da_validade())
            .await
            .unwrap();
        let vence = info().valido_ate;

        let com_30 = banco
            .lista_de_empresas(false, vence - Duration::days(30))
            .await
            .unwrap();
        let situacao = com_30[0].certificado.as_ref().unwrap();
        assert!(situacao.aviso_vencimento);
        assert_eq!(situacao.dias_para_vencer, 30);
        assert!(!situacao.vencido);

        // Dias arredondados para cima, a mesma regra do aviso: 30 dias e 5 horas são 31 dias e
        // ainda não avisam; 29 dias e 19 horas são 30 e avisam.
        let com_30_e_horas = banco
            .situacao_certificado(id, vence - Duration::days(30) - Duration::hours(5))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(com_30_e_horas.dias_para_vencer, 31);
        assert!(!com_30_e_horas.aviso_vencimento);
        let com_29_e_horas = banco
            .situacao_certificado(id, vence - Duration::days(29) - Duration::hours(19))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(com_29_e_horas.dias_para_vencer, 30);
        assert!(com_29_e_horas.aviso_vencimento);

        // Válido por mais algumas horas: "vence em 1 dia", nunca "em 0 dias".
        let com_horas = banco
            .situacao_certificado(id, vence - Duration::hours(20))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(com_horas.dias_para_vencer, 1);
        assert!(!com_horas.vencido && com_horas.aviso_vencimento);

        let com_31 = banco
            .lista_de_empresas(false, vence - Duration::days(31))
            .await
            .unwrap();
        assert!(!com_31[0].certificado.as_ref().unwrap().aviso_vencimento);

        let vencido = banco
            .situacao_certificado(id, vence + Duration::days(1))
            .await
            .unwrap()
            .unwrap();
        assert!(vencido.vencido && vencido.aviso_vencimento);
    }

    /// Empresa desativada não recebe certificado novo nem troca o ativo; reativada, volta a poder.
    #[tokio::test]
    async fn empresa_desativada_nao_importa_nem_ativa() {
        let (banco, cofre, id) = banco_com_empresa("11222333000181").await;
        let agora = dentro_da_validade();
        banco.importar_certificado(&cofre, id, PFX, SENHA, agora).await.unwrap();
        let cert = banco.certificados(id).await.unwrap()[0].id;
        banco.desativar_empresa(id).await.unwrap();

        let erro = banco
            .importar_certificado(&cofre, id, PFX, SENHA, agora)
            .await
            .unwrap_err();
        assert!(erro.to_string().contains("desativad"), "{erro}");
        let erro = banco.ativar_certificado(id, cert, agora).await.unwrap_err();
        assert!(erro.to_string().contains("desativad"), "{erro}");

        banco.reativar_empresa(id).await.unwrap();
        banco.ativar_certificado(id, cert, agora).await.unwrap();
    }

    #[tokio::test]
    async fn empresa_sem_certificado_vem_sem_situacao() {
        let (banco, _, _) = banco_com_empresa("11222333000181").await;
        let lista = banco.lista_de_empresas(false, Utc::now()).await.unwrap();
        assert_eq!(lista[0].certificado, None);
    }
}
