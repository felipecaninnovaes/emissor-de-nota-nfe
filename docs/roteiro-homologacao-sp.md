# Roteiro manual — homologação da SEFAZ-SP (spec 0001, R15 / CA15)

Executado **pela pessoa responsável**, com o e-CNPJ A1 e a empresa de teste cadastrada na homologação da SEFAZ-SP. O agente não executa este roteiro: só o prepara. Nada aqui tem valor fiscal (`tpAmb=2`).

## Antes de começar
1. **xmllint** no `PATH` (`xmllint --version`). No Windows: `choco install xsltproc` ou o libxml2 do MSYS2.
2. **Configuração:** copie `exemplos/nfe-poc.exemplo.toml` para `nfe-poc.toml` na raiz do repositório (ignorado pelo git) e preencha com os dados da empresa de teste: caminho do `.pfx`, CNPJ, IE, endereço e código IBGE do município, destinatário e item.
3. **Cadeia ICP-Brasil:** em 2026-12-01 o servidor `homologacao.nfe.fazenda.sp.gov.br` apresentou um certificado em que o Windows não confia (ERR_CERT_AUTHORITY_INVALID no navegador). Se o passo 1 falhar com erro de TLS, baixe do site do ITI as cadeias da AC Raiz ICP-Brasil (v5/v10) e as intermediárias da AC do servidor, em PEM, e liste os arquivos em `certificado.raizes_extras`.
4. **IBS/CBS:** confirme com a contabilidade `ibs_cbs` (CST, `cClassTrib` e alíquotas). O padrão é o do ano-teste 2026 (CBS 0,9%, IBS estadual 0,1%).
5. **CSRT:** se a SEFAZ rejeitar por falta de CSRT/`hashCSRT`, obtenha o CSRT da UF e preencha `responsavel_tecnico.id_csrt` e `csrt`.
6. Escolha uma **série** de teste (ex.: 1) e um **número** livre (ex.: o próximo da série em homologação).

Compile uma vez:
```powershell
cargo build -p nfe-poc --release
```
O executável fica em `target\release\nfe-poc.exe`. Cada comando pede a senha do certificado no terminal (sem eco), menos o `danfe`. Os XML vão para a pasta `saida`.

## Passos

| # | Comando | Esperado |
|---|---|---|
| 1 | `nfe-poc status` | cStat **107** (serviço em operação) |
| 2 | `nfe-poc emitir --serie 1 --numero N` | Lote 104 e NF-e cStat **100**; `saida/<chave>-procNFe.xml` gravado; anote a chave e o protocolo |
| 3 | `nfe-poc consultar --chave <chave>` | cStat **100** e o mesmo protocolo |
| 4 | `nfe-poc danfe --chave <chave>` | `saida/<chave>.danfe.pdf`; confira a chave em grupos de 4, o código de barras (leia com um leitor ou app) e a marca "SEM VALOR FISCAL" |
| 5 | `nfe-poc cancelar --chave <chave> --justificativa "Teste de cancelamento em homologacao"` | cStat **135**; `saida/<chave>-110111-01-procEvento.xml` gravado |
| 6 | `nfe-poc inutilizar --serie 1 --inicio <N+1> --fim <N+2> --justificativa "Teste de inutilizacao em homologacao"` (troque `<N+1>` e `<N+2>` pelos números, ex.: 2 e 3) | Em SP, cStat **998** (serviço desativado): o Ajuste SINIEF 40/2026 dispensou a inutilização em AC, BA e SP. Fora dessas UFs seria 102 com `saida/inut-1-<N+1>-<N+2>.xml` gravado |

Regras durante o roteiro:
- Não repita comandos em sequência rápida: a SEFAZ bloqueia por consumo indevido (cStat 656) por cerca de 1 hora.
- Se o `emitir` disser que a situação é incerta, **não emita de novo**: rode o passo 3.
- Rejeição (cStat 2xx/3xx/4xx/5xx/7xx/8xx) não consome o número: corrija a configuração e rode o `emitir` de novo com `--forcar`. Duas exceções, em que o número **não** volta a ser usado:
  - **539** (duplicidade com outra chave): o número já tem uma NF-e; a CLI consulta a chave informada pela SEFAZ e manda usar o próximo número.
  - **Denegação** (110, 301, 302, 303): o número foi consumido; o `procNFe` da denegada fica gravado e não há DANFE nem cancelamento.

## Registro da execução

Preencha depois de executar. Anote os cStat de rejeição que aparecerem: eles viram mensagens em `crates/nfe-poc/src/mensagens.rs` (R16).

| # | Data/hora | cStat | xMotivo | Protocolo | Observações |
|---|---|---|---|---|---|
| 1 | 2026-12-01 | 107 | Serviço em Operação | — | tMed 1 s |
| 2 | 2026-12-01 | 696 | Operação com não contribuinte deve indicar operação com consumidor final | — | 1ª tentativa: o exemplo de config tinha `consumidor_final = false` com `ind_ie_dest = 9`; corrigido no código (recusa antes do envio) e no exemplo |
| 2 | 2026-12-01 | 100 | Autorizado o uso da NF-e | 135260011113142 | lote 104; série 1, número 1; `procNFe` gravado |
| 3 | 2026-12-01 | 100 | Autorizado o uso da NF-e | 135260011113142 | mesmo protocolo |
| 4 | 2026-12-01 | — | — | — | PDF gerado e conferido pela pessoa responsável: chave em grupos de 4, código de barras lido, marca "SEM VALOR FISCAL" |
| 5 | 2026-12-01 | 135 | Evento registrado e vinculado a NF-e | 135260011113264 | lote de evento 128; `procEvento` gravado |
| 6 | 2026-12-01 | 998 | Rejeição: Serviço Desativado | — | faixa 2–4; inutilização desativada em SP (Ajuste SINIEF 40/2026) |
