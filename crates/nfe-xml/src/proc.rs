//! Arquivos de distribuição (spec 0001, R9 e R11): `nfeProc`, `procEventoNFe` e `ProcInutNFe`.
//! Juntam o documento assinado enviado e o grupo de resposta recortado do retorno, ambos sem
//! re-serializar: os bytes assinados chegam ao arquivo exatamente como foram enviados.

use roxmltree::Document;

use crate::escrita::Xml;
use crate::nfe::{NS_NFE, VERSAO_NFE};
use crate::pedidos::VERSAO_EVENTO;
use crate::retornos::{Protocolo, RetEvento, RetornoInutilizacao};

#[derive(Debug, thiserror::Error)]
pub enum ErroProc {
    #[error("o protocolo não é de autorização nem de denegação (cStat {0})")]
    NaoAutorizado(u16),
    #[error("o protocolo é da chave {protocolo}, mas a NF-e é {nfe}")]
    ChaveDiferente { protocolo: String, nfe: String },
    #[error("a NF-e enviada não tem infNFe com Id")]
    SemId,
    #[error("XML malformado: {0}")]
    Xml(#[from] roxmltree::Error),
}

fn chave_da_nfe(nfe: &str) -> Result<String, ErroProc> {
    let doc = Document::parse(nfe)?;
    doc.descendants()
        .find(|n| n.tag_name().name() == "infNFe" && n.tag_name().namespace() == Some(NS_NFE))
        .and_then(|n| n.attribute("Id"))
        .and_then(|id| id.strip_prefix("NFe"))
        .map(str::to_string)
        .ok_or(ErroProc::SemId)
}

/// `nfeProc` = NF-e assinada + `protNFe` de autorização (ou de denegação) da mesma chave.
pub fn montar_nfe_proc(nfe_assinada: &str, protocolo: &Protocolo) -> Result<String, ErroProc> {
    if !protocolo.autorizado() && !protocolo.denegado() {
        return Err(ErroProc::NaoAutorizado(protocolo.situacao.c_stat));
    }
    let chave = chave_da_nfe(nfe_assinada)?;
    if chave != protocolo.chave {
        return Err(ErroProc::ChaveDiferente {
            protocolo: protocolo.chave.clone(),
            nfe: chave,
        });
    }
    let mut x = Xml::com_declaracao(nfe_assinada.len() + protocolo.xml.len() + 128);
    x.abrir_com("nfeProc", &[("xmlns", NS_NFE), ("versao", VERSAO_NFE)]);
    x.embutir(nfe_assinada);
    x.embutir(&protocolo.xml);
    x.fechar("nfeProc");
    Ok(x.0)
}

/// `procEventoNFe` = evento assinado + `retEvento`.
pub fn montar_proc_evento(evento_assinado: &str, ret: &RetEvento) -> String {
    let mut x = Xml::com_declaracao(evento_assinado.len() + ret.xml.len() + 128);
    x.abrir_com("procEventoNFe", &[("xmlns", NS_NFE), ("versao", VERSAO_EVENTO)]);
    x.embutir(evento_assinado);
    x.embutir(&ret.xml);
    x.fechar("procEventoNFe");
    x.0
}

/// `ProcInutNFe` = inutilização assinada + `retInutNFe`.
pub fn montar_proc_inutilizacao(inut_assinada: &str, ret: &RetornoInutilizacao) -> String {
    let mut x = Xml::com_declaracao(inut_assinada.len() + ret.xml.len() + 128);
    x.abrir_com("ProcInutNFe", &[("xmlns", NS_NFE), ("versao", VERSAO_NFE)]);
    x.embutir(inut_assinada);
    x.embutir(&ret.xml);
    x.fechar("ProcInutNFe");
    x.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nfe::{dados_de_exemplo, gerar_nfe};
    use crate::retornos::exemplos::*;
    use crate::retornos::{ler_autorizacao, ler_evento, ler_inutilizacao};
    use crate::xsd::{Esquema, ValidadorXsd, Xmllint};
    use crate::{PedidoCancelamento, PedidoInutilizacao, gerar_evento_cancelamento, gerar_inutilizacao, verificar};
    use chrono::DateTime;
    use nfe_cert::CertificadoA1;
    use nfe_core::{ChaveAcesso, Cnpj, FaixaInutilizacao, Justificativa, NumeroNf, Serie, Uf};

    const PFX: &[u8] = include_bytes!("../../nfe-cert/tests/fixtures/teste-ecnpj-aes.pfx");

    fn certificado() -> CertificadoA1 {
        CertificadoA1::carregar(PFX, "1234").unwrap()
    }

    fn nfe_e_protocolo(c_stat: &str) -> (String, Protocolo) {
        let nfe = gerar_nfe(&dados_de_exemplo()).unwrap();
        let assinada = nfe.assinar(&certificado()).unwrap();
        let prot = prot_nfe(
            nfe.chave.as_str(),
            c_stat,
            "Autorizado o uso da NF-e",
            Some("135260000000001"),
        );
        let protocolo = ler_autorizacao(&em_soap(&ret_envi_protocolo(&prot)))
            .unwrap()
            .protocolo
            .unwrap();
        (assinada, protocolo)
    }

    #[test]
    fn preserva_bytes_da_nfe() {
        let (nfe, protocolo) = nfe_e_protocolo("100");
        let proc = montar_nfe_proc(&nfe, &protocolo).unwrap();
        let sem_declaracao = nfe.split_once("?>").unwrap().1;
        assert!(proc.contains(sem_declaracao));
        assert!(proc.contains(&protocolo.xml));
        assert!(proc.ends_with("</protNFe></nfeProc>"));
        verificar(&proc).unwrap();
    }

    #[test]
    fn aceita_protocolo_de_denegacao() {
        let (nfe, protocolo) = nfe_e_protocolo("302");
        assert!(
            montar_nfe_proc(&nfe, &protocolo)
                .unwrap()
                .contains("<cStat>302</cStat>")
        );
    }

    #[test]
    fn recusa_protocolo_de_rejeicao_ou_de_outra_chave() {
        let (nfe, protocolo) = nfe_e_protocolo("233");
        assert!(matches!(
            montar_nfe_proc(&nfe, &protocolo),
            Err(ErroProc::NaoAutorizado(233))
        ));
        let (nfe, mut protocolo) = nfe_e_protocolo("100");
        protocolo.chave = "0".repeat(44);
        assert!(matches!(
            montar_nfe_proc(&nfe, &protocolo),
            Err(ErroProc::ChaveDiferente { .. })
        ));
    }

    #[test]
    #[ignore = "requer xmllint no PATH"]
    fn procs_validam_no_xsd_oficial() {
        let v = Xmllint::padrao();
        let (nfe, protocolo) = nfe_e_protocolo("100");
        v.validar(&montar_nfe_proc(&nfe, &protocolo).unwrap(), Esquema::ProcNFe)
            .unwrap();

        let chave = ChaveAcesso::parse(&protocolo.chave).unwrap();
        let evento = gerar_evento_cancelamento(
            &PedidoCancelamento {
                ambiente: nfe_core::Ambiente::Homologacao,
                chave: chave.clone(),
                cnpj: Cnpj::parse("11222333000181").unwrap(),
                protocolo: "135260000000001".into(),
                justificativa: Justificativa::new("Nota emitida em teste de homologacao").unwrap(),
                data: DateTime::parse_from_rfc3339("2026-12-01T10:05:00-03:00").unwrap(),
                sequencia: 1,
            },
            &certificado(),
        )
        .unwrap();
        let ret = ler_evento(&ret_evento(
            chave.as_str(),
            "135",
            "Evento registrado",
            Some("135260000000002"),
        ))
        .unwrap();
        v.validar(
            &montar_proc_evento(&evento.xml, &ret.eventos[0]),
            Esquema::ProcEventoCancelamento,
        )
        .unwrap();

        let n = |v| NumeroNf::new(v).unwrap();
        let inut = gerar_inutilizacao(
            &PedidoInutilizacao {
                uf: Uf::Sp,
                ano: 2026,
                cnpj: Cnpj::parse("11222333000181").unwrap(),
                serie: Serie::new(1).unwrap(),
                faixa: FaixaInutilizacao::new(n(124), n(125)).unwrap(),
                justificativa: Justificativa::new("Numeracao pulada em teste de homologacao").unwrap(),
            },
            &certificado(),
        )
        .unwrap();
        let ret = ler_inutilizacao(&ret_inut("102", "Inutilizacao homologada", Some("135260000000003"))).unwrap();
        v.validar(&montar_proc_inutilizacao(&inut.xml, &ret), Esquema::ProcInutNFe)
            .unwrap();
    }
}
