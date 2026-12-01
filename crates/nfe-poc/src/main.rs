//! `nfe-poc`: prova de conceito da NF-e em homologação da SEFAZ-SP (spec 0001).

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Context;
use clap::{Parser, Subcommand};
use nfe_core::{ChaveAcesso, NumeroNf, Serie, gerar_cnf};
use nfe_poc::certificado::{Terminal, abrir};
use nfe_poc::config::Config;
use nfe_poc::emitir::emitir;
use nfe_poc::{Ambiente, Saida, operacoes};
use nfe_sefaz::ClienteSefaz;
use nfe_xml::Xmllint;
use nfe_xml::xsd::pasta_xsd_do_repositorio;

#[derive(Parser)]
#[command(
    name = "nfe-poc",
    version,
    about = "Prova de conceito da NF-e em homologação da SEFAZ-SP (sem valor fiscal)"
)]
struct Cli {
    /// Arquivo de configuração (modelo em exemplos/nfe-poc.exemplo.toml).
    #[arg(long, default_value = "nfe-poc.toml")]
    config: PathBuf,
    #[command(subcommand)]
    comando: Comando,
}

#[derive(Subcommand)]
enum Comando {
    /// Consulta o status do serviço de autorização.
    Status,
    /// Consulta a situação e o protocolo de uma NF-e pela chave.
    Consultar {
        #[arg(long)]
        chave: String,
    },
    /// Monta, assina, valida no XSD e envia uma NF-e (homologação).
    Emitir {
        /// Série (0–999).
        #[arg(long)]
        serie: u32,
        /// Número (1–999.999.999).
        #[arg(long)]
        numero: u64,
        /// Emite mesmo que a pasta de saída já tenha NF-e com a mesma série e número.
        #[arg(long)]
        forcar: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match executar(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erro: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn executar(cli: Cli) -> anyhow::Result<()> {
    let config = Config::ler(&cli.config)?;
    let agora = chrono::Local::now().fixed_offset();
    let certificado = abrir(
        &config.certificado.pfx,
        &config.emitente.cnpj,
        &Terminal,
        agora.to_utc(),
    )?;
    let raizes = config
        .certificado
        .raizes_extras
        .iter()
        .map(|p| std::fs::read(p).with_context(|| format!("não foi possível ler {}", p.display())))
        .collect::<anyhow::Result<Vec<_>>>()?;
    let sefaz = ClienteSefaz::novo(&certificado, &raizes)?;
    let validador = Xmllint::new(&config.xmllint, pasta_xsd_do_repositorio());
    let saida = Saida::new(&config.saida);
    let amb = Ambiente {
        sefaz: &sefaz,
        validador: &validador,
        saida: &saida,
        agora,
    };
    let mut out = std::io::stdout();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    rt.block_on(async {
        match cli.comando {
            Comando::Status => operacoes::status(&amb, &mut out).await.map(drop),
            Comando::Consultar { chave } => {
                let chave = ChaveAcesso::parse(&chave)?;
                operacoes::consultar(&amb, &chave, &mut out).await.map(drop)
            }
            Comando::Emitir { serie, numero, forcar } => {
                let numero = NumeroNf::new(numero)?;
                let dados = config.dados_nfe(Serie::new(serie)?, numero, gerar_cnf(numero), agora)?;
                emitir(&amb, &dados, &certificado, forcar, &mut out).await.map(drop)
            }
        }
    })
}
