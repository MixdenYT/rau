// Prueba el runtime escrito en Rau dentro de un navegador de verdad (Chromium, con Playwright): cada programa de
// `ejemplos/`, `bench/` y `bench/memoria/` que no necesita el sistema, compilado a WebAssembly por la orden `rau`
// escrita en Rau, tiene que escribir en la página lo que dice `pruebas/esperado/` y no dejar objetos vivos.
//
// Uso: node herramientas/probar-navegador.mjs [rau]      (por defecto, target/rau-propio/rau)
// Necesita `playwright` (con su Chromium) al alcance de Node.
import { execFileSync } from 'node:child_process';
import { createServer } from 'node:http';
import { mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const raiz = join(dirname(fileURLToPath(import.meta.url)), '..');
const rau = process.argv[2] ?? join(raiz, 'target/rau-propio/rau' + (process.platform === 'win32' ? '.exe' : ''));
let chromium;
try {
  ({ chromium } = createRequire(import.meta.url)('playwright'));
} catch {
  console.error('error: hace falta playwright (npm install playwright && npx playwright install chromium)');
  process.exit(2);
}

// Los mismos programas que `probar-sin-rust.sh` ejecuta en WebAssembly.
const NECESITA_SISTEMA = /archivo|leer\(|leer_entrada|esperar\(|entorno\(|paralelo|argumentos_del_programa|imprimir_error|^externa "/m;
const programas = [];
for (const carpeta of ['ejemplos', 'bench', 'bench/memoria']) {
  for (const nombre of readdirSync(join(raiz, carpeta)).sort()) {
    if (!nombre.endsWith('.rau') || nombre === 'errores.rau') continue;
    if (NECESITA_SISTEMA.test(readFileSync(join(raiz, carpeta, nombre), 'utf8'))) continue;
    programas.push(`${carpeta}/${nombre}`);
  }
}

const tmp = mkdtempSync(join(tmpdir(), 'rau_navegador_'));
const archivos = new Map(); // ruta de la página → bytes
const casos = [];
for (const [i, programa] of programas.entries()) {
  const salida = join(tmp, String(i));
  execFileSync(rau, ['wasm', join(raiz, programa), '-o', salida], { stdio: 'ignore' });
  for (const f of readdirSync(salida)) archivos.set(`/${i}/${f}`, readFileSync(join(salida, f)));
  casos.push({ programa, carpeta: `/${i}`, esperado: readFileSync(join(raiz, 'pruebas/esperado', programa.replace(/\.rau$/, '').replaceAll('/', '_') + '.txt'), 'utf8') });
}
rmSync(tmp, { recursive: true, force: true });
archivos.set('/', Buffer.from('<!doctype html><meta charset="utf-8"><title>Rau</title>'));

const TIPOS = { mjs: 'text/javascript', wasm: 'application/wasm' };
const servidor = createServer((peticion, respuesta) => {
  const bytes = archivos.get(peticion.url);
  if (!bytes) return respuesta.writeHead(404).end();
  respuesta.writeHead(200, { 'Content-Type': TIPOS[peticion.url.split('.').pop()] ?? 'text/html' }).end(bytes);
});
await new Promise((listo) => servidor.listen(0, '127.0.0.1', listo));
const origen = `http://127.0.0.1:${servidor.address().port}`;

const navegador = await chromium.launch();
let mal = 0;
try {
  const pagina = await navegador.newPage();
  await pagina.goto(origen + '/');
  for (const caso of casos) {
    // En un Worker: como en un juego, y con su propia pila para los programas muy recursivos.
    const r = await pagina.evaluate(async (carpeta) => {
      const codigo = `
        import { ejecutar } from '${location.origin}${carpeta}/rau.mjs';
        const bytes = async (n) => new Uint8Array(await (await fetch('${location.origin}${carpeta}/' + n)).arrayBuffer());
        try {
          let salida = '';
          const r = await ejecutar(await bytes('programa.wasm'), { runtime: await bytes('rau_runtime.wasm'), escribir: (t) => { salida += t; } });
          postMessage({ salida, error: r.error && r.error.mensaje, vivos: r.vivos });
        } catch (e) {
          postMessage({ salida: '', error: 'excepción: ' + e, vivos: -1 });
        }`;
      const trabajador = new Worker(URL.createObjectURL(new Blob([codigo], { type: 'text/javascript' })), { type: 'module' });
      return await new Promise((listo) => {
        trabajador.onmessage = (m) => listo(m.data);
        trabajador.onerror = (e) => listo({ salida: '', error: 'no arranca: ' + e.message, vivos: -1 });
      });
    }, caso.carpeta);
    const fallo = r.error ? `error: ${r.error}` : r.salida !== caso.esperado ? 'no escribe lo esperado' : r.vivos !== 0 ? `quedan ${r.vivos} objetos vivos` : null;
    if (fallo) {
      mal++;
      console.error(`FALLA: ${caso.programa} en el navegador: ${fallo}`);
    }
  }
  console.log(`${casos.length - mal} programas bien en ${navegador.browserType().name()} ${navegador.version()}, ${mal} mal`);
} finally {
  await navegador.close();
  servidor.close();
}
process.exit(mal ? 1 : 0);
