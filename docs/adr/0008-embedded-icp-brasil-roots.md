# 0008 — ACs raiz ICP-Brasil embutidas para validar o servidor da SEFAZ

- **Status:** aceito
- **Data:** 2026-12-01
- **Decisores:** Felipe CN

## Contexto
O `nfe-sefaz` monta o cliente mTLS com native-tls: SChannel no Windows e OpenSSL no Linux. O certificado do servidor da SEFAZ é validado contra o repositório do sistema, mais as raízes extras em PEM que `ClienteSefaz::novo(certificado, raizes_extras)` recebe.

Na Fase 0, a CLI lia essas raízes de `raizes_extras` no `nfe-poc.toml`. Na homologação SP, o repositório do Windows bastou.

Num app instalado na máquina de um cliente, o repositório do sistema pode não ter as ACs da ICP-Brasil. É comum em Windows desatualizado e em Linux. O usuário também não deve ter de configurar arquivos de certificado.

O R9 da [spec 0002](../specs/0002-desktop-app-foundation/spec.md) pede que o app embuta as ACs raiz ICP-Brasil vigentes e que a origem e o SHA-256 de cada arquivo fiquem registrados.

## Opções consideradas
1. **Embutir no binário os PEM das raízes vigentes do ITI e somá-los ao repositório do sistema.** Funciona sem configuração. A origem fica auditável por SHA-256 no repositório. O custo é atualizar à mão quando o ITI publicar ou revogar uma raiz.
2. **Só o repositório do sistema.** Não há nada a manter, mas a conexão falha em máquinas sem as ACs ICP-Brasil, e a única saída seria pedir ao usuário que instale certificados no sistema.
3. **O usuário aponta os arquivos de raiz, como na CLI.** Fica flexível, mas joga um passo técnico e propenso a erro em quem não é técnico. O caminho ainda teria de vir do diálogo do sistema.

## Decisão
Escolhemos a **opção 1**.

**Quais arquivos:**
- as ACs raiz ICP-Brasil vigentes publicadas pelo ITI: v5, v10 e v11, se publicada;
- ficam em `crates/app/raizes/`, em PEM;
- o usuário baixa os arquivos do site do ITI, e o agente não baixa nada.

**Registro de origem:**
- `crates/app/raizes/ORIGEM.md` guarda, para cada arquivo, a URL do ITI, a data do download e o SHA-256;
- `src/raizes.rs` embute os arquivos com `include_bytes!`, junto com uma tabela de SHA-256;
- um teste recalcula cada hash e carrega cada raiz, falhando se um arquivo mudar sem o registro mudar junto.

**Uso restrito:**
- as raízes servem **só** para validar o certificado do servidor da SEFAZ, somadas ao repositório do sistema, que continua valendo;
- não validam o certificado A1 do usuário, nem as conexões com BrasilAPI e ViaCEP.

**Atualização:** a troca de uma raiz é uma mudança de código, que passa por PR e revisão.

## Consequências
- ✅ O status e, depois, a emissão funcionam em máquinas sem as ACs ICP-Brasil instaladas, sem nenhuma configuração.
- ✅ Origem auditável. Uma troca silenciosa de arquivo quebra o teste.
- ⚠️ Raiz nova ou revogada pelo ITI exige uma versão nova do app. Até lá, só o repositório do sistema cobre a mudança.
- ⚠️ Se o servidor da SEFAZ-SP usar uma cadeia fora da ICP-Brasil, as raízes embutidas não ajudam, e vale o repositório do sistema. O roteiro manual (CA14) confirma o caso real no Windows.
