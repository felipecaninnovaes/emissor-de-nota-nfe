# 0009 — Tarefas

Cada tarefa é um commit, deixa `just check` verde ao terminar e tem um teste que a prova.

- [x] **T0** — plano, tarefas e ADR 0012
  - Requisitos: —
  - Arquivos: `docs/specs/0009-auto-save-notes-folder/{plan,tasks}.md`, `docs/adr/0012-notes-folder-layout.md`, `docs/adr/README.md`
  - Teste: —
  - Verificar: `just check`

- [x] **T1** — `ChaveAcesso::ano_mes` e `Banco::remover_configuracao`
  - Requisitos: R2, R9
  - Arquivos: `crates/nfe-core/src/chave.rs`, `crates/nfe-db/src/lib.rs`
  - Teste:
    - `chave::tests::ano_mes` (o ano sai como 2000 + AA);
    - `testes::remover_configuracao` (no `lib.rs` do `nfe-db`): apaga a chave, aceita uma chave ausente e recusa `cofre`.
  - Verificar: `just test -p nfe-core chave`, `just test -p nfe-db configuracao`

- [x] **T2** — módulo `pasta_notas` (nomes, pasta padrão, gravação atômica e conflito)
  - Requisitos: R1, R2, R5, R6
  - Arquivos: `crates/app/src/{pasta_notas,lib}.rs`
  - Teste:
    - CA1: `pasta_padrao_de`, com `USERPROFILE` ou `HOME`;
    - CA2: o nome de "ACME Ind. / Com.: Ltda.", e a pasta `Homologação\` só em homologação;
    - CA3: 100 caracteres terminando em ponto;
    - CA9: um `rename` sobre uma pasta falha sem deixar temporário;
    - CA10: XML igual → `JaExistia`; XML diferente → `Conflito`, com o arquivo intacto;
    - o DANFE só é substituído com `substituir`;
    - um temporário `.gravando` de outra gravação não é tocado.
  - Verificar: `just test -p emissor-nfe pasta_notas`

- [x] **T3** — separar a montagem dos arquivos da exportação
  - Requisitos: R3, R11
  - Arquivos: `crates/app/src/servicos/exportar.rs`, `crates/app/tests/exportar.rs`
  - Teste:
    - `tests/exportar.rs` passa sem mudança;
    - CA16: `exportar_para_a_pasta_das_notas_recusa` (os arquivos já existem e nada é sobrescrito).
  - Verificar: `just test -p emissor-nfe --test exportar`

- [x] **T4** — serviço `arquivamento`: raiz, troca da raiz e gravação de uma nota
  - Requisitos: R1, R3, R7, R9, R13
  - Arquivos: `crates/app/src/{estado,lib}.rs` (`fontes_danfe`, `Estado::com_fontes`, `GravacaoEmAndamento`), `crates/app/src/servicos/{arquivamento,mod,cofre}.rs`, `crates/app/tests/pasta_notas.rs`
  - Teste:
    - CA1: banco sem `pasta_notas` → pasta padrão; troca e "Voltar ao padrão" auditadas em `pasta_notas_alterada`;
    - CA11, no serviço: a raiz é um arquivo, então a gravação dá aviso com motivo e caminho e grava `nfe_gravacao_na_pasta_falhou`;
    - R3: autorizada, denegada e cancelada geram os arquivos certos;
    - o cofre não bloqueia enquanto há `GravacaoEmAndamento`.
  - Verificar: `just test -p emissor-nfe --test pasta_notas`

- [x] **T5** — `ComAviso` e gravação automática na emissão, no reenvio e na consulta
  - Requisitos: R4a, R7
  - Arquivos: `crates/app/src/servicos/notas.rs`, `crates/app/src/comandos.rs`, testes afetados em `crates/app/tests/`
  - Teste, em `tests/pasta_notas.rs` com a `SefazSimulada`:
    - CA4: confirmar, corrigir e reenviar, e consultar a incerta; `procNFe` igual byte a byte e DANFE sem "CANCELADA";
    - CA5;
    - CA6;
    - CA11: a nota fica autorizada e o retorno traz `aviso_pasta`;
    - CA14.
  - Verificar: `just test -p emissor-nfe`

- [x] **T6** — gravação automática no cancelamento e na carta de correção
  - Requisitos: R4b, R4c, R7
  - Arquivos: `crates/app/src/servicos/{cancelamento,carta_correcao}.rs`, `crates/app/src/comandos.rs`, `crates/app/tests/pasta_notas.rs`
  - Teste:
    - CA7, no envio e na consulta: `110111-01` gravado, o DANFE passa a ter "CANCELADA" e o `procNFe` não muda;
    - CA8: `110110-02` gravado e o DANFE não muda; evento rejeitado ou incerto não grava nada;
    - CA11 no cancelamento e na carta.
  - Verificar: `just test -p emissor-nfe`

- [x] **T7** — "Gravar as que faltam"
  - Requisitos: R8, R13
  - Arquivos: `crates/app/src/servicos/arquivamento.rs`, `crates/app/src/{comandos,main}.rs`, `crates/app/tests/pasta_notas.rs`
  - Teste:
    - CA12, nos dois ambientes: na segunda execução, todas aparecem como "já completas" e nada é reescrito;
    - CA13;
    - a auditoria `notas_gravadas_na_pasta` traz o resumo.
  - Verificar: `just test -p emissor-nfe --test pasta_notas`

- [x] **T8** — abrir pastas e comandos da pasta raiz
  - Requisitos: R9, R10
  - Arquivos: `crates/app/src/servicos/arquivamento.rs`, `crates/app/src/{comandos,main}.rs`, `crates/app/tests/pasta_notas.rs`
  - Teste:
    - CA15: `pasta_da_nota` de uma nota de homologação aponta para `Homologação\…\AAAA-MM`;
    - uma pasta inexistente dá erro e não é criada;
    - `pasta_do_emitente` por ambiente.
  - Verificar: `just test -p emissor-nfe --test pasta_notas`

- [x] **T9** — interface: Configurações, botões, avisos e texto do "Ativar Produção"
  - Requisitos: R9, R10, R12
  - Arquivos: `crates/app/ui/index.html`, `crates/app/ui/app.js`, `crates/app/ui/js/{configuracoes,notas,emitir}.js`, `crates/app/ui/estilo.css`
  - Teste: as regras ficam nos testes de serviço; a conferência visual é manual, pela pessoa, em homologação.
  - Verificar: `just check` e `node --check` nos módulos JS

- [x] **T10** — auditoria e log dos fluxos
  - Requisitos: R13
  - Arquivos: `crates/app/tests/fluxo_pasta_notas.rs` (processo próprio, porque `registro::iniciar` é global)
  - Teste (CA17): nos fluxos de CA11, CA12 e CA14, a auditoria e o log citam série, número, chave, ambiente e motivo, e não contêm `<`, nem o nome ou o documento do destinatário.
  - Verificar: `just test -p emissor-nfe --test fluxo_pasta_notas`

- [x] **T11** — documentação
  - Requisitos: R14
  - Arquivos: `docs/architecture.md`, `CHANGELOG.md` (`[Unreleased]`), `docs/roteiro-app-producao-sp.md`, `docs/specs/README.md`
  - Teste: —
  - Verificar: `just check`

## Conferência manual (pessoa responsável, em homologação)
1. Emitir uma nota e ver os arquivos em `Documentos\NF-e\Homologação\<RAZÃO - CNPJ>\<AAAA-MM>\`.
2. Registrar uma carta de correção e um cancelamento; o DANFE passa a ter a marca "CANCELADA".
3. Trocar a pasta raiz em Configurações, emitir outra nota e conferir que ela vai para a pasta nova.
4. "Gravar as que faltam na pasta" e conferir o resumo.
5. "Abrir pasta" na tela Notas e no detalhe.

## Notas de desvio
<!-- T#: o que mudou em relação ao plano e por quê -->
- T3: a montagem saiu como `documentos_da_nota` (os XMLs) e `DocumentosNota::danfe`, que só é chamado quando o DANFE vai ser gravado. O teste do CA16 foi para a T5, porque só existe pasta das notas depois da gravação automática.
- T5: o CA16 entrou em `tests/pasta_notas.rs`. Os testes de fluxo, que criam o estado à mão, passaram a chamar `comum::usar_pasta_temporaria`, para nenhum teste gravar na pasta Documentos de quem os roda. O `emite_com_990_linhas` desliga as fontes: o limite de 60 s é da montagem, da assinatura e do envio, e o DANFE de dezenas de folhas, gerado depois do desfecho, ficaria dentro da medida em modo de depuração.
- T9: o `estilo.css` não precisou mudar (a tela usa as classes que já existem); o aviso da pasta ficou numa função `avisarPasta` em `util.js`, usada por `emitir.js` e `notas.js`.
- T10: o fluxo emite notas denegadas, para não depender das fontes do sistema. A raiz temporária dos testes e a raiz num arquivo vão direto ao banco, então só as duas trocas pelo serviço aparecem como `pasta_notas_alterada`.
