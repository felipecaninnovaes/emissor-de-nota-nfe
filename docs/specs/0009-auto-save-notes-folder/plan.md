# 0009 — Plano técnico

- **Spec:** [spec.md](spec.md)
- **Status:** aprovado

## Decisões do usuário (2026-12-10)
- **Pasta padrão fora do Windows:**
  - Windows: `%USERPROFILE%\Documents\NF-e`.
  - Outros sistemas: `$HOME/Documents/NF-e`, sem XDG e sem dependência nova.
  - O padrão não é gravado no banco. Assim, um banco copiado de outra máquina passa a usar a pasta da máquina local.
- **Uma rotina para todos os gatilhos:** depois da emissão, do cancelamento e da carta de correção, a gravação completa tudo o que falta da nota. É a mesma rotina do "Gravar as que faltam". A única diferença é que o cancelamento troca o DANFE.
  - Isso vai além do texto do R4c: a carta também grava o que tinha ficado faltando antes.
  - Se a gravação da autorização falhou, a carta ou o cancelamento seguintes completam a pasta.

## Respostas às questões em aberto da spec
- **Formato da pasta como contrato.** → [ADR 0012](../../adr/0012-notes-folder-layout.md). Ela registra o caminho, a subpasta `Homologação\`, o `AAAA-MM` tirado do AAMM da chave, os nomes de arquivo da exportação, o que nunca é sobrescrito e a chave `pasta_notas` em `configuracao`.
- **Código de `arquivo.rs` do NFS-e.** É adaptado, não copiado.
  - No NFS-e, o `gravar` sobrescreve pelo `rename` (o teste `grava_sem_deixar_temporario` confirma), e o R6 proíbe isso aqui.
  - O código fica no próprio app, que é o único a usá-lo (a CLI não muda), em `crates/app/src/pasta_notas.rs`.
  - Fica fora da regra de cópias da [ADR 0004](../../adr/0004-repositorio-separado-com-crates-copiados.md), que vale só para `nfe-cert`, `c14n.rs`, `assinatura.rs` e `escrita.rs`.
- **Pasta Documentos fora do Windows.** A regra é a de "Decisões do usuário": `$HOME/Documents/NF-e`, sem XDG.

## Abordagem

### 1. Peças pequenas fora do app (R2, R9)
- `nfe-core/src/chave.rs`: `ChaveAcesso::ano_mes() -> (i32, u32)`, lido das posições 2 a 6, com o ano em `2000 + AA`. Hoje não há acessor para isso; o `parse` garante dígitos nessas posições.
- `nfe-db/src/lib.rs`: `Banco::remover_configuracao(chave)`, usado pelo "Voltar ao padrão". Recusa a chave `cofre`, como `definir_configuracao` (`lib.rs:119`).
- Não há migração. A raiz fica em `configuracao` (`0001_inicial.sql:4`), na chave `pasta_notas`.

### 2. `crates/app/src/pasta_notas.rs`: regras puras e gravação no disco (R1, R2, R5, R6)
- `nome_seguro(texto)`, adaptado de `nfse-emissor/src/arquivo.rs:11` do NFS-e. Troca `<>:"/\|?*` e caracteres de controle por espaço, junta espaços repetidos e tira ponto e espaço do fim.
- `nome_pasta_emitente(razao, cnpj)` monta `"<razão> - <CNPJ>"` com até 80 caracteres. Só a razão social é cortada, e o pedaço que sobra não termina em ponto nem espaço.
- `pasta_mes(raiz, ambiente, razao, cnpj, (ano, mes))` monta `<raiz>\[Homologação\]<nome>\<AAAA-MM>`.
- `pasta_padrao_de(userprofile, home)` é a função pura, testável. `pasta_padrao()` lê as variáveis de ambiente.
- `gravar_atomico(caminho, bytes)`:
  - cria as pastas que faltam;
  - grava num temporário único, `<nome>.<pid>-<contador>.gravando`, para que duas gravações simultâneas nunca escrevam no mesmo arquivo;
  - faz `sync_all` e depois `rename`;
  - se der erro, apaga o temporário.
- `gravar_xml(caminho, bytes) -> Gravacao { Gravado | JaExistia | Conflito }`:
  - arquivo existente com o mesmo conteúdo → `JaExistia`;
  - arquivo existente com conteúdo diferente → `Conflito`, e nada é escrito;
  - arquivo ausente → `gravar_atomico`.
- `gravar_danfe(caminho, gerar, substituir)` só gera o DANFE, que custa CPU, quando ele vai ser gravado. Sem `substituir`, mantém o arquivo que já existe.

### 3. `servicos/exportar.rs`: separar a montagem (R3, R11)
- `documentos_xml(banco, nota)` e `danfe(nota, proc, fontes)` saem de `exportar_com` (`exportar.rs:56-114`), com os mesmos nomes de arquivo (`:62`, `:77`, `:99`).
- A exportação continua igual:
  - a pasta é escolhida pela pessoa;
  - grava com `create_new`;
  - recusa se o arquivo já existe.

### 4. `servicos/arquivamento.rs` (novo): raiz, gravação de uma nota e avisos (R1, R3, R7, R9, R13)
- `pasta_raiz(banco)` devolve o valor configurado ou o `pasta_padrao()`. `obter(estado)` devolve `{ atual, padrao }`.
- `definir(estado, caminho)` e `voltar_ao_padrao(estado)` auditam `pasta_notas_alterada` com a raiz antiga e a nova. O caminho precisa ser absoluto e UTF-8, e só chega pelo seletor do Rust.
- `gravar_nota(banco, fontes, empresa, nota, substituir_danfe) -> Option<String>`:
  - Só age em nota autorizada, denegada ou cancelada.
  - Os arquivos são os do R3.
  - A pasta usa a razão social atual e o `ano_mes` da chave.
  - Não para no primeiro erro: os demais arquivos são gravados mesmo assim (CA10).
  - O aviso devolvido junta o motivo e o caminho.
- Registro (R13), nunca com XML nem dados do destinatário:
  - conflito ou falha → auditoria `nfe_gravacao_na_pasta_falhou` (ambiente, série, número, chave e motivo) e `tracing::warn!`;
  - sucesso → só `tracing::info!`, com os mesmos campos.
- Se a própria auditoria falhar, vira `warn!` e não derruba o desfecho (R7).
- **Fontes injetáveis.** `Estado.fontes_danfe: fn() -> Result<Fontes, ErroFonte>`, com padrão `Fontes::do_sistema`. Os testes trocam com `Estado::com_fontes`. Para a raiz, basta gravar `pasta_notas` no banco.
- **Cofre durante a gravação.** A guarda RAII `GravacaoEmAndamento` é um contador em `estado.rs`, ao lado de `em_andamento` (`:37`).
  - `operacao_em_andamento()` (`:62`) passa a olhar também esse contador, e o `cofre::bloquear` recusa no meio de uma gravação.
  - A guarda não ocupa o emitente.

### 5. Gravação automática nos serviços (R4, R7)
- `ComAviso<T> { #[serde(flatten)] valor: T, aviso_pasta: Option<String> }`, com `Deref<Target = T>`. O JSON fica com os campos de hoje mais `avisoPasta`.
- Passam a devolver `ComAviso`:
  - `notas::confirmar[_em]` e `notas::reenviar[_em]`, pelo `enviar_e_registrar` (`servicos/notas.rs:211`);
  - `notas::consultar` (`:472`);
  - `cancelamento::cancelar[_em]` e `cancelamento::consultar` (`cancelamento.rs:139`, `:240`);
  - `carta_correcao::enviar[_em]` e `carta_correcao::consultar` (`carta_correcao.rs:96`, `:186`).
- A gravação só acontece depois do `registrar_desfecho*`, e só quando o resultado é:
  - nota autorizada ou denegada;
  - cancelamento ou carta com situação `Registrado`.
- A sequência é:
  1. marca `GravacaoEmAndamento`;
  2. `drop` da `EmAndamento`, que libera o emitente;
  3. `gravar_nota`, com `substituir_danfe` só quando o cancelamento foi registrado.
- O trabalho já roda em `em_thread_bloqueante` (`comandos.rs:35`), fora do executor assíncrono.

### 6. "Gravar as que faltam" (R8, R13)
- `arquivamento::gravar_as_que_faltam(estado, empresa_id) -> Resumo { gravadas, completas, puladas, falhas }`:
  1. junta `banco.notas(empresa, Homologacao)` e `banco.notas(empresa, Producao)`;
  2. filtra as autorizadas, denegadas e canceladas, pela situação derivada do `SELECT_NOTA`;
  3. pula a nota com `cancelamento_pendente` (`cancelamentos.rs:324`);
  4. chama `gravar_nota(.., false)`.
- Uma nota é `completa` quando todos os arquivos já existiam.
- Usa `GravacaoEmAndamento`, não `EmAndamento`.
- Audita `notas_gravadas_na_pasta` com o resumo.

### 7. Abrir pastas e comandos (R9, R10)
- `pasta_do_emitente(estado, empresa_id, ambiente)` e `pasta_da_nota(estado, empresa_id, nota_id)` devolvem o caminho, ou erro se a pasta não existe. Não criam nada.
- `abrir_no_sistema(caminho)`, adaptado de `crates/app/src/comandos/comum.rs:76` do NFS-e:
  - chama `explorer`, `open` ou `xdg-open` por `std::process::Command`;
  - passa o caminho como argumento em vetor, sem shell;
  - sem plugin novo.
- Comandos novos em `comandos.rs`, registrados em `main.rs`:
  - `obter_pasta_notas`;
  - `escolher_pasta_notas`, com `pick_folder` no Rust, como em `comandos.rs:456`;
  - `voltar_pasta_notas_padrao`;
  - `abrir_pasta_notas`;
  - `abrir_pasta_emitente`;
  - `abrir_pasta_nota`;
  - `gravar_notas_que_faltam`.
- A interface nunca manda caminho.

### 8. Interface (R9, R10, R12)
- **Tela "Configurações"**, nova (`data-tela="configuracoes"`, com o módulo `ui/js/configuracoes.js`):
  - mostra a pasta atual (marcando quando é a padrão);
  - botões "Escolher pasta…", "Voltar ao padrão" e "Abrir";
  - avisa que a troca vale só para as próximas gravações e que a pasta guarda documentos fiscais em claro, fora do banco cifrado.
- **Tela Notas:** "Abrir pasta", que abre a do emitente no ambiente filtrado, e "Gravar as que faltam na pasta", que mostra o resumo e fica desabilitado enquanto roda.
- **Detalhe da nota:** "Abrir pasta" para nota autorizada, denegada ou cancelada.
- **Avisos:** o `avisoPasta` aparece em toast nos desfechos de `emitir.js` e `notas.js`.
- **Diálogo "Ativar Produção":** novo texto de backup (`index.html:321-322`).

### 9. Documentação (R14)
- `docs/architecture.md`.
- `CHANGELOG.md` (`[Unreleased]`).
- `docs/roteiro-app-producao-sp.md`.
- `docs/specs/README.md`.

## Alternativas descartadas
| Alternativa | Por que não |
|---|---|
| Copiar o `arquivo::gravar` do NFS-e como está | Ele sobrescreve pelo `rename`, e o R6 proíbe sobrescrever XML. |
| Crate novo para a pasta das notas | Só o app usa; a CLI segue em `saida/`. Um módulo do app basta. |
| `dirs::document_dir` (pasta conhecida do Windows e XDG no Linux) | Seria uma dependência nova, e o usuário preferiu a regra simples, consistente com o NFS-e no Windows. |
| Gravar só o arquivo do evento na carta e no cancelamento | São duas rotinas para manter. O usuário escolheu completar o que falta. |
| `tauri-plugin-opener` para abrir pastas | Seria uma dependência e uma permissão novas. O `std::process::Command` com argumento em vetor já é o padrão do NFS-e. |
| Estado novo no banco ("gravada na pasta") | A spec proíbe (R7). A situação é conferida no disco. |
| Gravar segurando a `EmAndamento` | Prenderia o emitente durante a geração do DANFE. A `GravacaoEmAndamento` protege o cofre sem ocupar o emitente. |

## Contratos alterados
- **Pasta das notas:** contrato novo com quem lê a pasta (contadores, ERPs). → ADR 0012.
- **`nfe-core`:** `ChaveAcesso::ano_mes`.
- **`nfe-db`:** `Banco::remover_configuracao` e a chave `pasta_notas` em `configuracao`, sem migração.
- **App:**
  - sete comandos IPC novos;
  - `confirmar_emissao`, `reenviar_nota`, `consultar_nota`, `cancelar_nota`, `consultar_cancelamento`, `enviar_carta_correcao` e `consultar_carta_correcao` devolvem o mesmo JSON mais `avisoPasta`;
  - ações de auditoria novas: `nfe_gravacao_na_pasta_falhou`, `notas_gravadas_na_pasta` e `pasta_notas_alterada`.
- **Sem mudança:** XMLs da NF-e, exportação manual, CLI, migrações, `nfe-cert`, `c14n.rs`, `assinatura.rs` e `escrita.rs`.

## Estratégia de teste
| R / CA | Tipo | Onde |
|---|---|---|
| R2 (AAMM) | unitário | `nfe-core` `chave::tests` |
| R9 (voltar ao padrão, banco) | integração | `nfe-db/tests` |
| R1, R2, R5, R6 / CA1, CA2, CA3, CA9, CA10 | unitário com pasta temporária | `emissor_nfe::pasta_notas::tests` |
| R11 / CA16 | integração | `app/tests/exportar.rs` |
| R1, R7, R9 / CA1, CA11, CA14 | integração | `app/tests/pasta_notas.rs` |
| R4a / CA4, CA5, CA6 | integração com `SefazSimulada` | `app/tests/pasta_notas.rs` |
| R4b, R4c / CA7, CA8 | integração com `SefazSimulada` | `app/tests/pasta_notas.rs` |
| R8 / CA12, CA13 | integração | `app/tests/pasta_notas.rs` |
| R10 / CA15 | integração (cálculo do caminho, sem abrir) | `app/tests/pasta_notas.rs` |
| R13 / CA17 | integração com log | `app/tests/fluxo_pasta_notas.rs` (processo próprio) |
| R9, R10, R12 (interface) | manual | conferência em homologação |

Os testes com DANFE real são pulados quando faltam as fontes do sistema, como em `tests/exportar.rs:51`. Os outros injetam fontes que falham.

## Riscos e mitigação
- **DANFE aberto no leitor de PDF.** No Windows, o `rename` falha. Isso vira um aviso dizendo para fechar o arquivo, apagá-lo e gravar de novo.
- **Retorno de sete serviços alterado.** O `Deref` e o `flatten` preservam o JSON e a maior parte dos testes.
- **Raiz numa unidade de rede fora do ar.** A gravação falha com aviso (R7), e o "Gravar as que faltam" resolve depois.

## Rollback
Reverter os commits. Não há migração; a chave `pasta_notas` fica inofensiva no banco. Os arquivos já gravados ficam na pasta.

## Decisões que viram ADR
- → [ADR 0012](../../adr/0012-notes-folder-layout.md): caminho, nomes dos arquivos, regras de não sobrescrever e local da raiz.
