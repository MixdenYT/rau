// Ensambla `herramientas/sistema_windows_arm64.asm` con armasm64 (de las Build Tools de Visual Studio) y escribe sus
// bytes en `compilador/arm64.ara`, entre las líneas `# --- anfitrion_arm64 ---` y `# --- fin de anfitrion_arm64 ---`:
// los bytes (con los saltos entre sus funciones ya resueltos) y dónde empieza cada función que se exporta.
//
//     node herramientas/sistema-arm64.mjs [ruta/a/armasm64.exe]
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync, mkdtempSync, readdirSync, existsSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';

const raiz = join(dirname(fileURLToPath(import.meta.url)), '..');

function buscarArmasm() {
  for (const vs of ['C:/Program Files (x86)/Microsoft Visual Studio', 'C:/Program Files/Microsoft Visual Studio']) {
    if (!existsSync(vs)) continue;
    for (const ano of readdirSync(vs)) for (const ed of existsSync(join(vs, ano)) ? readdirSync(join(vs, ano)) : []) {
      const msvc = join(vs, ano, ed, 'VC/Tools/MSVC');
      if (!existsSync(msvc)) continue;
      for (const v of readdirSync(msvc).sort().reverse()) for (const host of ['Hostarm64', 'Hostx64', 'Hostx86']) {
        const p = join(msvc, v, 'bin', host, 'arm64', 'armasm64.exe');
        if (existsSync(p)) return p;
      }
    }
  }
  throw new Error('no se encontró armasm64.exe: pásalo como argumento');
}

const armasm = process.argv[2] ?? buscarArmasm();
const tmp = mkdtempSync(join(tmpdir(), 'ara_arm64_'));
const obj = join(tmp, 'sistema.obj');
execFileSync(armasm, ['-nologo', join(raiz, 'herramientas/sistema_windows_arm64.asm'), '-o', obj], { stdio: 'inherit' });

// El .obj (COFF de ARM64): la sección de código, sus símbolos y sus reubicaciones (solo saltos BRANCH26 dentro de ella).
const b = readFileSync(obj);
if (b.readUInt16LE(0) !== 0xaa64) throw new Error('no es un objeto de ARM64');
const nSecciones = b.readUInt16LE(2), simbolos = b.readUInt32LE(8), nSimbolos = b.readUInt32LE(12), opcional = b.readUInt16LE(16);
const cadenas = simbolos + 18 * nSimbolos;
const nombreDe = (s) => (b.readUInt32LE(s) === 0 ? b.toString('latin1', cadenas + b.readUInt32LE(s + 4)) : b.toString('latin1', s, s + 8)).replace(/\0.*$/, '');
let codigo = null, numero = 0, reloc = 0, nReloc = 0;
for (let i = 0; i < nSecciones; i++) {
  const s = 20 + opcional + 40 * i;
  if (b.toString('latin1', s, s + 8).replace(/\0.*$/, '').startsWith('.text')) {
    codigo = Buffer.from(b.subarray(b.readUInt32LE(s + 20), b.readUInt32LE(s + 20) + b.readUInt32LE(s + 16)));
    reloc = b.readUInt32LE(s + 24);
    nReloc = b.readUInt16LE(s + 32);
    numero = i + 1;
  }
}
const donde = {};
const porIndice = {};
for (let i = 0; i < nSimbolos; i++) {
  const s = simbolos + 18 * i;
  if (b.readInt16LE(s + 12) === numero) {
    porIndice[i] = b.readUInt32LE(s + 8);
    if (b[s + 16] === 2) donde[nombreDe(s)] = b.readUInt32LE(s + 8);
  }
  i += b[s + 17];
}
for (let k = 0; k < nReloc; k++) {
  const r = reloc + 10 * k;
  const pos = b.readUInt32LE(r), sim = b.readUInt32LE(r + 4), tipo = b.readUInt16LE(r + 8);
  if (tipo !== 3 || porIndice[sim] === undefined) throw new Error(`reubicación que no se sabe resolver (tipo ${tipo})`);
  const ins = codigo.readUInt32LE(pos);
  const salto = ((porIndice[sim] - pos) >> 2) & 0x3ffffff;
  codigo.writeUInt32LE(((ins & 0xfc000000) | salto) >>> 0, pos);
}
donde.pedir = codigo.length - 4;
if (codigo.readUInt32LE(donde.pedir) !== 0x14000000) throw new Error('falta el `b .` del final (pedir)');

const lineas = [];
for (let i = 0; i < codigo.length; i += 24) lineas.push(`    b += [${[...codigo.subarray(i, i + 24)].join(', ')}]`);
const bloque = [
  '# --- anfitrion_arm64 ---',
  '# (Lo escribe `herramientas/sistema-arm64.mjs` a partir de `herramientas/sistema_windows_arm64.asm`.)',
  'func anfitrion_arm64() -> lista[entero]:',
  '    b = sin_bytes()',
  ...lineas,
  '    devolver b',
  '',
  'func anfitrion_arm64_donde() -> diccionario[texto, entero]:',
  `    devolver {${Object.entries(donde).map(([k, v]) => `"${k}": ${v}`).join(', ')}}`,
  '# --- fin de anfitrion_arm64 ---',
].join('\n');

const ruta = join(raiz, 'compilador/arm64.ara');
const texto = existsSync(ruta) ? readFileSync(ruta, 'utf8') : '';
const nuevo = texto.replace(/# --- anfitrion_arm64 ---[\s\S]*# --- fin de anfitrion_arm64 ---/, () => bloque);
if (nuevo === texto && !texto.includes(bloque)) throw new Error('faltan las marcas `# --- anfitrion_arm64 ---` en arm64.ara');
writeFileSync(ruta, nuevo);
console.log(`anfitrión ARM64: ${codigo.length} bytes; ${JSON.stringify(donde)}`);
