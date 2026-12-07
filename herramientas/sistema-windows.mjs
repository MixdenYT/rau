// Ensambla `herramientas/sistema_windows_x64.asm` con ml64 (de las Build Tools de Visual Studio) y escribe sus bytes
// en `compilador/nativo.rau`, entre las líneas `# --- sistema_windows ---` y `# --- fin de sistema_windows ---`.
//
//     node herramientas/sistema-windows.mjs [ruta/a/ml64.exe]
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync, mkdtempSync, readdirSync, existsSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';

const raiz = join(dirname(fileURLToPath(import.meta.url)), '..');

function buscarMl64() {
  for (const vs of ['C:/Program Files (x86)/Microsoft Visual Studio', 'C:/Program Files/Microsoft Visual Studio']) {
    if (!existsSync(vs)) continue;
    for (const ano of readdirSync(vs)) for (const ed of existsSync(join(vs, ano)) ? readdirSync(join(vs, ano)) : []) {
      const msvc = join(vs, ano, ed, 'VC/Tools/MSVC');
      if (!existsSync(msvc)) continue;
      for (const v of readdirSync(msvc).sort().reverse()) for (const host of ['Hostx64', 'Hostarm64', 'Hostx86']) {
        const p = join(msvc, v, 'bin', host, 'x64', 'ml64.exe');
        if (existsSync(p)) return p;
      }
    }
  }
  throw new Error('no se encontró ml64.exe: pásalo como argumento');
}

const ml64 = process.argv[2] ?? buscarMl64();
const tmp = mkdtempSync(join(tmpdir(), 'rau_asm_'));
const obj = join(tmp, 'sistema.obj');
const fuente = join(raiz, 'herramientas/sistema_windows_x64.asm');
if (/llvm-ml/.test(ml64)) {
  // Fuera de Windows vale `llvm-ml` (de LLVM), que entiende lo mismo salvo la etiqueta pública `sistema::`.
  const copia = join(tmp, 'sistema.asm');
  writeFileSync(copia, readFileSync(fuente, 'utf8').replace(/^sistema::/m, 'sistema:'));
  execFileSync(ml64, ['-m64', '/c', '/Fo' + obj, copia], { stdio: 'inherit' });
} else {
  execFileSync(ml64, ['/nologo', '/c', '/Fo' + obj, fuente], { stdio: 'inherit' });
}

// El .obj (COFF): la sección de código, sin reubicaciones, y dónde empieza `sistema`.
const b = readFileSync(obj);
const nSecciones = b.readUInt16LE(2), simbolos = b.readUInt32LE(8), nSimbolos = b.readUInt32LE(12), opcional = b.readUInt16LE(16);
let codigo = null, numero = 0;
for (let i = 0; i < nSecciones; i++) {
  const s = 20 + opcional + 40 * i;
  const nombre = b.toString('latin1', s, s + 8).replace(/\0.*$/, '');
  if (nombre.startsWith('.text')) {
    if (b.readUInt16LE(s + 32) !== 0) throw new Error('el código tiene reubicaciones: todo tiene que ser relativo');
    codigo = b.subarray(b.readUInt32LE(s + 20), b.readUInt32LE(s + 20) + b.readUInt32LE(s + 16));
    numero = i + 1;
  }
}
const cadenas = simbolos + 18 * nSimbolos;
let inicioSistema = -1;
for (let i = 0; i < nSimbolos; i++) {
  const s = simbolos + 18 * i;
  const nombre = b.readUInt32LE(s) === 0 ? b.toString('latin1', cadenas + b.readUInt32LE(s + 4)).replace(/\0.*$/, '') : b.toString('latin1', s, s + 8).replace(/\0.*$/, '');
  if (nombre === 'sistema' && b.readInt16LE(s + 12) === numero) inicioSistema = b.readUInt32LE(s + 8);
  i += b[s + 17];
}
if (!codigo || inicioSistema < 0) throw new Error('falta el código o el símbolo `sistema`');

const lineas = (nombre, bytes) => {
  const l = [];
  for (let i = 0; i < bytes.length; i += 24) l.push(`    ${nombre} += [${[...bytes.subarray(i, i + 24)].join(', ')}]`);
  return l;
};
const bloque = [
  '# --- sistema_windows ---',
  '# (Lo escribe `herramientas/sistema-windows.mjs` a partir de `herramientas/sistema_windows_x64.asm`.)',
  'func llamada_windows() -> lista[entero]:',
  '    b = sin_bytes()',
  ...lineas('b', codigo.subarray(0, inicioSistema)),
  '    devolver b',
  '',
  'func sistema_windows_bytes() -> lista[entero]:',
  '    b = sin_bytes()',
  ...lineas('b', codigo.subarray(inicioSistema)),
  '    devolver b',
  '# --- fin de sistema_windows ---',
].join('\n');

const ruta = join(raiz, 'compilador/nativo.rau');
const texto = readFileSync(ruta, 'utf8');
const nuevo = texto.replace(/# --- sistema_windows ---[\s\S]*# --- fin de sistema_windows ---/, () => bloque);
if (nuevo === texto && !texto.includes(bloque)) throw new Error('faltan las marcas `# --- sistema_windows ---` en nativo.rau');
writeFileSync(ruta, nuevo);
console.log(`llamada: ${inicioSistema} bytes; sistema: ${codigo.length - inicioSistema} bytes`);
