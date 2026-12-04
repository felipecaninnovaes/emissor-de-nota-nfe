// Emissão (spec 0003, R5 a R9): formulário, revisão sem gravar nada e confirmação, que reserva o
// número e envia à homologação SP. Também serve para corrigir e reenviar a nota rejeitada.

import { $, chamar, decimalE4, documento, esc, invoke, mostrarErro, reais, toast } from "./util.js";
import { emitenteAtual, irPara } from "./navegacao.js";
import { quandoEntrar } from "./trava.js";

const form = $("#form-emitir");
const campo = (nome) => form.elements.namedItem(nome);

let opcoes = null;
let destinatarios = [];
let produtos = [];
/** Número da revisão: a confirmação é recusada se a numeração mudou desde então. */
let revisada = null;
/** Corrigindo uma rejeitada: `{ notaId, serie, numero }`; null numa emissão nova. */
let reenvio = null;

quandoEntrar(async () => {
  opcoes = await invoke("opcoes_emissao");
  campo("formaPagamento").innerHTML = opcoes.formasPagamento
    .map((f) => `<option value="${esc(f.codigo)}">${esc(f.codigo)} — ${esc(f.texto)}</option>`)
    .join("");
  limpar();
});

document.addEventListener("emitente", () => {
  reenvio = null;
  carregar().catch((e) => toast(String(e), true));
});
document.addEventListener("tela", (ev) => {
  if (ev.detail === "emitir") carregar().catch((e) => toast(String(e), true));
});

/** Disponibilidade (R1, R10) e as listas de escolha, só com os ativos (CA6). */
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
    invoke("listar_destinatarios", { empresaId, incluirDesativados: false }),
    invoke("listar_produtos", { empresaId, incluirDesativados: false }),
  ]);
  destinatarios = dests;
  produtos = prods;
  const faltam = [];
  if (!dests.length) faltam.push("cadastre um destinatário em Destinatários");
  if (!prods.length) faltam.push("cadastre um produto em Produtos");
  const motivos = [...disp.motivos, ...faltam];
  aviso.innerHTML = motivos.length
    ? `<div class="aviso atencao" role="status"><span><strong>Emissão indisponível.</strong><ul>${motivos
        .map((m) => `<li>${esc(m)}</li>`)
        .join("")}</ul></span></div>`
    : "";
  form.hidden = motivos.length > 0;
  preencherEscolhas();
  mostrarReenvio();
}

function preencherEscolhas() {
  const destAnterior = campo("destinatarioId").value;
  const prodAnterior = campo("produtoId").value;
  campo("destinatarioId").innerHTML = destinatarios
    .map((d) => `<option value="${d.id}">${esc(d.nome)} — ${esc(documento(d.documento))}</option>`)
    .join("");
  campo("produtoId").innerHTML = produtos
    .map((p) => `<option value="${p.id}">${esc(p.codigo)} — ${esc(p.descricao)}</option>`)
    .join("");
  if (destinatarios.some((d) => String(d.id) === destAnterior)) campo("destinatarioId").value = destAnterior;
  if (produtos.some((p) => String(p.id) === prodAnterior)) campo("produtoId").value = prodAnterior;
  else sugerirPreco();
  ajustarConsumidor();
}

function sugerirPreco() {
  const p = produtos.find((x) => String(x.id) === campo("produtoId").value);
  if (p) campo("precoUnitario").value = decimalE4(p.precoE4).replace(/\./g, "");
}

/** Venda a não contribuinte (indIEDest 9) é sempre a consumidor final (regra 696). */
function ajustarConsumidor() {
  const d = destinatarios.find((x) => String(x.id) === campo("destinatarioId").value);
  const forcado = d?.indIeDest === 9;
  if (forcado) campo("consumidorFinal").checked = true;
  campo("consumidorFinal").disabled = forcado;
  $("#emitir-consumidor-ajuda").textContent = forcado
    ? "Destinatário não contribuinte: a venda é sempre a consumidor final."
    : "";
}

campo("produtoId").addEventListener("change", sugerirPreco);
campo("destinatarioId").addEventListener("change", ajustarConsumidor);

function limpar() {
  form.reset();
  reenvio = null;
  $("#erro-emitir").hidden = true;
  campo("naturezaOperacao").value = opcoes?.naturezaPadrao ?? "";
  campo("formaPagamento").value = "17";
  preencherEscolhas();
  sugerirPreco();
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
}

/** Chamado pelo detalhe da nota rejeitada: abre o formulário com os dados da última tentativa. */
export async function corrigirEReenviar(nota, formulario) {
  irPara("emitir");
  // As listas de escolha precisam estar carregadas antes de marcar o destinatário e o produto.
  await carregar();
  reenvio = { notaId: nota.id, serie: nota.serie, numero: nota.numero };
  if (formulario) {
    campo("destinatarioId").value = String(formulario.destinatarioId);
    campo("produtoId").value = String(formulario.produtoId);
    campo("quantidade").value = formulario.quantidade;
    campo("precoUnitario").value = formulario.precoUnitario;
    campo("naturezaOperacao").value = formulario.naturezaOperacao;
    campo("formaPagamento").value = formulario.formaPagamento;
    campo("consumidorFinal").checked = formulario.consumidorFinal;
  }
  ajustarConsumidor();
  mostrarReenvio();
}

function lerFormulario() {
  return {
    destinatarioId: Number(campo("destinatarioId").value),
    produtoId: Number(campo("produtoId").value),
    quantidade: campo("quantidade").value.trim(),
    precoUnitario: campo("precoUnitario").value.trim(),
    naturezaOperacao: campo("naturezaOperacao").value.trim(),
    formaPagamento: campo("formaPagamento").value,
    consumidorFinal: campo("consumidorFinal").checked,
  };
}

// ---------------------------------------------------------------- revisão (R6)

form.addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const erro = $("#erro-emitir");
  erro.hidden = true;
  const formulario = lerFormulario();
  try {
    const r = await chamar("preparar_emissao", { empresaId: emitenteAtual(), formulario });
    revisada = { empresaId: emitenteAtual(), formulario, numero: r.numero, reenvio };
    mostrarRevisao(r);
  } catch (e) {
    mostrarErro(erro, e);
  }
});

const caixa = (legenda, valor, colunas = 3, classe = "") =>
  `<div class="caixa ${classe}" style="grid-column: span ${colunas}"><span class="legenda">${esc(legenda)}</span><span class="valor">${valor}</span></div>`;

function mostrarRevisao(r) {
  const serie = reenvio ? reenvio.serie : r.serie;
  const numero = reenvio ? reenvio.numero : r.numero;
  const it = r.item;
  $("#revisao-quadro").innerHTML = `
    <div class="quadro">
      <div class="titulo-quadro">NF-e modelo 55 · homologação SP</div>
      ${caixa("Série", esc(serie), 2)}${caixa("Número", esc(numero), 2)}
      ${caixa("Natureza da operação", esc(r.naturezaOperacao), 8)}
      ${caixa("Emitente", `${esc(r.emitente)}<br><span class="dado">${esc(documento(r.emitenteCnpj))}</span>`, 6)}
      ${caixa("Destinatário", `${esc(r.destinatario)}<br><span class="dado">${esc(documento(r.destinatarioDocumento))}</span>`, 6)}
    </div>
    <div class="quadro">
      <div class="titulo-quadro">Item</div>
      ${caixa("Código", esc(it.codigo), 2)}${caixa("Descrição", esc(it.descricao), 4)}
      ${caixa("NCM", `<span class="dado">${esc(it.ncm)}</span>`, 2)}
      ${caixa("Quantidade", `<span class="dado">${esc(decimalE4(it.quantidadeE4))} ${esc(it.unidade)}</span>`, 2)}
      ${caixa("Preço unitário", `<span class="dado">R$ ${esc(decimalE4(it.precoUnitarioE4))}</span>`, 2)}
    </div>
    <div class="quadro">
      <div class="titulo-quadro">Pagamento e tributos</div>
      ${caixa("Forma de pagamento", esc(r.formaPagamento), 4)}
      ${caixa("Consumidor final", r.consumidorFinal ? "Sim" : "Não", 2)}
      ${caixa("Valor total", `R$ ${esc(reais(r.valorTotalCentavos))}`, 6, "total")}
      ${caixa("Tributos", `<ul>${r.tributos.map((t) => `<li>${esc(t)}</li>`).join("")}</ul>`, 12)}
    </div>`;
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
          numeroEsperado: revisada.numero,
        });
    revisada = null;
    $("#dlg-revisao").close();
    limpar();
    avisarDesfecho(nota);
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
