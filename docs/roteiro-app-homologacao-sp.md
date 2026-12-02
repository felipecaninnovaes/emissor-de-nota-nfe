# Roteiro manual — app desktop na homologação da SEFAZ-SP (spec 0002, R14 / CA14)

Executado **pela pessoa responsável**, no Windows, com o e-CNPJ A1 da empresa de teste cadastrada na homologação da SEFAZ-SP. O agente não executa este roteiro: só o prepara. Nada aqui tem valor fiscal (`tpAmb=2`) e o app ainda não emite.

## Antes de começar
1. **Pasta de dados limpa:** o app guarda tudo em `%APPDATA%\br.emissor-nfe.app`. Para testar a primeira abertura, a pasta não pode ter `emissor-nfe.db` nem `emissor-nfe.cofre` (renomeie a pasta se ela existir).
2. **Dados da empresa de teste:** CNPJ, IE de SP, CRT, endereço com CEP e código IBGE do município. A consulta de CNPJ e de CEP no app preenche boa parte.
3. **Certificado:** o `.pfx` A1 da empresa e a senha dele.

Abra o app em modo de desenvolvimento (a primeira compilação demora alguns minutos):
```powershell
just app
```

## Passos

| # | Ação | Esperado |
|---|---|---|
| 1 | Primeira abertura: crie a senha mestra (10 caracteres ou mais, confirmação igual, marque "Anotei a senha") | O app abre na tela Emitentes; `emissor-nfe.db` e `emissor-nfe.cofre` aparecem na pasta de dados |
| 2 | Abra o app uma segunda vez, com o primeiro ainda aberto | Aviso "O Emissor NF-e já está aberto neste computador" e a segunda janela fecha |
| 3 | Novo emitente → digite o CNPJ → **Consultar**; confira e complete IE, CRT e endereço (**Buscar** no CEP, se precisar) → Salvar | O emitente aparece na lista com "Sem certificado" |
| 4 | Tente salvar outro emitente com o mesmo CNPJ | Recusa com "já está cadastrada" e o botão para editar o cadastro existente |
| 5 | **Abrir** o emitente → **Importar certificado…** → escolha o `.pfx` no diálogo → senha errada → Importar | Mensagem "a senha está errada ou o arquivo não é um .pfx"; nada muda no histórico |
| 6 | Repita com a senha certa | Certificado ativo, com titular e validade; se faltarem 30 dias ou menos, aparece o aviso de vencimento na lista e no detalhe |
| 7 | **Status da SEFAZ** | cStat **107**, `xMotivo` e o tempo médio. O botão fica travado enquanto a consulta não termina |
| 8 | **Bloquear** | Volta à tela da senha mestra |
| 9 | Informe uma senha mestra errada | "senha mestra incorreta"; os arquivos da pasta de dados continuam lá |
| 10 | Informe a senha certa | A lista volta com o emitente e o certificado do passo 6 |

Regras durante o roteiro:
- Não repita o status em sequência rápida: a SEFAZ bloqueia por consumo indevido (cStat 656) por cerca de 1 hora, e o app mostra essa orientação.
- Erro de TLS no passo 7 (certificado do servidor não confiável): anote a mensagem e a AC que emitiu o certificado do servidor. O app já soma ao Windows as ACs raiz ICP-Brasil v5, v10 e v11 ([ADR 0008](adr/0008-embedded-icp-brasil-roots.md)); se faltar uma intermediária, ela entra em `crates/app/raizes/` por PR.

## Registro da execução

Preencha depois de executar.

| Data | Versão (commit) | Passos | Resultado | Observações |
|---|---|---|---|---|
| 2026-12-02 | `ce35d59` | 1–10 | Todos os passos com o resultado esperado, incluindo cStat 107 no status (relatado pelo usuário) | — |
