// Trava: senha mestra que abre o cofre (e o banco cifrado). Adaptada do trava.js do Emissor de NFS-e.

import { $, chamar, invoke, mostrarErro, toast } from "./util.js";

let cofreExiste = true;
const aoEntrar = [];

/** Telas registram aqui o que carregar quando o cofre abre. */
export function quandoEntrar(fn) {
  aoEntrar.push(fn);
}

// Descarta a chave da memória e recarrega a interface: volta à tela de senha, sem dados na tela.
$("#bloquear").addEventListener("click", async () => {
  try {
    await invoke("bloquear_cofre");
    location.reload();
  } catch (e) {
    toast(String(e), true);
  }
});

export async function iniciarTrava() {
  const s = await invoke("situacao_cofre");
  if (s.aberto) return entrar();
  cofreExiste = s.existe;
  if (!cofreExiste) {
    $("#trava-ajuda").textContent =
      "Primeiro uso: crie a senha mestra (mínimo 10 caracteres; uma frase é mais fácil de lembrar).";
    $("#bloco-confirmacao").hidden = false;
    $("#senha2").required = true;
    $("#senha").autocomplete = "new-password";
    $("#botao-trava").textContent = "Criar e abrir";
  }
  $("#senha").focus();
}

$("#form-trava").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const erro = $("#erro-trava");
  erro.hidden = true;
  const senha = $("#senha").value;
  if (!cofreExiste) {
    if ([...senha].length < 10) return mostrarErro(erro, "A senha mestra precisa ter pelo menos 10 caracteres.");
    if (senha !== $("#senha2").value) return mostrarErro(erro, "As senhas não conferem.");
    if (!$("#senha-anotada").checked) {
      return mostrarErro(erro, "Anote a senha mestra em lugar seguro e marque a confirmação: sem ela, nada abre.");
    }
  }
  const botao = $("#botao-trava");
  botao.disabled = true;
  botao.textContent = "Abrindo...";
  try {
    await chamar(cofreExiste ? "abrir_cofre" : "criar_cofre", { senha });
    $("#senha").value = "";
    $("#senha2").value = "";
    await entrar();
  } catch (e) {
    mostrarErro(erro, e);
    botao.disabled = false;
    botao.textContent = cofreExiste ? "Abrir" : "Criar e abrir";
  }
});

async function entrar() {
  $("#trava").hidden = true;
  $("#app").hidden = false;
  for (const fn of aoEntrar) {
    try {
      await fn();
    } catch (e) {
      toast(String(e), true);
    }
  }
}
