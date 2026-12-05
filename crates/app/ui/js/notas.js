// Notas do emitente (spec 0003, R9 a R12): lista, detalhe com o histórico de tentativas e as ações
// "Corrigir e reenviar" (rejeitada), "Consultar na SEFAZ" (incerta) e "Exportar" (autorizada ou
// denegada). O app nunca reenvia sozinho.

import { $, chamar, dataHora, esc, invoke, reais, toast } from "./util.js";
import { emitenteAtual } from "./navegacao.js";
import { corrigirEReenviar } from "./emitir.js";

const ROTULOS = {
  enviando: "Enviando",
  autorizada: "Autorizada",
  denegada: "Denegada",
  rejeitada: "Rejeitada",
  incerta: "Situação incerta",
};

let notas = [];
/** Detalhe aberto (resposta de `detalhe_nota`). */
let atual = null;

document.addEventListener("emitente", () => carregarNotas().catch((e) => toast(String(e), true)));
document.addEventListener("tela", (ev) => {
  if (ev.detail === "notas") carregarNotas().catch((e) => toast(String(e), true));
});
document.addEventListener("abrir-nota", (ev) => abrirNota(ev.detail).catch((e) => toast(String(e), true)));

const selo = (s) => `<span class="selo ${esc(s)}">${esc(ROTULOS[s] ?? s)}</span>`;

async function carregarNotas() {
  const empresaId = emitenteAtual();
  const corpo = $("#lista-notas");
  if (!empresaId) {
    notas = [];
    corpo.innerHTML = `<tr><td colspan="6" class="vazio">Cadastre um emitente e escolha-o no topo.</td></tr>`;
    return;
  }
  notas = await invoke("listar_notas", { empresaId });
  corpo.innerHTML = notas.length
    ? notas
        .map(
          (n, i) => `<tr>
        <td class="dado">${esc(n.serie)} / ${esc(n.numero)}</td>
        <td>${esc(n.destinatarioNome)}</td>
        <td class="num">${esc(reais(n.valorTotalCentavos))}</td>
        <td class="dado">${esc(dataHora(n.emitidaEm))}</td>
        <td>${selo(n.situacao)}</td>
        <td><button type="button" class="botao pequeno" data-i="${i}">Abrir</button></td>
      </tr>`,
        )
        .join("")
    : `<tr><td colspan="6" class="vazio">Nenhuma nota emitida por este emitente.</td></tr>`;
}

$("#lista-notas").addEventListener("click", (ev) => {
  const b = ev.target.closest("button[data-i]");
  if (b) abrirNota(notas[Number(b.dataset.i)].id).catch((e) => toast(String(e), true));
});

async function abrirNota(id) {
  atual = await invoke("detalhe_nota", { notaId: id });
  renderizar();
  if (!$("#dlg-nota").open) $("#dlg-nota").showModal();
}

function orientacao(n) {
  switch (n.situacao) {
    case "autorizada":
      return `<div class="aviso ok"><span>Autorizada. Exporte o XML e o DANFE para guardar e enviar ao destinatário.</span></div>`;
    case "denegada":
      return `<div class="aviso erro"><span>Uso denegado: o número foi consumido e não há DANFE. Exporte o XML para guardar.</span></div>`;
    case "rejeitada":
      return n.reenviavel
        ? `<div class="aviso atencao"><span>Rejeitada. Corrija e reenvie: a série e o número continuam os mesmos.</span></div>`
        : `<div class="aviso erro"><span>Rejeitada sem reenvio: este número já foi usado fora deste app. Emita com o próximo número.</span></div>`;
    case "incerta":
      return `<div class="aviso atencao"><span>Não se sabe se a SEFAZ autorizou. Use "Consultar na SEFAZ";
        nada é reenviado automaticamente, e outra emissão deste emitente fica bloqueada até resolver.</span></div>`;
    default:
      return `<div class="aviso atencao"><span>Envio em andamento.</span></div>`;
  }
}

function renderizar() {
  const n = atual.nota;
  $("#titulo-nota").textContent = `NF-e série ${n.serie} número ${n.numero}`;
  $("#nota-resumo").textContent = `${n.destinatarioNome} · R$ ${reais(n.valorTotalCentavos)} · emitida em ${dataHora(n.emitidaEm)}`;
  $("#nota-situacao").innerHTML = `<p>${selo(n.situacao)}</p>${orientacao(n)}`;
  const linhas = [
    ["Chave de acesso", `<span class="dado">${esc(n.chave)}</span>`],
    ["Protocolo", n.protocolo ? `<span class="dado">${esc(n.protocolo)}</span>` : "—"],
    ["Itens", atual.quantidadeItens != null ? esc(atual.quantidadeItens) : "—"],
    ["Último retorno", n.cStat != null ? `cStat ${esc(n.cStat)} — ${esc(n.xMotivo ?? "")}` : esc(n.xMotivo ?? "—")],
  ];
  $("#nota-dados").innerHTML = `<div class="quadro">${linhas
    .map(
      ([l, v]) =>
        `<div class="caixa c12"><span class="legenda">${esc(l)}</span><span class="valor">${v}</span></div>`,
    )
    .join("")}</div>`;
  $("#nota-tentativas").innerHTML = atual.tentativas
    .map(
      (t) => `<tr>
        <td class="dado">${esc(dataHora(t.criadaEm))}</td>
        <td class="dado" title="${esc(t.chave)}">${esc(t.chave)}</td>
        <td>${t.cStat != null ? `cStat ${esc(t.cStat)} — ${esc(t.xMotivo ?? "")}` : esc(t.falha ?? t.xMotivo ?? "sem retorno")}</td>
      </tr>`,
    )
    .join("");
  $("#nota-reenviar").hidden = !atual.podeReenviar;
  $("#nota-consultar").hidden = !atual.podeConsultar;
  $("#nota-exportar").hidden = !atual.podeExportar;
  $("#nota-exportar").textContent = n.situacao === "denegada" ? "Exportar XML…" : "Exportar XML e DANFE…";
}

$("#nota-reenviar").addEventListener("click", () => {
  $("#dlg-nota").close();
  corrigirEReenviar(atual.nota, atual.formulario).catch((e) => toast(String(e), true));
});

$("#nota-consultar").addEventListener("click", async () => {
  const botao = $("#nota-consultar");
  botao.disabled = true;
  botao.textContent = "Consultando…";
  try {
    const n = await chamar("consultar_nota", { empresaId: atual.nota.empresaId, notaId: atual.nota.id });
    toast(n.situacao === "incerta" ? "A situação continua incerta; consulte de novo mais tarde." : `Nota ${ROTULOS[n.situacao].toLowerCase()}.`, n.situacao !== "autorizada");
    await abrirNota(n.id);
    await carregarNotas();
  } catch (e) {
    toast(String(e), true);
  } finally {
    botao.disabled = false;
    botao.textContent = "Consultar na SEFAZ";
  }
});

$("#nota-exportar").addEventListener("click", async () => {
  try {
    const r = await chamar("exportar_nota", { empresaId: atual.nota.empresaId, notaId: atual.nota.id });
    if (r) toast(`Exportado: ${r.arquivos.join(", ")}.`);
  } catch (e) {
    toast(String(e), true);
  }
});
