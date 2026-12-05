// Notas do emitente (spec 0003, R9 a R12): lista, detalhe com o histórico de tentativas e as ações
// "Corrigir e reenviar" (rejeitada), "Consultar na SEFAZ" (incerta) e "Exportar" (autorizada,
// denegada ou cancelada). Cancelamento (spec 0005): "Cancelar nota" (autorizada), o histórico dos
// pedidos e o "Consultar na SEFAZ" do cancelamento incerto. O app nunca reenvia sozinho.

import { $, chamar, dataHora, esc, invoke, mostrarErro, reais, toast } from "./util.js";
import { emitenteAtual } from "./navegacao.js";
import { corrigirEReenviar } from "./emitir.js";

const ROTULOS = {
  enviando: "Enviando",
  autorizada: "Autorizada",
  denegada: "Denegada",
  rejeitada: "Rejeitada",
  incerta: "Situação incerta",
  cancelada: "Cancelada",
};

/** Situação de cada pedido de cancelamento. */
const ROTULOS_CANCELAMENTO = {
  enviando: "Enviando",
  registrado: "Registrado",
  rejeitado: "Rejeitado",
  incerto: "Pendente de confirmação",
};
const SELO_CANCELAMENTO = { enviando: "enviando", registrado: "cancelada", rejeitado: "rejeitada", incerto: "incerta" };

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
  renderizarLista();
}

/** A lista com o filtro de situação (spec 0005, R8). */
function renderizarLista() {
  const corpo = $("#lista-notas");
  const filtro = $("#notas-filtro").value;
  const visiveis = notas.map((n, i) => [n, i]).filter(([n]) => !filtro || n.situacao === filtro);
  corpo.innerHTML = visiveis.length
    ? visiveis
        .map(
          ([n, i]) => `<tr>
        <td class="dado">${esc(n.serie)} / ${esc(n.numero)}</td>
        <td>${esc(n.destinatarioNome)}</td>
        <td class="num">${esc(reais(n.valorTotalCentavos))}</td>
        <td class="dado">${esc(dataHora(n.emitidaEm))}</td>
        <td>${selo(n.situacao)}</td>
        <td><button type="button" class="botao pequeno" data-i="${i}">Abrir</button></td>
      </tr>`,
        )
        .join("")
    : `<tr><td colspan="6" class="vazio">${notas.length ? "Nenhuma nota nesta situação." : "Nenhuma nota emitida por este emitente."}</td></tr>`;
}

$("#notas-filtro").addEventListener("change", renderizarLista);

$("#lista-notas").addEventListener("click", (ev) => {
  const b = ev.target.closest("button[data-i]");
  if (b) abrirNota(notas[Number(b.dataset.i)].id).catch((e) => toast(String(e), true));
});

async function abrirNota(id) {
  atual = await invoke("detalhe_nota", { notaId: id });
  renderizar();
  if (!$("#dlg-nota").open) $("#dlg-nota").showModal();
}

/** Pedido de cancelamento pendente (enviando ou incerto), se houver. */
const cancelamentoPendente = () => atual.eventos.find((c) => c.situacao === "enviando" || c.situacao === "incerto");

function orientacao(n) {
  if (n.situacao === "autorizada" && cancelamentoPendente()) {
    return `<div class="aviso atencao"><span>Cancelamento pendente de confirmação: não se sabe se a SEFAZ registrou.
      Use "Consultar na SEFAZ"; nada é reenviado automaticamente. Outras notas deste emitente podem ser emitidas.</span></div>`;
  }
  switch (n.situacao) {
    case "cancelada":
      return `<div class="aviso erro"><span>Cancelada: o cancelamento foi registrado na SEFAZ. Exporte o XML, o evento e o DANFE para guardar.</span></div>`;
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
  $("#nota-bloco-eventos").hidden = !atual.eventos.length;
  $("#nota-eventos").innerHTML = atual.eventos
    .map(
      (c) => `<tr>
        <td class="dado">${esc(dataHora(c.criadoEm))}</td>
        <td>${esc(c.justificativa)}</td>
        <td><span class="selo ${esc(SELO_CANCELAMENTO[c.situacao] ?? "")}">${esc(ROTULOS_CANCELAMENTO[c.situacao] ?? c.situacao)}</span></td>
        <td>${c.cStat != null ? `cStat ${esc(c.cStat)} — ${esc(c.xMotivo ?? "")}` : esc(c.falha ?? c.xMotivo ?? "sem retorno")}</td>
        <td class="dado">${c.protocolo ? esc(c.protocolo) : "—"}</td>
      </tr>`,
    )
    .join("");
  $("#nota-reenviar").hidden = !atual.podeReenviar;
  $("#nota-consultar").hidden = !atual.podeConsultar;
  $("#nota-consultar-cancelamento").hidden = !atual.podeConsultarCancelamento;
  $("#nota-cancelar").hidden = !atual.podeCancelar;
  $("#nota-exportar").hidden = !atual.podeExportar;
  $("#nota-exportar").textContent =
    n.situacao === "denegada" ? "Exportar XML…" : n.situacao === "cancelada" ? "Exportar XMLs e DANFE…" : "Exportar XML e DANFE…";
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

// ---------- cancelamento (spec 0005) ----------

/** Tamanho útil da justificativa: sem os espaços das pontas, em caracteres (como o Rust conta). */
const tamanhoUtil = (texto) => [...texto.trim()].length;

function atualizarContador() {
  const n = tamanhoUtil($("#cancelar-justificativa").value);
  const valida = n >= 15 && n <= 255;
  $("#cancelar-contador").textContent = `${n} de 15 a 255 caracteres`;
  $("#cancelar-contador").classList.toggle("alerta", !valida);
  $("#cancelar-confirmar").disabled = !valida;
}

$("#cancelar-justificativa").addEventListener("input", atualizarContador);

$("#nota-cancelar").addEventListener("click", async () => {
  try {
    const p = await chamar("preparar_cancelamento", { empresaId: atual.nota.empresaId, notaId: atual.nota.id });
    const linhas = [
      ["Série / número", `${esc(p.serie)} / ${esc(p.numero)}`],
      ["Chave de acesso", `<span class="dado">${esc(p.chave)}</span>`],
      ["Destinatário", esc(p.destinatario)],
      ["Valor total", `R$ ${esc(reais(p.valorTotalCentavos))}`],
      ["Autorizada em", p.autorizadaEm ? esc(dataHora(p.autorizadaEm)) : "—"],
    ];
    $("#cancelar-quadro").innerHTML = `<div class="quadro">${linhas
      .map(([l, v]) => `<div class="caixa c12"><span class="legenda">${esc(l)}</span><span class="valor">${v}</span></div>`)
      .join("")}</div>`;
    $("#cancelar-prazo").hidden = !p.avisoPrazo;
    $("#cancelar-prazo").textContent = p.avisoPrazo ? `Atenção: ${p.avisoPrazo}.` : "";
    $("#cancelar-justificativa").value = "";
    $("#erro-cancelar").hidden = true;
    atualizarContador();
    $("#dlg-cancelar").showModal();
  } catch (e) {
    toast(String(e), true);
  }
});

$("#cancelar-confirmar").addEventListener("click", async () => {
  const botao = $("#cancelar-confirmar");
  // Desabilitado já no primeiro clique: o pedido sai uma vez só.
  if (botao.disabled) return;
  botao.disabled = true;
  botao.textContent = "Enviando…";
  try {
    const c = await chamar("cancelar_nota", {
      empresaId: atual.nota.empresaId,
      notaId: atual.nota.id,
      justificativa: $("#cancelar-justificativa").value,
    });
    $("#dlg-cancelar").close();
    const mensagens = {
      registrado: "Cancelamento registrado: a nota está cancelada.",
      rejeitado: `Cancelamento rejeitado: ${c.cStat != null ? `cStat ${c.cStat} — ` : ""}${c.xMotivo ?? c.falha ?? ""}. A nota continua autorizada.`,
      incerto: 'Não se sabe se a SEFAZ registrou o cancelamento. Use "Consultar na SEFAZ".',
    };
    toast(mensagens[c.situacao] ?? "Cancelamento enviado.", c.situacao !== "registrado");
    await abrirNota(atual.nota.id);
    await carregarNotas();
  } catch (e) {
    mostrarErro($("#erro-cancelar"), e);
    atualizarContador();
  } finally {
    botao.textContent = "Cancelar nota";
  }
});

$("#nota-consultar-cancelamento").addEventListener("click", async () => {
  const botao = $("#nota-consultar-cancelamento");
  botao.disabled = true;
  botao.textContent = "Consultando…";
  try {
    const c = await chamar("consultar_cancelamento", { empresaId: atual.nota.empresaId, notaId: atual.nota.id });
    const mensagens = {
      registrado: "Cancelamento confirmado: a nota está cancelada.",
      rejeitado: "O cancelamento não foi registrado na SEFAZ; a nota continua autorizada e pode ser cancelada de novo.",
      incerto: "O cancelamento continua pendente; consulte de novo mais tarde.",
    };
    toast(mensagens[c.situacao] ?? "Consulta feita.", c.situacao !== "registrado");
    await abrirNota(atual.nota.id);
    await carregarNotas();
  } catch (e) {
    toast(String(e), true);
  } finally {
    botao.disabled = false;
    botao.textContent = "Consultar na SEFAZ";
  }
});
