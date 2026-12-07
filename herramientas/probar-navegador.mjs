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
// El compilador para JavaScript (`compilador/web.rau`), que también tiene que servir dentro de la página.
execFileSync('sh', [join(raiz, 'herramientas/compilador-rau.sh'), join(tmp, 'rau_compilador.wasm'), rau], { stdio: 'ignore' });
archivos.set('/compilador/rau_compilador.wasm', readFileSync(join(tmp, 'rau_compilador.wasm')));
for (const f of ['rau.mjs', 'compilador.mjs']) archivos.set(`/compilador/${f}`, readFileSync(join(raiz, 'crates/rau_wasm/js', f)));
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
  // El compilador, en la propia página (no en un Worker): compila un proyecto de dos archivos, lo ejecuta, sitúa un
  // error y da formato.
  const c = await pagina.evaluate(async () => {
    try {
      const { crearCompilador } = await import('/compilador/compilador.mjs');
      const { cargar } = await import('/compilador/rau.mjs');
      const rau = await crearCompilador(await (await fetch('/compilador/rau_compilador.wasm')).arrayBuffer());
      const motor = ['motor.rau', 'externa tipo Nodo\nexterna evento empieza()\n'];
      const r = rau.compilar([motor, ['jugador.rau', 'clase Jugador extiende Nodo:\n    vida = 3\n\n    cuando empieza():\n        vida -= 1\n        imprimir("vida: {vida}")\n']]);
      if (!r.ok) return { fallo: 'no compila: ' + JSON.stringify(r.errores) };
      let salida = '';
      const juego = await cargar(r.modulo, { runtime: rau.runtime, escribir: (t) => { salida += t; } });
      juego.llamar(juego.juego.clases[0].eventos[0].exportacion, juego.exports['Jugador.crear'](0));
      if (salida !== 'vida: 2\n' || juego.error()) return { fallo: `al ejecutar lo compilado: ${salida} ${JSON.stringify(juego.error())}` };
      const e = rau.compilar([motor, ['roto.rau', 'clase Roto extiende Nodo:\n    cuando empieza():\n        vida = "á" + 1\n']]).errores[0];
      if (!e || e.archivo !== 'roto.rau' || e.linea !== 3 || e.columna !== 16) return { fallo: 'el error no está donde toca: ' + JSON.stringify(e) };
      const f = rau.formatear('func f( a:entero )->entero:\n  devolver a\n');
      if (!f.ok || !f.texto.includes('devolver a') || rau.formatear('func f(:\n').ok) return { fallo: 'el formato: ' + JSON.stringify(f) };
      return { fallo: null };
    } catch (e) {
      return { fallo: 'excepción: ' + e };
    }
  });
  const programasMal = mal;
  if (c.fallo) {
    mal++;
    console.error(`FALLA: el compilador en el navegador: ${c.fallo}`);
  } else console.log('el compilador escrito en Rau compila, sitúa los errores y da formato dentro de la página');
  console.log(`${casos.length - programasMal} programas bien en ${navegador.browserType().name()} ${navegador.version()}, ${programasMal} mal`);
} finally {
  await navegador.close();
  servidor.close();
}
process.exit(mal ? 1 : 0);
