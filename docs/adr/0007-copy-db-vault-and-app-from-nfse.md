# 0007 — Banco, cofre e app desktop copiados do Emissor de NFS-e

- **Status:** aceito
- **Data:** 2026-12-01
- **Decisores:** Felipe CN

## Contexto
A [spec 0002](../specs/0002-desktop-app-foundation/spec.md) pede, para a primeira fatia da Fase 1:
- um app desktop atrás de uma senha mestra;
- o banco inteiro cifrado;
- empresas emitentes e certificados A1 guardados sem nenhum segredo em claro.

O Emissor de NFS-e (`D:\PROJECTS\emissor-de-nota`) já tem tudo isso em Produção:
- `nfse-db` (`abertura.rs`, `cofre.rs`, `empresas.rs`): SQLCipher, Argon2id e AES-256-GCM com contexto por registro;
- `crates/app`: Tauri 2, interface sem bundler, IBM Plex e CSP `default-src 'self'`.

A [ADR 0004](0004-repositorio-separado-com-crates-copiados.md) cobriu só a cópia de `nfse-cert`, `nfse-core::documento` e de três arquivos de `nfse-xml` na Fase 0. Esta ADR estende a mesma estratégia ao banco, ao cofre e ao app, e registra onde a cópia diverge do original.

Três exigências da spec 0002 não existem no NFS-e:
- testar os comandos sem a janela (R13);
- devolver "cofre bloqueado" (CA4);
- permitir só uma instância do app.

## Opções consideradas
1. **Copiar para `nfe-db` e `crates/app`, com divergências mínimas e registradas.** O código já validado entra com os testes dele. O custo é portar correções à mão, como na ADR 0004.
2. **Extrair crates compartilhados (`doc-db`, `doc-cofre`) e usar por dependência git.** Fica uma cópia só, mas os dois produtos ficam acoplados antes do MVP da NF-e, e seria preciso alterar o projeto de NFS-e agora. A ADR 0004 adiou essa opção para depois do MVP.
3. **Escrever do zero.** Seria um design livre para a NF-e, mas reabriria decisões já tomadas e provadas no NFS-e: SQLCipher com chave bruta, o sidecar `.cofre`, `synchronous = FULL` e os parâmetros do Argon2id.

## Decisão
Escolhemos a **opção 1**.

**Copiados sem mudança de comportamento:**
- de `nfse-db`:
  - `cofre.rs` inteiro: Argon2id com 64 MiB, 3 passadas e 1 de paralelismo; senha de no mínimo 10 caracteres e não previsível; `cifrar`/`decifrar` com AAD;
  - em `abertura.rs`: WAL, `synchronous = FULL`, chave em hex por `pragma key`, log de SQL desligado e `spawn_blocking` para o Argon2id;
  - em `lib.rs`: `transacao()` com `BEGIN IMMEDIATE` e `auditar`;
  - `contexto_certificado`, `importar_certificado` e `certificado_ativo`.
- do app: `tauri.conf.json` (CSP), `capabilities/`, `dialogo.rs`, `pasta_dados.rs`, `registro.rs`, `cnpj.rs`, `cep.rs`, e de `ui/` a estrutura, o CSS, as fontes e os componentes.

**Divergências deliberadas:**
- **Sem conversão de banco legado.** Sai `cifrar_banco_em_claro`, porque não existe banco em claro da NF-e.
- **Migrações recomeçam em 0001.** O esquema vem do NFS-e, mas só com `configuracao`, `auditoria`, `pessoa`, `empresa` e `certificado`, e as colunas seguem a NF-e (IE, CRT, código IBGE do município, UF).
- **Identidade própria.** O identifier é `br.emissor-nfe.app`, e os arquivos são `emissor-nfe.db`, `emissor-nfe.cofre` e `logs/emissor-nfe.*.log`. Assim os dois apps convivem na mesma máquina.
- **Serviços separados dos comandos.** A lógica fica em funções `async` comuns do crate do app (`servicos::*`), testadas sem janela. Os `#[tauri::command]` só chamam essas funções.
- **"cofre bloqueado"** é a mensagem dos comandos de dados com o cofre fechado. O NFS-e usa "abra o sistema com a senha mestra".
- **Instância única por trava de arquivo.** A trava é `std::fs::File::try_lock` sobre `emissor-nfe.trava`, na pasta de dados. Não entra `tauri-plugin-single-instance`. O `rust-version` do workspace sobe de 1.88 para 1.89.
- **Fora desta fatia:** `tauri-plugin-updater`, backup, exportação `.nfemp` e e-mail.

O projeto de NFS-e não é alterado.

## Consequências
- ✅ Banco, cofre e app começam com código que já roda em Produção, junto com os testes dele.
- ✅ Comandos testáveis sem janela, como pede o R13.
- ✅ Instância única sem dependência nova.
- ⚠️ Correções de segurança no cofre ou na abertura do banco precisam ser portadas à mão nos dois sentidos. As divergências acima precisam ser lembradas nessa hora.
- ⚠️ Toolchains abaixo de 1.89 deixam de compilar o workspace.
- ⚠️ Um banco ou cofre do NFS-e não abre no app da NF-e, nem o contrário. Os esquemas são diferentes, embora o formato do `.cofre` seja o mesmo.
