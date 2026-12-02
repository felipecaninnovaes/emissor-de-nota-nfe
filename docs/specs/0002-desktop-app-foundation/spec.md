# 0002 — Esqueleto do app desktop: cofre, empresas, certificados e status da SEFAZ

- **Status:** implementada <!-- rascunho | aprovada | implementada | abandonada -->
- **Autor:** Felipe CN
- **Data:** 2026-12-01
- **ADRs relacionados:** [0003](../../adr/0003-licenca-idioma-e-merge.md), [0004](../../adr/0004-repositorio-separado-com-crates-copiados.md). A criar: ADR da cópia do banco, do cofre e do app do Emissor de NFS-e; ADR das ACs raiz ICP-Brasil embutidas.

## Contexto e problema
A Fase 0 ([spec 0001](../0001-nfe-proof-of-concept/spec.md)) provou na homologação da SEFAZ-SP, por uma CLI, que o certificado A1, o mTLS, a assinatura, o leiaute e o SOAP funcionam. Quem vai emitir (o dono de uma pequena empresa ou o escritório de contabilidade que atende várias) não usa CLI.

A CLI também deixa a desejar em outros pontos:
- a senha do `.pfx` é digitada a cada comando;
- os dados da empresa ficam num `.toml` em claro;
- não há histórico de certificados.

Antes da emissão no app, a Fase 1 ([análise de requisitos](../../analise-de-requisitos.md) §9) precisa da base que todas as próximas fatias usam: o app desktop, o banco cifrado, as empresas e os certificados. Esta base vem do Emissor de NFS-e, que já está em Produção.

## Objetivos
- Ter o app desktop (Tauri 2) do Emissor de NF-e aberto atrás de uma senha mestra, com o banco inteiro cifrado.
- Cadastrar várias empresas emitentes e os certificados A1 delas, sem nenhum segredo em claro no disco.
- Provar, de dentro do app, a conexão com a SEFAZ-SP em homologação (status do serviço, cStat 107).

## Fora de escopo
- **Fluxo fiscal:** emissão, cancelamento, carta de correção, DANFE, destinatários, produtos, perfis de tributação, naturezas de operação e numeração/séries.
- **Ambiente:** Produção. Nenhum endereço de Produção no código; `tpAmb` é sempre 2.
- **UFs:** emitente fora de SP e outros autorizadores (SVRS, SVAN, SVC). A tabela de autorizador por UF existe, mas só com SP.
- **Distribuição:** instaladores (MSI/DMG/AppImage), atualização automática e testes manuais em Linux/macOS.
- **Infraestrutura copiável depois:** backup local e na nuvem, exportação de empresas (`.nfemp`), e-mail/SMTP.
- **Trocas de segredo:** troca da senha mestra e recuperação de senha esquecida. A senha mestra não tem recuperação, como no NFS-e.
- **Design:** um design system novo. O visual é o do NFS-e, com o vocabulário da NF-e.

## Requisitos
| ID | Requisito | Prioridade |
|---|---|---|
| R1 | Novo crate `nfe-db` com o banco SQLite/SQLCipher (`sqlx`, WAL, `synchronous = FULL`, migrações numeradas, transação `BEGIN IMMEDIATE`) e o cofre (Argon2id + AES-256-GCM, senha mestra de no mínimo 10 caracteres e não previsível), copiados de `nfse-db` (`abertura.rs`, `cofre.rs`) sem mudar comportamento (ADR 0004). | obrigatório |
| R2 | Novo crate `app` (Tauri 2) com a interface em HTML/CSS/JS sem bundler, CSP `default-src 'self'` e fontes IBM Plex. Estrutura, CSS e componentes vêm do app do NFS-e, com o vocabulário da NF-e (Emitente/Destinatário, SEFAZ). | obrigatório |
| R3 | Primeira abertura: o app pede a criação da senha mestra (com confirmação) e cria `emissor-nfe.cofre` e `emissor-nfe.db` na pasta de dados do app. Nas aberturas seguintes, pede a senha e abre o banco. Senha errada mostra mensagem e não apaga nem recria nada. | obrigatório |
| R4 | Botão "Bloquear": descarta a chave da memória, fecha o banco e volta à tela de senha. Todo comando que lê ou grava dados exige o cofre aberto. | obrigatório |
| R5 | Cadastro de empresas emitentes (várias), com:<br>- CNPJ, numérico ou alfanumérico (NT 2025.001);<br>- razão social e nome fantasia;<br>- endereço com código IBGE do município e CEP;<br>- telefone e e-mail;<br>- IE e CRT (1 Simples Nacional, 2 Simples com excesso de sublimite, 3 Regime Normal, 4 MEI);<br>- UF, que nesta fatia só aceita SP;<br>- ambiente, que nesta fatia só aceita homologação.<br>Listar, criar, editar e desativar (nunca apagar). | obrigatório |
| R6 | Consulta de CNPJ (BrasilAPI) e de CEP (ViaCEP) para preencher o cadastro, copiadas do NFS-e (`cnpj.rs`, `cep.rs`). Só o CNPJ ou o CEP saem da máquina, por ação explícita do usuário. | obrigatório |
| R7 | Importação do certificado A1 (`.pfx`) por empresa:<br>- o caminho vem do diálogo do sistema, nunca da interface;<br>- confere a senha, o CNPJ (mesma raiz da empresa), o uso para autenticação de cliente e a validade;<br>- guarda o `.pfx` e a senha cifrados com AES-256-GCM, com contexto por registro;<br>- mantém o histórico, com um certificado ativo por empresa. | obrigatório |
| R8 | Alerta de vencimento: a empresa cujo certificado ativo vence em 30 dias ou menos aparece com aviso na lista e no detalhe. Certificado vencido não pode ser importado nem ativado. | obrigatório |
| R9 | O app embute as ACs raiz ICP-Brasil vigentes (públicas, do ITI) e as usa só para validar o certificado do **servidor** da SEFAZ, além do repositório do sistema. A origem e o SHA-256 de cada arquivo ficam registrados no repositório. | obrigatório |
| R10 | Ação "Status da SEFAZ" por empresa: usa o certificado ativo e o `nfe-sefaz` da Fase 0 (`NFeStatusServico4`, homologação SP) e mostra `cStat`, `xMotivo` e o tempo médio. Sem certificado ativo, a ação fica indisponível e diz por quê. | obrigatório |
| R11 | Auditoria: tabela `auditoria`, como no NFS-e, registrando abrir e bloquear o cofre, senha errada, criar/editar/desativar empresa, importar/ativar certificado e consultar status. Nunca grava senha, `.pfx` nem XML completo. | obrigatório |
| R12 | Nenhum segredo em claro no disco nem em log. Senha mestra, senha do `.pfx` e chave do cofre só ficam em memória, com `Zeroizing` onde o código copiado já usa. | obrigatório |
| R13 | `just check` passa no Windows, e o CI compila o workspace com o app também no Linux (job `xml`, via devbox). Testes do `nfe-db` e dos comandos sem depender da janela. | obrigatório |
| R14 | Roteiro manual em `docs/` (criar cofre → cadastrar empresa → importar `.pfx` → status 107 → bloquear → reabrir com senha errada e certa), executado pelo usuário no Windows e registrado. | obrigatório |

## Critérios de aceite
Cada critério vira pelo menos um teste (CA14 é manual).

- **CA1 (R1, R3)** — Dada uma pasta de dados vazia, quando o cofre é criado com uma senha válida, então `emissor-nfe.db` e `emissor-nfe.cofre` existem, e o `.db` não abre sem a chave (SQLCipher recusa).
- **CA2 (R1, R3)** — Dado um cofre existente, quando se tenta abrir com a senha errada, então o erro é "senha mestra incorreta" e os dois arquivos ficam intactos (mesmo SHA-256 de antes).
- **CA3 (R1)** — Dada uma senha com menos de 10 caracteres, ou previsível (ex.: `1234567890`), quando se cria o cofre, então a criação é recusada com mensagem.
- **CA4 (R4)** — Dado o cofre aberto, quando "Bloquear" é acionado, então os comandos de dados devolvem "cofre bloqueado" até a senha ser informada de novo.
- **CA5 (R5)** — Dada uma empresa com CNPJ alfanumérico válido, UF SP e CRT 1, quando é salva, então aparece na lista. Com CNPJ de DV errado, UF diferente de SP, CRT fora de 1–4, IE ou código IBGE em formato inválido, o salvamento é recusado com a mensagem do campo.
- **CA6 (R5)** — Dada uma empresa salva, quando ela é desativada, então some da lista de ativas, continua no banco e pode ser reativada. Não existe comando de apagar.
- **CA7 (R7)** — Dado o `.pfx` de teste (CNPJ 11222333000181, senha de teste) e uma empresa com o mesmo CNPJ, quando ele é importado, então fica ativo. O conteúdo gravado no banco não contém os bytes do `.pfx` nem a senha em claro.
- **CA8 (R7, R8)** — Dado um `.pfx` de outro CNPJ, sem uso de autenticação de cliente, vencido, ou uma senha errada, quando é importado, então é recusado com a mensagem específica e nada é gravado.
- **CA9 (R7)** — Dados dois certificados importados para a mesma empresa, quando o segundo é ativado, então o primeiro fica no histórico como inativo e só há um ativo.
- **CA10 (R8)** — Dado um certificado ativo que vence em 30 dias ou menos, na data simulada, quando a lista de empresas é carregada, então a empresa vem marcada com aviso de vencimento; com 31 dias, não vem.
- **CA11 (R10)** — Dada uma SEFAZ simulada que responde cStat 107, quando "Status da SEFAZ" roda para a empresa, então o resultado traz 107, `xMotivo` e `tMed`, e a auditoria registra a consulta sem XML.
- **CA12 (R9)** — Dado o conjunto de raízes embutidas, quando o cliente da SEFAZ é montado, então cada raiz é carregada sem erro, e o teste confere o SHA-256 de cada arquivo com o registro de origem.
- **CA13 (R11, R12)** — Depois de um fluxo completo nos testes (criar cofre, empresa, importar certificado, status), nenhuma linha da `auditoria` nem saída de log contém a senha mestra, a senha do `.pfx` ou os bytes do `.pfx`.
- **CA14 (R14)** — Dado o app no Windows com o `.pfx` real da empresa de teste, quando o usuário executa o roteiro, então obtém 107 no status, a senha errada é recusada e o reabrir com a senha certa mostra a empresa e o certificado.

## Casos de borda e erros
- **Pasta de dados sem banco:** com `emissor-nfe.cofre` presente e sem `emissor-nfe.db` (ou com ele vazio), o app recusa abrir, em vez de criar um banco vazio. É o mesmo comportamento do NFS-e.
- **CNPJ:**
  - com ou sem máscara;
  - alfanumérico com letras minúsculas, que são normalizadas;
  - CNPJ já cadastrado: o app recusa duplicar e oferece editar o cadastro existente.
- **Consulta BrasilAPI/ViaCEP fora do ar ou CNPJ inexistente:** mensagem; o cadastro manual continua possível.
- **Certificado:**
  - `.pfx` com cifra legada (3DES/RC2), que o `nfe-cert` já lê;
  - arquivo que não é PKCS#12;
  - senha vazia.
- **Status da SEFAZ:**
  - timeout, TLS recusado ou SOAP Fault: mensagem explícita, nada é gravado além da auditoria;
  - cStat 656 (consumo indevido): a orientação da Fase 0;
  - consultas repetidas em sequência: o botão fica bloqueado enquanto uma consulta está em andamento.
- **Duas janelas ou duas instâncias:** só uma instância do app abre o banco; a segunda avisa e sai.

## Invariantes (o que não pode mudar)
- **Código copiado do NFS-e:** o cofre, a abertura do banco e a assinatura não mudam de comportamento sem ADR (ADR 0004).
- **Crates da Fase 0:** `nfe-cert`, `nfe-xml` e `nfe-sefaz` continuam com a mesma API. A CLI `nfe-poc` continua compilando e passando nos testes.
- **Ambiente:** nenhum endereço de Produção e nenhum `tpAmb=1` no código.
- **Interface:**
  - o caminho de arquivo nunca vem da interface;
  - CSP `default-src 'self'`;
  - sem Node nem bundler.

## Restrições
- **Segurança e privacidade:**
  - banco inteiro cifrado (SQLCipher);
  - certificados cifrados (AES-256-GCM);
  - nada de segredo em log (LGPD);
  - BrasilAPI e ViaCEP só recebem o CNPJ ou o CEP.
- **Dependências:** as do app do NFS-e (Tauri 2 e plugins, `sqlx`, `argon2`, `aes-gcm`), justificadas no PR e passando no `just deny`. Nada além do que o NFS-e já usa sem justificativa própria.
- **Plataforma:** Windows é o alvo testado; Linux e macOS só precisam compilar (o CI compila no Linux).
- **Desempenho:** abrir o cofre (Argon2id com 64 MiB e 3 passadas) leva poucos segundos e roda fora da thread da interface, como no NFS-e.

## Questões em aberto
- [ ] Quais arquivos de AC raiz ICP-Brasil embutir (v5, v10, e as intermediárias que a SEFAZ-SP usa)? Conferir no ITI e no certificado servido pela homologação SP durante o `/plan`.
- [ ] O nome da pasta de dados (`app_data_dir`) e o identificador do app (`bundle identifier`) precisam ser diferentes dos do NFS-e para os dois apps conviverem na mesma máquina. Definir no `/plan`.
- [ ] Copiar já a tabela `pessoa` do NFS-e (emitente e, depois, destinatário na mesma tabela) ou começar só com `empresa`? Decidir no `/plan` olhando o esquema do NFS-e.

## Histórico de mudanças
| Data | Mudança | Motivo |
|---|---|---|
| 2026-12-01 | Criação | Primeira fatia da Fase 1 da [análise de requisitos](../../analise-de-requisitos.md) |
| 2026-12-01 | Spec aprovada | Aprovação do usuário |
| 2026-12-02 | Spec implementada | Tarefas T1–T13 concluídas e CA14 executado pelo usuário no Windows ([registro](../../roteiro-app-homologacao-sp.md#registro-da-execução)) |
