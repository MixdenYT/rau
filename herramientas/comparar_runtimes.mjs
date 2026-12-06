// Ejecuta cada programa compilado con dos runtimes y compara lo que escribe, el error con el que acaba y los
// objetos que deja vivos. Sirve para comprobar que el runtime escrito en Ara (`runtime/`) hace lo mismo que el
// de Rust.
//
//     node --stack-size=7800 herramientas/comparar_runtimes.mjs referencia.wasm otro.wasm programa.wasm...
//
// Escribe `iguales N de M` y `distintos:` con los programas que no coinciden (y en qué, de los primeros).
import { readFileSync } from 'node:fs';
import { basename } from 'node:path';
import { ejecutar } from '../crates/ara_wasm/js/ara.mjs';

const [referencia, otro, ...programas] = process.argv.slice(2);
if (!otro) {
  console.error('uso: node comparar_runtimes.mjs referencia.wasm otro.wasm programa.wasm...');
  process.exit(2);
}
const runtimes = [readFileSync(referencia), readFileSync(otro)];

async function correr(programa, runtime) {
  let salida = '';
  try {
    const r = await ejecutar(programa, { runtime, escribir: (t) => { salida += t; } });
    return JSON.stringify({ salida, error: r.error, vivos: r.vivos });
  } catch (e) {
    return JSON.stringify({ salida, excepcion: String(e).slice(0, 200) });
  }
}

const distintos = [];
for (const ruta of programas) {
  const programa = readFileSync(ruta);
  const [a, b] = [await correr(programa, runtimes[0]), await correr(programa, runtimes[1])];
  if (a !== b) distintos.push([ruta, a, b]);
}
console.log(`iguales ${programas.length - distintos.length} de ${programas.length}`);
console.log(`distintos: ${distintos.map((d) => basename(d[0])).join(' ')}`);
for (const [ruta, a, b] of distintos.slice(0, 3)) {
  let i = 0;
  while (i < a.length && a[i] === b[i]) i++;
  console.log(`--- ${ruta}\n  referencia: …${a.slice(Math.max(0, i - 60), i + 160)}\n  otro:       …${b.slice(Math.max(0, i - 60), i + 160)}`);
}
