// Prueba diferencial de los dos compiladores de Rau, el de Rust (`target/rau_web.wasm`) y el escrito en Rau
// (`target/rau_compilador.wasm`): les da los mismos programas estropeados al azar (una línea que falta, un nombre
// cambiado, un sangrado roto…) y comprueba que contestan lo mismo, los mismos errores en el mismo sitio o el mismo
// módulo byte a byte, y que dan el mismo formato. Los programas salen de `ejemplos/`, `bench/` y `compilador/`.
//
// Uso: node herramientas/comparar-compiladores.mjs [casos] [semilla]      (por defecto, 300 casos)
// Antes: herramientas/compilador-rau.sh y herramientas/compilador-wasm.sh
import { readFile, readdir } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { crearCompilador } from '../crates/rau_wasm/js/compilador.mjs';

const raiz = join(dirname(fileURLToPath(import.meta.url)), '..');
const casos = Number(process.argv[2] ?? 300);
let semilla = Number(process.argv[3] ?? 1) >>> 0;
// Números al azar que se repiten con la misma semilla (xorshift).
const azar = (n) => {
  semilla ^= semilla << 13; semilla >>>= 0;
  semilla ^= semilla >>> 17;
  semilla ^= semilla << 5; semilla >>>= 0;
  return semilla % n;
};
const uno = (lista) => lista[azar(lista.length)];

const enRau = await crearCompilador(await readFile(join(raiz, 'target/rau_compilador.wasm')));
const enRust = await crearCompilador(await readFile(join(raiz, 'target/rau_web.wasm')));

/**
 * Un programa con código suelto, como proyecto sin él (los scripts de un proyecto no pueden tenerlo): las
 * sentencias del nivel superior pasan a una función.
 */
const DEFINICION = /^(func|estructura|enumeracion|const|global|importar|clase|externa)\b/;
function sinCodigoSuelto(texto) {
  const definiciones = [], sueltas = [];
  let destino = definiciones;
  for (const linea of texto.split('\n')) {
    if (linea !== '' && !/^\s/.test(linea) && !linea.startsWith('#')) destino = DEFINICION.test(linea) ? definiciones : sueltas;
    destino.push(destino === sueltas ? '    ' + linea : linea);
  }
  return definiciones.join('\n') + '\nfunc principal_del_programa():\n    pasar\n' + sueltas.join('\n') + '\n';
}

const programas = []; // cada uno: [[clave, texto], ...]
for (const carpeta of ['ejemplos', 'bench', 'bench/memoria']) {
  for (const nombre of (await readdir(join(raiz, carpeta))).sort()) {
    if (!nombre.endsWith('.rau')) continue;
    const texto = await readFile(join(raiz, carpeta, nombre), 'utf8');
    if (/^importar /m.test(texto)) continue;
    programas.push([[nombre, sinCodigoSuelto(texto)]]);
  }
}
const modulosCompilador = [];
for (const nombre of (await readdir(join(raiz, 'compilador'))).sort()) {
  if (nombre.endsWith('.rau') && !['orden.rau', 'rau.rau', 'web.rau', 'medir.rau'].includes(nombre)) modulosCompilador.push([nombre, await readFile(join(raiz, 'compilador', nombre), 'utf8')]);
}
// Los módulos del compilador que no importan a los demás, cada uno por su cuenta (el proyecto entero tarda más).
for (const m of modulosCompilador) if (!/^importar /m.test(m[1])) programas.push([m]);

const PALABRAS = ['if', 'else', 'elif', 'while', 'for', 'def', 'return', 'print', 'true', 'and', 'len', 'int', 'si', 'sino', 'mientras', 'para', 'en', 'devolver', 'func', 'estructura', 'y', 'o', 'no', 'verdadero', 'falso', 'romper', 'continuar', 'pasar', 'segun', 'caso', 'entero', 'texto', 'decimal', 'booleano', 'lista', 'nada'];
const TROZOS = ['(', ')', '[', ']', '{', '}', ':', ',', '.', '"', "'", '=', '==', '+', '-', '*', '/', '//', '%', '->', '#', ' ', '\t', '1', '0', '1.5', '"a"', 'ñ', '\\', '\n', '    '];
/** Estropea un texto de una de varias maneras. */
function estropear(texto) {
  const lineas = texto.split('\n');
  const i = azar(lineas.length);
  const nombres = texto.match(/[A-Za-zÀ-ÿ_][A-Za-zÀ-ÿ_0-9]*/g) ?? ['x'];
  switch (azar(12)) {
    case 0: lineas.splice(i, 1); break; // una línea que falta
    case 1: lineas.splice(i, 0, lineas[azar(lineas.length)]); break; // una línea repetida en otro sitio
    case 2: lineas[i] = lineas[i].replace(/^ {4}/, ''); break; // menos sangrado
    case 3: lineas[i] = '    ' + lineas[i]; break; // más sangrado
    case 4: { // un nombre por otro
      const de = uno(nombres), a = uno(nombres);
      lineas[i] = lineas[i].replace(new RegExp(`\\b${de}\\b`), a);
      const j = lineas.findIndex((l) => new RegExp(`\\b${de}\\b`).test(l));
      if (j >= 0) lineas[j] = lineas[j].replace(new RegExp(`\\b${de}\\b`), a);
      break;
    }
    case 5: { // un carácter menos
      const l = lineas[i];
      if (l.length > 0) { const p = azar(l.length); lineas[i] = l.slice(0, p) + l.slice(p + 1); }
      break;
    }
    case 6: { // algo metido en medio
      const l = lineas[i], p = azar(l.length + 1);
      lineas[i] = l.slice(0, p) + uno(TROZOS) + l.slice(p);
      break;
    }
    case 7: lineas[i] = lineas[i].replace(/\d+/, () => uno(['"texto"', '1.5', 'verdadero', '[]', '99999999999999999999', '0'])); break; // un número por otra cosa
    case 8: lineas[i] = lineas[i].replace(/"[^"]*"/, () => uno(['7', '2.5', 'falso', '"{x}"', '"{"', '"\\q"'])); break; // un texto por otra cosa
    case 9: { // una palabra clave por otra
      const l = lineas[i];
      lineas[i] = l.replace(/[a-zñ]+/, uno(PALABRAS));
      break;
    }
    case 10: { // dos líneas cambiadas de sitio
      const j = azar(lineas.length);
      [lineas[i], lineas[j]] = [lineas[j], lineas[i]];
      break;
    }
    default: { // un tipo por otro
      lineas[i] = lineas[i].replace(/: (entero|texto|decimal|booleano)/, () => ': ' + uno(['entero', 'texto', 'decimal', 'booleano', 'lista[entero]', 'Nada', 'diccionario[texto, entero]']));
    }
  }
  return lineas.join('\n');
}

const iguales = (a, b) => (a === null) === (b === null) && (a === null || (a.length === b.length && a.every((x, i) => x === b[i])));
const resumen = (r) => JSON.stringify({ ok: r.ok, errores: r.errores.map((e) => [e.archivo, e.linea, e.columna, e.linea_fin, e.columna_fin, e.inicio, e.fin, e.mensaje, e.etiqueta, e.nota]), archivos: r.archivos.map((a) => [a.clave, a.base]) });
let distintos = 0, conErrores = 0;
for (let caso = 0; caso < casos; caso++) {
  const semillaDelCaso = semilla;
  let proyecto = uno(programas).map(([clave, texto]) => [clave, texto]);
  // De vez en cuando, sin estropear y varias veces estropeado.
  const veces = azar(8) === 0 ? 0 : 1 + azar(3);
  for (let v = 0; v < veces; v++) {
    const k = azar(proyecto.length);
    proyecto[k][1] = estropear(proyecto[k][1]);
  }
  const a = enRust.compilar(proyecto), b = enRau.compilar(proyecto);
  if (!a.ok) conErrores++;
  // El formato: los dos lo dan igual, darlo dos veces no cambia nada y el programa formateado sigue compilando.
  let formato = '';
  for (const [clave, texto] of proyecto) {
    const fa = enRust.formatear(texto), fb = enRau.formatear(texto);
    if (fa.ok !== fb.ok || fa.texto !== fb.texto) formato = `${clave}: el formato es distinto (Rust ${JSON.stringify(fa).slice(0, 300)}, Rau ${JSON.stringify(fb).slice(0, 300)})`;
    else if (fa.ok) {
      const otra = enRau.formatear(fa.texto);
      if (!otra.ok || otra.texto !== fa.texto) formato = `${clave}: dar formato dos veces no da lo mismo`;
    } else if (a.ok) formato = `${clave}: compila pero no se le puede dar formato (${fa.texto.slice(0, 200)})`;
  }
  if (formato === '' && a.ok) {
    const c = enRau.compilar(proyecto.map(([clave, texto]) => [clave, enRau.formatear(texto).texto]));
    if (!c.ok) formato = `con formato ya no compila: ${resumen(c).slice(0, 300)}`;
  }
  if (formato !== '') {
    distintos++;
    if (distintos <= 5) {
      console.error(`✘ caso ${caso} (semilla ${semillaDelCaso}): ${formato}`);
      if (process.env.RAU_GUARDAR) (await import('node:fs')).writeFileSync(join(process.env.RAU_GUARDAR, `formato${caso}.rau`), proyecto[0][1]);
    }
  } else if (resumen(a) !== resumen(b) || !iguales(a.modulo, b.modulo)) {
    distintos++;
    if (distintos <= 5) {
      console.error(`✘ caso ${caso} (semilla ${semillaDelCaso}), ${proyecto.map((p) => p[0]).join(' ')}:`);
      console.error(`  Rust: ${resumen(a).slice(0, 600)}`);
      console.error(`  Rau:  ${resumen(b).slice(0, 600)}`);
      if (process.env.RAU_GUARDAR) (await import('node:fs')).writeFileSync(join(process.env.RAU_GUARDAR, `caso${caso}.rau`), proyecto[0][1]);
    }
  }
}
console.log(`${casos} casos (${conErrores} con errores de compilación): ${distintos === 0 ? 'los dos compiladores contestan lo mismo en todos' : `${distintos} distintos`}`);
process.exit(distintos ? 1 : 0);
