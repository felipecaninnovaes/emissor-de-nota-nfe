# Roteiro manual — app desktop na Produção da SEFAZ-SP (spec 0008, CA14, CA15 e CA17; spec 0012)

Executado **pela pessoa responsável pela empresa**, no Windows, com o e-CNPJ A1 dela. **O agente não executa este roteiro nem nada em Produção**: ele só prepara o roteiro.

A partir do passo 14, as notas têm **valor fiscal**: geram imposto, entram na escrituração, e o cancelamento não devolve o número. Combine com o contador, antes de começar, a venda real de baixo valor que será emitida e a série e o número de Produção a usar.

## Antes de começar
1. **Feche o app** e copie a pasta de dados inteira. A versão nova migra o banco (migração 0010), e o banco migrado não abre numa versão antiga do app; sem a cópia, não há como voltar.
   ```powershell
   Copy-Item -Recurse "$env:APPDATA\br.emissor-nfe.app" "$env:USERPROFILE\Documents\emissor-nfe-copia-antes-da-0008"
   ```
   Guarde a cópia até terminar o roteiro. Ela tem o banco cifrado (`emissor-nfe.db`, `-wal`, `-shm`) e o `emissor-nfe.cofre`; a senha mestra continua a mesma.
2. **Credenciamento:** confirme com o contador que a empresa está credenciada a emitir NF-e na SEFAZ-SP em Produção.
3. **CSRT:** pela NT 2018.005 v1.52 (julho de 2025, a versão vigente no Portal da NF-e em 10/12/2026), a exigência do CSRT (`idCSRT` e `hashCSRT`, regra ZD07-10, rejeição 975) fica a critério de cada UF, e a única UF com data é o **Paraná**; São Paulo não é citado. O portal da NF-e da SEFAZ-SP também não fala em CSRT, e em homologação a nota foi autorizada sem ele. Então o app emite sem CSRT. Se a empresa de software tiver um CSRT para SP, cadastre-o em **Responsável técnico** antes do passo 14. Se a primeira nota de Produção voltar **rejeitada com cStat 975** ("Obrigatória a informação do identificador do CSRT e do Hash do CSRT"), a exigência existe: cadastre o CSRT e use **Corrigir e reenviar** (mesma série e número). Anote o resultado nas observações.
4. **Venda real combinada:** destinatário e produto cadastrados de verdade, com valor baixo. Tenha também a série e o próximo número de Produção: 1 e 1 se a empresa nunca emitiu NF-e em Produção, ou a continuação da sequência do emissor anterior.
5. O certificado ativo precisa estar dentro da validade, e o responsável técnico, cadastrado.

Abra o app em modo de desenvolvimento:
```powershell
just app
```

## Passos

| # | Ação | Esperado |
|---|---|---|
| 1 | Abra o cofre com a senha mestra | O app abre normalmente (migração 0010 aplicada); o cabeçalho tem o selo "Homologação" e a faixa "MODO TESTE" |
| 2 | **Notas** | As notas antigas estão lá, com o filtro "Homologação (testes)" e o selo "Homologação" em cada uma; série, número e situação iguais aos de antes |
| 3 | **Emitentes** → Abrir o emitente | O bloco "Ambiente da SEFAZ-SP" mostra "Homologação"; "Série e numeração da NF-e (Homologação)" tem a mesma série e o mesmo próximo número de antes; o status diz "(Homologação SP)" |
| 4 | **Status da SEFAZ** | cStat **107** (homologação) |
| 5 | **Ativar Produção…** | O diálogo mostra os três avisos (valor fiscal, copiar a pasta das notas para fora do computador, credenciamento), série 1 e número 1 e o campo do CNPJ; "Ativar Produção" fica desabilitado |
| 6 | Digite um CNPJ diferente do emitente | "Ativar Produção" continua desabilitado |
| 7 | Digite o CNPJ certo, com pontuação → mude a série para 890 → **Ativar Produção** | Recusa com a faixa da série ("a série vai de 0 a 889"); o emitente continua em Homologação |
| 8 | Deixe a série e o próximo número combinados com o contador (passo 4 de "Antes de começar") → **Ativar Produção** (um clique) | O botão mostra "Consultando a SEFAZ de Produção…" e trava; com cStat 107, o diálogo fecha com "Produção ativada" |
| 9 | Olhe o cabeçalho e o detalhe do emitente (**CA14**) | Selo vermelho "Produção" no cabeçalho, sem a faixa "MODO TESTE"; o bloco de ambiente diz que as notas têm valor fiscal; "Série e numeração da NF-e (Produção)" com a série e o número do passo 8; "Voltar para Homologação" no lugar de "Ativar Produção" |
| 10 | **Status da SEFAZ** | cStat **107**, agora da Produção (o título diz "Produção SP") |
| 11 | **Emitentes** | O emitente tem o selo "Produção" na lista |
| 12 | **Notas** (**CA15**) | O filtro abre em "Produção" e a lista está vazia; com "Homologação (testes)", as notas antigas voltam, cada uma com o selo "Homologação" |
| 13 | **Emitir** → destinatário e produto da venda real → **Revisar** | O quadro diz "NF-e modelo 55 · Produção SP", e o texto diz que a NF-e "vai para a Produção da SEFAZ-SP e tem valor fiscal"; série e número de Produção; destinatário com o **nome real** |
| 14 | **Confirmar e emitir** (um clique) — **CA17** | "Autorizada" (cStat **100**), com chave e protocolo. Se voltar rejeitada, anote o `cStat` e o `xMotivo` (975: veja o CSRT em "Antes de começar") e use **Corrigir e reenviar** |
| 15 | Abra a nota | Sem o selo "Homologação"; a chave tem `55` no modelo e a série e o número de Produção |
| 16 | **Exportar XML e DANFE…** numa pasta vazia → abra o PDF | `<chave>-procNFe.xml` com `<tpAmb>1</tpAmb>` e o nome real do destinatário em `xNome`; o DANFE **sem** "SEM VALOR FISCAL" nem o texto de homologação. Entregue o DANFE ao destinatário. Os mesmos arquivos já estão na pasta das notas: **Abrir pasta** no detalhe abre `<raiz>\<RAZÃO - CNPJ>\<AAAA-MM>\` (sem `Homologação\`; a raiz aparece em **Configurações**). Copie essa pasta para fora deste computador com regularidade |
| 17 | Confira a nota no portal da SEFAZ-SP (consulta pública pela chave de acesso) | A nota consta como autorizada |
| 18 | **Notas** → filtro "Homologação (testes)" → abra uma nota antiga autorizada → **Cancelar nota** (só se for preciso cancelar uma nota de teste) | O diálogo diz que o pedido vai para "a homologação da SEFAZ-SP (testes, sem valor fiscal)", mesmo com o emitente em Produção. Feche sem cancelar se não for o caso |
| 19 | Abra a nota de Produção do passo 14 → **Carta de correção** e **Cancelar nota** (abra os diálogos sem enviar) | Os dois dizem que o evento vai para "a Produção da SEFAZ-SP e tem valor fiscal". **Não envie** sem combinar com o contador: o cancelamento de Produção é definitivo |
| 20 | **Emitentes** → Abrir → **Voltar para Homologação** → confirme | "Emitente de volta em Homologação"; selo "Homologação" e faixa "MODO TESTE" de volta; a numeração de Homologação é a de antes da ativação |
| 21 | **Ativar Produção…** de novo (só abrir o diálogo) → **Cancelar** | A série e o próximo número sugeridos são os de Produção guardados (o número seguinte ao da nota do passo 14) |
| 22 | Se a empresa vai continuar emitindo pelo app, ative a Produção de novo com a numeração sugerida | Produção ativa, com a numeração continuando |

## Registro do CA17
Anote e guarde junto da cópia do passo 1 de "Antes de começar":
- data e hora da ativação, série e próximo número de Produção usados;
- chave de acesso, protocolo, `cStat` e valor da nota real do passo 14;
- se o CSRT foi necessário (cStat 975) ou não;
- qualquer rejeição ou mensagem inesperada, com o `cStat` e o `xMotivo`.

## Virada para 2027 (spec 0012)
Antes de 01/01/2027, depois de os passos 51–56 do roteiro de homologação terem dado a nota autorizada:

| # | Ação | Esperado |
|---|---|---|
| V1 | Feche o app e copie a pasta de dados (como no passo 1 de "Antes de começar") → instale esta versão | O app abre com o emitente em Produção; as notas de 2026 continuam saindo como antes |
| V2 | Peça à contabilidade as alíquotas efetivas do IBS e da CBS no Simples da apuração do DAS que vale para janeiro de 2027 → **Editar** o emitente → preencha as duas → Salvar | O detalhe mostra as duas alíquotas e "alteradas em" com a data de hoje |
| V3 | Confira o "Atividade no Simples" de cada produto vendido (01 é revenda) com a contabilidade | Os produtos com o código certo |
| V4 | Na primeira nota de 2027: **Revisar** | "IBS no Simples" e "CBS no Simples" com as alíquotas do passo V2. Se aparecer o aviso de que as alíquotas foram alteradas num mês anterior, confira com a contabilidade se ainda valem para o mês e atualize, se for o caso |
| V5 | **Confirmar e emitir** | "Autorizada" (cStat **100**). Anote a chave, o protocolo e o `cStat`; se voltar rejeitada, anote o `cStat` e o `xMotivo` e não emita outra antes de falar com o suporte |

A cada mês, quando a faixa de receita do DAS muda, atualize as alíquotas no emitente antes da primeira nota do mês: a revisão avisa quando elas são de um mês anterior.

## Regras durante o roteiro
- Uma operação por vez; o app recusa a segunda enquanto a primeira não termina.
- Nota em "Situação incerta" em Produção: **não emita outra**. Abra a nota e use **Consultar na SEFAZ**. O app nunca reenvia sozinho e não deixa trocar de ambiente enquanto houver envio sem resposta.
- Até 31/12/2026 23:59:59 (horário de Brasília), a nota de Produção sai com as regras do IBS/CBS de 2026; a partir de 01/01/2027 00:00, com as do Simples de 2027 (spec 0012), que exigem as alíquotas efetivas no emitente (veja "Virada para 2027").
- A emissão em Produção é recusada a partir de 01/01/2029 00:00 (horário de Brasília): as regras do IBS/CBS de 2029 ainda não estão no app.
- Não repita o status em sequência rápida: a SEFAZ bloqueia por consumo indevido (cStat 656) por cerca de 1 hora.
- Para desfazer a versão **antes** de emitir em Produção: feche o app, volte à versão anterior e restaure a cópia do passo 1 de "Antes de começar". **Depois** de emitir em Produção, não desfaça: as notas reais estão no banco; use "Voltar para Homologação", se for o caso.
