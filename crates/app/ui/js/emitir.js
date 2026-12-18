// Emissão (spec 0003, R5 a R9; spec 0004, R3 a R5): formulário com linhas de item, revisão sem
// gravar nada e confirmação, que reserva o número e envia à SEFAZ-SP do ambiente do emitente. Também serve para
// corrigir e reenviar a nota rejeitada e para emitir uma cópia de outra nota (spec 0016).

import { $, avisarPasta, chamar, decimalE4, destinoSefaz, documento, esc, invoke, mostrarErro, nomeAmbiente, reais, seloHomologacao, toast } from "./util.js";
import { ambienteAtual, crtAtual, emitenteAtual, irPara, ufAtual } from "./navegacao.js";
import { quandoEntrar } from "./trava.js";
import { anunciar, formatarNcm, ligarCombobox } from "./componentes.js";
import { erroNoCampo, limparErro, marcarErro } from "./formularios.js";
import { abrirDestinatario, abrirProduto } from "./cadastros.js";

const form = $("#form-emitir");
const campo = (nome) => form.elements.namedItem(nome);

let opcoes = null;
/** Destinatário escolhido (spec 0010, R3); null enquanto nenhum foi escolhido. */
let destinatario = null;
/** Há produto ativo para escolher: sem nenhum, a emissão fica indisponível (CA6). */
let haProdutos = false;
/** Número da revisão: a confirmação é recusada se a numeração mudou desde então. */
let revisada = null;
/** Corrigindo uma rejeitada: `{ notaId, serie, numero }`; null numa emissão nova. */
let reenvio = null;
/** Cópia de outra nota (spec 0016, R5): `{ ambiente }` da nota copiada; null sem cópia. */
let copia = null;
/** `idDest` do destinatário escolhido (spec 0013, R11): 1 dentro da UF do emitente, 2 fora. */
let idDest = 1;

/** Máximo de linhas (`nItem` de 1 a 990). */
const MAX_ITENS = 990;
/** Tamanho máximo do texto das informações complementares, depois de normalizado (spec 0014, R3). */
const MAX_INFORMACOES = 4500;
/** Erro do Rust com o prefixo do campo vai para junto dele (spec 0014, R3). */
const CAMPOS_EMISSAO = { informacoesComplementares: "informacoesComplementares" };
const corpoLinhas = $("#emitir-linhas");

quandoEntrar(async () => {
  opcoes = await invoke("opcoes_emissao");
  campo("formaPagamento").innerHTML = opcoes.formasPagamento
    .map((f) => `<option value="${esc(f.codigo)}">${esc(f.codigo)} — ${esc(f.texto)}</option>`)
    .join("");
  limpar();
});

document.addEventListener("emitente", () => {
  reenvio = null;
  copia = null;
  // Destinatário e produtos de outro emitente não valem para este: as escolhas são descartadas.
  escolherDestinatario(null);
  corpoLinhas.replaceChildren();
  carregar().catch((e) => toast(String(e), true));
});
document.addEventListener("tela", (ev) => {
  if (ev.detail === "emitir") carregar().catch((e) => toast(String(e), true));
});

/**
 * Disponibilidade (R1, R10) e se há destinatário e produto ativos (CA6); os dois vêm pela busca
 * (spec 0010, R3, R5).
 */
async function carregar() {
  const empresaId = emitenteAtual();
  const aviso = $("#emitir-indisponivel");
  if (!empresaId) {
    aviso.innerHTML = `<div class="aviso atencao"><span>Cadastre um emitente e escolha-o no topo.</span></div>`;
    form.hidden = true;
    return;
  }
  const [disp, dests, prods] = await Promise.all([
    invoke("disponibilidade_emissao", { empresaId }),
    invoke("buscar_destinatarios", { empresaId, termo: "" }),
    invoke("buscar_produtos", { empresaId, termo: "" }),
  ]);
  haProdutos = prods.length > 0;
  const faltam = [];
  if (!dests.length) faltam.push("cadastre um destinatário em Destinatários");
  if (!haProdutos) faltam.push("cadastre um produto em Produtos");
  const motivos = [...disp.motivos, ...faltam];
  aviso.innerHTML = motivos.length
    ? `<div class="aviso atencao" role="status"><span><strong>Emissão indisponível.</strong><ul>${motivos
        .map((m) => `<li>${esc(m)}</li>`)
        .join("")}</ul></span></div>`
    : "";
  form.hidden = motivos.length > 0;
  await atualizarProdutosDasLinhas();
  if (!linhas().length && haProdutos) adicionarLinha();
  ajustarConsumidor();
  recalcular();
  mostrarReenvio();
}

// ---------------------------------------------------------------- linhas de item (spec 0004, R3; spec 0010, R5, R6)

const linhas = () => [...corpoLinhas.querySelectorAll("tr")];
/** Produto escolhido na linha (o objeto do cadastro), ou undefined. */
const produtoDa = (tr) => tr.produto;
const campoProduto = (tr) => tr.querySelector("[data-produto]");
const campoCfop = (tr) => tr.querySelector('[data-campo="cfop"]');
/** Informações adicionais da linha (`infAdProd`, spec 0018, R2). */
const campoInfo = (tr) => tr.querySelector("[data-info]");

/** `idDest` de um destinatário: 2 quando a UF é outra que a do emitente (spec 0013, R11). */
const idDestDe = (d) => (d?.endereco?.uf && d.endereco.uf !== ufAtual() ? 2 : 1);
/** CFOP do produto para o destino atual; vazio sem produto lido do cadastro. */
const cfopDoProduto = (p) =>
  (idDest === 2 ? p?.tributacao?.cfopInterestadual : p?.tributacao?.cfopInterno) ?? "";

/** Preço do produto como a tela mostra: vírgula, sem separador de milhar. */
const precoDoProduto = (p) => decimalE4(p.precoE4).replace(/\./g, "");
/** "NCM 6109.10.00 · descrição" da tabela do Siscomex, ou só o código fora dela (spec 0019, R8). */
const ncmDoProduto = (p) => `NCM ${formatarNcm(p.ncm)}${p.descricaoNcm ? ` · ${p.descricaoNcm}` : ""}`;
const INDISPONIVEL = "Produto indisponível (desativado ou de outro emitente)";
/** O que o campo mostra com o produto escolhido. */
const rotuloProduto = (p) => (!p ? "" : p.descricao === undefined ? INDISPONIVEL : `${p.codigo} — ${p.descricao}`);

/**
 * Marca o produto da linha. `p` é o produto do cadastro ou, no reenvio de uma rejeitada cujo produto
 * não é mais deste emitente, só `{ id }`: fica escolhido como indisponível, com o aviso (R7).
 */
function escolherProduto(tr, p) {
  tr.produto = p ?? undefined;
  if (p) tr.dataset.produtoId = String(p.id);
  else delete tr.dataset.produtoId;
  campoProduto(tr).value = rotuloProduto(p);
}

/**
 * Relê os produtos das linhas (desativado ou alterado em Produtos desde a escolha). Só o cadastro
 * muda: o preço digitado na linha fica.
 */
async function atualizarProdutosDasLinhas() {
  const ids = [...new Set(linhas().map((tr) => produtoDa(tr)?.id).filter((id) => id !== undefined))];
  if (!ids.length) return;
  const achados = await invoke("produtos_por_id", { empresaId: emitenteAtual(), ids });
  const porId = new Map(achados.map((p) => [p.id, p]));
  for (const tr of linhas()) {
    const id = produtoDa(tr)?.id;
    if (id !== undefined) escolherProduto(tr, porId.get(id) ?? { id });
  }
}

/** Acrescenta uma linha: vazia, com quantidade 1, ou com `dados` da rejeitada (`produto` já lido). */
function adicionarLinha(dados = null) {
  if (linhas().length >= MAX_ITENS) return null;
  const tr = document.createElement("tr");
  tr.innerHTML = `
    <td><div class="busca"><input data-produto autocomplete="off" spellcheck="false" placeholder="Código ou descrição">
      <div class="resultados" hidden></div></div><p class="erro-campo" hidden></p>
      <div class="linha-info"><input data-info autocomplete="off" placeholder="Informações adicionais (opcional)" aria-describedby="emitir-info-ajuda">
        <button type="button" class="botao pequeno" data-aplicar-todos>Aplicar a todos</button></div></td>
    <td><input inputmode="numeric" maxlength="4" required autocomplete="off" spellcheck="false" data-campo="cfop"></td>
    <td><input inputmode="decimal" required autocomplete="off" data-campo="quantidade"></td>
    <td><input inputmode="decimal" required autocomplete="off" data-campo="preco"></td>
    <td class="num dado" data-campo="valor">—</td>
    <td><button type="button" class="botao pequeno perigo" data-remover>Remover</button></td>`;
  corpoLinhas.append(tr);
  ligarProduto(tr);
  escolherProduto(tr, dados?.produto ?? null);
  // O CFOP guardado na rejeitada vale no reenvio (CA23); sem ele, o do produto para o destino.
  campoCfop(tr).value = dados?.cfop ?? cfopDoProduto(dados?.produto);
  tr.querySelector('[data-campo="quantidade"]').value = dados ? dados.quantidade : "1";
  tr.querySelector('[data-campo="preco"]').value = dados ? dados.precoUnitario : "";
  // O texto guardado na nota vale no reenvio e na cópia (spec 0018, R9); vazio nas de antes da spec.
  campoInfo(tr).value = dados?.informacoesAdicionais ?? "";
  rotular();
  recalcular();
  return tr;
}

/** Busca do produto na linha (R5), com "Cadastrar novo produto…" no fim da lista (R6). */
function ligarProduto(tr) {
  const input = campoProduto(tr);
  const aoEscolher = (p) => {
    escolherProduto(tr, p);
    tr.querySelector('[data-campo="preco"]').value = precoDoProduto(p);
    campoCfop(tr).value = cfopDoProduto(p);
    // R2: o texto padrão do produto substitui o da linha, inclusive o editado.
    campoInfo(tr).value = p.informacoesAdicionais ?? "";
    recalcular();
    const info = p.informacoesAdicionais ? ` Informações adicionais: ${p.informacoesAdicionais}.` : "";
    anunciar(`Produto escolhido: ${rotuloProduto(p)}. Preço unitário ${precoDoProduto(p)}. CFOP ${cfopDoProduto(p)}.${info}`);
  };
  ligarCombobox(input, tr.querySelector(".resultados"), {
    rotulo: "Produtos",
    vazio: "Nenhum produto ativo encontrado.",
    contagem: (n) => (n === 1 ? "1 produto encontrado." : `${n} produtos encontrados.`),
    // Com o produto escolhido à vista, clicar ou descer a seta mostra os primeiros.
    termo: () => (input.value === rotuloProduto(produtoDa(tr)) ? "" : input.value.trim()),
    buscar: (termo) => {
      const empresaId = emitenteAtual();
      return empresaId ? invoke("buscar_produtos", { empresaId, termo }) : null;
    },
    opcao: (p) => `${esc(p.codigo)} — ${esc(p.descricao)}<small>R$ ${esc(precoDoProduto(p))} / ${esc(p.unidade)} · ${esc(ncmDoProduto(p))}</small>`,
    aoEscolher,
    acaoFinal: {
      texto: "Cadastrar novo produto…",
      aoEscolher: (termo) => {
        if (!emitenteAtual()) return toast("Escolha um emitente no topo.", true);
        // Salvo, o novo fica na linha com o preço dele; cancelar não muda a linha.
        abrirProduto(null, {
          descricao: termo === rotuloProduto(produtoDa(tr)) ? "" : termo,
          aoSalvar: (salvo) => {
            haProdutos = true;
            if (tr.isConnected) aoEscolher(salvo);
          },
        });
      },
    },
  });
  // Saindo do campo sem escolher, ele volta a mostrar o produto da linha.
  input.addEventListener("blur", () => {
    input.value = rotuloProduto(produtoDa(tr));
  });
  input.addEventListener("focus", () => input.select());
}

/** Rótulos acessíveis com o número da linha, refeitos quando uma linha sai. */
function rotular() {
  linhas().forEach((tr, i) => {
    const n = i + 1;
    campoProduto(tr).setAttribute("aria-label", `Produto da linha ${n}`);
    campoCfop(tr).setAttribute("aria-label", `CFOP da linha ${n}`);
    campoCfop(tr).setAttribute("aria-describedby", "emitir-cfop-ajuda");
    tr.querySelector('[data-campo="quantidade"]').setAttribute("aria-label", `Quantidade da linha ${n}`);
    tr.querySelector('[data-campo="preco"]').setAttribute("aria-label", `Preço unitário da linha ${n}`);
    campoInfo(tr).setAttribute("aria-label", `Informações adicionais da linha ${n}`);
    tr.querySelector("[data-aplicar-todos]").setAttribute("aria-label", `Aplicar as informações adicionais da linha ${n} a todas as linhas`);
    tr.querySelector("[data-remover]").setAttribute("aria-label", `Remover a linha ${n}`);
  });
}

/** Valor com até 4 casas em décimos de milésimo (BigInt); null se não for um número válido. */
function e4(texto) {
  const m = /^(\d+)(?:[.,](\d{1,4}))?$/.exec(texto.trim());
  return m ? BigInt(m[1]) * 10000n + BigInt((m[2] ?? "").padEnd(4, "0")) : null;
}

/**
 * Valor de cada linha e total, com a mesma conta do `nfe-xml` (quantidade × preço, meio para cima
 * ao centavo). Só uma prévia: a revisão é que vale. Marca produto indisponível e produto repetido.
 */
function recalcular() {
  let total = 0n;
  let completo = true;
  const vistos = new Map();
  linhas().forEach((tr, i) => {
    const produto = produtoDa(tr);
    const q = e4(tr.querySelector('[data-campo="quantidade"]').value);
    const p = e4(tr.querySelector('[data-campo="preco"]').value);
    const valor = q !== null && p !== null ? (q * p + 500000n) / 1000000n : null;
    tr.querySelector('[data-campo="valor"]').textContent = valor === null ? "—" : reais(Number(valor));
    if (valor === null) completo = false;
    else total += valor;
    let aviso = "";
    if (!produto) {
      // Linha ainda sem produto: o aviso só aparece ao revisar.
      aviso = tr.dataset.semProduto ? "Escolha o produto desta linha." : "";
    } else if (!produto.ativo) {
      aviso = "Produto desativado ou de outro emitente: troque o produto ou remova a linha.";
    } else if (vistos.has(produto.id)) {
      aviso = `Este produto já está na linha ${vistos.get(produto.id)}: ajuste a quantidade lá.`;
    } else {
      vistos.set(produto.id, i + 1);
    }
    if (produto) delete tr.dataset.semProduto;
    const erro = tr.querySelector(".erro-campo");
    erro.textContent = aviso;
    erro.hidden = !aviso;
    tr.classList.toggle("linha-invalida", Boolean(aviso));
    // aria-invalid="" vale como falso: o leitor de tela só anuncia com "true".
    if (aviso) campoProduto(tr).setAttribute("aria-invalid", "true");
    else campoProduto(tr).removeAttribute("aria-invalid");
  });
  const n = linhas().length;
  $("#emitir-total").textContent = completo && n ? reais(Number(total)) : "—";
  $("#emitir-adicionar").disabled = n >= MAX_ITENS || !haProdutos;
  $("#emitir-contagem").textContent =
    n >= MAX_ITENS ? `${n} itens: é o máximo de uma NF-e.` : `${n} ${n === 1 ? "item" : "itens"}`;
}

/**
 * Marca a linha citada numa mensagem do Rust ("linha N: …") e põe o foco no campo dela: o CFOP ou as
 * informações adicionais quando o erro é deles, senão o produto.
 */
function marcarLinhaDoErro(mensagem) {
  const m = /linha (\d+): (CFOP|informações adicionais)?/.exec(String(mensagem));
  const tr = m ? linhas()[Number(m[1]) - 1] : null;
  if (tr) {
    tr.classList.add("linha-invalida");
    const campo = m[2] === "CFOP" ? campoCfop(tr) : m[2] ? campoInfo(tr) : campoProduto(tr);
    campo.focus();
  }
}

$("#emitir-adicionar").addEventListener("click", () => {
  adicionarLinha()?.querySelector("[data-produto]").focus();
});

// R3: copia o texto da linha (mesmo vazio) para todas as outras; o cadastro não muda.
corpoLinhas.addEventListener("click", (ev) => {
  const botao = ev.target.closest("[data-aplicar-todos]");
  if (!botao) return;
  const origem = botao.closest("tr");
  const outras = linhas().filter((tr) => tr !== origem);
  for (const tr of outras) campoInfo(tr).value = campoInfo(origem).value;
  if (outras.length) {
    anunciar(outras.length === 1 ? "Texto aplicado à outra linha." : `Texto aplicado às outras ${outras.length} linhas.`);
  }
});

corpoLinhas.addEventListener("click", (ev) => {
  const botao = ev.target.closest("[data-remover]");
  if (!botao) return;
  const tr = botao.closest("tr");
  const seguinte = tr.nextElementSibling ?? tr.previousElementSibling;
  tr.remove();
  rotular();
  recalcular();
  (seguinte?.querySelector("[data-remover]") ?? $("#emitir-adicionar")).focus();
});

corpoLinhas.addEventListener("input", (ev) => {
  if (ev.target.dataset.campo) recalcular();
});

// ---------------------------------------------------------------- destinatário (spec 0010, R3, R4, R7)

const termoDestinatario = $("#emitir-destinatario");
const textoDestinatario = (d) => (d.documento ? `${d.nome} — ${documento(d.documento)}` : d.nome);

/**
 * Escolhe o destinatário (ou volta para a busca, com null). `aviso` aparece junto da escolha: o
 * destinatário de uma rejeitada que não está mais ativo (R7).
 */
function escolherDestinatario(d, aviso = "") {
  destinatario = d;
  // Outra UF muda o `idDest`: as linhas voltam ao CFOP do produto para o novo destino (R11).
  const novo = idDestDe(d);
  if (novo !== idDest) {
    idDest = novo;
    for (const tr of linhas()) campoCfop(tr).value = cfopDoProduto(produtoDa(tr));
  }
  $("#emitir-destinatario-escolhido").hidden = !d;
  $("#emitir-destinatario-busca").hidden = !!d;
  $("#emitir-destinatario-resultados").hidden = true;
  termoDestinatario.value = "";
  limparErro(termoDestinatario);
  if (d) $("#emitir-destinatario-texto").textContent = textoDestinatario(d);
  const p = $("#emitir-destinatario-aviso");
  p.textContent = aviso;
  p.hidden = !aviso;
  ajustarConsumidor();
}

ligarCombobox(termoDestinatario, $("#emitir-destinatario-resultados"), {
  rotulo: "Destinatários",
  vazio: "Nenhum destinatário ativo encontrado.",
  contagem: (n) => (n === 1 ? "1 destinatário encontrado." : `${n} destinatários encontrados.`),
  buscar: (termo) => {
    const empresaId = emitenteAtual();
    return empresaId ? invoke("buscar_destinatarios", { empresaId, termo }) : null;
  },
  opcao: (d) => `${esc(d.nome)}<small>${esc(documento(d.documento))}</small>`,
  aoEscolher: (d) => {
    escolherDestinatario(d);
    anunciar(`Destinatário escolhido: ${textoDestinatario(d)}.`);
    $("#emitir-destinatario-trocar").focus();
  },
});

$("#emitir-destinatario-trocar").addEventListener("click", () => {
  escolherDestinatario(null);
  termoDestinatario.focus();
});

$("#emitir-novo-destinatario").addEventListener("click", (ev) => {
  ev.preventDefault();
  if (!emitenteAtual()) return toast("Escolha um emitente no topo.", true);
  // Salvo, o novo fica escolhido; cancelar não muda a emissão (R4).
  abrirDestinatario(null, (salvo) => escolherDestinatario(salvo));
});

/** Venda a não contribuinte (indIEDest 9) é sempre a consumidor final (regra 696). */
function ajustarConsumidor() {
  const forcado = destinatario?.indIeDest === 9;
  if (forcado) campo("consumidorFinal").checked = true;
  campo("consumidorFinal").disabled = forcado;
  $("#emitir-consumidor-ajuda").textContent = forcado
    ? "Destinatário não contribuinte: a venda é sempre a consumidor final."
    : "";
}

/** A mesma normalização do Rust (spec 0014, R2): quebras de linha e tabulações viram espaço, sem espaços repetidos nem nas pontas. */
const normalizarInformacoes = (texto) => texto.replace(/\r\n|[\r\n\t]/g, " ").split(" ").filter(Boolean).join(" ");

/** Contador do campo das informações complementares, sobre o texto normalizado (spec 0014, R1). */
function atualizarContadorInformacoes() {
  const n = [...normalizarInformacoes(campo("informacoesComplementares").value)].length;
  const restantes = MAX_INFORMACOES - n;
  const contador = $("#emitir-complementares-contador");
  contador.textContent = restantes >= 0
    ? `${restantes.toLocaleString("pt-BR")} de 4.500 caracteres restantes`
    : `${(-restantes).toLocaleString("pt-BR")} caracteres acima do limite de 4.500`;
  contador.classList.toggle("alerta", restantes < 0);
}
campo("informacoesComplementares").addEventListener("input", atualizarContadorInformacoes);

function limpar() {
  form.reset();
  limparErro(campo("informacoesComplementares"));
  atualizarContadorInformacoes();
  reenvio = null;
  copia = null;
  escolherDestinatario(null);
  $("#erro-emitir").hidden = true;
  campo("naturezaOperacao").value = opcoes?.naturezaPadrao ?? "";
  campo("formaPagamento").value = "17";
  corpoLinhas.replaceChildren();
  if (haProdutos) adicionarLinha();
  ajustarConsumidor();
  recalcular();
  mostrarReenvio();
}
$("#emitir-limpar").addEventListener("click", limpar);

function mostrarReenvio() {
  const aviso = $("#emitir-reenvio");
  aviso.hidden = !reenvio;
  if (reenvio) {
    aviso.innerHTML = `<span>Corrigindo a nota rejeitada série ${reenvio.serie} número ${reenvio.numero}: o reenvio usa
      a mesma série e o mesmo número, com uma chave nova.</span>`;
  }
  $("#emitir-revisar").textContent = reenvio ? "Revisar o reenvio" : "Revisar";
  mostrarCopia();
}

/** Spec 0016, R5: a cópia de uma nota de outro ambiente avisa onde a nova será emitida. */
function mostrarCopia() {
  const aviso = $("#emitir-copia");
  const atual = ambienteAtual();
  const outro = Boolean(copia && emitenteAtual() && copia.ambiente !== atual);
  aviso.hidden = !outro;
  aviso.innerHTML = outro
    ? `<span>Cópia de uma nota de ${esc(nomeAmbiente(copia.ambiente))}: esta nota será emitida em ${esc(nomeAmbiente(atual))}.</span>`
    : "";
}

/** Chamado pelo detalhe da nota rejeitada: abre o formulário com os dados da última tentativa. */
export async function corrigirEReenviar(nota, formulario) {
  irPara("emitir");
  // As listas de escolha precisam estar carregadas antes de marcar o destinatário e os produtos.
  await carregar();
  reenvio = { notaId: nota.id, serie: nota.serie, numero: nota.numero, ambiente: nota.ambiente };
  if (formulario) await preencherComNota(nota, formulario);
  ajustarConsumidor();
  mostrarReenvio();
}

/**
 * A tela Emitir tem algo que a cópia substituiria (spec 0016, R4): destinatário escolhido, linha com
 * produto ou a correção de uma rejeitada.
 */
export function emitirPreenchida() {
  return Boolean(destinatario || reenvio || linhas().some((tr) => produtoDa(tr)));
}

/**
 * "Copiar" do detalhe da nota (spec 0016, R2 a R5): a tela Emitir abre limpa, numa emissão nova (não
 * é reenvio), com o destinatário, as linhas e o resto do formulário da nota.
 */
export async function copiarNota(nota, formulario) {
  irPara("emitir");
  await carregar();
  limpar();
  await preencherComNota(nota, formulario);
  copia = { ambiente: nota.ambiente };
  ajustarConsumidor();
  mostrarReenvio();
}

/** Preenche a tela com o formulário guardado numa nota (reenvio da rejeitada e cópia). */
async function preencherComNota(nota, formulario) {
  await escolherDestinatarioDaNota(nota, formulario.destinatarioId);
  // Descrição, NCM e unidade vêm do cadastro atual; quantidade e preço, da nota (R5). Produto
  // desativado fica escolhido com o aviso; o de outro emitente, como indisponível (spec 0010, R7).
  const ids = [...new Set(formulario.itens.map((l) => l.produtoId))];
  const achados = await invoke("produtos_por_id", { empresaId: emitenteAtual(), ids });
  const porId = new Map(achados.map((p) => [p.id, p]));
  corpoLinhas.replaceChildren();
  for (const l of formulario.itens) adicionarLinha({ ...l, produto: porId.get(l.produtoId) ?? { id: l.produtoId } });
  campo("naturezaOperacao").value = formulario.naturezaOperacao;
  campo("formaPagamento").value = formulario.formaPagamento;
  campo("consumidorFinal").checked = formulario.consumidorFinal;
  // O texto guardado na nota, editável (spec 0014, R6); vazio nas notas de antes da spec.
  campo("informacoesComplementares").value = formulario.informacoesComplementares ?? "";
  // Sem a marca de erro de uma revisão anterior: o texto guardado é outro.
  limparErro(campo("informacoesComplementares"));
  atualizarContadorInformacoes();
}

/**
 * "Emitir outra para este destinatário", do detalhe de uma nota autorizada (spec 0010, R17): a tela
 * Emitir abre limpa com o destinatário escolhido.
 */
export async function emitirPara(destinatarioId) {
  irPara("emitir");
  await carregar();
  limpar();
  const d = await invoke("destinatario_por_id", { empresaId: emitenteAtual(), id: destinatarioId });
  if (d?.ativo) {
    escolherDestinatario(d);
    // O próximo passo é o produto da primeira linha.
    linhas()[0]?.querySelector("[data-produto]")?.focus();
  } else {
    toast("O destinatário desta nota não está mais ativo: escolha outro.", true);
  }
}

/**
 * Destinatário da rejeitada (R7): fica escolhido mesmo desativado ou de outro emitente, com o aviso;
 * a revisão no Rust recusa como hoje.
 */
async function escolherDestinatarioDaNota(nota, id) {
  const d = await invoke("destinatario_por_id", { empresaId: emitenteAtual(), id });
  if (d?.ativo) return escolherDestinatario(d);
  escolherDestinatario(d ?? { id, nome: nota.destinatarioNome ?? `Destinatário ${id}`, documento: "" },
    "Destinatário desativado ou de outro emitente: troque");
}

function lerFormulario() {
  return {
    destinatarioId: destinatario.id,
    itens: linhas().map((tr) => ({
      produtoId: produtoDa(tr)?.id ?? null,
      quantidade: tr.querySelector('[data-campo="quantidade"]').value.trim(),
      precoUnitario: tr.querySelector('[data-campo="preco"]').value.trim(),
      cfop: campoCfop(tr).value.trim(),
      // Como foi digitado: o Rust normaliza e valida (spec 0018, R4 e R5).
      informacoesAdicionais: campoInfo(tr).value,
    })),
    naturezaOperacao: campo("naturezaOperacao").value.trim(),
    formaPagamento: campo("formaPagamento").value,
    consumidorFinal: campo("consumidorFinal").checked,
    // Vai como foi digitado: o Rust normaliza e valida (spec 0014, R2 e R3).
    informacoesComplementares: campo("informacoesComplementares").value,
  };
}

// ---------------------------------------------------------------- atalhos (spec 0016, R11, R12)

/** No macOS, ⌘ no lugar de Ctrl. */
const MAC = /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
const MODIFICADOR = MAC ? "⌘" : "Ctrl";

$("#emitir-atalhos").textContent = `Atalhos: ${MODIFICADOR}+I adiciona item · ${MODIFICADOR}+Enter revisa`;
for (const [botao, tecla, acao] of [
  ["#emitir-adicionar", "I", "Adiciona uma linha de item"],
  ["#emitir-revisar", "Enter", "Revisa a nota antes de emitir"],
]) {
  $(botao).title = `${acao} (${MODIFICADOR}+${tecla})`;
  $(botao).setAttribute("aria-keyshortcuts", `${MAC ? "Meta" : "Control"}+${tecla}`);
}

/** Os atalhos valem com a tela Emitir visível, a emissão disponível e nenhum diálogo aberto. */
function atalhosValem() {
  const tela = form.closest("[data-tela]");
  return Boolean(tela && !tela.hidden && !form.hidden && !document.querySelector("dialog[open]"));
}

document.addEventListener("keydown", (ev) => {
  const modificador = MAC ? ev.metaKey && !ev.ctrlKey : ev.ctrlKey && !ev.metaKey;
  if (!modificador || ev.altKey || ev.shiftKey || ev.isComposing || ev.defaultPrevented) return;
  const adicionar = ev.key.toLowerCase() === "i";
  if ((!adicionar && ev.key !== "Enter") || !atalhosValem()) return;
  ev.preventDefault();
  if (!adicionar) {
    // O mesmo que "Revisar", também de dentro das informações complementares.
    form.requestSubmit($("#emitir-revisar"));
    return;
  }
  // Uma lista de busca aberta fecha antes da linha nova.
  for (const lista of form.querySelectorAll(".resultados")) lista.hidden = true;
  // Como o botão: sem produto ativo ou no limite de 990 linhas, nada (a contagem já avisa o limite).
  if ($("#emitir-adicionar").disabled) return;
  adicionarLinha()?.querySelector("[data-produto]").focus();
});

// ---------------------------------------------------------------- revisão (R6)

form.addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const erro = $("#erro-emitir");
  erro.hidden = true;
  if (!destinatario) {
    // Sem destinatário, o erro aparece junto do campo (spec 0010, R3).
    marcarErro(termoDestinatario, "Escolha o destinatário da nota.");
    termoDestinatario.focus();
    return;
  }
  // Linha sem produto: o aviso aparece na linha, com o foco no campo dela (spec 0010, R5).
  const vazia = linhas().find((tr) => !produtoDa(tr));
  if (vazia) {
    vazia.dataset.semProduto = "1";
    recalcular();
    campoProduto(vazia).focus();
    return;
  }
  const formulario = lerFormulario();
  try {
    const r = await chamar("preparar_emissao", { empresaId: emitenteAtual(), formulario });
    revisada = { empresaId: emitenteAtual(), formulario, ambiente: r.ambiente, serie: r.serie, numero: r.numero, reenvio };
    mostrarRevisao(r);
  } catch (e) {
    if (!erroNoCampo(e, CAMPOS_EMISSAO, form)) {
      mostrarErro(erro, e);
      marcarLinhaDoErro(e);
    }
  }
});

const caixa = (legenda, valor, colunas = 3, classe = "") =>
  `<div class="caixa c${colunas} ${classe}"><span class="legenda">${esc(legenda)}</span><span class="valor">${valor}</span></div>`;

function mostrarRevisao(r) {
  const serie = reenvio ? reenvio.serie : r.serie;
  const numero = reenvio ? reenvio.numero : r.numero;
  // O reenvio vai ao ambiente da nota; a emissão, ao do emitente (spec 0008, R6, R10).
  const ambiente = reenvio ? reenvio.ambiente : r.ambiente;
  $("#revisao-ajuda").textContent = `Ao confirmar, o número é reservado e a NF-e vai para ${destinoSefaz(ambiente)}.`;
  $("#revisao-quadro").innerHTML = `
    <div class="quadro">
      <div class="titulo-quadro">NF-e modelo 55 · ${esc(nomeAmbiente(ambiente))} SP${seloHomologacao(ambiente)}</div>
      ${caixa("Série", esc(serie), 2)}${caixa("Número", esc(numero), 2)}
      ${caixa("Natureza da operação", esc(r.naturezaOperacao), 8)}
      ${caixa("Emitente", `${esc(r.emitente)}<br><span class="dado">${esc(documento(r.emitenteCnpj))}</span>`, 6)}
      ${caixa("Destinatário", `${esc(r.destinatario)}<br><span class="dado">${esc(documento(r.destinatarioDocumento))}</span>`, 6)}
    </div>
    <div class="quadro">
      <div class="titulo-quadro">Itens (${r.itens.length})</div>
      <div class="itens-revisao"><table>
        <thead><tr><th scope="col" class="num">Nº</th><th scope="col">Código</th><th scope="col">Descrição</th><th scope="col">NCM</th>
          <th scope="col">CFOP</th><th scope="col">Situação</th>
          <th scope="col" class="num">Quantidade</th><th scope="col" class="num">Preço unitário</th><th scope="col" class="num">Valor</th></tr></thead>
        <tbody>${r.itens
          .map(
            (it, i) => `<tr><td class="num dado">${i + 1}</td><td class="texto">${esc(it.codigo)}</td><td class="texto">${esc(it.descricao)}${it.informacoesAdicionais ? `<br><small class="info-adicional">${esc(it.informacoesAdicionais)}</small>` : ""}</td>
              <td class="dado">${esc(it.ncm)}</td><td class="dado">${esc(it.cfop)}</td>
              <td class="texto">${esc(it.situacao)}${it.icms.length ? `<br><small class="dado">${it.icms.map(esc).join("; ")}</small>` : ""}</td>
              <td class="num dado">${esc(decimalE4(it.quantidadeE4))} ${esc(it.unidade)}</td>
              <td class="num dado">R$ ${esc(decimalE4(it.precoUnitarioE4))}</td><td class="num dado">R$ ${esc(reais(it.valorCentavos))}</td></tr>`,
          )
          .join("")}</tbody>
      </table></div>
    </div>
    <div class="quadro">
      <div class="titulo-quadro">Pagamento e tributos</div>
      ${caixa("Forma de pagamento", esc(r.formaPagamento), 4)}
      ${caixa("Consumidor final", r.consumidorFinal ? "Sim" : "Não", 2)}
      ${caixa("Valor total", `R$ ${esc(reais(r.valorTotalCentavos))}`, 6, "total")}
      ${r.ibsCbsInformado
        ? caixa("IBS total (soma dos itens)", `<span class="dado">R$ ${esc(reais(r.ibsCentavos))}</span>`, 6) +
          caixa("CBS total (soma dos itens)", `<span class="dado">R$ ${esc(reais(r.cbsCentavos))}</span>`, 6)
        : ""}
      ${crtAtual() === 3
        ? caixa("Base do ICMS (soma dos itens)", `<span class="dado">R$ ${esc(reais(r.icmsBaseCentavos))}</span>`, 6) +
          caixa("ICMS total (soma dos itens)", `<span class="dado">R$ ${esc(reais(r.icmsCentavos))}</span>`, 6)
        : ""}
      ${r.creditoSnCentavos
        ? caixa("Crédito do ICMS no Simples", `<span class="dado">R$ ${esc(reais(r.creditoSnCentavos))}</span>`, 12)
        : ""}
      ${caixa("Tributos", `<ul>${r.tributos.map((t) => `<li>${esc(t)}</li>`).join("")}</ul>`, 12)}
    </div>
    ${r.informacoesComplementares
      ? `<div class="quadro">
          <div class="titulo-quadro">Informações complementares</div>
          ${caixa("Como sai na nota e no DANFE", esc(r.informacoesComplementares), 12)}
        </div>`
      : ""}
    ${r.avisos.map((a) => `<div class="aviso atencao" role="status"><span>${esc(a)}</span></div>`).join("")}`;
  $("#erro-revisao").hidden = true;
  $("#revisao-confirmar").disabled = false;
  $("#dlg-revisao").showModal();
}

// ---------------------------------------------------------------- confirmar (R7, R8, R9)

$("#form-revisao").addEventListener("submit", async (ev) => {
  if (ev.submitter?.value !== "confirmar") {
    revisada = null;
    return;
  }
  ev.preventDefault();
  const botao = $("#revisao-confirmar");
  // Um clique só: o botão trava até a resposta (o Rust também recusa a segunda emissão).
  if (botao.disabled || !revisada) return;
  botao.disabled = true;
  botao.textContent = "Enviando à SEFAZ…";
  const erro = $("#erro-revisao");
  erro.hidden = true;
  try {
    const nota = revisada.reenvio
      ? await chamar("reenviar_nota", {
          empresaId: revisada.empresaId,
          notaId: revisada.reenvio.notaId,
          formulario: revisada.formulario,
        })
      : await chamar("confirmar_emissao", {
          empresaId: revisada.empresaId,
          formulario: revisada.formulario,
          ambienteEsperado: revisada.ambiente,
          serieEsperada: revisada.serie,
          numeroEsperado: revisada.numero,
        });
    revisada = null;
    $("#dlg-revisao").close();
    limpar();
    avisarDesfecho(nota);
    avisarPasta(nota);
    irPara("notas");
    document.dispatchEvent(new CustomEvent("abrir-nota", { detail: nota.id }));
  } catch (e) {
    mostrarErro(erro, e);
  } finally {
    botao.textContent = "Confirmar e emitir";
  }
});

function avisarDesfecho(n) {
  const id = `Série ${n.serie} número ${n.numero}`;
  if (n.situacao === "autorizada") toast(`${id}: autorizada (protocolo ${n.protocolo}).`);
  else if (n.situacao === "denegada") toast(`${id}: uso denegado pela SEFAZ.`, true);
  else if (n.situacao === "rejeitada") toast(`${id}: rejeitada — ${n.xMotivo ?? ""}`, true);
  else toast(`${id}: situação incerta. Use "Consultar na SEFAZ" antes de emitir outra.`, true);
}
