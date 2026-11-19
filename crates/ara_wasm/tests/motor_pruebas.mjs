// Un motor de juegos de juguete para probar las clases de Ara compiladas a WebAssembly (ver docs/JUEGOS.md).
// Uso: node motor_pruebas.mjs programa.wasm escenario.mjs
//
// El escenario exporta por defecto una función asíncrona que recibe { crear, evento, avanzar, salida, ara, nodos,
// teclas } y mueve el juego. Todo lo que pasa se escribe en `salida`, que se imprime al final.
import { cargar, HAY_JSPI } from '../js/ara.mjs';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const [rutaPrograma, rutaEscenario] = process.argv.slice(2);
// `ARA_RUNTIME` elige otro runtime (el de Rust, `runtime/rust/ara_runtime.wasm`, por ejemplo).
const runtime = readFileSync(process.env.ARA_RUNTIME || join(dirname(fileURLToPath(import.meta.url)), '../runtime/ara_runtime.wasm'));
const salida = [];
const nodos = [];
const teclas = new Set();
let tiempo = 0;
let esperas = [];

const opciones = {
  runtime,
  escribir: (t) => salida.push(t.replace(/\n$/, '')),
  esperar: (s) => new Promise((resolver) => esperas.push({ fin: tiempo + s, resolver })),
  anfitrion: (ara) => ({
    'Nodo.x': (n) => nodos[n].x,
    'Nodo.x=': (n, v) => { nodos[n].x = v; },
    'Nodo.nombre': (n) => ara.textoNuevo(nodos[n].nombre),
    'Nodo.nombre=': (n, t) => { nodos[n].nombre = ara.leerTexto(t); },
    'Nodo.es': (n, t) => (nodos[n].nombre === ara.leerTexto(t) ? 1 : 0),
    'Nodo.eliminar': (n) => { nodos[n].eliminado = true; salida.push(`eliminado ${nodos[n].nombre}`); },
    'Personaje.saltar#1': (n) => salida.push(`salta ${nodos[n].nombre}`),
    'Personaje.saltar#2': (n, f) => salida.push(`salta ${nodos[n].nombre} con ${f}`),
    se_pulsa: (t) => (teclas.has(ara.leerTexto(t)) ? 1 : 0),
    grupo: (t) => ara.listaDeManejadores(nodos.map((n, i) => [n, i]).filter(([n]) => n.grupo === ara.leerTexto(t)).map(([, i]) => i)),
    puntos: (k) => { salida.push(`puntos ${k}`); },
    falla: () => { ara.fallar('el anfitrión no puede'); return 0n; },
  }),
};
let ara = await cargar(readFileSync(rutaPrograma), { ...opciones, foto: true });
/** Vuelve a cargar el juego desde una foto de su memoria (los nodos del motor siguen siendo los mismos). */
const recargar = async (foto) => {
  ara = await cargar(readFileSync(rutaPrograma), { ...opciones, foto });
  return ara;
};

const informar = () => {
  const e = ara.error();
  if (e) {
    salida.push(`error: ${e.mensaje} [${e.inicio},${e.fin}]`);
    ara.limpiarError();
  }
};

/** Crea un nodo y, si se da, el objeto de su clase. */
const crear = (nombre, clase = null, extra = {}) => {
  const n = { nombre, x: 0, clase, objeto: null, ...extra };
  nodos.push(n);
  if (clase) {
    n.objeto = ara.exports[`${clase}.crear`](nodos.length - 1);
    informar();
  }
  return nodos.length - 1;
};

/** Lanza un evento a todos los nodos con clase que lo escuchan (los textos se pasan como textos de Ara). */
const evento = (nombre, ...args) => {
  for (const n of nodos) {
    if (!n.objeto || n.eliminado) continue;
    const clase = ara.juego.clases.find((c) => c.nombre === n.clase);
    for (const ev of clase.eventos) {
      if (ev.evento !== nombre) continue;
      if (ev.filtro !== null && String(args[0]) !== ev.filtro) continue;
      const valores = args.map((a) => (typeof a === 'string' ? ara.textoNuevo(a) : a));
      const r = ara.llamar(ev.exportacion, n.objeto, ...valores);
      if (r && typeof r.then === 'function') r.then(informar);
      informar();
    }
  }
};

/** Avanza el tiempo de juego y deja seguir a los eventos que esperaban. */
const avanzar = async (dt) => {
  tiempo += dt;
  const listas = esperas.filter((e) => e.fin <= tiempo + 1e-9).sort((a, b) => a.fin - b.fin);
  esperas = esperas.filter((e) => !listas.includes(e));
  for (const e of listas) {
    e.resolver();
    await new Promise((r) => setImmediate(r));
  }
};

const escenario = (await import(pathToFileURL(rutaEscenario).href)).default;
await escenario({ crear, evento, avanzar, salida, ara, nodos, teclas, informar, HAY_JSPI, recargar });
for (const n of nodos) if (n.objeto) ara.exports[`${n.clase}.soltar`](n.objeto);
salida.push(`vivos ${ara.vivos()}`);
process.stdout.write(salida.join('\n') + '\n');
