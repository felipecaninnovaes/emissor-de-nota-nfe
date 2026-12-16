// Notas do emitente (spec 0003, R9 a R12): lista com busca e mês (spec 0016), detalhe com o histórico de tentativas e as ações
// "Corrigir e reenviar" (rejeitada), "Consultar na SEFAZ" (incerta) e "Exportar" (autorizada,
// denegada ou cancelada). Cancelamento (spec 0005): "Cancelar nota" (autorizada), o histórico dos
// pedidos e o "Consultar na SEFAZ" do cancelamento incerto. Carta de correção (spec 0006): "Carta
// de correção" (autorizada), o selo "CC-e" na lista, o histórico junto dos cancelamentos e o
// "Consultar na SEFAZ" da carta incerta. O app nunca reenvia sozinho.

import { $, avisarPasta, chamar, dataHora, destinoSefaz, esc, invoke, mostrarErro, nomeAmbiente, reais, seloHomologacao, toast } from "./util.js";
import { ambienteAtual, emitenteAtual } from "./navegacao.js";
import { copiarNota, corrigirEReenviar, emitirPara, emitirPreenchida } from "./emitir.js";
import { confirmar } from "./formularios.js";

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
/** Na carta de correção, "registrado" não cancela a nota. */
const SELO_CARTA = { ...SELO_CANCELAMENTO, registrado: "autorizada" };

let notas = [];
/** Detalhe aberto (resposta de `detalhe_nota`). */
let atual = null;
/** Só a resposta do último pedido aparece (spec 0016, digitação rápida na busca). */
let sequencia = 0;
/** O mesmo para os meses do filtro, que mudam com o ambiente e o emitente. */
let sequenciaMeses = 0;

const avisar = (p) => p.catch((e) => toast(String(e), true));

// Trocado o emitente (ou o ambiente dele), a lista volta ao ambiente atual do emitente (spec 0008,
// R11) e o mês volta para "Todos"; o termo da busca fica (spec 0016, R9).
document.addEventListener("emitente", () => {
  $("#notas-ambiente").value = ambienteAtual();
  avisar(recarregarComMeses(true));
});
document.addEventListener("tela", (ev) => {
  if (ev.detail === "notas") avisar(recarregarComMeses(false));
});
document.addEventListener("abrir-nota", (ev) => abrirNota(ev.detail).catch((e) => toast(String(e), true)));

const selo = (s) => `<span class="selo ${esc(s)}">${esc(ROTULOS[s] ?? s)}</span>`;

/**
 * Os meses com nota no ambiente escolhido (spec 0016, R8) e depois a lista. `todos` volta o mês para
 * "Todos"; sem ele, o mês escolhido fica se ainda tiver nota.
 */
async function recarregarComMeses(todos) {
  const minha = ++sequenciaMeses;
  const select = $("#notas-mes");
  const escolhido = todos ? "" : select.value;
  const empresaId = emitenteAtual();
  const meses = empresaId ? await invoke("meses_notas", { empresaId, ambiente: $("#notas-ambiente").value }) : [];
  // Trocas seguidas de ambiente ou emitente: só a última resposta preenche o filtro.
  if (minha !== sequenciaMeses) return;
  select.innerHTML = `<option value="">Todos</option>${meses
    .map((m) => `<option value="${esc(m.valor)}">${esc(m.rotulo)}</option>`)
    .join("")}`;
  select.value = meses.some((m) => m.valor === escolhido) ? escolhido : "";
  await carregarNotas();
}

async function carregarNotas() {
  const minha = ++sequencia;
  const empresaId = emitenteAtual();
  const corpo = $("#lista-notas");
  if (!empresaId) {
    notas = [];
    corpo.innerHTML = `<tr><td colspan="6" class="vazio">Cadastre um emitente e escolha-o no topo.</td></tr>`;
    $("#notas-contagem").textContent = "";
    return;
  }
  // Busca e mês no Rust (spec 0016, R7, R8); a situação filtra aqui, sobre o resultado.
  const lista = await invoke("listar_notas", {
    empresaId,
    ambiente: $("#notas-ambiente").value,
    termo: $("#notas-busca").value.trim(),
    mes: $("#notas-mes").value || null,
  });
  if (minha !== sequencia) return;
  notas = lista;
  renderizarLista();
}

/** A lista com o filtro de situação (spec 0005, R8), junto da busca e do mês (spec 0016, R9). */
function renderizarLista() {
  const corpo = $("#lista-notas");
  const filtro = $("#notas-filtro").value;
  const comFiltros = Boolean(filtro || $("#notas-busca").value.trim() || $("#notas-mes").value);
  const visiveis = notas.map((n, i) => [n, i]).filter(([n]) => !filtro || n.situacao === filtro);
  corpo.innerHTML = visiveis.length
    ? visiveis
        .map(
          ([n, i]) => `<tr>
        <td class="dado">${esc(n.serie)} / ${esc(n.numero)}</td>
        <td>${esc(n.destinatarioNome)}</td>
        <td class="num">${esc(reais(n.valorTotalCentavos))}</td>
        <td class="dado">${esc(dataHora(n.emitidaEm))}</td>
        <td>${selo(n.situacao)}${n.temCartaCorrecao ? ' <span class="selo cce" title="Com carta de correção registrada">CC-e</span>' : ""}${seloHomologacao(n.ambiente)}</td>
        <td><button type="button" class="botao pequeno" data-i="${i}">Abrir</button></td>
      </tr>`,
        )
        .join("")
    : `<tr><td colspan="6" class="vazio">${
        comFiltros
          ? "Nenhuma nota com esses filtros."
          : `Nenhuma nota em ${nomeAmbiente($("#notas-ambiente").value)} deste emitente.`
      }</td></tr>`;
  // Acessibilidade (spec 0016): o resultado anuncia a quantidade de notas.
  const n = visiveis.length;
  $("#notas-contagem").textContent = n === 1 ? "1 nota" : `${n} notas`;
}

$("#notas-filtro").addEventListener("change", renderizarLista);
$("#notas-ambiente").addEventListener("change", () => avisar(recarregarComMeses(true)));
$("#notas-mes").addEventListener("change", () => avisar(carregarNotas()));
let espera = null;
$("#notas-busca").addEventListener("input", () => {
  clearTimeout(espera);
  espera = setTimeout(() => avisar(carregarNotas()), 200);
});

$("#lista-notas").addEventListener("click", (ev) => {
  const b = ev.target.closest("button[data-i]");
  if (b) abrirNota(notas[Number(b.dataset.i)].id).catch((e) => toast(String(e), true));
});

async function abrirNota(id) {
  atual = await invoke("detalhe_nota", { notaId: id });
  renderizar();
  if (!$("#dlg-nota").open) $("#dlg-nota").showModal();
}

const pendente = (c) => c.situacao === "enviando" || c.situacao === "incerto";
/** Pedido de cancelamento pendente (enviando ou incerto), se houver. */
const cancelamentoPendente = () => atual.eventos.find(pendente);
/** Carta de correção pendente (enviando ou incerta), se houver. */
const cartaPendente = () => atual.cartasCorrecao.find(pendente);

function orientacao(n) {
  if (n.situacao === "autorizada" && cancelamentoPendente()) {
    return `<div class="aviso atencao"><span>Cancelamento pendente de confirmação: não se sabe se a SEFAZ registrou.
      Use "Consultar na SEFAZ"; nada é reenviado automaticamente. Outras notas deste emitente podem ser emitidas.</span></div>`;
  }
  if (n.situacao === "autorizada" && cartaPendente()) {
    return `<div class="aviso atencao"><span>Carta de correção pendente de confirmação: não se sabe se a SEFAZ registrou.
      Use "Consultar na SEFAZ"; nada é reenviado automaticamente. Até resolver, a nota não aceita outra carta nem o cancelamento.</span></div>`;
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
  $("#nota-situacao").innerHTML = `<p>${selo(n.situacao)}${seloHomologacao(n.ambiente)}</p>${orientacao(n)}`;
  // Spec 0016, R10: chave e protocolo com o botão de copiar ao lado.
  const copiar = (qual, rotulo) =>
    ` <button type="button" class="botao pequeno" data-copiar="${qual}" aria-label="${rotulo}">Copiar</button>`;
  const linhas = [
    ["Chave de acesso", `<span class="dado">${esc(n.chave)}</span>${copiar("chave", "Copiar chave de acesso")}`],
    [
      "Protocolo",
      n.protocolo ? `<span class="dado">${esc(n.protocolo)}</span>${copiar("protocolo", "Copiar protocolo")}` : "—",
    ],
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
  // Spec 0006, R8: cancelamentos e cartas de correção juntos, em ordem de data.
  const historico = [
    ...atual.eventos.map((c) => ({ ...c, evento: "Cancelamento", texto: c.justificativa, selos: SELO_CANCELAMENTO })),
    ...atual.cartasCorrecao.map((c) => ({
      ...c,
      evento: `Carta de correção nº ${c.nSeqEvento}`,
      texto: c.correcao,
      selos: SELO_CARTA,
    })),
  ].sort((a, b) => a.criadoEm.localeCompare(b.criadoEm));
  $("#nota-bloco-eventos").hidden = !historico.length;
  $("#nota-eventos").innerHTML = historico
    .map(
      (c) => `<tr>
        <td class="dado">${esc(dataHora(c.criadoEm))}</td>
        <td>${esc(c.evento)}</td>
        <td>${esc(c.texto)}</td>
        <td><span class="selo ${esc(c.selos[c.situacao] ?? "")}">${esc(ROTULOS_CANCELAMENTO[c.situacao] ?? c.situacao)}</span></td>
        <td>${c.cStat != null ? `cStat ${esc(c.cStat)} — ${esc(c.xMotivo ?? "")}` : esc(c.falha ?? c.xMotivo ?? "sem retorno")}</td>
        <td class="dado">${c.protocolo ? esc(c.protocolo) : "—"}</td>
      </tr>`,
    )
    .join("");
  $("#nota-reenviar").hidden = !atual.podeReenviar;
  // Spec 0010, R17: a regra (autorizada, destinatário ativo do mesmo emitente) fica no Rust.
  $("#nota-emitir-outra").hidden = !atual.podeEmitirOutra;
  // Spec 0016, R1: a regra de quando copiar fica no Rust.
  $("#nota-copiar").hidden = !atual.podeCopiar;
  $("#nota-consultar").hidden = !atual.podeConsultar;
  $("#nota-consultar-cancelamento").hidden = !atual.podeConsultarCancelamento;
  $("#nota-cancelar").hidden = !atual.podeCancelar;
  $("#nota-corrigir").hidden = !atual.podeCorrigir;
  $("#nota-consultar-carta").hidden = !atual.podeConsultarCartaCorrecao;
  $("#nota-exportar").hidden = !atual.podeExportar;
  // Spec 0009, R10: a pasta do mês da nota que vai para a pasta das notas.
  $("#nota-abrir-pasta").hidden = !["autorizada", "denegada", "cancelada"].includes(n.situacao);
  $("#nota-exportar").textContent =
    n.situacao === "denegada"
      ? "Exportar XML…"
      : n.situacao === "cancelada" || n.temCartaCorrecao
        ? "Exportar XMLs e DANFE…"
        : "Exportar XML e DANFE…";
}

$("#nota-reenviar").addEventListener("click", () => {
  $("#dlg-nota").close();
  corrigirEReenviar(atual.nota, atual.formulario).catch((e) => toast(String(e), true));
});

// Spec 0016, R4: com a tela Emitir preenchida, pergunta antes de substituir; "Cancelar" mantém o detalhe.
$("#nota-copiar").addEventListener("click", async () => {
  const { nota, formulario } = atual;
  if (
    emitirPreenchida() &&
    !(await confirmar("Substituir o que está na tela Emitir pela cópia desta nota?", { ok: "Substituir" }))
  ) {
    return;
  }
  $("#dlg-nota").close();
  copiarNota(nota, formulario).catch((e) => toast(String(e), true));
});

// Spec 0016, R10: só os dígitos vão para a área de transferência.
$("#nota-dados").addEventListener("click", async (ev) => {
  const b = ev.target.closest("button[data-copiar]");
  if (!b || !atual) return;
  const chave = b.dataset.copiar === "chave";
  const valor = String((chave ? atual.nota.chave : atual.nota.protocolo) ?? "").replace(/\D/g, "");
  try {
    await navigator.clipboard.writeText(valor);
    toast(chave ? "Chave copiada" : "Protocolo copiado");
  } catch {
    toast("Não foi possível copiar; selecione o texto e copie à mão.", true);
  }
});

$("#nota-emitir-outra").addEventListener("click", () => {
  $("#dlg-nota").close();
  emitirPara(atual.formulario.destinatarioId).catch((e) => toast(String(e), true));
});

$("#nota-consultar").addEventListener("click", async () => {
  const botao = $("#nota-consultar");
  botao.disabled = true;
  botao.textContent = "Consultando…";
  try {
    const n = await chamar("consultar_nota", { empresaId: atual.nota.empresaId, notaId: atual.nota.id });
    toast(n.situacao === "incerta" ? "A situação continua incerta; consulte de novo mais tarde." : `Nota ${ROTULOS[n.situacao].toLowerCase()}.`, n.situacao !== "autorizada");
    avisarPasta(n);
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
    $("#cancelar-ajuda").textContent = `O pedido de cancelamento (evento 110111) vai para ${destinoSefaz(
      atual.nota.ambiente,
    )}. Fechar este diálogo não grava nem envia nada.`;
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
    avisarPasta(c);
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
    avisarPasta(c);
    await abrirNota(atual.nota.id);
    await carregarNotas();
  } catch (e) {
    toast(String(e), true);
  } finally {
    botao.disabled = false;
    botao.textContent = "Consultar na SEFAZ";
  }
});

// ---------- carta de correção (spec 0006) ----------

/** Correção válida no leiaute: só caracteres imprimíveis até "ÿ" e espaço; nada de quebra de linha. */
const caracteresValidos = (texto) => [...texto.trim()].every((c) => c === " " || (c >= "!" && c <= "ÿ" && !(c >= "\u007f" && c <= " ")));

function atualizarContadorCarta() {
  const texto = $("#carta-texto").value;
  const n = tamanhoUtil(texto);
  const caracteres = caracteresValidos(texto);
  const valida = n >= 15 && n <= 1000 && caracteres;
  $("#carta-contador").textContent = caracteres
    ? `${n} de 15 a 1.000 caracteres`
    : `${n} caracteres; há quebra de linha ou caractere não aceito pela SEFAZ (como aspas curvas)`;
  $("#carta-contador").classList.toggle("alerta", !valida);
  $("#carta-confirmar").disabled = !valida;
}

$("#carta-texto").addEventListener("input", atualizarContadorCarta);

$("#nota-corrigir").addEventListener("click", async () => {
  try {
    const p = await chamar("preparar_carta_correcao", { empresaId: atual.nota.empresaId, notaId: atual.nota.id });
    const linhas = [
      ["Série / número", `${esc(p.serie)} / ${esc(p.numero)}`],
      ["Chave de acesso", `<span class="dado">${esc(p.chave)}</span>`],
      ["Destinatário", esc(p.destinatario)],
      ["Carta", `CC-e nº ${esc(p.sequencia)} de ${esc(p.maximo)}`],
    ];
    $("#carta-quadro").innerHTML = `<div class="quadro">${linhas
      .map(([l, v]) => `<div class="caixa c12"><span class="legenda">${esc(l)}</span><span class="valor">${v}</span></div>`)
      .join("")}</div>`;
    $("#carta-ajuda").textContent = `A carta de correção (evento 110110) vai para ${destinoSefaz(
      atual.nota.ambiente,
    )}. Fechar este diálogo não grava nem envia nada.`;
    $("#carta-condicoes").textContent = p.condicoesDeUso;
    // R2: a nova carta substitui as anteriores, então começa com a última registrada.
    $("#carta-substitui").hidden = p.correcaoAnterior == null;
    $("#carta-texto").value = p.correcaoAnterior ?? "";
    $("#erro-carta").hidden = true;
    atualizarContadorCarta();
    $("#dlg-carta-correcao").showModal();
  } catch (e) {
    toast(String(e), true);
  }
});

$("#carta-confirmar").addEventListener("click", async () => {
  const botao = $("#carta-confirmar");
  // Desabilitado já no primeiro clique: o pedido sai uma vez só.
  if (botao.disabled) return;
  botao.disabled = true;
  botao.textContent = "Enviando…";
  try {
    const c = await chamar("enviar_carta_correcao", {
      empresaId: atual.nota.empresaId,
      notaId: atual.nota.id,
      correcao: $("#carta-texto").value,
    });
    $("#dlg-carta-correcao").close();
    const mensagens = {
      registrado: `Carta de correção nº ${c.nSeqEvento} registrada.`,
      rejeitado: `Carta de correção rejeitada: ${c.cStat != null ? `cStat ${c.cStat} — ` : ""}${c.xMotivo ?? c.falha ?? ""}. Pode enviar de novo.`,
      incerto: 'Não se sabe se a SEFAZ registrou a carta de correção. Use "Consultar na SEFAZ".',
    };
    toast(mensagens[c.situacao] ?? "Carta de correção enviada.", c.situacao !== "registrado");
    avisarPasta(c);
    await abrirNota(atual.nota.id);
    await carregarNotas();
  } catch (e) {
    mostrarErro($("#erro-carta"), e);
    atualizarContadorCarta();
  } finally {
    botao.textContent = "Enviar carta de correção";
  }
});

$("#nota-consultar-carta").addEventListener("click", async () => {
  const botao = $("#nota-consultar-carta");
  botao.disabled = true;
  botao.textContent = "Consultando…";
  try {
    const c = await chamar("consultar_carta_correcao", { empresaId: atual.nota.empresaId, notaId: atual.nota.id });
    const mensagens = {
      registrado: `Carta de correção nº ${c.nSeqEvento} confirmada.`,
      rejeitado: "A carta de correção não foi registrada na SEFAZ; pode enviar de novo.",
      incerto: "A carta de correção continua pendente; consulte de novo mais tarde.",
    };
    toast(mensagens[c.situacao] ?? "Consulta feita.", c.situacao !== "registrado");
    avisarPasta(c);
    await abrirNota(atual.nota.id);
    await carregarNotas();
  } catch (e) {
    toast(String(e), true);
  } finally {
    botao.disabled = false;
    botao.textContent = "Consultar na SEFAZ";
  }
});

// ---------- pasta das notas (spec 0009) ----------

$("#nota-abrir-pasta").addEventListener("click", async () => {
  try {
    await chamar("abrir_pasta_nota", { empresaId: atual.nota.empresaId, notaId: atual.nota.id });
  } catch (e) {
    toast(String(e), true);
  }
});

$("#notas-abrir-pasta").addEventListener("click", async () => {
  const empresaId = emitenteAtual();
  if (!empresaId) return toast("Escolha um emitente no topo.", true);
  try {
    await chamar("abrir_pasta_emitente", { empresaId, ambiente: $("#notas-ambiente").value });
  } catch (e) {
    toast(String(e), true);
  }
});

/** "Série 1 número 2 (Homologação)" de uma nota do resumo. */
const identificar = (n) => `série ${n.serie} número ${n.numero} (${nomeAmbiente(n.ambiente)})`;

$("#notas-gravar-faltam").addEventListener("click", async () => {
  const empresaId = emitenteAtual();
  if (!empresaId) return toast("Escolha um emitente no topo.", true);
  const botao = $("#notas-gravar-faltam");
  // Desabilitado enquanto grava: uma rodada por vez.
  if (botao.disabled) return;
  botao.disabled = true;
  botao.textContent = "Gravando…";
  try {
    const r = await chamar("gravar_notas_que_faltam", { empresaId });
    toast(
      `Pasta das notas: ${r.gravadas} nota(s) com arquivos gravados agora, ${r.completas} já completa(s).`,
    );
    for (const p of r.puladas) toast(`NF-e ${identificar(p)} pulada: ${p.motivo}.`, true);
    for (const f of r.falhas) toast(`NF-e ${identificar(f)}: ${f.motivo}.`, true);
  } catch (e) {
    toast(String(e), true);
  } finally {
    botao.disabled = false;
    botao.textContent = "Gravar as que faltam na pasta";
  }
});
