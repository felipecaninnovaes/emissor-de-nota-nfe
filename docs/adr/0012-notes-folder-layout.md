# 0012 — Pasta das notas: caminho, nomes dos arquivos e o que nunca é sobrescrito

- **Status:** aceito
- **Data:** 2026-12-10
- **Decisores:** Felipe CN

## Contexto
Pela [spec 0009](../specs/0009-auto-save-notes-folder/spec.md), o app grava sozinho o XML e o DANFE de cada nota autorizada, denegada ou cancelada numa pasta por emitente e mês, fora do banco cifrado. O contador, o cliente e ERPs vão ler essa pasta, então o caminho e os nomes viram um contrato difícil de mudar depois. Quem depende dela:
- **Pessoas e programas que leem a pasta.** Com o layout trocado, deixam de achar os arquivos.
- **Rotinas de cópia e backup montadas pela pessoa.** Uma pasta nova pode ficar de fora sem ninguém notar.

O que está em jogo:
- **Separar teste de real.** Notas de homologação não podem se misturar com as reais (objetivo da spec).
- **Estabilidade do mês.** A data de emissão está no `dhEmi`, mas a chave de acesso já carrega o AAMM, é o que o contador vê, e não depende de fuso.
- **Nunca adulterar documento fiscal.** O XML autorizado guardado no banco é a prova. Um arquivo diferente com o mesmo nome na pasta indica algo errado, e sobrescrevê-lo apagaria a evidência.
- **DANFE cancelado.** O DANFE muda de conteúdo quando a nota é cancelada (marca "CANCELADA"), e quem abre a pasta precisa ver o estado atual.
- **Banco copiado de outra máquina.** Um caminho padrão gravado no banco apontaria para a pasta de outro computador.

O Emissor de NFS-e já grava em `Documentos\NFS-e\<NOME - CNPJ>\<AAAA-MM>\` (`nfse-emissor/src/arquivo.rs`). Lá o `rename` sobrescreve o destino, e a pasta de homologação não é separada (aquele projeto não tem esse problema na pasta).

## Opções consideradas
1. **`<raiz>\[Homologação\]<RAZÃO - CNPJ>\<AAAA-MM>\`, com o mês tirado da chave, nomes da exportação de hoje, XML nunca sobrescrito e DANFE substituído só na passagem para cancelada.**
   - Prós:
     - segue o NFS-e, que as mesmas pessoas já conhecem;
     - a homologação fica numa subpasta separada, fácil de ignorar ou apagar;
     - os nomes são os que a exportação já usa;
     - o mês não depende de fuso.
   - Contras:
     - a razão social no nome muda de pasta quando o cadastro muda;
     - o limite de 80 caracteres corta razões longas.
2. **Pasta só pelo CNPJ (`<CNPJ>\<AAAA-MM>\`).**
   - Prós: estável quando a razão social muda.
   - Contras: ilegível para quem navega a pasta; difere do NFS-e.
3. **Ambiente como sufixo do emitente (`<RAZÃO - CNPJ> (Homologação)\`).**
   - Prós: um nível a menos.
   - Contras: as pastas de teste ficam intercaladas com as reais na raiz.
4. **Sobrescrever sempre, como o NFS-e.**
   - Prós: código mais simples.
   - Contras: pode apagar um XML diferente e mascarar um erro.

## Decisão
Escolhemos a **opção 1**.

**Caminho.**
- Produção: `<raiz>\<RAZÃO SOCIAL - CNPJ>\<AAAA-MM>\`. Homologação: `<raiz>\Homologação\<RAZÃO SOCIAL - CNPJ>\<AAAA-MM>\`.
- `AAAA-MM` é o AAMM da chave de acesso, com o ano `20AA`.
- Razão social: a do cadastro na hora da gravação, limpa para ser nome válido no Windows (`<>:"/\|?*` e caracteres de controle viram espaço, espaços repetidos viram um, sem ponto ou espaço no fim).
- CNPJ: sem pontuação.
- O nome da pasta do emitente tem até 80 caracteres, e só a razão social é cortada.

**Arquivos.** São os nomes da exportação manual:
- `<chave>-procNFe.xml`;
- `<chave>-danfe.pdf`, com a marca "CANCELADA" quando a nota está cancelada; a nota denegada não tem DANFE;
- `<chave>-110111-NN-procEventoNFe.xml` para o cancelamento;
- `<chave>-110110-NN-procEventoNFe.xml` para cada carta de correção.

Os XMLs saem byte a byte como guardados no banco.

**Gravação.**
- Cada arquivo é escrito num temporário na mesma pasta, com `sync`, e renomeado no fim.
- **XML nunca é sobrescrito.** Se já existe com o mesmo conteúdo, conta como gravado. Se existe com conteúdo diferente, fica intacto e gera aviso.
- O DANFE é gravado se não existe e só é substituído na passagem para cancelada.
- Falha ou conflito não muda o desfecho da nota: vira aviso e vai para a auditoria.

**Pasta raiz.**
- Fica na tabela `configuracao`, chave `pasta_notas`.
- Sem a chave, vale o padrão da máquina local, que **não** é gravado no banco: `%USERPROFILE%\Documents\NF-e` no Windows e `$HOME/Documents/NF-e` nos outros sistemas.
- Trocar a raiz vale para as próximas gravações. Nada é movido.

**Código.** O de `arquivo.rs` do NFS-e é adaptado em `crates/app/src/pasta_notas.rs`, não copiado, porque a regra de sobrescrita é outra. Fica fora da lista de cópias da [ADR 0004](0004-repositorio-separado-com-crates-copiados.md).

## Consequências
- ✅ Quem recebe a pasta acha cada nota pelo emitente e pelo mês, com os mesmos nomes da exportação.
- ✅ Notas de teste ficam isoladas em `Homologação\`.
- ✅ Um XML na pasta nunca diverge em silêncio do que está no banco.
- ⚠️ Mudar a razão social cria uma pasta nova. As notas antigas ficam na anterior, e o "Gravar as que faltam" grava de novo na nova.
- ⚠️ Mudar o caminho ou os nomes depois quebra quem lê a pasta. Exige nova ADR que substitua esta e um aviso no CHANGELOG.
- ⚠️ A pasta guarda documentos fiscais em claro, fora do banco cifrado. As telas avisam isso.
