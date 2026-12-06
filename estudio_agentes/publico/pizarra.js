// Pizarra del estudio: el roadmap del proyecto que mantiene el director.
// Este archivo pinta la pizarra en la pestaña «Pizarra» del estudio, en la página aparte /pizarra (pantalla completa)
// y en el .html que se descarga. El servidor (servidor.rau) manda las fases ya con su estado real según las tareas.
"use strict";

const Pizarra = (() => {
  const NOMBRE_ESTADO = { pendiente: "Por hacer", en_curso: "En marcha", hecha: "Hecha" };

  // Estilos de la pizarra: van en el JS para que la descarga .html los lleve dentro.
  const CSS = `
.pz { --tiza: #22223a; --tinta: #2b2b44; --marcador: #6d28d9; background: #fbfaf6; color: var(--tinta); border-radius: 18px;
  border: 10px solid #c9b79c; box-shadow: inset 0 0 0 2px #e9e2d3, 0 14px 30px rgba(0,0,0,.35); padding: 18px 18px 22px; position: relative;
  font: 15px/1.4 system-ui, -apple-system, "Segoe UI", Roboto, sans-serif; color-scheme: light; }
.pz * { box-sizing: border-box; }
.pz-mano { font-family: "Caveat", "Segoe Print", "Comic Sans MS", cursive; }
.pz-cabeza { display: flex; align-items: baseline; justify-content: space-between; gap: 10px; flex-wrap: wrap; margin-bottom: 10px; }
.pz-cabeza h2 { margin: 0; font-size: 30px; line-height: 1.05; color: var(--tiza); font-weight: 700; }
.pz-cabeza small { color: #77748c; font-size: 12px; }
.pz-ahora { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; margin-bottom: 16px; }
.pz-ahora div { border: 2px dashed #d7d2c4; border-radius: 12px; padding: 8px 12px; background: #fff; }
.pz-ahora b { display: block; font-size: 12px; text-transform: uppercase; letter-spacing: .06em; color: #8a86a0; }
.pz-ahora span { font-size: 22px; line-height: 1.15; color: var(--tiza); }
.pz-ahora .siguiente span { color: var(--marcador); }
.pz-camino { display: flex; gap: 12px; overflow-x: auto; padding: 4px 2px 10px; scroll-snap-type: x proximity; }
.pz-fase { flex: 0 0 230px; scroll-snap-align: start; background: #fff; border: 2px solid #e4dfd2; border-radius: 14px; padding: 10px 12px 12px; position: relative; }
.pz-fase::after { content: "➜"; position: absolute; right: -15px; top: 18px; color: #c9c3b3; font-size: 16px; }
.pz-fase:last-child::after { display: none; }
.pz-fase.en_curso { border-color: #f59e0b; box-shadow: 0 0 0 3px rgba(245,158,11,.18); }
.pz-fase.hecha { border-color: #10b981; background: #f3fcf8; }
.pz-fase.actual { transform: translateY(-2px); }
.pz-num { display: inline-grid; place-items: center; width: 26px; height: 26px; border-radius: 50%; background: #ece8dc; font-weight: 700; font-size: 13px; margin-right: 6px; }
.pz-fase.hecha .pz-num { background: #10b981; color: #fff; }
.pz-fase.en_curso .pz-num { background: #f59e0b; color: #fff; }
.pz-fase h3 { display: flex; align-items: center; margin: 0 0 4px; font-size: 23px; line-height: 1.05; color: var(--tiza); text-transform: none; letter-spacing: 0; font-weight: 700; }
.pz-estado { font-size: 11px; font-weight: 700; text-transform: uppercase; letter-spacing: .05em; color: #8a86a0; }
.pz-fase.en_curso .pz-estado { color: #b45309; }
.pz-fase.hecha .pz-estado { color: #047857; }
.pz-detalle { font-size: 13px; color: #5b5872; margin: 6px 0 8px; }
.pz-barra { height: 8px; border-radius: 999px; background: #eeeae0; overflow: hidden; margin-bottom: 8px; }
.pz-barra i { display: block; height: 100%; background: linear-gradient(90deg, #f59e0b, #10b981); border-radius: inherit; }
.pz-notas { display: flex; flex-direction: column; gap: 6px; }
.pz-nota { display: flex; gap: 6px; align-items: flex-start; font-size: 13px; line-height: 1.25; padding: 6px 8px; border-radius: 6px; background: #fff7c2;
  box-shadow: 0 2px 4px rgba(0,0,0,.08); border-left: 4px solid var(--c, #a78bfa); text-align: left; width: 100%; border-top: 0; border-right: 0; border-bottom: 0; color: inherit; font: inherit; }
.pz-nota.hecha { background: #e7f8ef; color: #3f6656; }
.pz-nota small { color: #8a86a0; white-space: nowrap; }
.pz-nota.esperando { background: #ffe6c7; }
.pz-nota.error { background: #ffe1e6; }
.pz-nota.en_curso { background: #fff1a8; }
.pz-nota.revisando { background: #ece4ff; }
.pz-nota em { margin-left: auto; font-style: normal; flex-shrink: 0; }
button.pz-nota { cursor: pointer; }
.pz-vacio { text-align: center; padding: 30px 10px; color: #77748c; font-size: 24px; }
.pz-meta { display: flex; justify-content: space-between; flex-wrap: wrap; gap: 6px; margin-top: 8px; font-size: 12px; color: #77748c; }
.pz-escribiendo { color: var(--marcador); font-weight: 700; animation: pz-parpadeo 1.2s infinite; }
@keyframes pz-parpadeo { 50% { opacity: .35; } }
/* Vertical: en el panel del estudio y en pantallas estrechas */
.pz.vertical .pz-camino { flex-direction: column; overflow: visible; }
.pz.vertical .pz-fase { flex-basis: auto; }
.pz.vertical .pz-fase::after { content: "⬇"; right: auto; left: 50%; top: auto; bottom: -15px; transform: translateX(-50%); }
.pz.vertical .pz-ahora { grid-template-columns: 1fr; }
.pz.vertical .pz-ahora span { font-size: 20px; }
@media (max-width: 860px) {
  .pz-camino { flex-direction: column; overflow: visible; }
  .pz-fase::after { content: "⬇"; right: auto; left: 50%; top: auto; bottom: -15px; transform: translateX(-50%); }
  .pz { border-width: 7px; padding: 12px; }
  .pz-ahora { grid-template-columns: 1fr; }
  .pz-cabeza h2 { font-size: 26px; }
  .pz-fase { flex-basis: auto; }
}`;

  function esc(v) {
    return String(v == null ? "" : v).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }
  function hora(segundos) {
    if (!segundos) return "";
    const d = new Date(segundos * 1000);
    return d.toLocaleString("es-ES", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
  }
  function ponerEstilos(doc) {
    const d = doc || document;
    if (d.getElementById("pz-estilos")) return;
    const s = d.createElement("style");
    s.id = "pz-estilos";
    s.textContent = CSS;
    d.head.appendChild(s);
  }

  const ICONO = { hecha: "✔", en_curso: "✎", esperando: "❓", revisando: "🔀", error: "⚠", pendiente: "" };

  // La pizarra en HTML. `clicable`: las notas de tareas son botones que abren la tarea en el estudio.
  function html(datos, clicable, vertical) {
    const pz = datos.pizarra;
    const p = datos.proyecto;
    if (!p) return '<div class="pz"><div class="pz-vacio pz-mano">La pizarra está en blanco: empieza un proyecto.</div></div>';
    if (!pz || !pz.fases.length) {
      return `<div class="pz"><div class="pz-cabeza"><h2 class="pz-mano">${esc(p.nombre)}</h2></div><div class="pz-vacio pz-mano">${p.fase === "planificando" ? "El director está dibujando el plan…" : "Todavía no hay fases en la pizarra."}</div></div>`;
    }
    const agentes = {};
    for (const a of datos.agentes) agentes[a.id] = a;
    const fasesHtml = pz.fases.map((f, i) => {
      const numero = i + 1;
      const tareas = datos.tareas.filter((t) => t.tipo === "normal" && t.fase === numero);
      const porcentaje = f.total ? Math.round((f.hechas / f.total) * 100) : f.estado === "hecha" ? 100 : 0;
      const notas = tareas.map((t) => {
        const a = agentes[t.rol];
        const color = a ? a.color : "#a78bfa";
        const quien = a ? "· " + a.nombre : "";
        const etiqueta = clicable ? "button" : "div";
        const extra = clicable ? ` data-accion="abrir-tarea" data-valor="${esc(t.id)}"` : "";
        return `<${etiqueta} class="pz-nota ${esc(t.estado)}" style="--c:${esc(color)}"${extra}><span>${esc(t.titulo)} <small>${esc(quien)}</small></span><em>${ICONO[t.estado] || ""}</em></${etiqueta}>`;
      }).join("");
      const actual = numero === pz.fase_actual && f.estado !== "hecha" ? " actual" : "";
      return `<section class="pz-fase ${esc(f.estado)}${actual}">
<span class="pz-estado">${NOMBRE_ESTADO[f.estado] || esc(f.estado)}${f.total ? ` · ${f.hechas}/${f.total}` : ""}</span>
<h3 class="pz-mano"><span class="pz-num">${numero}</span>${esc(f.titulo)}</h3>
${f.detalle ? `<div class="pz-detalle">${esc(f.detalle)}</div>` : ""}
<div class="pz-barra"><i style="width:${porcentaje}%"></i></div>
<div class="pz-notas">${notas}</div></section>`;
    }).join("");
    const final = p.fase === "terminado" ? "hecha" : p.fase === "cerrando" ? "en_curso" : "pendiente";
    const finalHtml = `<section class="pz-fase ${final}"><span class="pz-estado">${NOMBRE_ESTADO[final]}</span>
<h3 class="pz-mano"><span class="pz-num">🏁</span>Entrega final</h3><div class="pz-detalle">El director une todo el trabajo del equipo.</div>
<div class="pz-barra"><i style="width:${final === "hecha" ? 100 : final === "en_curso" ? 50 : 0}%"></i></div></section>`;
    const director = agentes.director;
    let estado = pz.fecha ? "Actualizada por " + esc(director ? director.nombre : "el director") + " · " + hora(pz.fecha) : "";
    if (pz.actualizando) estado = `<span class="pz-escribiendo">✎ ${esc(director ? director.nombre : "El director")} está escribiendo en la pizarra…</span>`;
    else if (pz.pendiente) estado += " · repaso pedido";
    const hechas = datos.tareas.filter((t) => t.tipo === "normal" && t.estado === "hecha").length;
    const total = datos.tareas.filter((t) => t.tipo === "normal").length;
    return `<div class="pz${vertical ? " vertical" : ""}">
<div class="pz-cabeza"><h2 class="pz-mano">📋 ${esc(p.nombre)}</h2><small>${hechas}/${total} tareas hechas</small></div>
<div class="pz-ahora"><div><b>Ahora mismo</b><span class="pz-mano">${esc(pz.actual || "…")}</span></div>
<div class="siguiente"><b>Lo siguiente</b><span class="pz-mano">${esc(pz.siguiente || "…")}</span></div></div>
<div class="pz-camino">${fasesHtml}${finalHtml}</div>
<div class="pz-meta"><span>${estado}</span><span>Hecho en Rau</span></div></div>`;
  }

  // Una página .html suelta con la pizarra tal cual está ahora (para guardarla o enviarla).
  function documento(datos) {
    const titulo = datos.proyecto ? datos.proyecto.nombre : "Pizarra";
    return `<!doctype html><html lang="es"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Pizarra · ${esc(titulo)}</title>
<link rel="preconnect" href="https://fonts.googleapis.com"><link href="https://fonts.googleapis.com/css2?family=Caveat:wght@600;700&display=swap" rel="stylesheet">
<style>body{margin:0;padding:16px;background:#1b1b26;min-height:100vh}${CSS}</style></head>
<body>${html(datos, false)}</body></html>`;
  }

  function descargar(datos) {
    const p = datos.proyecto;
    const base = (p ? p.nombre : "pizarra").normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
    const url = URL.createObjectURL(new Blob([documento(datos)], { type: "text/html;charset=utf-8" }));
    const enlace = document.createElement("a");
    enlace.href = url;
    enlace.download = "pizarra-" + (base || "proyecto") + ".html";
    document.body.appendChild(enlace);
    enlace.click();
    enlace.remove();
    setTimeout(() => URL.revokeObjectURL(url), 2000);
  }

  // Resumen de una línea para la pizarrita de la sala.
  function resumen(datos) {
    const pz = datos.pizarra;
    if (!datos.proyecto || !pz || !pz.fases.length) return null;
    if (datos.proyecto.fase === "terminado") return { fase: "🏁", titulo: "¡Entregado!", total: pz.fases.length };
    const n = pz.fase_actual || 1;
    const f = pz.fases[n - 1];
    return { fase: n, titulo: f ? f.titulo : "", total: pz.fases.length, escribiendo: pz.actualizando };
  }

  return { html, documento, descargar, resumen, ponerEstilos, esc };
})();

// ───────── Página aparte: /pizarra (pantalla completa, se actualiza sola) ─────────
if (document.body && document.body.dataset.pagina === "pizarra") {
  Pizarra.ponerEstilos();
  let clave = "";
  try { clave = JSON.parse(localStorage.getItem("estudio_clave") || '""'); } catch (e) { clave = ""; }
  let ultimo = null;
  let firma = "";

  const pintar = () => {
    if (!ultimo) return;
    const nueva = JSON.stringify([ultimo.pizarra, ultimo.proyecto, ultimo.tareas.map((t) => [t.id, t.estado, t.titulo, t.fase, t.rol])]);
    if (nueva === firma) return;
    firma = nueva;
    document.getElementById("tablero").innerHTML = Pizarra.html(ultimo, false);
    document.title = "Pizarra · " + (ultimo.proyecto ? ultimo.proyecto.nombre : "Estudio de agentes");
  };

  const traer = async () => {
    let r;
    try {
      r = await fetch("/api/estado", { headers: { "x-clave": clave }, cache: "no-store" });
    } catch (e) {
      document.getElementById("estado-pizarra").textContent = "Sin conexión… reintentando";
      return;
    }
    if (r.status === 401) {
      document.getElementById("capa-clave").hidden = false;
      return;
    }
    if (!r.ok) return;
    ultimo = await r.json();
    document.getElementById("estado-pizarra").textContent = "En directo · se actualiza sola";
    pintar();
  };

  document.addEventListener("submit", async (ev) => {
    ev.preventDefault();
    clave = document.getElementById("texto-clave").value;
    try { localStorage.setItem("estudio_clave", JSON.stringify(clave)); } catch (e) { /* sin almacenamiento */ }
    document.getElementById("capa-clave").hidden = true;
    await traer();
  });
  document.getElementById("btn-descargar").addEventListener("click", () => { if (ultimo) Pizarra.descargar(ultimo); });
  document.addEventListener("visibilitychange", () => { if (!document.hidden) traer(); });
  traer();
  setInterval(traer, 3000);
}
