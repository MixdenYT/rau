// Prueba diferencial de los dos runtimes de Rau, el de referencia en Rust y el escrito en Rau (el que va en los
// ejecutables): estropea al azar los programas de `ejemplos/` y `bench/` (una línea que falta, un nombre cambiado,
// un número por otro…), se queda con los que aún compilan y los ejecuta con los dos. Tienen que escribir lo mismo,
// acabar con el mismo error en el mismo sitio y dejar los mismos objetos vivos (ninguno). Así se ejercitan los
// caminos de error (índices fuera de rango, divisiones entre cero, conversiones que fallan…), que los programas
// correctos no pisan.
//
// Uso: node herramientas/comparar-ejecuciones.mjs [casos] [semilla]      (por defecto, 200 casos)
// Antes: herramientas/compilador-rau.sh (el compilador para JavaScript, que es el que compila aquí)
import { readFile, readdir } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Worker, isMainThread, parentPort, workerData } from 'node:worker_threads';
import { crearCompilador } from '../crates/rau_wasm/js/compilador.mjs';
import { cargar } from '../crates/rau_wasm/js/rau.mjs';

const MOTOR = 'externa tipo Nodo\nexterna evento empieza()\n';

if (!isMainThread) {
  // Un programa con un runtime: lo que escribe, el error con el que acaba y los objetos que deja vivos.
  const { modulo, runtime } = workerData;
  let salida = '';
  try {
    const rau = await cargar(modulo, { runtime, ahora: () => 1700000000, escribir: (t) => { if (salida.length < 200000) salida += t; } });
    const objeto = rau.exports['Programa.crear'](0);
    rau.llamar(rau.juego.clases[0].eventos[0].exportacion, objeto);
    const error = rau.error();
    if (error) rau.limpiarError();
    rau.exports['Programa.soltar']?.(objeto);
    parentPort.postMessage(JSON.stringify({ salida, error, vivos: error ? null : rau.vivos() }));
  } catch (e) {
    parentPort.postMessage(JSON.stringify({ salida, excepcion: String(e).slice(0, 200) }));
  }
} else {
  const raiz = join(dirname(fileURLToPath(import.meta.url)), '..');
  const casos = Number(process.argv[2] ?? 200);
  let semilla = Number(process.argv[3] ?? 1) >>> 0;
  const azar = (n) => {
    semilla ^= semilla << 13; semilla >>>= 0;
    semilla ^= semilla >>> 17;
    semilla ^= semilla << 5; semilla >>>= 0;
    return semilla % n;
  };
  const uno = (lista) => lista[azar(lista.length)];
  const compilador = await crearCompilador(await readFile(join(raiz, 'target/rau_compilador.wasm')));
  const runtimes = [await readFile(join(raiz, 'crates/rau_wasm/runtime/rust/rau_runtime.wasm')), await readFile(join(raiz, 'crates/rau_wasm/runtime/rau_runtime.wasm'))];

  // El código suelto de un programa, como el evento de una clase: así se puede llamar desde fuera.
  const DEFINICION = /^(func|estructura|enumeracion|const|global|importar)\b/;
  const comoClase = (texto) => {
    const definiciones = [], sueltas = [];
    let destino = definiciones;
    for (const linea of texto.split('\n')) {
      if (linea !== '' && !/^\s/.test(linea) && !linea.startsWith('#')) destino = DEFINICION.test(linea) ? definiciones : sueltas;
      destino.push(destino === sueltas ? '        ' + linea : linea);
    }
    return MOTOR + definiciones.join('\n') + '\nclase Programa extiende Nodo:\n    cuando empieza():\n        pasar\n' + sueltas.join('\n') + '\n';
  };
  const NO_VALE = /^importar |archivo|leer\(|leer_entrada|esperar\(|entorno\(|paralelo|argumentos_del_programa|imprimir_error|aleatorio|ahora\(|reloj|tcp_|http_|ejecutar\(|salir\(|^externa /m;
  const programas = [];
  for (const carpeta of ['ejemplos', 'bench/memoria']) {
    for (const nombre of (await readdir(join(raiz, carpeta))).sort()) {
      if (!nombre.endsWith('.rau')) continue;
      const texto = await readFile(join(raiz, carpeta, nombre), 'utf8');
      if (!NO_VALE.test(texto)) programas.push([nombre, texto]);
    }
  }

  /** Estropea un texto sin romper (casi nunca) la sintaxis: lo que interesa es que compile y haga otra cosa. */
  function estropear(texto) {
    const lineas = texto.split('\n');
    const i = azar(lineas.length);
    const nombres = texto.match(/\b[a-zñ_][a-zñ_0-9]*\b/g) ?? ['x'];
    switch (azar(9)) {
      case 0: if (/^\s+\S/.test(lineas[i]) && !lineas[i].trimEnd().endsWith(':')) lineas.splice(i, 1); break;
      case 1: lineas[i] = lineas[i].replace(/\b\d+\b/, () => uno(['0', '1', '-1', '2', '7', '100', '1000000', '9223372036854775807', '-9223372036854775808'])); break;
      case 2: lineas[i] = lineas[i].replace(/\d+\.\d+/, () => uno(['0.0', '-1.5', '1e308', '1e-320', '0.1'])); break;
      case 3: lineas[i] = lineas[i].replace(/ (\+|-|\*|\/\/|%|\/) /, () => ' ' + uno(['+', '-', '*', '//', '%', '/']) + ' '); break;
      case 4: lineas[i] = lineas[i].replace(/ (<|>|<=|>=|==|!=) /, () => ' ' + uno(['<', '>', '<=', '>=', '==', '!=']) + ' '); break;
      case 5: { const de = uno(nombres), a = uno(nombres); lineas[i] = lineas[i].replace(new RegExp(`\\b${de}\\b`), a); break; }
      case 6: lineas[i] = lineas[i].replace(/"[^"{}\\]*"/, () => uno(['""', '"ñ"', '"12"', '"-3.5"', '"a,b,,c"', '" "', '"😀é"'])); break;
      case 7: lineas[i] = lineas[i].replace(/\[(\w+)\]/, (_, x) => `[${x} ${uno(['+', '-'])} ${uno(['1', '2', '100'])}]`); break;
      default: lineas[i] = lineas[i].replace(/rango\(([^,()]+)\)/, (_, x) => `rango(${uno(['0', '-1', x + ' + 1', x + ' * 2', '3'])})`);
    }
    return lineas.join('\n');
  }

  /** Ejecuta un módulo con un runtime, en otro hilo y con un tiempo máximo: su resultado, o null si no acaba. */
  const ejecutar = (modulo, runtime) => new Promise((listo) => {
    const hilo = new Worker(fileURLToPath(import.meta.url), { workerData: { modulo, runtime }, stackSizeMb: 32, resourceLimits: { stackSizeMb: 32 } });
    const plazo = setTimeout(() => { hilo.terminate(); listo(null); }, 4000);
    hilo.once('message', (m) => { clearTimeout(plazo); hilo.terminate(); listo(m); });
    hilo.once('error', (e) => { clearTimeout(plazo); listo(JSON.stringify({ excepcion: 'el hilo: ' + String(e).slice(0, 200) })); });
  });

  let ejecutados = 0, conError = 0, distintos = 0, sinAcabar = 0;
  for (let caso = 0; ejecutados + sinAcabar < casos && caso < casos * 20; caso++) {
    const semillaDelCaso = semilla;
    const [nombre, original] = uno(programas);
    let texto = original;
    for (let v = azar(4); v > 0; v--) texto = estropear(texto);
    const r = compilador.compilar([['programa.rau', comoClase(texto)]]);
    if (!r.ok) continue;
    const [a, b] = [await ejecutar(r.modulo, runtimes[0]), await ejecutar(r.modulo, runtimes[1])];
    if (a === null || b === null) { sinAcabar++; continue; }
    ejecutados++;
    if (JSON.parse(a).error) conError++;
    if (a !== b) {
      distintos++;
      if (distintos <= 5) {
        let i = 0;
        while (i < a.length && a[i] === b[i]) i++;
        console.error(`✘ ${nombre} (semilla ${semillaDelCaso}):\n  Rust: …${a.slice(Math.max(0, i - 80), i + 200)}\n  Rau:  …${b.slice(Math.max(0, i - 80), i + 200)}`);
        if (process.env.RAU_GUARDAR) (await import('node:fs')).writeFileSync(join(process.env.RAU_GUARDAR, `ejecucion${semillaDelCaso}.rau`), texto);
      }
    }
  }
  console.log(`${ejecutados} programas ejecutados con los dos runtimes (${conError} acaban en error, ${sinAcabar} no acaban a tiempo): ${distintos === 0 ? 'hacen lo mismo en todos' : `${distintos} distintos`}`);
  process.exit(distintos ? 1 : 0);
}
