//! Importação de produtos por planilha (spec 0020): as linhas lidas do CSV do Bling, já com o
//! de-para, são conferidas com as regras do cadastro pelo diálogo ([`NovoProduto::de_formulario`]).

use std::collections::{HashMap, HashSet};
use std::fmt;

use serde::{Deserialize, Serialize};
use sqlx::Row;

use nfe_core::Crt;

use crate::produtos::{FormularioProduto, NovoProduto, campos, inserir_produto_em, preco};
use crate::{Banco, ErroBanco, Resultado, agora, auditar_em};

/// Recusa do emitente do Regime Normal (R2): o CSV não traz o CST do ICMS.
pub const MENSAGEM_REGIME_NORMAL: &str =
    "o CSV do Bling não traz o CST do ICMS; cadastre os produtos do Regime Normal pelo diálogo";

/// Quantas outras linhas o erro do código repetido cita (R5).
const MAX_LINHAS_CITADAS: usize = 5;

/// Uma linha da grade da prévia (R4, R7), com os campos como a pessoa os vê.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinhaImportacao {
    /// Número da linha no arquivo (o cabeçalho é a linha 1).
    pub linha: usize,
    /// A caixa "importar" da grade.
    pub importar: bool,
    pub codigo: String,
    pub descricao: String,
    pub unidade: String,
    pub ncm: String,
    pub preco: String,
    pub origem: String,
    pub ativo: bool,
    pub informacoes_adicionais: String,
}

/// O que fazer com as linhas cujo código já existe no emitente (R6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ModoExistente {
    #[default]
    Ignorar,
    Atualizar,
}

/// Erro de uma linha num campo (R5): `linha N: campo: motivo`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErroLinha {
    pub linha: usize,
    /// O campo do cadastro (`código`, `preço unitário`, `NCM`…), para a grade achar a célula.
    pub campo: String,
    pub motivo: String,
}

impl fmt::Display for ErroLinha {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "linha {}: {}: {}", self.linha, self.campo, self.motivo)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinhaConferida {
    pub linha: usize,
    /// O código já existe no emitente, ativo ou desativado (R6).
    pub ja_cadastrado: bool,
    pub erros: Vec<ErroLinha>,
}

/// Quantidades do resumo da prévia (R7). Só as linhas marcadas contam como novas, atualizadas,
/// ignoradas ou com erro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resumo {
    pub novos: usize,
    pub atualizados: usize,
    pub ignorados: usize,
    pub desmarcados: usize,
    pub com_erro: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Previa {
    /// Na ordem das linhas recebidas.
    pub linhas: Vec<LinhaConferida>,
    pub resumo: Resumo,
}

impl Previa {
    /// Há erro numa linha marcada: a gravação é recusada (R8).
    pub fn bloqueia(&self) -> bool {
        self.resumo.com_erro > 0
    }
}

/// Uma linha conferida e, sem erro, o produto que ela grava.
pub(crate) struct Avaliada {
    pub conferida: LinhaConferida,
    pub produto: Option<NovoProduto>,
}

fn formulario(l: &LinhaImportacao) -> FormularioProduto {
    // Só os campos do CSV: a tributação fica ausente e vale o padrão do cadastro (R4).
    FormularioProduto {
        codigo: l.codigo.clone(),
        descricao: l.descricao.clone(),
        ncm: l.ncm.clone(),
        unidade: l.unidade.clone(),
        preco: l.preco.clone(),
        origem: Some(l.origem.clone()),
        informacoes_adicionais: Some(l.informacoes_adicionais.clone()),
        ..Default::default()
    }
}

/// O nome do campo como a pessoa o lê; o do texto padrão vem do formulário em camelCase.
fn nome_do_campo(campo: &str) -> &str {
    if campo == campos::INFORMACOES_ADICIONAIS {
        "informações adicionais"
    } else {
        campo
    }
}

/// Confere cada linha com a regra do diálogo e os códigos repetidos entre as marcadas (R5), e
/// marca os códigos que já existem no emitente (R6).
pub(crate) fn avaliar(linhas: &[LinhaImportacao], crt: Crt, existentes: &HashSet<String>) -> Resultado<Vec<Avaliada>> {
    if crt == Crt::RegimeNormal {
        return Err(ErroBanco::Regra(MENSAGEM_REGIME_NORMAL.into()));
    }
    // Linhas marcadas por código, para o código repetido.
    let mut por_codigo: HashMap<&str, Vec<usize>> = HashMap::new();
    for l in linhas.iter().filter(|l| l.importar) {
        let codigo = l.codigo.trim();
        if !codigo.is_empty() {
            por_codigo.entry(codigo).or_default().push(l.linha);
        }
    }
    Ok(linhas
        .iter()
        .map(|l| {
            let codigo = l.codigo.trim();
            let mut erros = Vec::new();
            let produto = match NovoProduto::de_formulario(formulario(l), crt) {
                Ok(p) => Some(p),
                Err(e) => {
                    erros.push(ErroLinha {
                        linha: l.linha,
                        campo: nome_do_campo(e.campo).to_owned(),
                        motivo: e.motivo,
                    });
                    None
                }
            };
            if l.importar
                && let Some(numeros) = por_codigo.get(codigo).filter(|n| n.len() > 1)
            {
                // Só as primeiras: com milhares de linhas iguais, a mensagem não cresce com o arquivo.
                let citadas: Vec<String> = numeros
                    .iter()
                    .filter(|n| **n != l.linha)
                    .take(MAX_LINHAS_CITADAS)
                    .map(ToString::to_string)
                    .collect();
                let resto = numeros.len() - 1 - citadas.len();
                let mais = if resto > 0 {
                    format!(" e em mais {resto}")
                } else {
                    String::new()
                };
                erros.push(ErroLinha {
                    linha: l.linha,
                    campo: "código".into(),
                    motivo: format!("repetido nas linhas {}{mais}", citadas.join(", ")),
                });
            }
            Avaliada {
                produto: produto.filter(|_| erros.is_empty()),
                conferida: LinhaConferida {
                    linha: l.linha,
                    ja_cadastrado: existentes.contains(codigo),
                    erros,
                },
            }
        })
        .collect())
}

/// O destino de uma linha na gravação (R6, R8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Destino {
    Desmarcada,
    ComErro,
    Nova,
    Atualizada,
    Ignorada,
}

pub(crate) fn destino(l: &LinhaImportacao, a: &Avaliada, modo: ModoExistente) -> Destino {
    match (
        l.importar,
        a.conferida.erros.is_empty(),
        a.conferida.ja_cadastrado,
        modo,
    ) {
        (false, ..) => Destino::Desmarcada,
        (true, false, ..) => Destino::ComErro,
        (true, true, false, _) => Destino::Nova,
        (true, true, true, ModoExistente::Atualizar) => Destino::Atualizada,
        (true, true, true, ModoExistente::Ignorar) => Destino::Ignorada,
    }
}

fn resumo(avaliadas: &[Avaliada], linhas: &[LinhaImportacao], modo: ModoExistente) -> Resumo {
    let mut r = Resumo::default();
    for (l, a) in linhas.iter().zip(avaliadas) {
        match destino(l, a, modo) {
            Destino::Desmarcada => r.desmarcados += 1,
            Destino::ComErro => r.com_erro += 1,
            Destino::Nova => r.novos += 1,
            Destino::Atualizada => r.atualizados += 1,
            Destino::Ignorada => r.ignorados += 1,
        }
    }
    r
}

/// A prévia das linhas (R5, R6, R7) para o emitente de `crt`, com os códigos que ele já tem.
pub fn conferir(
    linhas: &[LinhaImportacao],
    crt: Crt,
    existentes: &HashSet<String>,
    modo: ModoExistente,
) -> Resultado<Previa> {
    let avaliadas = avaliar(linhas, crt, existentes)?;
    let resumo = resumo(&avaliadas, linhas, modo);
    Ok(Previa {
        linhas: avaliadas.into_iter().map(|a| a.conferida).collect(),
        resumo,
    })
}

pub(crate) async fn codigos_do_emitente<'e, E>(executor: E, empresa_id: i64) -> Resultado<HashSet<String>>
where
    E: sqlx::Executor<'e, Database = sqlx::Sqlite>,
{
    Ok(sqlx::query("SELECT codigo FROM produto WHERE empresa_id = ?")
        .bind(empresa_id)
        .fetch_all(executor)
        .await?
        .iter()
        .map(|r| r.get::<String, _>(0))
        .collect())
}

impl Banco {
    /// "Conferir" da prévia (R7): as linhas como estão na grade, com os códigos que o emitente tem
    /// agora, inclusive os desativados.
    pub async fn conferir_importacao(
        &self,
        empresa_id: i64,
        linhas: &[LinhaImportacao],
        modo: ModoExistente,
    ) -> Resultado<Previa> {
        let crt = self.empresa(empresa_id).await?.crt;
        let existentes = codigos_do_emitente(self.pool(), empresa_id).await?;
        conferir(linhas, crt, &existentes, modo)
    }

    /// "Importar" (R8): confere de novo as linhas dentro da transação e, sem erro numa linha
    /// marcada, grava tudo nela; com erro, nada é gravado e a prévia volta com os erros.
    pub async fn importar_produtos(
        &self,
        empresa_id: i64,
        linhas: &[LinhaImportacao],
        modo: ModoExistente,
    ) -> Resultado<Desfecho> {
        let mut tx = self.transacao().await?;
        // Dentro da transação: o CRT e os códigos de agora, não os da prévia (CA7).
        let crt: u8 = sqlx::query("SELECT crt FROM empresa WHERE id = ?")
            .bind(empresa_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(ErroBanco::NaoEncontrado("empresa"))?
            .get(0);
        let crt = Crt::parse(crt).map_err(|e| ErroBanco::DadoInvalido(format!("crt: {e}")))?;
        let existentes = codigos_do_emitente(&mut *tx, empresa_id).await?;
        let avaliadas = avaliar(linhas, crt, &existentes)?;
        let previa_resumo = resumo(&avaliadas, linhas, modo);
        if previa_resumo.com_erro > 0 {
            // A transação cai sem gravar nada.
            return Ok(Desfecho::ComErros(Previa {
                linhas: avaliadas.into_iter().map(|a| a.conferida).collect(),
                resumo: previa_resumo,
            }));
        }
        let mut importados = Importados::default();
        for (l, a) in linhas.iter().zip(&avaliadas) {
            let destino = destino(l, a, modo);
            let Some(p) = a.produto.as_ref() else {
                continue;
            };
            match destino {
                Destino::Desmarcada | Destino::ComErro => {}
                Destino::Nova => {
                    let id = inserir_produto_em(&mut tx, empresa_id, p).await?;
                    if !l.ativo {
                        sqlx::query("UPDATE produto SET ativo = 0 WHERE id = ?")
                            .bind(id)
                            .execute(&mut *tx)
                            .await?;
                    }
                    importados.criados += 1;
                }
                Destino::Atualizada => {
                    atualizar_pela_importacao(&mut tx, empresa_id, p).await?;
                    importados.atualizados += 1;
                }
                Destino::Ignorada => importados.ignorados += 1,
            }
        }
        auditar_em(
            &mut tx,
            "produtos_importados",
            empresa_id,
            &format!(
                "criados {}, atualizados {}, ignorados {}",
                importados.criados, importados.atualizados, importados.ignorados
            ),
        )
        .await?;
        tx.commit().await?;
        Ok(Desfecho::Gravado(importados))
    }
}

/// O "atualizar" de R6: só os dados que vêm do arquivo. A tributação (CFOP, CSOSN, CST, IBS/CBS,
/// `cAtivSN`) e a situação do produto existente ficam como estão.
async fn atualizar_pela_importacao(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    empresa_id: i64,
    p: &NovoProduto,
) -> Resultado<()> {
    let id: i64 = sqlx::query(
        "UPDATE produto SET descricao = ?, ncm = ?, unidade = ?, preco_e4 = ?, orig = ?,
             informacoes_adicionais = ?, atualizado_em = ?
         WHERE empresa_id = ? AND codigo = ? RETURNING id",
    )
    .bind(&p.descricao)
    .bind(p.ncm.as_str())
    .bind(&p.unidade)
    .bind(preco(p.preco_e4)?)
    .bind(i64::from(p.origem.codigo().parse::<u8>().unwrap_or(0)))
    .bind(p.informacoes_adicionais.as_deref())
    .bind(agora())
    .bind(empresa_id)
    .bind(&p.codigo)
    .fetch_one(&mut **tx)
    .await?
    .get(0);
    // O mesmo registro da edição pelo diálogo (R9).
    auditar_em(
        tx,
        "produto_editado",
        empresa_id,
        &format!("produto {id} ({})", p.codigo),
    )
    .await
}

/// Quantidades gravadas pela importação (R8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Importados {
    pub criados: usize,
    pub atualizados: usize,
    pub ignorados: usize,
}

/// O que a gravação fez: gravou tudo ou recusou tudo, com os erros da prévia (R8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Desfecho {
    Gravado(Importados),
    ComErros(Previa),
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn linha(n: usize, codigo: &str) -> LinhaImportacao {
        LinhaImportacao {
            linha: n,
            importar: true,
            codigo: codigo.into(),
            descricao: "Relé auxiliar".into(),
            unidade: "PÇ".into(),
            ncm: "8512.20.22".into(),
            preco: "12,50".into(),
            origem: "0".into(),
            ativo: true,
            informacoes_adicionais: String::new(),
        }
    }

    fn existentes(codigos: &[&str]) -> HashSet<String> {
        codigos.iter().map(|c| (*c).to_owned()).collect()
    }

    fn previa(linhas: &[LinhaImportacao], ja: &[&str], modo: ModoExistente) -> Previa {
        conferir(linhas, Crt::SimplesNacional, &existentes(ja), modo).unwrap()
    }

    fn mensagens(p: &Previa, i: usize) -> Vec<String> {
        p.linhas[i].erros.iter().map(ToString::to_string).collect()
    }

    /// R5, CA4: o erro vem com a linha do arquivo e o campo do cadastro.
    #[test]
    fn erro_por_linha_e_campo() {
        let sem_codigo = linha(3, "  ");
        let preco_zero = LinhaImportacao {
            preco: "0,00".into(),
            ..linha(4, "B")
        };
        let p = previa(&[linha(2, "A"), sem_codigo, preco_zero], &[], ModoExistente::Ignorar);
        assert!(p.linhas[0].erros.is_empty());
        assert_eq!(mensagens(&p, 1), ["linha 3: código: obrigatório"]);
        assert_eq!(mensagens(&p, 2), ["linha 4: preço unitário: deve ser maior que zero"]);
        assert_eq!(p.linhas.iter().map(|l| l.linha).collect::<Vec<_>>(), [2, 3, 4]);
    }

    /// O campo do texto padrão sai com o nome que a pessoa lê.
    #[test]
    fn informacoes_adicionais_com_o_nome_legivel() {
        let l = LinhaImportacao {
            informacoes_adicionais: "x".repeat(501),
            ..linha(2, "A")
        };
        let p = previa(&[l], &[], ModoExistente::Ignorar);
        assert_eq!(p.linhas[0].erros[0].campo, "informações adicionais");
    }

    /// R5, CA4: o código repetido entre as linhas marcadas dá erro em todas, com as outras linhas.
    #[test]
    fn codigo_repetido_entre_marcadas_com_as_outras_linhas() {
        let p = previa(
            &[linha(2, "7"), linha(3, "8"), linha(4, " 7"), linha(5, "7")],
            &[],
            ModoExistente::Ignorar,
        );
        assert_eq!(mensagens(&p, 0), ["linha 2: código: repetido nas linhas 4, 5"]);
        assert!(p.linhas[1].erros.is_empty());
        assert_eq!(mensagens(&p, 2), ["linha 4: código: repetido nas linhas 2, 5"]);
        assert_eq!(mensagens(&p, 3), ["linha 5: código: repetido nas linhas 2, 4"]);
        assert_eq!(p.resumo.com_erro, 3);
    }

    /// O código repetido em muitas linhas cita só as 5 primeiras outras: a mensagem não cresce com
    /// o arquivo (10.000 linhas com o mesmo código).
    #[test]
    fn codigo_repetido_cita_no_maximo_5_linhas() {
        let linhas: Vec<_> = (2..=9).map(|n| linha(n, "7")).collect();
        let p = previa(&linhas, &[], ModoExistente::Ignorar);
        assert_eq!(
            mensagens(&p, 0),
            ["linha 2: código: repetido nas linhas 3, 4, 5, 6, 7 e em mais 2"]
        );
        assert_eq!(
            mensagens(&p, 7),
            ["linha 9: código: repetido nas linhas 2, 3, 4, 5, 6 e em mais 2"]
        );

        let muitas: Vec<_> = (2..10_002).map(|n| linha(n, "7")).collect();
        let p = previa(&muitas, &[], ModoExistente::Ignorar);
        let tamanho: usize = p.linhas.iter().flat_map(|l| &l.erros).map(|e| e.motivo.len()).sum();
        assert!(tamanho < 1_000_000, "{tamanho} bytes de mensagens");
    }

    /// Desmarcada, a linha não conta para o código repetido.
    #[test]
    fn repetido_so_conta_entre_marcadas() {
        let desmarcada = LinhaImportacao {
            importar: false,
            ..linha(3, "7")
        };
        let p = previa(&[linha(2, "7"), desmarcada], &[], ModoExistente::Ignorar);
        assert!(p.linhas.iter().all(|l| l.erros.is_empty()));
        assert!(!p.bloqueia());
    }

    /// R6: o código de um produto do emitente, ativo ou desativado, é "já cadastrado".
    #[test]
    fn ja_cadastrado_inclui_desativado() {
        let p = previa(&[linha(2, "7\t"), linha(3, "8")], &["7"], ModoExistente::Ignorar);
        assert!(p.linhas[0].ja_cadastrado);
        assert!(!p.linhas[1].ja_cadastrado);
    }

    /// R7: o resumo depende da opção de R6; as linhas desmarcadas e com erro não contam como novas.
    #[test]
    fn resumo_por_modo() {
        let linhas = [
            linha(2, "novo"),
            linha(3, "ja"),
            LinhaImportacao {
                importar: false,
                ..linha(4, "outro")
            },
            LinhaImportacao {
                preco: "0".into(),
                ..linha(5, "caro")
            },
        ];
        let ignorar = previa(&linhas, &["ja"], ModoExistente::Ignorar).resumo;
        assert_eq!(
            ignorar,
            Resumo {
                novos: 1,
                atualizados: 0,
                ignorados: 1,
                desmarcados: 1,
                com_erro: 1
            }
        );
        let atualizar = previa(&linhas, &["ja"], ModoExistente::Atualizar).resumo;
        assert_eq!((atualizar.atualizados, atualizar.ignorados), (1, 0));
    }

    /// Casos de borda: origem fora de 0 a 8 é erro na linha.
    #[test]
    fn origem_fora_de_0_a_8() {
        let l = LinhaImportacao {
            origem: "9".into(),
            ..linha(2, "A")
        };
        let p = previa(&[l], &[], ModoExistente::Ignorar);
        assert_eq!(p.linhas[0].erros[0].campo, "origem");
    }

    /// R2, CA9: o emitente do Regime Normal é recusado com a mensagem da spec.
    #[test]
    fn crt_3_recusado() {
        let e = conferir(
            &[linha(2, "A")],
            Crt::RegimeNormal,
            &HashSet::new(),
            ModoExistente::Ignorar,
        )
        .unwrap_err();
        assert_eq!(e.to_string(), MENSAGEM_REGIME_NORMAL);
    }

    /// O modo vai pelo IPC em minúsculas.
    #[test]
    fn modo_em_camel_case() {
        assert_eq!(
            serde_json::to_string(&ModoExistente::Atualizar).unwrap(),
            "\"atualizar\""
        );
        assert_eq!(ModoExistente::default(), ModoExistente::Ignorar);
    }
}
