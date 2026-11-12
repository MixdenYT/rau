// Estudio de agentes — interfaz del navegador.
// El servidor (servidor.ara) guarda todo y hace el trabajo; esta página solo lo muestra y manda tus decisiones.
"use strict";

const $ = (sel) => document.querySelector(sel);
const $$ = (sel) => Array.from(document.querySelectorAll(sel));

let clave = leerLocal("estudio_clave", "");
let datos = null;
const vista = { pestana: "agente", agente: "director", tarea: null, editando: false, nueva: false };
let firmaPanel = "";
let firmaSala = "";
let armado = "";
let personajes = {};
let lugares = {};
let preguntasAntes = -1;
let borrador = [];
let modoCapa = "idea";

const PIELES = ["#f1c7a5", "#e0a47e", "#9a6644", "#f3d3b6", "#c68863", "#7a4a2e"];
const PELOS = ["#3b2a20", "#7c2d5b", "#141414", "#b45309", "#52525b", "#1e3a8a", "#f5d0a9"];
const NOMBRES = ["Lía", "Bit", "Nora", "Max", "Iris", "Gael", "Luna", "Kira", "Pau", "Vega", "Nico", "Zoe", "Mar", "Rocco", "Ada", "Leo"];
const PRESETS = [
  ["estandar", "Estándar", ["diseno", "codigo", "investigacion"]],
  ["juego", "Juego 2D", ["juego", "arte", "animacion2d", "codigo", "niveles", "musica", "qa"]],
  ["juego3d", "Juego 3D", ["juego", "modelado3d", "animacion3d", "codigo", "niveles", "vfx", "musica", "qa"]],
  ["web", "Web / App", ["diseno", "codigo", "codigo", "qa"]],
  ["youtube", "Vídeo YouTube", ["guion", "marketing", "investigacion", "arte"]],
  ["solo", "Solo 1", ["otro"]],
];
const NOMBRE_ESTADO = { pendiente: "En cola", en_curso: "Trabajando", esperando: "Te pregunta", revisando: "En GitHub", hecha: "Hecha", error: "Error", bloqueada: "Esperando a otros", con_fallo: "Hecha con fallos" };
const NOMBRE_GIT = { publicando: "Subiendo a GitHub…", ci: "GitHub Actions compila y captura…", qa: "El QA lo revisa…", fusionando: "Fusionando en main…", fusionada: "Fusionada en main", cambios: "Corrigiendo lo que pidió el QA", fallo: "Falló en GitHub", no_compila: "No compila: espera al dueño" };
const FASES = { planificando: "El director está planificando…", trabajando: "En marcha", cerrando: "Preparando la entrega final", terminado: "¡Proyecto terminado!" };
const NOMBRE_FIGURA = { gorra: "Gorra", boina: "Boina", auriculares: "Auriculares", gafas: "Gafas", sombrero: "Sombrero", casco: "Casco", lazo: "Lazo", antena: "Antena" };
// Modelos de la API de Claude, de más rápido a más listo (y la IA propia del servidor). Se puede escribir cualquier otro en Ajustes.
const MODELOS = [
  ["local", "IA propia", "en el servidor, gratis y lenta"],
  ["claude-haiku-5-5", "Haiku 5.5", "rápido y barato"],
  ["claude-sonnet-5-5", "Sonnet 5.5", "equilibrado"],
  ["claude-opus-5-5", "Opus 5.5", "muy listo"],
  ["claude-fable-5-1", "Fable 5.1", "el más listo"],
];
const ESFUERZOS = [["low", "bajo"], ["medium", "medio"], ["high", "alto"], ["xhigh", "muy alto"], ["max", "máximo"]];
const ICONO_PAUSA = '<svg width="14" height="14" viewBox="0 0 14 14"><rect x="2" y="1" width="3.5" height="12" rx="1.2" fill="currentColor"/><rect x="8.5" y="1" width="3.5" height="12" rx="1.2" fill="currentColor"/></svg>';
const ICONO_SEGUIR = '<svg width="14" height="14" viewBox="0 0 14 14"><path d="M3 1.5 L12.5 7 L3 12.5 Z" fill="currentColor"/></svg>';

// ───────────────────────── Utilidades ─────────────────────────

function leerLocal(k, def) {
  try { const v = localStorage.getItem(k); return v == null ? def : JSON.parse(v); } catch (e) { return def; }
}
function guardarLocal(k, v) {
  try { localStorage.setItem(k, JSON.stringify(v)); } catch (e) { /* sin almacenamiento */ }
}
function esc(v) {
  return String(v == null ? "" : v).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
}
let temporizadorAviso = null;
function avisar(mensaje, esError) {
  const caja = $("#toast");
  caja.textContent = mensaje;
  caja.className = esError ? "toast error" : "toast";
  caja.hidden = false;
  clearTimeout(temporizadorAviso);
  temporizadorAviso = setTimeout(() => { caja.hidden = true; }, 3500);
}
const agentePorId = (id) => datos.agentes.find((a) => a.id === id) || null;
const buscarTarea = (id) => datos.tareas.find((t) => t.id === id) || null;
const conPregunta = () => datos.tareas.filter((t) => t.pregunta);
function estadoVisible(t) {
  if (t.estado === "hecha" && t.problema) return "con_fallo";
  if (t.estado === "pendiente" && t.depende.some((d) => { const x = buscarTarea(d); return x && x.estado !== "hecha"; })) return "bloqueada";
  return t.estado;
}
function numeroDe(id) {
  let n = 0;
  for (const c of String(id)) n += c.charCodeAt(0);
  return n;
}
function horaTexto(segundos) {
  const d = new Date(segundos * 1000);
  return String(d.getHours()).padStart(2, "0") + ":" + String(d.getMinutes()).padStart(2, "0");
}

function nombreModelo(id) {
  const m = MODELOS.find((x) => x[0] === id);
  return m ? m[1] : id;
}
function nombreEsfuerzo(e) {
  const x = ESFUERZOS.find((y) => y[0] === e);
  return x ? x[1] : e;
}
// «Sonnet 5.5 · medio», y si es el general del estudio lo dice
function cerebroTexto(a) {
  const propio = a.modelo || a.esfuerzo;
  return `${nombreModelo(a.modelo_usado)} · ${nombreEsfuerzo(a.esfuerzo_usado)}${propio ? "" : " (general)"}`;
}
// Los dos desplegables del «cerebro» de un agente: modelo y esfuerzo ("" = el general del estudio)
function selectoresCerebro(modelo, esfuerzo, atributos) {
  const aj = datos.ajustes;
  const general = `General (${nombreModelo(aj.modelo)})`;
  const conocidos = MODELOS.map((m) => m[0]);
  const extra = modelo && !conocidos.includes(modelo) ? `<option value="${esc(modelo)}" selected>${esc(modelo)}</option>` : "";
  const modelos = `<option value="">${esc(general)}</option>` + MODELOS.map((m) => `<option value="${m[0]}"${m[0] === modelo ? " selected" : ""}>${m[1]} · ${m[2]}</option>`).join("") + extra;
  const esfuerzos = `<option value="">General (${esc(nombreEsfuerzo(aj.esfuerzo))})</option>` + ESFUERZOS.map((e) => `<option value="${e[0]}"${e[0] === esfuerzo ? " selected" : ""}>Esfuerzo ${e[1]}</option>`).join("");
  return `<div class="fila-mini cerebro"><label title="Modelo de IA">🧠<select ${atributos("modelo")} aria-label="Modelo de IA">${modelos}</select></label>
<label title="Cuánto piensa antes de responder"><select ${atributos("esfuerzo")} aria-label="Esfuerzo">${esfuerzos}</select></label></div>`;
}

// Markdown mínimo → HTML
function mdLinea(s) {
  return esc(s).replace(/`([^`]+)`/g, "<code>$1</code>").replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
}
function md(fuente) {
  if (!fuente) return "";
  const html = [];
  let codigo = null;
  let lista = false;
  for (const linea of String(fuente).split(/\r?\n/)) {
    const limpia = linea.trim();
    if (limpia.startsWith("```")) {
      if (codigo === null) {
        if (lista) { html.push("</ul>"); lista = false; }
        codigo = [];
      } else {
        html.push("<pre><code>" + esc(codigo.join("\n")) + "</code></pre>");
        codigo = null;
      }
      continue;
    }
    if (codigo !== null) { codigo.push(linea); continue; }
    const esItem = /^([-*]|\d+[.)])\s/.test(limpia);
    if (lista && !esItem) { html.push("</ul>"); lista = false; }
    if (!limpia) continue;
    if (limpia.startsWith("|") && limpia.endsWith("|")) {
      if (/^\|[\s:|-]+\|$/.test(limpia)) continue;
      const celdas = limpia.slice(1, -1).split("|").map((c) => "<td>" + mdLinea(c.trim()) + "</td>");
      html.push('<div class="fila-tabla"><table><tr>' + celdas.join("") + "</tr></table></div>");
    } else if (limpia.startsWith("#")) {
      const nivel = limpia.match(/^#+/)[0].length;
      const h = Math.min(nivel, 4);
      html.push(`<h${h}>${mdLinea(limpia.slice(nivel).trim())}</h${h}>`);
    } else if (esItem) {
      if (!lista) { html.push("<ul>"); lista = true; }
      html.push("<li>" + mdLinea(limpia.replace(/^([-*]|\d+[.)])\s+/, "")) + "</li>");
    } else {
      html.push("<p>" + mdLinea(limpia) + "</p>");
    }
  }
  if (codigo !== null) html.push("<pre><code>" + esc(codigo.join("\n")) + "</code></pre>");
  if (lista) html.push("</ul>");
  return html.join("");
}

// ───────────────────────── Personajes ─────────────────────────

function accesorio(figura, color) {
  switch (figura) {
    case "gorra": return `<path d="M20 22 Q35 4 50 22 Z" fill="${color}"/><rect x="34" y="18" width="22" height="5" rx="2.5" fill="${color}"/><circle cx="35" cy="9" r="2.2" fill="#fff" opacity=".8"/>`;
    case "boina": return `<ellipse cx="33" cy="13" rx="17" ry="7" fill="${color}" transform="rotate(-12 33 13)"/><circle cx="24" cy="8" r="2.5" fill="${color}"/><rect x="48" y="14" width="3" height="16" rx="1.5" fill="#fbbf24" transform="rotate(20 49 22)"/>`;
    case "auriculares": return `<path d="M19 26 Q19 6 35 6 Q51 6 51 26" stroke="${color}" stroke-width="4" fill="none"/><rect x="15" y="22" width="8" height="12" rx="4" fill="${color}"/><rect x="47" y="22" width="8" height="12" rx="4" fill="${color}"/>`;
    case "gafas": return `<circle cx="29" cy="27" r="5.5" stroke="${color}" stroke-width="2.5" fill="rgba(255,255,255,.15)"/><circle cx="41" cy="27" r="5.5" stroke="${color}" stroke-width="2.5" fill="rgba(255,255,255,.15)"/><path d="M34.5 27 h1" stroke="${color}" stroke-width="2.5"/>`;
    case "sombrero": return `<ellipse cx="35" cy="15" rx="22" ry="4.5" fill="${color}"/><rect x="24" y="1" width="22" height="15" rx="5" fill="${color}"/><rect x="24" y="11" width="22" height="3" fill="#1a1a24" opacity=".35"/>`;
    case "casco": return `<path d="M18 22 Q18 5 35 5 Q52 5 52 22 Z" fill="${color}"/><rect x="16" y="20" width="38" height="4" rx="2" fill="${color}"/><rect x="33" y="5" width="4" height="16" fill="#fff" opacity=".35"/>`;
    case "lazo": return `<path d="M35 9 L24 3 L24 15 Z" fill="${color}"/><path d="M35 9 L46 3 L46 15 Z" fill="${color}"/><circle cx="35" cy="9" r="3.2" fill="${color}"/>`;
    default: return `<path d="M35 10 L35 -2" stroke="#1a1a24" stroke-width="2"/><circle cx="35" cy="-3" r="4" fill="${color}"/><rect x="23" y="9" width="24" height="5" rx="2.5" fill="${color}"/>`;
  }
}

function personajeSvg(a) {
  const n = numeroDe(a.id + a.nombre);
  const piel = PIELES[n % PIELES.length];
  const pelo = PELOS[Math.floor(n / 3) % PELOS.length];
  const c = a.color;
  return `<svg viewBox="0 -8 70 92" aria-hidden="true"><g class="cuerpo-anim">
<rect x="25" y="64" width="8" height="16" rx="3" fill="#2a2a3a"/><rect x="37" y="64" width="8" height="16" rx="3" fill="#2a2a3a"/>
<rect x="13" y="43" width="9" height="20" rx="4.5" fill="${c}" opacity=".8"/><rect x="48" y="43" width="9" height="20" rx="4.5" fill="${c}" opacity=".8"/>
<rect x="19" y="39" width="32" height="30" rx="11" fill="${c}"/>
<rect x="31" y="45" width="8" height="8" rx="2" fill="#fff" opacity=".35"/>
<circle cx="35" cy="25" r="15" fill="${piel}"/>
<path d="M20 23 Q22 9 35 9 Q48 9 50 23 Q44 15 35 16 Q26 15 20 23 Z" fill="${pelo}"/>
<g fill="#1a1a24"><circle cx="29" cy="27" r="2"/><circle cx="41" cy="27" r="2"/></g>
<path d="M30 33 Q35 37 40 33" stroke="#1a1a24" stroke-width="2" fill="none" stroke-linecap="round"/>
<circle cx="25" cy="31" r="2.3" fill="#fb7185" opacity=".35"/><circle cx="45" cy="31" r="2.3" fill="#fb7185" opacity=".35"/>
${accesorio(a.figura, c)}
</g></svg>`;
}

function posicion(i, total) {
  if (total === 1) return [50, 32];
  const ang = ((-90 + (i * 360) / total) * Math.PI) / 180;
  return [50 + 36 * Math.cos(ang), 53 + 31 * Math.sin(ang)];
}
function posicionCafe(i, total) {
  const ang = ((-90 + (i * 360) / total) * Math.PI) / 180;
  return [50 + 11 * Math.cos(ang), 56 + 9 * Math.sin(ang)];
}

function crearSala() {
  const mesas = $("#mesas");
  const capa = $("#personajes");
  mesas.innerHTML = "";
  capa.innerHTML = "";
  personajes = {};
  lugares = {};
  const total = datos.agentes.length;
  $("#sala").classList.toggle("muchos", total > 5);
  datos.agentes.forEach((a, i) => {
    const pos = posicion(i, total);
    const mesa = document.createElement("div");
    mesa.className = "mesa";
    mesa.id = "mesa-" + a.id;
    mesa.style.left = pos[0] + "%";
    mesa.style.top = pos[1] + "%";
    mesa.style.setProperty("--c", a.color);
    mesa.innerHTML = `<div class="pantalla"></div><span class="etiqueta"><b>${esc(a.nombre)}</b><span class="et-titulo"> · ${esc(a.titulo)}</span></span>`;
    mesas.appendChild(mesa);
    const p = document.createElement("div");
    p.className = "personaje libre";
    p.dataset.accion = "agente";
    p.dataset.valor = a.id;
    p.style.setProperty("--c", a.color);
    p.innerHTML = '<div class="burbuja"></div>' + personajeSvg(a) + `<div class="sombra"></div><div class="nombre">${esc(a.nombre)}</div>`;
    capa.appendChild(p);
    personajes[a.id] = p;
  });
}

function actualizarSala() {
  const firma = JSON.stringify(datos.agentes.map((a) => [a.id, a.nombre, a.color, a.figura, a.titulo]));
  if (firma !== firmaSala) { firmaSala = firma; crearSala(); }
  const total = datos.agentes.length;
  datos.agentes.forEach((a, i) => {
    const p = personajes[a.id];
    const enMesa = datos.proyecto !== null && (a.estado !== "libre" || a.tarea !== "");
    const pos = enMesa ? posicion(i, total) : posicionCafe(i, total);
    const lugar = enMesa ? "mesa" : "cafe";
    if (lugares[a.id] && lugares[a.id] !== lugar) {
      p.classList.add("caminando");
      setTimeout(() => p.classList.remove("caminando"), 1400);
    }
    lugares[a.id] = lugar;
    p.style.left = pos[0] + "%";
    p.style.top = (enMesa ? pos[1] - 4 : pos[1]) + "%";
    p.classList.toggle("libre", a.estado === "libre");
    p.classList.toggle("trabajando", a.estado === "trabajando");
    p.classList.toggle("esperando", a.estado === "esperando");
    p.classList.toggle("seleccionado", vista.pestana === "agente" && vista.agente === a.id);
    const burbuja = p.querySelector(".burbuja");
    if (a.estado === "esperando") burbuja.textContent = "❓ ¡Elige!";
    else if (a.estado === "trabajando") burbuja.textContent = "⌨️ " + (a.frase || "Trabajando…");
    else burbuja.textContent = a.frase || "…";
    const mesa = $("#mesa-" + a.id);
    if (mesa) mesa.classList.toggle("activa", a.estado === "trabajando");
  });
}

// ───────────────────────── Editor de equipo ─────────────────────────

function miembroDeTipo(t, nombre) {
  const base = datos.tipos[t];
  return { id: "nuevo", nombre, tipo: t, titulo: "", habilidad: base.habilidad, color: base.color, figura: base.figura, modelo: "", esfuerzo: "", abierto: false, habEditada: false };
}
function nombreLibre() {
  const usados = borrador.map((m) => m.nombre);
  return NOMBRES.find((n) => !usados.includes(n)) || "Agente " + borrador.length;
}
function abrirCapa(modo) {
  modoCapa = modo;
  borrador = datos.agentes.map((a) => ({
    id: a.id, nombre: a.nombre, tipo: a.tipo, titulo: a.tipo === "otro" ? a.titulo : "", habilidad: a.habilidad,
    color: a.color, figura: a.figura, modelo: a.modelo || "", esfuerzo: a.esfuerzo || "", abierto: false,
    habEditada: a.tipo !== "director" && datos.tipos[a.tipo] && a.habilidad !== datos.tipos[a.tipo].habilidad,
  }));
  $("#bloque-idea").hidden = modo === "equipo";
  $("#aviso-otro-proyecto").hidden = !datos.proyecto;
  $("#capa-proyectos").hidden = true;
  $("#titulo-capa").textContent = modo === "equipo" ? "Editar equipo" : "Nuevo proyecto";
  $("#btn-enviar-idea").textContent = modo === "equipo" ? "Guardar equipo" : "Empezar";
  $("#btn-cerrar-idea").hidden = modo === "idea" && datos.proyecto === null && !(datos.proyectos || []).length;
  $("#presets").innerHTML = PRESETS.map((p) => `<button type="button" class="chip-btn" data-accion="preset" data-valor="${p[0]}">${p[1]} · ${p[2].length}</button>`).join("");
  pintarEditor();
  $("#capa-idea").hidden = false;
  if (modo === "idea") $("#texto-idea").focus();
}
function filaMiembro(i, m) {
  const a = { id: m.id + i, nombre: m.nombre, color: m.color, figura: m.figura };
  const cerebro = selectoresCerebro(m.modelo, m.esfuerzo, (campo) => `data-campo="${campo}" data-i="${i}"`);
  if (m.tipo === "director") {
    return `<div class="miembro director" style="--c:${m.color}"><div class="mini">${personajeSvg(a)}</div>
<div class="campos"><input type="text" value="${esc(m.nombre)}" data-campo="nombre" data-i="${i}" maxlength="24" aria-label="Nombre del director">
<small class="muted">Director · planifica, reparte, lleva la pizarra y hace la entrega final</small>${cerebro}</div></div>`;
  }
  const tipos = Object.keys(datos.tipos).map((t) => `<option value="${t}"${t === m.tipo ? " selected" : ""}>${esc(datos.tipos[t].titulo)}</option>`).join("");
  const figuras = datos.figuras.map((f) => `<option value="${f}"${f === m.figura ? " selected" : ""}>${NOMBRE_FIGURA[f] || f}</option>`).join("");
  let extra = "";
  if (m.abierto || m.tipo === "otro") {
    const titulo = m.tipo === "otro" ? `<input type="text" value="${esc(m.titulo)}" data-campo="titulo" data-i="${i}" maxlength="30" placeholder="Nombre del puesto (ej.: Animador 3D)">` : "";
    extra = `<div class="detalle-miembro">${titulo}
<textarea rows="3" data-campo="habilidad" data-i="${i}" maxlength="600" placeholder="¿Qué hace este agente?">${esc(m.habilidad)}</textarea>
<div class="fila-mini"><label>Figura <select data-campo="figura" data-i="${i}">${figuras}</select></label>
<label>Color <input type="color" value="${m.color}" data-campo="color" data-i="${i}"></label></div></div>`;
  }
  return `<div class="miembro" style="--c:${m.color}"><div class="mini">${personajeSvg(a)}</div>
<div class="campos"><div class="fila-mini"><input type="text" value="${esc(m.nombre)}" data-campo="nombre" data-i="${i}" maxlength="24" aria-label="Nombre">
<select data-campo="tipo" data-i="${i}" aria-label="Tipo de trabajo">${tipos}</select></div>${cerebro}${extra}</div>
<div class="acciones-miembro"><button type="button" class="mini-btn" data-accion="detalle-miembro" data-valor="${i}" title="Personalizar">${m.abierto ? "▴" : "✎"}</button>
<button type="button" class="mini-btn" data-accion="quitar-miembro" data-valor="${i}" title="Quitar">✕</button></div></div>`;
}
function pintarEditor() {
  const n = borrador.length - 1;
  const lleno = n >= datos.max_agentes;
  $("#editor-equipo").innerHTML = borrador.map((m, i) => filaMiembro(i, m)).join("") +
    `<div class="pie-editor"><span class="muted">${n} agente${n !== 1 ? "s" : ""} + director</span>
<button type="button" class="secundario" data-accion="agregar-miembro"${lleno ? " disabled" : ""}>+ Añadir agente</button></div>`;
}
function cambiarCampo(el) {
  const i = Number(el.dataset.i);
  const m = borrador[i];
  if (!m) return;
  const campo = el.dataset.campo;
  m[campo] = el.value;
  if (campo === "habilidad") m.habEditada = true;
  if (campo === "tipo") {
    const base = datos.tipos[el.value];
    if (!m.habEditada) m.habilidad = base.habilidad;
    m.color = base.color;
    m.figura = base.figura;
    pintarEditor();
  } else if (campo === "figura" || campo === "color") {
    pintarEditor();
  }
}
function aplicarPreset(id) {
  const p = PRESETS.find((x) => x[0] === id);
  if (!p) return;
  borrador = [borrador[0]];
  for (const t of p[2]) borrador.push(miembroDeTipo(t, nombreLibre()));
  pintarEditor();
}
function equipoParaEnviar() {
  const campos = { equipo: borrador.length };
  borrador.forEach((m, i) => {
    for (const k of ["id", "nombre", "tipo", "titulo", "habilidad", "color", "figura", "modelo", "esfuerzo"]) campos[`equipo.${i}.${k}`] = m[k];
  });
  return campos;
}

// ───────────────────────── Panel ─────────────────────────

const chip = (e) => `<span class="chip ${e}">${NOMBRE_ESTADO[e] || e}</span>`;

function itemTarea(t) {
  const a = agentePorId(t.rol);
  const color = a ? a.color : "#888";
  const quien = a ? a.nombre : "Sin asignar";
  let sub = t.problema ? "⚠ " + t.problema : t.estado === "hecha" && t.resumen ? t.resumen : t.pregunta ? t.pregunta.texto : quien;
  if (t.parcial && t.estado !== "hecha") sub = "↻ Seguirá donde lo dejó · " + quien;
  if (t.git && t.git.pr && t.estado !== "hecha" && NOMBRE_GIT[t.git.estado]) sub = `PR #${t.git.pr} · ${NOMBRE_GIT[t.git.estado]}`;
  if (t.tipo === "revision") sub = "🔍 Revisión del QA · " + quien;
  return `<button class="item" style="--c:${color}" data-accion="abrir-tarea" data-valor="${t.id}">
<span class="bolita"></span><span class="txt"><strong>${esc(t.titulo)}</strong><small>${esc(sub)}</small></span>${chip(estadoVisible(t))}</button>`;
}

function cajaPregunta(t) {
  const p = t.pregunta;
  const botones = p.opciones.map((op, i) => {
    const marca = i === p.recomendada ? '<span class="recomendada">recomendada</span>' : "";
    return `<button class="opcion" data-accion="opcion" data-id="${t.id}" data-valor="${esc(op.titulo)}"><b>${esc(op.titulo)}${marca}</b><small>${esc(op.detalle)}</small></button>`;
  }).join("");
  return `<div class="caja pregunta"><small class="muted">«${esc(t.titulo)}»</small><strong>${esc(p.texto)}</strong>
${botones}
<textarea id="resp-${t.id}" rows="2" placeholder="…u otra cosa: escribe tu respuesta" style="margin-top:10px"></textarea>
<div class="fila"><button class="secundario" data-accion="responder-libre" data-id="${t.id}">Responder con mi texto</button></div></div>`;
}

function panelAgente() {
  const a = agentePorId(vista.agente);
  if (!a) return '<p class="vacio">Toca un agente para ver qué hace.</p>';
  const estadoTxt = { libre: "Libre", trabajando: "Trabajando", esperando: "Esperando tu respuesta" }[a.estado] || a.estado;
  const html = [`<div class="cabeza-agente"><div class="avatar">${personajeSvg(a)}</div>
<div><h2>${esc(a.nombre)}</h2><span class="muted">${esc(a.titulo)} · ${estadoTxt}</span></div></div>
<p>💬 ${esc(a.frase)}</p><details class="habilidad"><summary>Qué hace</summary><p>${esc(a.habilidad)}</p></details>
<details class="habilidad cerebro-agente"><summary>🧠 Piensa con ${esc(cerebroTexto(a))}</summary>
${selectoresCerebro(a.modelo, a.esfuerzo, (campo) => `id="cerebro-${campo}"`)}
<button class="secundario" data-accion="guardar-cerebro" data-id="${esc(a.id)}" style="width:100%;margin-top:8px">Guardar para ${esc(a.nombre)}</button></details>`];
  const actual = a.tarea ? buscarTarea(a.tarea) : null;
  if (actual) html.push("<h3>Ahora mismo</h3>" + itemTarea(actual));
  for (const t of datos.tareas.filter((t) => t.pregunta && t.rol === a.id)) html.push(cajaPregunta(t));
  const suyas = datos.tareas.filter((t) => t.rol === a.id);
  if (suyas.length) html.push('<h3>Sus tareas</h3><div class="lista">' + suyas.map(itemTarea).join("") + "</div>");
  if (!datos.proyecto) html.push('<p class="vacio">Aún no hay proyecto. Cuéntale tu idea al equipo.</p><button class="primario" data-accion="nueva-idea" style="width:100%">Nuevo proyecto</button>');
  html.push('<button class="secundario" data-accion="editar-equipo" style="width:100%;margin-top:14px">👥 Editar equipo</button>');
  return html.join("");
}

function opcionesAgentes(seleccionado) {
  return datos.agentes.filter((a) => a.id !== "director").map((a) => `<option value="${a.id}"${a.id === seleccionado ? " selected" : ""}>${esc(a.nombre)} · ${esc(a.titulo)}</option>`).join("");
}

function panelTareas() {
  if (vista.tarea) {
    const t = buscarTarea(vista.tarea);
    if (t) return detalleTarea(t);
    vista.tarea = null;
  }
  if (!datos.proyecto) return '<p class="vacio">Sin proyecto todavía.</p><button class="primario" data-accion="nueva-idea" style="width:100%">Nuevo proyecto</button>';
  const html = [];
  if (vista.nueva) {
    html.push(`<div class="caja"><strong>Nueva tarea</strong>
<input type="text" id="nueva-titulo" placeholder="Título" style="margin-top:10px">
<textarea id="nueva-desc" rows="3" placeholder="¿Qué hay que hacer?" style="margin-top:8px"></textarea>
<select id="nueva-rol" style="margin-top:8px">${opcionesAgentes("")}</select>
<div class="fila"><button class="secundario" data-accion="cancelar-nueva">Cancelar</button><button class="primario" data-accion="crear-tarea">Crear</button></div></div>`);
  } else {
    html.push('<button class="secundario" data-accion="mostrar-nueva" style="width:100%">+ Añadir tarea</button>');
  }
  for (const [titulo, estado] of [["Te preguntan", "esperando"], ["En marcha", "en_curso"], ["En GitHub", "revisando"], ["Con error", "error"], ["Hechas con fallos", "con_fallo"], ["En cola", "pendiente"], ["Hechas", "hecha"]]) {
    // «Hechas con fallos» sale aparte: no se mezclan con las que de verdad están bien
    const grupo = datos.tareas.filter((t) => estado === "con_fallo" ? estadoVisible(t) === "con_fallo"
      : estado === "hecha" ? t.estado === "hecha" && !t.problema : t.estado === estado);
    if (!grupo.length) continue;
    const boton = estado === "error" && grupo.length > 1 ? '<button class="mini-btn ancho" data-accion="reintentar-todas" title="Reintentar todas">↻ todas</button>' : "";
    html.push(`<h3>${titulo} · ${grupo.length}${boton}</h3><div class="lista">` + grupo.map(itemTarea).join("") + "</div>");
  }
  return html.join("");
}

function detalleTarea(t) {
  const a = agentePorId(t.rol);
  const quien = a ? `${a.nombre} · ${a.titulo}` : "Sin asignar";
  const html = ['<button class="volver" data-accion="volver">← Todas las tareas</button>'];
  if (vista.editando) {
    const selector = t.tipo === "normal" ? `<label class="muted" style="display:block;margin-top:8px">Asignada a<select id="editar-rol" style="margin-top:4px">${opcionesAgentes(t.rol)}</select></label>` : "";
    html.push(`<div class="caja"><strong>Editar tarea</strong>
<input type="text" id="editar-titulo" value="${esc(t.titulo)}" style="margin-top:10px">
<textarea id="editar-desc" rows="4" style="margin-top:8px">${esc(t.descripcion)}</textarea>${selector}
<div class="fila"><button class="secundario" data-accion="cancelar-edicion">Cancelar</button><button class="primario" data-accion="guardar-edicion" data-id="${t.id}">Guardar</button></div></div>`);
  } else {
    html.push(`<h2>${esc(t.titulo)}</h2><div class="muted">${esc(quien)} · ${chip(estadoVisible(t))}</div><p>${esc(t.descripcion)}</p>`);
  }
  if (t.pregunta) html.push(cajaPregunta(t));
  if (t.problema) html.push(`<div class="caja aviso-fallo"><strong>⚠ Terminada con fallos</strong><p class="muted">${esc(t.problema)}</p><button class="primario" data-accion="arreglar" data-id="${t.id}">🔧 Que lo arreglen</button></div>`);
  if (t.error) html.push(`<div class="caja"><strong style="color:var(--rojo)">Algo falló</strong><p class="muted">${esc(t.error)}</p><button class="primario" data-accion="reintentar" data-id="${t.id}">Reintentar</button></div>`);
  if (t.parcial && t.estado !== "hecha") html.push(`<div class="caja"><strong>↻ Se quedó sin espacio a mitad</strong><p class="muted">Lo que llevaba escrito está guardado y el agente seguirá justo donde lo dejó (continuación ${t.continuaciones} de 3).</p></div>`);
  if (t.avance && t.estado !== "hecha") html.push(`<h3>Avance mientras decides</h3><div class="md">${md(t.avance)}</div>`);
  if (t.git && (t.git.pr || t.git.archivos.length)) html.push(cajaGitTarea(t));
  if (t.resultado) {
    const version = t.versiones > 0 ? ` · versión ${t.versiones + 1}` : "";
    html.push(`<h3>Resultado${version} <button class="mini-btn" data-accion="copiar" data-id="${t.id}" title="Copiar">⧉</button></h3><div class="md">${md(t.resultado)}</div>`);
  } else if (t.estado === "en_curso") {
    html.push('<p class="vacio">⌨️ Trabajando en ello…</p>');
  }
  if (t.respuestas.length) html.push("<h3>Tus decisiones</h3>" + t.respuestas.map((r) => `<div class="nota"><small>${esc(r.pregunta)}</small>${esc(r.respuesta)}</div>`).join(""));
  if (t.notas.length) html.push("<h3>Tus comentarios</h3>" + t.notas.map((n) => `<div class="nota"><small>${n.aplicada ? "aplicado" : "pendiente"}</small>${esc(n.texto)}</div>`).join(""));
  if (!vista.editando) {
    const ocupado = t.estado === "en_curso";
    const esPlan = t.tipo === "plan";
    const avisoPlan = esPlan ? '<p class="muted" style="font-size:13px">Rehacer el plan conserva las tareas hechas y en marcha; solo cambia las que no han empezado. Si solo quieres pasar un enlace o una regla al equipo, usa <b>Indicaciones</b> en la pestaña Proyecto.</p>' : "";
    const seguroPlan = armado === "rehacer-" + t.id;
    html.push(`<h3>¿Algo se ve mal?</h3>${avisoPlan}
<textarea id="nota-${t.id}" rows="3" placeholder="Escribe qué cambiar. Ej.: usa colores más cálidos, cambia la librería por…"></textarea>
<div class="fila"><button class="secundario" data-accion="nota" data-id="${t.id}">Guardar comentario</button>
<button class="primario${seguroPlan ? " armado" : ""}" data-accion="rehacer" data-id="${t.id}"${ocupado ? " disabled" : ""}>${seguroPlan ? "¿Replanificar? Toca otra vez" : esPlan ? "Replanificar con cambios" : "Rehacer con cambios"}</button></div>
<div class="fila"><button class="secundario" data-accion="editar" data-id="${t.id}">Editar tarea</button>`);
    if (t.tipo !== "plan") {
      const seguro = armado === "borrar-" + t.id;
      html.push(`<button class="peligro${seguro ? " armado" : ""}" data-accion="borrar" data-id="${t.id}">${seguro ? "¿Seguro? Toca otra vez" : "Borrar"}</button>`);
    }
    html.push("</div>");
  }
  return html.join("");
}

function panelPizarra() {
  const pz = datos.pizarra;
  const html = [Pizarra.html(datos, true, true)];
  if (datos.proyecto && pz && pz.fases.length && datos.proyecto.fase !== "terminado") {
    const director = agentePorId("director");
    html.push(`<h3>Hablar con ${esc(director ? director.nombre : "el director")}</h3>
<textarea id="nota-pizarra" rows="2" placeholder="Opcional: qué quieres que cambie o tenga en cuenta (ej.: añade una fase de pruebas con jugadores)"></textarea>
<div class="fila"><button class="primario" data-accion="pedir-pizarra"${pz.actualizando ? " disabled" : ""}>${pz.actualizando ? "Escribiendo…" : pz.pendiente ? "Repaso pedido ✓" : "Pedir que la repase"}</button></div>`);
  }
  html.push(`<div class="fila"><a class="secundario enlace-btn" href="/pizarra" target="_blank" rel="noopener">⛶ Abrir en grande</a>
<button class="secundario" data-accion="descargar-pizarra"${datos.proyecto ? "" : " disabled"}>⬇ Descargar .html</button></div>
<p class="muted" style="font-size:12px">El director la repasa solo cada 3 tareas terminadas. El avance de cada fase se calcula en directo con sus tareas.</p>`);
  return html.join("");
}

// Lo que la tarea tiene en GitHub: la Pull Request, su estado, las capturas y los archivos.
function cajaGitTarea(t) {
  const g = t.git;
  const enlace = g.url ? `<a href="${esc(g.url)}" target="_blank" rel="noopener">PR #${g.pr} ↗</a>` : "Sin PR todavía";
  const estado = NOMBRE_GIT[g.estado] || "";
  const ci = g.estado === "qa" || g.estado === "fusionando" || g.estado === "fusionada" || g.capturas.length
    ? (g.ci_ok ? '<span class="chip hecha">Compila y se ejecuta</span>' : '<span class="chip error">Falló al compilar o ejecutar</span>') : "";
  const rondas = g.rondas ? ` · ${g.rondas} ronda${g.rondas > 1 ? "s" : ""} de cambios` : "";
  const capturas = g.capturas.length && g.pr && g.sha
    ? `<div class="capturas">${g.capturas.map((c) => `<img alt="${esc(c)}" data-captura="${esc(g.pr + "/" + g.sha + "/" + c)}">`).join("")}</div><a class="volver" href="/capturas.html?tarea=${esc(t.id)}" target="_blank" rel="noopener">⛶ Ver capturas en grande</a>`
    : "";
  return `<div class="caja github"><strong>🔀 GitHub · ${enlace}</strong>
<p class="muted" style="margin:6px 0">${esc(estado)}${rondas}${g.rama ? " · rama " + esc(g.rama) : ""}</p>${ci}${capturas}
<button class="secundario" data-accion="ver-archivos" data-id="${esc(t.id)}" style="width:100%;margin-top:10px">📄 Ver ${g.archivos.length} archivo${g.archivos.length === 1 ? "" : "s"}</button>
<div id="archivos-${esc(t.id)}"></div></div>`;
}

// Las capturas vienen de la rama «capturas» del repo privado, a través del servidor (en base64).
const capturasCargadas = {};
async function cargarCapturas() {
  for (const img of $$("img[data-captura]")) {
    const ruta = img.dataset.captura;
    if (capturasCargadas[ruta]) { img.src = capturasCargadas[ruta]; continue; }
    if (img.dataset.pedida) continue;
    img.dataset.pedida = "1";
    try {
      const r = await fetch("/api/captura?ruta=" + ruta.split("/").map(encodeURIComponent).join("/"), { headers: { "x-clave": clave } });
      const d = await r.json();
      if (d.content) { capturasCargadas[ruta] = "data:image/png;base64," + d.content.replace(/\s/g, ""); img.src = capturasCargadas[ruta]; }
    } catch (e) { /* sin captura */ }
  }
}

function panelPreguntas() {
  const lista = conPregunta();
  if (!lista.length) return '<p class="vacio">No hay preguntas pendientes. 🎉<br>Cuando un agente necesite que elijas algo aparecerá aquí.</p>';
  const intro = datos.modo === "auto" ? "En modo automático estas partes quedan aparte y el equipo sigue con lo demás." : "En modo manual el agente espera tu respuesta.";
  return `<p class="muted">${intro}</p>` + lista.map(cajaPregunta).join("");
}

const PROVEEDORES = [
  ["claude", "Claude Code en el servidor (tu suscripción, trabaja solo)"],
  ["cowork", "Cowork (tu plan de Claude, desde la app)"],
  ["api", "API de Anthropic (clave con saldo)"],
  ["demo", "Demo (simulado, sin IA)"],
];

function cajaAjustes() {
  const aj = datos.ajustes;
  const prov = aj.proveedor;
  let estado;
  if (prov === "claude") estado = aj.claude_token
    ? '<span class="chip hecha">⚡ Claude Code en el servidor</span>' + (aj.claude_del_servidor ? ' <small class="muted">(token del servidor)</small>' : "")
    : '<span class="chip error">Falta el token de Claude Code</span>';
  else if (prov === "cowork") estado = `<span class="chip en_curso">🤝 Modo Cowork</span> <small class="muted">${aj.cowork_pendientes} trabajo${aj.cowork_pendientes === 1 ? "" : "s"} esperando</small>`;
  else if (datos.demo) estado = prov === "demo" ? '<span class="chip pendiente">Modo demo</span>' : '<span class="chip error">Falta la clave de API</span>';
  else estado = `<span class="chip hecha">Clave ${esc(aj.clave)}</span>` + (aj.clave_del_servidor ? ' <small class="muted">(variable del servidor)</small>' : "");
  const limite = aj.limite > 0 ? aj.limite : "";
  const prueba = aj.prueba ? `<p class="muted" style="margin:8px 0 0">${esc(aj.prueba)}</p>` : "";
  const quitar = prov === "api" && aj.clave && !aj.clave_del_servidor ? '<button class="volver" style="margin-top:10px" data-accion="quitar-clave">Quitar la clave guardada</button>' : "";
  const ayudas = {
    claude: '<p class="muted" style="font-size:13px;margin:8px 0 0">El estudio ejecuta Claude Code en su propio servidor, con tu suscripción (Pro o Max): los agentes trabajan solos, día y noche, sin la app de Claude ni créditos de API. Cuenta para los límites de tu plan; si llegas al límite, el estudio espera y sigue solo. Crea el token en tu PC con <code>claude setup-token</code> y pégalo aquí.</p><label>Token de Claude Code<input type="password" id="aj-token-claude" autocomplete="off" placeholder="sk-ant-oat01-… (vacío = no cambiar)"></label>',
    cowork: '<p class="muted" style="font-size:13px;margin:8px 0 0">Los agentes dejan su trabajo en una cola y Claude lo hace desde Cowork con tu plan, sin gastar créditos de API. Abre Cowork y di <b>«trabaja en el estudio»</b> (o programa que lo haga cada hora). El modelo y el esfuerzo de cada agente se respetan en lo posible.</p>',
    api: '<label>Clave de API de Anthropic<input type="password" id="aj-clave" autocomplete="off" placeholder="sk-ant-… (vacío = no cambiar)"></label>',
  };
  // Se ve la ayuda del proveedor elegido en el desplegable, aunque aún no se haya guardado
  const ayuda = Object.keys(ayudas).map((k) => `<div data-solo-proveedor="${k}"${k === prov ? "" : " hidden"}>${ayudas[k]}</div>`).join("");
  const clave = "";
  const local = { lista: `<span class="chip hecha">IA propia lista</span>`, descargando: `<span class="chip en_curso">IA propia descargándose…</span>`, error: `<span class="chip error">La IA propia no se pudo descargar</span>` }[(aj.local || "").split(" ")[0]] || '<span class="chip pendiente">IA propia no instalada</span>';
  const cajaLocal = `<p class="muted" style="font-size:13px;margin:10px 0 0">${local} <small>(${esc(aj.modelo_local || "")})</small><br>Elige «IA propia» como cerebro de un agente para que trabaje con el modelo que corre dentro del servidor: gratis y sin depender de nadie, pero lenta y menos lista que Claude. Va bien para textos, guiones, investigación y música; para programar, mejor Claude.</p>`;
  return `<h3>Ajustes de IA</h3><div class="caja ajustes">${estado}
<label>Quién hace el trabajo<select id="aj-proveedor">${PROVEEDORES.map((p) => `<option value="${p[0]}"${p[0] === prov ? " selected" : ""}>${p[1]}</option>`).join("")}</select></label>
${ayuda}${clave}
<label>Modelo general (el de todos los agentes que no tengan uno propio)<input type="text" id="aj-modelo" list="lista-modelos" value="${esc(aj.modelo)}"><datalist id="lista-modelos">${MODELOS.map((m) => `<option value="${m[0]}">${m[1]} · ${m[2]}</option>`).join("")}</datalist></label>
<label>Esfuerzo general (cuánto piensan antes de responder)<select id="aj-esfuerzo">${ESFUERZOS.map((e) => `<option value="${e[0]}"${e[0] === aj.esfuerzo ? " selected" : ""}>${e[1]}</option>`).join("")}</select></label>
${cajaLocal}
<p class="muted" style="font-size:12px;margin:8px 0 0">Para que un agente sea más listo que otro, cámbiale el cerebro en «Editar equipo» o tocándolo en la sala.</p>
<label>Máximo de llamadas por proyecto<input type="number" id="aj-limite" min="0" value="${limite}" placeholder="Sin límite"></label>
<div class="fila"><button class="primario" data-accion="guardar-ajustes">Guardar</button><button class="secundario" data-accion="probar-ia">Probar</button></div>
${prueba}${quitar}</div>${cajaGitHub()}`;
}

function cajaGitHub() {
  const aj = datos.ajustes;
  const estado = aj.github
    ? `<span class="chip hecha">GitHub conectado${aj.github_login ? " · " + esc(aj.github_login) : ""}</span>` + (aj.github_del_servidor ? ' <small class="muted">(token del servidor)</small>' : "")
    : '<span class="chip pendiente">Sin GitHub</span>';
  const prueba = aj.prueba_github ? `<p class="muted" style="margin:8px 0 0">${esc(aj.prueba_github)}</p>` : "";
  return `<h3>GitHub</h3><div class="caja ajustes">${estado}
<p class="muted" style="font-size:13px;margin:8px 0 0">Con GitHub, cada proyecto tiene su repositorio privado y cada tarea es una Pull Request con archivos reales. GitHub Actions la compila, la ejecuta y saca capturas; el QA la revisa y, si está bien, se fusiona sola.</p>
<label>Token de GitHub<input type="password" id="aj-token-github" autocomplete="off" placeholder="github_pat_… o ghp_… (vacío = no cambiar)"></label>
<div class="fila"><button class="primario" data-accion="guardar-github">Guardar</button><button class="secundario" data-accion="probar-github"${aj.github ? "" : " disabled"}>Probar</button></div>${prueba}</div>`;
}

// Lo que todo el equipo tiene que tener en cuenta (un enlace, una regla, un dato): sin rehacer nada.
// Imágenes de referencia: lo que el dueño busca (estilo, personajes, pantallas). Los agentes las miran.
function cajaReferencias(p) {
  const refs = p.referencias || [];
  const lista = refs.map((r) => `<figure class="referencia"><img alt="${esc(r.nota || r.nombre)}" data-referencia="${esc(r.nombre)}"><figcaption>${esc(r.nota || r.nombre)}</figcaption><button class="mini-btn" data-accion="quitar-referencia" data-valor="${esc(r.nombre)}" title="Quitar">✕</button></figure>`).join("");
  return `<h3>Imágenes de referencia</h3>${refs.length ? `<div class="referencias">${lista}</div>` : '<p class="muted" style="font-size:13px">Sube imágenes de lo que buscas (estilo, personajes, pantallas de otros juegos…) y los agentes las mirarán antes de trabajar.</p>'}
<input type="text" id="nota-referencia" placeholder="Qué quieres de esta imagen (opcional). Ej.: la paleta y el estilo de los personajes">
<input type="file" id="archivo-referencia" accept="image/*" multiple hidden>
<div class="fila"><button class="secundario" data-accion="subir-referencia">🖼 Añadir imagen</button></div>`;
}

const referenciasCargadas = {};
async function cargarReferencias() {
  for (const img of $$("img[data-referencia]")) {
    const nombre = datos.proyecto_id + "/" + img.dataset.referencia;
    if (referenciasCargadas[nombre]) { img.src = referenciasCargadas[nombre]; continue; }
    if (img.dataset.pedida) continue;
    img.dataset.pedida = "1";
    try {
      const r = await fetch("/api/referencia?nombre=" + encodeURIComponent(img.dataset.referencia), { headers: { "x-clave": clave }, cache: "no-store" });
      const d = await r.json();
      if (d.datos) { referenciasCargadas[nombre] = d.datos; img.src = d.datos; }
    } catch (e) { /* se reintenta al repintar */ }
  }
}

// Reduce la imagen en el navegador (lado mayor de 1024 px, JPEG): pesa poco y a la IA le cuesta menos tokens verla.
function reducirImagen(archivo) {
  return new Promise((resolver, fallar) => {
    const img = new Image();
    img.onload = () => {
      const escala = Math.min(1, 1024 / Math.max(img.width, img.height));
      const lienzo = document.createElement("canvas");
      lienzo.width = Math.max(1, Math.round(img.width * escala));
      lienzo.height = Math.max(1, Math.round(img.height * escala));
      const ctx = lienzo.getContext("2d");
      ctx.fillStyle = "#ffffff";
      ctx.fillRect(0, 0, lienzo.width, lienzo.height);
      ctx.drawImage(img, 0, 0, lienzo.width, lienzo.height);
      URL.revokeObjectURL(img.src);
      resolver(lienzo.toDataURL("image/jpeg", 0.82).split(",")[1]);
    };
    img.onerror = () => fallar(new Error("No es una imagen"));
    img.src = URL.createObjectURL(archivo);
  });
}
async function subirReferencias(archivos) {
  const nota = valorDe("#nota-referencia").trim();
  let subidas = 0;
  for (const archivo of archivos) {
    try {
      if (await enviar("referencia", { datos: await reducirImagen(archivo), nota })) subidas++;
      else break;
    } catch (e) { avisar("No pude leer «" + archivo.name + "»", true); }
  }
  if (subidas) avisar(subidas === 1 ? "✓ Imagen añadida: el equipo la tendrá en cuenta" : `✓ ${subidas} imágenes añadidas`);
}

function cajaIndicaciones(p) {
  const lista = (p.indicaciones || []).map((t, i) => `<div class="nota indicacion"><span>${esc(t)}</span><button class="mini-btn" data-accion="quitar-indicacion" data-valor="${i}" title="Quitar">✕</button></div>`).join("");
  return `<h3>Indicaciones para todo el equipo</h3>${lista || '<p class="muted" style="font-size:13px">Lo que escribas aquí (un enlace, una regla, un dato) lo tendrán en cuenta todos los agentes en sus próximas tareas, sin rehacer nada.</p>'}
<textarea id="nueva-indicacion" rows="2" placeholder="Ej.: el motor es https://github.com/… — usadlo en todo el código"></textarea>
<div class="fila"><button class="secundario" data-accion="indicacion">+ Añadir indicación</button></div>`;
}

function panelProyecto() {
  const p = datos.proyecto;
  const html = [];
  if (!p) {
    html.push('<p class="vacio">Todavía no hay proyecto.</p>');
  } else {
    const hechas = datos.tareas.filter((t) => t.estado === "hecha").length;
    html.push(`<h2>${esc(p.nombre)}</h2><span class="muted">${esc(FASES[p.fase] || p.fase)}</span><h3>Idea</h3><p>${esc(p.idea)}</p>`);
    if (p.repo_estado) {
      const repoTxt = p.repo_estado === "listo" ? `<a href="${esc(p.repo_url)}" target="_blank" rel="noopener">github.com/${esc(p.repo)} ↗</a>`
        : p.repo_estado === "creando" ? "Creando el repositorio privado…"
        : `<span style="color:var(--rojo)">${esc(p.github_error || "No se pudo crear el repositorio")}</span> <button class="mini-btn ancho" data-accion="reintentar-repo">↻ reintentar</button>`;
      html.push(`<h3>Repositorio</h3><p>🔀 ${repoTxt}</p>`);
    }
    html.push(cajaIndicaciones(p));
    html.push(cajaReferencias(p));
    if (p.resumen) html.push(`<h3>Plan</h3><p>${esc(p.resumen)}</p>`);
    const final = p.final ? buscarTarea(p.final) : null;
    if (final) html.push(`<h3>Entrega final</h3><div class="md">${md(final.resultado)}</div>`);
    const limite = datos.ajustes.limite;
    const llamadas = limite > 0 ? `${datos.uso_proyecto}/${limite}` : datos.uso_proyecto;
    html.push(`<div class="metricas"><div><b>${hechas}/${datos.tareas.length}</b><small>tareas hechas</small></div>
<div><b>${conPregunta().length}</b><small>preguntas</small></div><div><b>${llamadas}</b><small>llamadas IA</small></div></div>
<button class="primario" data-accion="descargar-zip" style="width:100%;margin-top:10px" title="Todos los archivos del proyecto en un .zip, con o sin GitHub">⬇ Descargar proyecto (.zip)</button>
<button class="secundario" data-accion="exportar" style="width:100%;margin-top:6px">⬇ Solo los resultados (.md)</button>`);
  }
  const equipo = datos.agentes.map((a) => `<button class="item" style="--c:${a.color}" data-accion="agente" data-valor="${a.id}"><span class="bolita"></span><span class="txt"><strong>${esc(a.nombre)}</strong><small>${esc(a.titulo)} · 🧠 ${esc(cerebroTexto(a))}</small></span></button>`).join("");
  html.push(`<h3>Equipo · ${datos.agentes.length}</h3><div class="lista">${equipo}</div><button class="secundario" data-accion="editar-equipo" style="width:100%;margin-top:8px">👥 Editar equipo</button>`);
  html.push(cajaAjustes());
  const seguro = armado === "reiniciar";
  const otros = (datos.proyectos || []).length;
  html.push(`<div class="fila" style="margin-top:16px"><button class="secundario" data-accion="ver-proyectos">📁 Mis proyectos · ${otros}</button><button class="primario" data-accion="nueva-idea">+ Nuevo proyecto</button></div>`);
  if (p) html.push(`<div class="fila"><button class="peligro${seguro ? " armado" : ""}" data-accion="reiniciar">${seguro ? "¿Seguro? Se borra este proyecto · Toca otra vez" : "Borrar este proyecto"}</button></div>`);
  html.push("<h3>Registro</h3>");
  const registro = datos.registro.slice().reverse();
  if (!registro.length) html.push('<p class="muted">Vacío.</p>');
  for (const r of registro.slice(0, 60)) {
    const a = agentePorId(r.agente);
    html.push(`<div class="registro-linea" style="--c:${a ? a.color : "#999"}"><time>${horaTexto(r.t)}</time><b>${esc(a ? a.nombre : "Estudio")}</b> ${esc(r.texto)}</div>`);
  }
  html.push(`<p class="muted" style="font-size:12px;margin-top:12px">Hecho en Ara · ${datos.trabajadores} agentes pueden trabajar a la vez · ${datos.uso.entrada + datos.uso.salida} tokens en total</p>`);
  return html.join("");
}

// ───────────────────────── Proyectos ─────────────────────────

function pintarProyectos() {
  const lista = (datos.proyectos || []).slice().sort((a, b) => b.fecha - a.fecha);
  if (!lista.length) { $("#lista-proyectos").innerHTML = '<p class="vacio">Aún no hay proyectos.</p>'; return; }
  $("#lista-proyectos").innerHTML = lista.map((p) => {
    const fase = FASES[p.fase] || (p.fase ? p.fase : "Sin empezar");
    const estado = p.abierto ? '<span class="chip en_curso">Abierto</span>' : '<span class="chip pendiente">En espera</span>';
    const avance = p.total ? ` · ${p.hechas}/${p.total} tareas` : "";
    const fecha = p.fecha ? " · " + new Date(p.fecha * 1000).toLocaleDateString("es-ES", { day: "numeric", month: "short" }) : "";
    return `<button class="item proyecto-item${p.abierto ? " abierto" : ""}" data-accion="abrir-proyecto" data-valor="${esc(p.id)}">
<span class="txt"><strong>${esc(p.nombre || "Proyecto")}</strong><small>${esc(fase)}${avance}${fecha}</small><small class="idea-corta">${esc(p.idea)}</small></span>${estado}</button>`;
  }).join("");
}
function abrirProyectos() {
  pintarProyectos();
  $("#capa-proyectos").hidden = false;
}

function pintarPanel(forzar) {
  const contenido = $("#contenido");
  const activo = document.activeElement;
  const escribiendo = activo && ["TEXTAREA", "INPUT", "SELECT"].includes(activo.tagName) && contenido.contains(activo);
  const firma = JSON.stringify([vista, armado, datos.proyecto, datos.agentes, datos.tareas, datos.modo, datos.registro.length, datos.uso, datos.ajustes, datos.demo, datos.pizarra, datos.pausado]);
  if (firma === firmaPanel && !forzar) return;
  if (escribiendo && !forzar) return;
  firmaPanel = firma;
  const p = vista.pestana;
  const paneles = { agente: panelAgente, tareas: panelTareas, pizarra: panelPizarra, preguntas: panelPreguntas, proyecto: panelProyecto };
  contenido.innerHTML = (paneles[p] || panelProyecto)();
  cargarCapturas();
  cargarReferencias();
  for (const b of $$("#pestanas button")) {
    b.classList.toggle("activo", b.dataset.valor === p);
    if (b.dataset.valor === "preguntas") b.innerHTML = "Preguntas" + (conPregunta().length ? '<span class="punto"></span>' : "");
  }
}

function pintarBarra() {
  const p = datos.proyecto;
  $("#nombre-proyecto").textContent = p ? p.nombre : "Estudio de agentes";
  let fase = "Sin proyecto";
  if (p) {
    fase = FASES[p.fase] || p.fase;
    if (p.fase === "trabajando") {
      const conFallos = datos.tareas.filter((t) => t.problema).length;
      fase = `En marcha · ${datos.tareas.filter((t) => t.estado === "hecha").length}/${datos.tareas.length} tareas` + (conFallos ? ` · ⚠ ${conFallos} con fallos` : "");
    }
  }
  if (datos.pausado) fase = (datos.motivo_pausa ? "⏸ Parado · " : "⏸ En pausa · ") + fase;
  if (datos.demo) fase += " · demo";
  else if (datos.ajustes.proveedor === "cowork") fase += " · Cowork";
  $("#fase").textContent = fase;
  $("#modo-manual").classList.toggle("activo", datos.modo === "manual");
  $("#modo-auto").classList.toggle("activo", datos.modo === "auto");
  const pausa = $("#btn-pausa");
  pausa.innerHTML = datos.pausado ? ICONO_SEGUIR : ICONO_PAUSA;
  pausa.title = datos.pausado ? "Continuar" : "Pausar";
  pausa.classList.toggle("activo", datos.pausado);
  const n = conPregunta().length;
  $("#btn-preguntas").hidden = n === 0;
  $("#num-preguntas").textContent = n;
  document.title = (n ? `(${n}) ` : "") + "Estudio de agentes";
  if (preguntasAntes >= 0 && n > preguntasAntes) avisar("❓ Un agente necesita que elijas algo");
  preguntasAntes = n;
  const aviso = $("#aviso");
  aviso.classList.remove("error");
  if (datos.pausado) aviso.textContent = "Estudio en pausa";
  else if (p && p.fase === "planificando") aviso.textContent = "📋 " + agentePorId("director").nombre + " está planificando tu idea…";
  else aviso.textContent = "";
  if (!p && $("#capa-idea").hidden && $("#capa-clave").hidden && $("#capa-proyectos").hidden) {
    if ((datos.proyectos || []).length) abrirProyectos(); else abrirCapa("idea");
  }
  if (!$("#capa-proyectos").hidden) pintarProyectos();
  pintarBanda();
  pintarMiniPizarra();
}

// Aviso de arriba cuando el estudio se paró solo (sin saldo, límite de llamadas, la API falla) o está esperando a la API.
function pintarBanda() {
  const banda = $("#banda");
  let html = "";
  if (datos.pausado && datos.motivo_pausa) {
    html = `<span>⏸ ${esc(datos.motivo_pausa)}</span><button class="primario" data-accion="retomar">▶ Retomar</button>`;
  } else if (!datos.pausado && datos.espera_hasta > datos.ahora) {
    const segundos = Math.max(1, Math.round(datos.espera_hasta - datos.ahora));
    html = `<span>⏳ La API pidió un respiro: el equipo sigue solo en ${segundos} s, sin perder nada.</span><button class="secundario" data-accion="retomar">Reintentar ya</button>`;
  }
  if (!html && datos.ajustes.proveedor === "cowork" && datos.ajustes.cowork_pendientes > 0 && !datos.pausado) {
    const n = datos.ajustes.cowork_pendientes;
    html = `<span>🤝 ${n} trabajo${n === 1 ? "" : "s"} esperando a Cowork. Abre Cowork y di «trabaja en el estudio».</span>`;
  }
  banda.hidden = !html;
  if (banda.dataset.html !== html) { banda.dataset.html = html; banda.innerHTML = html; }
}

function pintarMiniPizarra() {
  const mini = $("#mini-pizarra");
  const r = Pizarra.resumen(datos);
  mini.hidden = !r;
  if (!r) return;
  const texto = `<b>📋 ${r.fase === "🏁" ? "🏁" : "Fase " + r.fase + "/" + r.total}</b><span>${esc(r.titulo)}</span>${r.escribiendo ? "<small>✎ escribiendo…</small>" : ""}`;
  if (mini.dataset.html !== texto) { mini.dataset.html = texto; mini.innerHTML = texto; }
  mini.classList.toggle("escribiendo", !!r.escribiendo);
}

function pintarTodo(forzar) {
  if (!datos) return;
  actualizarSala();
  pintarBarra();
  pintarPanel(forzar);
}

// ───────────────────────── Comunicación ─────────────────────────

function pedirClave() {
  $("#capa-clave").hidden = false;
  $("#capa-idea").hidden = true;
  $("#texto-clave").focus();
}

// El servidor (en Ara) recibe una línea por campo: `clave<TAB>valor`, con el valor escapado como en JSON.
function formulario(campos) {
  return Object.entries(campos).map(([k, v]) => {
    const valor = typeof v === "boolean" ? (v ? "1" : "0") : String(v == null ? "" : v);
    return k + "\t" + JSON.stringify(valor).slice(1, -1);
  }).join("\n");
}

async function actualizar() {
  let r;
  try {
    r = await fetch("/api/estado", { headers: { "x-clave": clave }, cache: "no-store" });
  } catch (e) {
    const aviso = $("#aviso");
    aviso.textContent = "Sin conexión con el estudio… reintentando";
    aviso.classList.add("error");
    return;
  }
  if (r.status === 401) return pedirClave();
  if (!r.ok) return;
  datos = await r.json();
  pintarTodo(false);
}

async function enviar(accion, campos) {
  let r;
  try {
    r = await fetch("/api/" + accion, { method: "POST", headers: { "x-clave": clave, "content-type": "text/plain;charset=utf-8" }, body: formulario(campos || {}) });
  } catch (e) {
    avisar("No hay conexión con el estudio", true);
    return null;
  }
  if (r.status === 401) { pedirClave(); return null; }
  let res = null;
  try { res = await r.json(); } catch (e) { /* respuesta vacía */ }
  if (!r.ok || !res) { avisar((res && res.error) || "Algo salió mal", true); return null; }
  datos = res.estado;
  pintarTodo(true);
  return res;
}

const valorDe = (sel) => { const el = $(sel); return el ? el.value : ""; };

function exportar() {
  const p = datos.proyecto;
  if (!p) return;
  const partes = [`# ${p.nombre}`, `**Idea:** ${p.idea}`];
  if (p.resumen) partes.push(`**Plan:** ${p.resumen}`);
  for (const t of datos.tareas) {
    if (!t.resultado || t.tipo === "plan") continue;
    const a = agentePorId(t.rol);
    partes.push(`---\n\n## ${t.titulo}\n_${a ? a.nombre + " · " + a.titulo : ""}_\n\n${t.resultado}`);
  }
  bajar(new Blob([partes.join("\n\n")], { type: "text/markdown;charset=utf-8" }), (slugNombre(p.nombre) || "proyecto") + ".md");
}

// ───────────────────────── Descargar el proyecto (.zip) ─────────────────────────
// El .zip se monta en el navegador (sin compresión, sin librerías): así el proyecto se puede bajar aunque GitHub
// no llegara a conectarse. Lleva los archivos que entregó cada tarea y, de las que solo dejaron texto, los bloques
// de código que van bajo un título con su ruta («## `scripts/x.gd`»); además, el texto de cada tarea en docs/.

function slugNombre(t) {
  return (t || "").normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
}

function bajar(blob, nombre) {
  const url = URL.createObjectURL(blob);
  const enlace = document.createElement("a");
  enlace.href = url;
  enlace.download = nombre;
  document.body.appendChild(enlace);
  enlace.click();
  enlace.remove();
  setTimeout(() => URL.revokeObjectURL(url), 2000);
}

// Una ruta de archivo sola en una línea («## `scripts/a.gd`», «**data/x.json**:»), o "".
function rutaDeLinea(linea) {
  const t = linea.trim().replace(/^#+\s*/, "").replace(/[*`]/g, "").replace(/\s*\((nuevo|cambia|completo|nueva)[^)]*\)\s*$/i, "").replace(/:$/, "").trim();
  if (!/^[\w.-]+(\/[\w.-]+)*\.[A-Za-z0-9]{1,10}$/.test(t) || t.includes("..")) return "";
  return t;
}

// Los archivos completos que hay escritos dentro de un texto en Markdown: [{ruta, contenido}]
function archivosDeTexto(texto) {
  const lineas = (texto || "").split("\n");
  const salida = [];
  let i = 0;
  while (i < lineas.length) {
    const valla = /^\s*(`{3,})/.exec(lineas[i]);
    if (!valla) { i++; continue; }
    let j = i - 1;
    while (j >= 0 && !lineas[j].trim()) j--;
    const ruta = j >= 0 ? rutaDeLinea(lineas[j]) : "";
    let fin = i + 1;
    while (fin < lineas.length && !lineas[fin].trim().startsWith(valla[1])) fin++;
    if (ruta) salida.push({ ruta, contenido: lineas.slice(i + 1, fin).join("\n") + "\n" });
    i = fin + 1;
  }
  return salida;
}

let tablaCrc = null;
function crc32(bytes) {
  if (!tablaCrc) {
    tablaCrc = new Uint32Array(256);
    for (let n = 0; n < 256; n++) {
      let c = n;
      for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
      tablaCrc[n] = c >>> 0;
    }
  }
  let crc = 0xffffffff;
  for (let i = 0; i < bytes.length; i++) crc = tablaCrc[(crc ^ bytes[i]) & 0xff] ^ (crc >>> 8);
  return (crc ^ 0xffffffff) >>> 0;
}

// archivos: Map ruta -> Uint8Array. Devuelve el Blob del .zip (método «almacenar», nombres en UTF-8).
function montarZip(archivos) {
  const codif = new TextEncoder();
  const ahora = new Date();
  const hora = (ahora.getHours() << 11) | (ahora.getMinutes() << 5) | (ahora.getSeconds() >> 1);
  const fecha = ((ahora.getFullYear() - 1980) << 9) | ((ahora.getMonth() + 1) << 5) | ahora.getDate();
  const trozos = [];
  const indice = [];
  let pos = 0;
  for (const [ruta, bytes] of archivos) {
    const nombre = codif.encode(ruta);
    const crc = crc32(bytes);
    const cab = new DataView(new ArrayBuffer(30));
    cab.setUint32(0, 0x04034b50, true); cab.setUint16(4, 20, true); cab.setUint16(6, 0x0800, true); cab.setUint16(8, 0, true);
    cab.setUint16(10, hora, true); cab.setUint16(12, fecha, true); cab.setUint32(14, crc, true);
    cab.setUint32(18, bytes.length, true); cab.setUint32(22, bytes.length, true); cab.setUint16(26, nombre.length, true);
    const cen = new DataView(new ArrayBuffer(46));
    cen.setUint32(0, 0x02014b50, true); cen.setUint16(4, 20, true); cen.setUint16(6, 20, true); cen.setUint16(8, 0x0800, true);
    cen.setUint16(12, hora, true); cen.setUint16(14, fecha, true); cen.setUint32(16, crc, true);
    cen.setUint32(20, bytes.length, true); cen.setUint32(24, bytes.length, true); cen.setUint16(28, nombre.length, true);
    cen.setUint32(42, pos, true);
    trozos.push(cab.buffer, nombre, bytes);
    indice.push(cen.buffer, nombre);
    pos += 30 + nombre.length + bytes.length;
  }
  const tamIndice = indice.reduce((n, x) => n + x.byteLength, 0);
  const fin = new DataView(new ArrayBuffer(22));
  fin.setUint32(0, 0x06054b50, true); fin.setUint16(8, archivos.size, true); fin.setUint16(10, archivos.size, true);
  fin.setUint32(12, tamIndice, true); fin.setUint32(16, pos, true);
  return new Blob([...trozos, ...indice, fin.buffer], { type: "application/zip" });
}

function bytesDeBase64(b64) {
  const bin = atob(b64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  return bytes;
}

let descargando = false;
async function descargarZip() {
  const p = datos.proyecto;
  if (!p || descargando) return;
  descargando = true;
  avisar("Preparando el .zip…");
  try {
    const codif = new TextEncoder();
    const archivos = new Map();
    const poner = (ruta, contenido) => {
      const limpia = ruta.replace(/\\/g, "/").replace(/^\/+/, "");
      if (!limpia || limpia.split("/").includes("..")) return;
      archivos.set(limpia, typeof contenido === "string" && contenido.startsWith("base64:") ? bytesDeBase64(contenido.slice(7))
        : typeof contenido === "string" ? codif.encode(contenido) : contenido);
    };
    // En el orden en que se hicieron: si dos tareas escriben el mismo archivo, vale el de la última
    const tareas = datos.tareas.filter((t) => t.resultado || (t.git && t.git.archivos.length))
      .sort((a, b) => (a.actualizada || 0) - (b.actualizada || 0));
    const leeme = [`# ${p.nombre}`, "", p.idea, ""];
    if (p.resumen) leeme.push("## Plan", "", p.resumen, "");
    if (p.repo_estado === "listo") leeme.push(`Repositorio: ${p.repo_url}`, "");
    leeme.push("## Equipo", "", ...datos.agentes.map((a) => `- **${a.nombre}** · ${a.titulo}`), "", "## Tareas", "");
    let sueltos = 0;
    for (const t of tareas) {
      const a = agentePorId(t.rol);
      const doc = t.tipo === "final" ? "docs/ENTREGA_FINAL.md" : `docs/tareas/${t.id}-${slugNombre(t.titulo) || "tarea"}.md`;
      leeme.push(`- [${t.titulo}](${doc})${a ? " · " + a.nombre : ""}${t.estado === "hecha" ? "" : " · " + t.estado}`);
      let propios = [];
      if (t.git && t.git.archivos.length) {
        const r = await fetch("/api/detalle?crudo=1&id=" + encodeURIComponent(t.id), { headers: { "x-clave": clave }, cache: "no-store" });
        if (r.ok) propios = (await r.json()).archivos || [];
      }
      if (!propios.length) {
        propios = archivosDeTexto(t.resultado);
        sueltos += propios.length;
      }
      for (const f of propios) poner(f.ruta, f.contenido);
      if (t.resultado && !propios.some((f) => f.ruta === doc)) poner(doc, `# ${t.titulo}\n\n${t.resultado}\n`);
    }
    if (sueltos) leeme.push("", `> ${sueltos} archivos de este .zip se han sacado de los bloques de código que los agentes escribieron en sus entregas (el proyecto no llegó a tener repositorio). Los cambios parciales («añade esto a…») siguen explicados en docs/tareas/ y hay que aplicarlos a mano.`);
    if (!archivos.has("README.md")) poner("README.md", leeme.join("\n") + "\n");
    else poner("docs/ESTUDIO.md", leeme.join("\n") + "\n");
    bajar(montarZip(archivos), (slugNombre(p.nombre) || "proyecto") + ".zip");
    avisar(`⬇ ${archivos.size} archivos en el .zip`);
  } catch (e) {
    avisar("No se pudo preparar el .zip: " + e.message, true);
  } finally {
    descargando = false;
  }
}

// ───────────────────────── Eventos ─────────────────────────

async function alClic(ev) {
  const el = ev.target.closest("[data-accion]");
  if (!el || !datos) return;
  const accion = el.dataset.accion;
  const valor = el.dataset.valor;
  const id = el.dataset.id;
  if (accion !== "borrar" && accion !== "reiniciar" && accion !== "rehacer") armado = "";

  switch (accion) {
    case "agente":
      Object.assign(vista, { pestana: "agente", agente: valor, editando: false });
      pintarTodo(true);
      if (window.innerWidth <= 860 && el.classList.contains("personaje")) $("#panel").scrollIntoView({ behavior: "smooth" });
      break;
    case "pestana":
      Object.assign(vista, { pestana: valor, tarea: null, editando: false });
      pintarTodo(true);
      break;
    case "ver-preguntas":
      vista.pestana = "preguntas";
      pintarTodo(true);
      break;
    case "abrir-tarea":
      Object.assign(vista, { pestana: "tareas", tarea: valor, editando: false });
      pintarTodo(true);
      $("#contenido").scrollTop = 0;
      break;
    case "volver":
      Object.assign(vista, { tarea: null, editando: false });
      pintarTodo(true);
      break;
    case "modo":
      await enviar("modo", { modo: valor });
      break;
    case "pausa":
      await enviar("pausa", { pausado: !datos.pausado });
      break;
    case "opcion":
      if (await enviar("responder", { id, respuesta: valor })) avisar("✓ Respuesta enviada");
      break;
    case "responder-libre": {
      const respuesta = valorDe("#resp-" + id).trim();
      if (!respuesta) avisar("Escribe tu respuesta primero", true);
      else if (await enviar("responder", { id, respuesta })) avisar("✓ Respuesta enviada");
      break;
    }
    case "nota": {
      const texto = valorDe("#nota-" + id).trim();
      if (!texto) avisar("Escribe el comentario primero", true);
      else if (await enviar("nota", { id, texto })) avisar("✓ Comentario guardado (se aplicará al rehacer)");
      break;
    }
    case "rehacer": {
      const t = buscarTarea(id);
      if (t && t.tipo === "plan" && armado !== "rehacer-" + id) { armado = "rehacer-" + id; pintarTodo(true); break; }
      armado = "";
      if (await enviar("nota", { id, texto: valorDe("#nota-" + id).trim(), rehacer: true })) avisar(t && t.tipo === "plan" ? "🔁 El director replanifica lo que falta" : "🔁 El agente rehará la tarea");
      break;
    }
    case "subir-referencia":
      $("#archivo-referencia").click();
      break;
    case "quitar-referencia":
      await enviar("referencia", { borrar: valor });
      break;
    case "indicacion": {
      const texto = valorDe("#nueva-indicacion").trim();
      if (!texto) avisar("Escribe la indicación primero", true);
      else if (await enviar("indicacion", { texto })) avisar("✓ Todo el equipo lo tendrá en cuenta");
      break;
    }
    case "quitar-indicacion":
      await enviar("indicacion", { borrar: valor });
      break;
    case "reintentar":
      await enviar("nota", { id, texto: "", rehacer: true });
      break;
    case "arreglar": {
      const t = buscarTarea(id);
      const texto = "Esta tarea quedó con fallos: " + ((t && t.problema) || "") + " Investiga la causa y arréglala (mira el registro de GitHub Actions y la última revisión del QA).";
      if (await enviar("nota", { id, texto, rehacer: true })) avisar("🔧 El agente la arreglará");
      break;
    }
    case "copiar": {
      const t = buscarTarea(id);
      try { await navigator.clipboard.writeText(t.resultado); avisar("✓ Copiado"); } catch (e) { avisar("No se pudo copiar", true); }
      break;
    }
    case "editar":
      vista.editando = true;
      pintarTodo(true);
      break;
    case "cancelar-edicion":
      vista.editando = false;
      pintarTodo(true);
      break;
    case "guardar-edicion": {
      const cambios = { id, titulo: valorDe("#editar-titulo"), descripcion: valorDe("#editar-desc") };
      if ($("#editar-rol")) cambios.rol = valorDe("#editar-rol");
      vista.editando = false;
      await enviar("editar", cambios);
      break;
    }
    case "borrar":
      if (armado === "borrar-" + id) {
        armado = "";
        vista.tarea = null;
        await enviar("borrar", { id });
      } else {
        armado = "borrar-" + id;
        pintarTodo(true);
      }
      break;
    case "mostrar-nueva":
      vista.nueva = true;
      pintarTodo(true);
      $("#nueva-titulo").focus();
      break;
    case "cancelar-nueva":
      vista.nueva = false;
      pintarTodo(true);
      break;
    case "crear-tarea": {
      const titulo = valorDe("#nueva-titulo").trim();
      if (!titulo) { avisar("Ponle un título", true); break; }
      if (await enviar("nueva", { titulo, descripcion: valorDe("#nueva-desc"), rol: valorDe("#nueva-rol") })) {
        vista.nueva = false;
        pintarTodo(true);
      }
      break;
    }
    case "nueva-idea":
      abrirCapa("idea");
      break;
    case "ver-proyectos":
      abrirProyectos();
      break;
    case "cerrar-proyectos":
      $("#capa-proyectos").hidden = true;
      break;
    case "abrir-proyecto":
      if (valor === datos.proyecto_id) { $("#capa-proyectos").hidden = true; break; }
      if (await enviar("abrir", { id: valor })) {
        $("#capa-proyectos").hidden = true;
        Object.assign(vista, { pestana: "pizarra", tarea: null, editando: false, nueva: false, agente: "director" });
        preguntasAntes = -1;
        pintarTodo(true);
        avisar("📁 Proyecto abierto");
      }
      break;
    case "editar-equipo":
      abrirCapa("equipo");
      break;
    case "cerrar-idea":
      $("#capa-idea").hidden = true;
      break;
    case "preset":
      aplicarPreset(valor);
      break;
    case "agregar-miembro":
      if (borrador.length - 1 < datos.max_agentes) {
        const m = miembroDeTipo("otro", nombreLibre());
        m.abierto = true;
        borrador.push(m);
        pintarEditor();
      }
      break;
    case "quitar-miembro":
      if (borrador.length <= 2) avisar("Hace falta al menos un agente además del director", true);
      else { borrador.splice(Number(valor), 1); pintarEditor(); }
      break;
    case "detalle-miembro": {
      const m = borrador[Number(valor)];
      m.abierto = !m.abierto;
      pintarEditor();
      break;
    }
    case "retomar":
      if (await enviar("pausa", { pausado: false })) avisar("▶ Retomando: cada agente sigue donde lo dejó");
      break;
    case "reintentar-todas":
      if (await enviar("reintentar", {})) avisar("↻ Tareas con error de nuevo en la cola");
      break;
    case "guardar-cerebro":
      if (await enviar("cerebro", { id, modelo: valorDe("#cerebro-modelo"), esfuerzo: valorDe("#cerebro-esfuerzo") })) avisar("🧠 Cerebro actualizado");
      break;
    case "pedir-pizarra":
      if (await enviar("pizarra", { texto: valorDe("#nota-pizarra").trim() })) avisar("📋 El director repasará la pizarra en cuanto pueda");
      break;
    case "descargar-pizarra":
      Pizarra.descargar(datos);
      break;
    case "guardar-ajustes": {
      const cambios = { proveedor: valorDe("#aj-proveedor"), modelo: valorDe("#aj-modelo"), esfuerzo: valorDe("#aj-esfuerzo"), limite: valorDe("#aj-limite") };
      const nueva = valorDe("#aj-clave").trim();
      if (nueva) cambios.clave_api = nueva;
      const tokenClaude = valorDe("#aj-token-claude").trim();
      if (tokenClaude) cambios.token_claude = tokenClaude;
      if (await enviar("ajustes", cambios)) avisar("✓ Ajustes guardados");
      break;
    }
    case "guardar-github": {
      const token = valorDe("#aj-token-github").trim();
      if (!token) { avisar("Pega el token de GitHub", true); break; }
      if (await enviar("ajustes", { token_github: token })) avisar("✓ Token de GitHub guardado; comprobando…");
      break;
    }
    case "probar-github":
      if (await enviar("github", {})) avisar("Comprobando GitHub…");
      break;
    case "reintentar-repo":
      if (await enviar("github", { que: "repo" })) avisar("Vuelvo a crear el repositorio");
      break;
    case "ver-archivos": {
      const caja = document.getElementById("archivos-" + id);
      if (!caja) break;
      caja.innerHTML = '<p class="muted">Cargando…</p>';
      try {
        const r = await fetch("/api/detalle?id=" + encodeURIComponent(id), { headers: { "x-clave": clave }, cache: "no-store" });
        const d = await r.json();
        // Las imágenes y los sonidos se ven y se oyen aquí mismo; el resto, como texto
        const ver = (a) => !a.medio ? `<pre><code>${esc(a.contenido)}</code></pre>`
          : a.medio.startsWith("data:audio") ? `<audio controls src="${esc(a.medio)}" style="width:100%;margin:8px 0"></audio>`
          : `<img class="medio" alt="${esc(a.ruta)}" src="${esc(a.medio)}">`;
        const icono = (a) => !a.medio ? "📄" : a.medio.startsWith("data:audio") ? "🔊" : "🖼";
        caja.innerHTML = d.archivos.map((a) => `<details class="archivo"${a.medio ? " open" : ""}><summary>${icono(a)} ${esc(a.ruta)}</summary>${ver(a)}</details>`).join("") +
          (d.ci ? `<details class="archivo"><summary>🧪 Registro de GitHub Actions</summary><pre><code>${esc(d.ci)}</code></pre></details>` : "");
      } catch (e) { caja.innerHTML = '<p class="muted">No se pudo cargar.</p>'; }
      break;
    }
    case "quitar-clave":
      if (await enviar("ajustes", { clave_api: "" })) avisar("Clave quitada: modo demo");
      break;
    case "probar-ia":
      if (await enviar("probar", {})) avisar("Probando la conexión…");
      break;
    case "exportar":
      exportar();
      break;
    case "descargar-zip":
      await descargarZip();
      break;
    case "reiniciar":
      if (armado === "reiniciar") { armado = ""; await enviar("reiniciar", {}); }
      else { armado = "reiniciar"; pintarTodo(true); }
      break;
  }
}

async function alEnviar(ev) {
  const form = ev.target.closest("[data-envio]");
  if (!form) return;
  ev.preventDefault();
  if (form.dataset.envio === "clave") {
    clave = valorDe("#texto-clave");
    guardarLocal("estudio_clave", clave);
    $("#capa-clave").hidden = true;
    await actualizar();
    return;
  }
  if (borrador.some((m) => !m.nombre.trim())) { avisar("Ponle nombre a todos los agentes", true); return; }
  if (modoCapa === "equipo") {
    if (await enviar("equipo", equipoParaEnviar())) { $("#capa-idea").hidden = true; avisar("✓ Equipo actualizado"); }
    return;
  }
  const idea = valorDe("#texto-idea").trim();
  if (!idea) { avisar("Escribe tu idea primero", true); return; }
  if (await enviar("idea", Object.assign({ idea }, equipoParaEnviar()))) {
    $("#capa-idea").hidden = true;
    $("#texto-idea").value = "";
    Object.assign(vista, { pestana: "tareas", tarea: null, agente: "director" });
    preguntasAntes = -1;
    pintarTodo(true);
  }
}

function alCambiar(ev) {
  const el = ev.target;
  if (el.id === "archivo-referencia") {
    if (el.files.length) subirReferencias([...el.files]);
    return;
  }
  if (el.id === "aj-proveedor") {
    document.querySelectorAll("[data-solo-proveedor]").forEach((d) => { d.hidden = d.dataset.soloProveedor !== el.value; });
    return;
  }
  if (el.dataset && el.dataset.campo && el.dataset.i != null) cambiarCampo(el);
}

document.addEventListener("click", alClic);
document.addEventListener("submit", alEnviar);
document.addEventListener("change", alCambiar);
document.addEventListener("input", (ev) => { if (["nombre", "habilidad", "titulo"].includes(ev.target.dataset && ev.target.dataset.campo)) alCambiar(ev); });
document.addEventListener("visibilitychange", () => { if (!document.hidden) actualizar(); });

Pizarra.ponerEstilos();
actualizar();
setInterval(actualizar, 2500);
