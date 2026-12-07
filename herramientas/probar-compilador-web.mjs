// Prueba el compilador de Rau para JavaScript escrito en Rau (`compilador/web.rau`, hecho con
// `herramientas/compilador-rau.sh`) a través de `crates/rau_wasm/js/compilador.mjs`: compila proyectos de varios
// archivos, sitúa los errores, da formato y ejecuta lo compilado. Si también está el de referencia en Rust
// (`target/rau_web.wasm`, de `herramientas/compilador-wasm.sh`), comprueba que los dos dan lo mismo: los mismos
// módulos byte a byte y los mismos errores.
//
// Uso: node herramientas/probar-compilador-web.mjs [rau_compilador.wasm] [rau_web.wasm]
import { readFile, readdir } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { crearCompilador, situar } from '../crates/rau_wasm/js/compilador.mjs';
import { cargar } from '../crates/rau_wasm/js/rau.mjs';

const raiz = join(dirname(fileURLToPath(import.meta.url)), '..');
const rutaRau = process.argv[2] ?? join(raiz, 'target/rau_compilador.wasm');
const rutaRust = process.argv[3] ?? join(raiz, 'target/rau_web.wasm');
if (!existsSync(rutaRau)) {
  console.error(`no está ${rutaRau}: hazlo con herramientas/compilador-rau.sh`);
  process.exit(2);
}
const enRau = await crearCompilador(await readFile(rutaRau));
let enRust = existsSync(rutaRust) ? await crearCompilador(await readFile(rutaRust)) : null;
// Un `rau_web.wasm` de antes de cambiar el runtime o el compilador no sirve para comparar: se avisa y se sigue sin él.
const iguales = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);
let aviso = '';
if (enRust && !iguales(enRau.runtime, enRust.runtime)) {
  enRust = null;
  aviso = ` (${rutaRust} lleva otro runtime: no se compara con él; rehazlo con herramientas/compilador-wasm.sh)`;
}

let pruebas = 0;
const fallos = [];
const comprobar = (nombre, condicion, detalle = '') => {
  pruebas++;
  if (!condicion) fallos.push(`${nombre}${detalle ? `: ${detalle}` : ''}`);
};
/** Compila con el compilador en Rau y, si está el de Rust, comprueba que da lo mismo. */
const compilar = (nombre, archivos) => {
  const r = enRau.compilar(archivos);
  if (enRust) {
    const s = enRust.compilar(archivos);
    comprobar(`${nombre}: mismos errores y archivos que el de Rust`, JSON.stringify({ ...r, modulo: null }, Object.keys(r.errores[0] ?? {}).concat(['ok', 'errores', 'archivos', 'clave', 'base']).sort()) === JSON.stringify({ ...s, modulo: null }, Object.keys(r.errores[0] ?? {}).concat(['ok', 'errores', 'archivos', 'clave', 'base']).sort()), `\n  Rau:  ${JSON.stringify({ ...r, modulo: null })}\n  Rust: ${JSON.stringify({ ...s, modulo: null })}`);
    comprobar(`${nombre}: mismo módulo que el de Rust`, (r.modulo === null) === (s.modulo === null) && (r.modulo === null || iguales(r.modulo, s.modulo)));
  }
  return r;
};

comprobar('el runtime es un módulo de WebAssembly', WebAssembly.validate(enRau.runtime));

// Un proyecto de juego: la API del motor, un módulo de utilidades y dos clases.
const MOTOR = `externa tipo Nodo
externa propiedad Nodo.x: decimal
externa func puntos(cuantos: entero)
externa evento empieza()
externa evento se_actualiza(delta: decimal)
`;
const proyecto = [
  ['motor.rau', MOTOR],
  ['util/mates.rau', 'const DOBLE = 2\n\nfunc doble(n: entero) -> entero:\n    devolver n * DOBLE\n'],
  ['jugador.rau', 'importar util.mates\n\nclase Jugador extiende Nodo:\n    exportar velocidad = 2.5\n    monedas = 0\n\n    cuando empieza():\n        monedas = doble(21)\n        puntos(monedas)\n        imprimir("empieza con {monedas}")\n\n    cuando se_actualiza(delta):\n        x += velocidad * delta\n'],
  ['enemigo.rau', 'clase Enemigo extiende Nodo:\n    vida = 3\n\n    cuando empieza():\n        vida -= 1\n        puntos(100 // (vida - 2))\n'],
];
const bien = compilar('proyecto', proyecto);
comprobar('el proyecto compila', bien.ok && bien.errores.length === 0 && bien.modulo !== null, JSON.stringify(bien.errores));
comprobar('los archivos, en orden, con su base', bien.archivos.map((a) => a.clave).join() === 'motor.rau,util/mates.rau,jugador.rau,enemigo.rau' && bien.archivos[0].base === 0 && bien.archivos[1].base === new TextEncoder().encode(MOTOR).length + 1);
if (bien.ok) {
  // Lo compilado se ejecuta: las clases, sus eventos y las externas.
  const salida = [], anotados = [], nodos = [{ x: 1 }, { x: 0 }];
  const rau = await cargar(bien.modulo, {
    runtime: enRau.runtime,
    escribir: (t) => salida.push(t),
    anfitrion: { 'Nodo.x': (n) => nodos[n].x, 'Nodo.x=': (n, v) => { nodos[n].x = v; }, puntos: (n) => anotados.push(Number(n)) },
  });
  const exportacion = (clase, evento) => rau.juego.clases.find((c) => c.nombre === clase).eventos.find((e) => e.evento === evento).exportacion;
  const jugador = rau.exports['Jugador.crear'](0);
  rau.llamar(exportacion('Jugador', 'empieza'), jugador);
  rau.llamar(exportacion('Jugador', 'se_actualiza'), jugador, 2);
  comprobar('lo compilado se ejecuta', rau.error() === null && salida.join('') === 'empieza con 42\n' && anotados.join() === '42' && nodos[0].x === 6, `${JSON.stringify(rau.error())} ${salida} ${anotados} ${nodos[0].x}`);
  // Un error de ejecución se sitúa en su archivo.
  const enemigo = rau.exports['Enemigo.crear'](1);
  rau.llamar(exportacion('Enemigo', 'empieza'), enemigo);
  const error = rau.error();
  const textos = Object.fromEntries(proyecto);
  const donde = error && situar(error.inicio, bien.archivos, textos);
  comprobar('un error de ejecución se sitúa en su archivo', error?.mensaje.startsWith('división entre cero') && donde?.archivo === 'enemigo.rau' && donde.linea === 6, JSON.stringify([error, donde]));
}

// Errores de compilación: de tipos (con letras de varios bytes delante), varios a la vez, de sintaxis, código suelto
// y un módulo que no está.
const mal = compilar('error de tipos', [...proyecto, ['roto.rau', 'clase Roto extiende Nodo:\n    cuando empieza():\n        vida = "á" + 1\n']]);
comprobar('un error de tipos, con su archivo, línea y columna', !mal.ok && mal.modulo === null && mal.errores[0]?.archivo === 'roto.rau' && mal.errores[0].linea === 3 && mal.errores[0].columna === 16, JSON.stringify(mal.errores));
const varios = compilar('varios errores', [['a.rau', 'func f() -> entero:\n    devolver "no"\n\nfunc g():\n    h()\n'], ['b.rau', 'func k(n: entero) -> texto:\n    devolver n\n']]);
comprobar('varios errores en varios archivos', varios.errores.length === 3 && varios.errores.map((e) => e.archivo).join() === 'a.rau,a.rau,b.rau', JSON.stringify(varios.errores));
const sintaxis = compilar('error de sintaxis', [['a.rau', 'func f(:\n    devolver 1\n']]);
comprobar('un error de sintaxis', !sintaxis.ok && sintaxis.errores.length === 1 && sintaxis.errores[0].archivo === 'a.rau' && sintaxis.errores[0].linea === 1);
const suelto = compilar('código suelto', [['a.rau', 'func f():\n    pasar\n'], ['b.rau', 'x = 1\n']]);
comprobar('los scripts no pueden tener código suelto', suelto.errores[0]?.archivo === 'b.rau' && suelto.errores[0].mensaje.includes('un módulo solo puede tener') && suelto.errores[0].nota !== null, JSON.stringify(suelto.errores));
const falta = compilar('módulo que no está', [['a.rau', 'importar nada\n\nfunc f():\n    pasar\n']]);
comprobar('un módulo que no está', falta.errores[0]?.mensaje === 'no se encontró el módulo `nada`' && falta.errores[0].archivo === 'a.rau', JSON.stringify(falta.errores));

// Las pistas: cada error común explica qué hacer, con las mismas palabras en los dos compiladores.
const PISTAS = [
  ['func f():\n    mientras verdadero:\n        romper\n    sino:\n        pasar\n', null, '`sino` va justo después del bloque de un `si`, con su misma sangría (es una palabra reservada: no sirve como nombre)'],
  ['func f():\n    caso 1:\n        pasar\n', null, '`caso` va dentro de un `segun` (es una palabra reservada: no sirve como nombre)'],
  ['func f():\n    imprimir("ab" * 3)\n', 'no se puede usar `*` entre texto y entero', 'para repetir un texto usa `repetir(texto, veces)`'],
  ['func f():\n    l = [1, 2]\n    quitar(l, 0)\n', '`quitar` necesita un diccionario como primer argumento', 'para quitar un elemento de una lista: `sacar(lista, indice)`'],
  ['func f():\n    l = [1, 2]\n    imprimir(sacar(l, "a"))\n', 'el índice de una lista debe ser entero', null],
  ['func f():\n    l = [1, 2, 3]\n    imprimir(l[1:2])\n', null, 'Rau no tiene rebanadas `[a:b]`: usa `sublista(lista, a, b)` o, con un texto, `subtexto(texto, a, b)`'],
  ['func f():\n    imprimir(1 en [1] == verdadero)\n', null, 'usa paréntesis: `(a en b) == c`'],
  ['func f():\n    paralelo para k, v en rango(3):\n        pasar\n', null, 'un bucle `paralelo para` recorre con una sola variable: `paralelo para i en rango(n):`'],
  ['func f():\n    para i, x en [1, 2]:\n        pasar\n', null, 'con una lista: `para i en rango(largo(lista)):` y dentro `lista[i]`'],
  ['func f():\n    si verdadero\n        imprimir(1)\n', null, 'falta `:` al final de la línea: lo que abre un bloque (`si`, `mientras`, `para`, `func`...) termina en `:`'],
  ['func f():\n    t = "hola"\n    imprimir(t[0])\n', 'no se puede indexar un valor de tipo texto', 'para leer una letra de un texto: `letras(texto)[i]`'],
  ['func f():\n    para c en "hola":\n        imprimir(c)\n', '`para` solo funciona con `rango(...)`, una lista o un diccionario', 'para recorrer las letras de un texto: `para letra en letras(texto):`'],
  ['func f():\n    imprimir(letra("hola"))\n', 'la función `letra` no existe', '¿quisiste decir `letras`?'],
  ['func f():\n    imprimr("hola")\n', 'la función `imprimr` no existe', '¿quisiste decir `imprimir`?'],
  ['func f():\n    contador = 5\n    imprimir(contdor)\n', 'la variable `contdor` no está definida', '¿quisiste decir `contador`?'],
  ['func sumar(a: entero) -> entero:\n    devolver a\nfunc f():\n    imprimir(sumr(1))\n', 'la función `sumr` no existe', '¿quisiste decir `sumar`?'],
  ['func f():\n    print("hola")\n', 'la función `print` no existe', 'en Rau, `print` se escribe `imprimir`'],
  ['func f():\n    x = true\n', 'la variable `true` no está definida', 'en Rau, `true` se escribe `verdadero`'],
  ['func f(a: int):\n    pasar\n', 'tipo desconocido `int`', 'en Rau, `int` se escribe `entero`'],
  ['func f(x: entero):\n    if x > 1:\n        pasar\n', null, 'en Rau, `if` se escribe `si`'],
  ['func f(x: entero):\n    si x > 1:\n        pasar\n    else:\n        pasar\n', null, 'en Rau, `else` se escribe `sino`'],
  ['def f():\n    pasar\n', null, 'en Rau, `def` se escribe `func`'],
  ['func f(x: entero):\n    si x > 1 and x < 3:\n        pasar\n', null, 'en Rau, `and` se escribe `y`'],
  ['func f(x: entero):\n    si x = 1:\n        pasar\n', null, 'para comparar dos valores se usa `==`; un solo `=` sirve para guardar un valor'],
  ['func f(x: entero) {\n    pasar\n}\n', null, 'en Rau los bloques empiezan con `:` y sangría, sin llaves'],
  ['func f():\n    x = 5;\n', 'carácter inesperado `;`', 'en Rau las líneas no terminan en `;`: quítalo'],
  ['func f():\n    imprimir("hola"\n', null, 'revisa que cada `(` tenga su `)`'],
  ['func f():\n    l = [1]\n    l.append(2)\n', null, 'en Rau se escribe `agregar(valor, ...)` en vez de `valor.append`'],
  ['func f():\n    l = [1]\n    imprimir(l.length)\n', null, 'en Rau se escribe `largo(valor)` en vez de `valor.length`'],
  ['func f(x: entero):\n    si x > 1 && x < 3:\n        pasar\n', 'carácter inesperado `&`', 'en Rau, `&&` se escribe `y`'],
  ['func f(x: entero):\n    si !(x > 1):\n        pasar\n', 'carácter inesperado `!`', 'en Rau, `!` se escribe `no` (y «distinto de» es `!=`)'],
  ['func f():\n    x = 5\n    x++\n', null, 'para sumar 1 a una variable se escribe `x += 1`'],
  ['func f():\n    x = 5\n    x--\n', null, 'para restar 1 a una variable se escribe `x -= 1`'],
  ['func f():\n    x = None\n', null, 'Rau no tiene un valor nulo: una variable siempre tiene un valor de su tipo'],
  ['func f():\n    n: entero = 2.5\n', 'tipos incompatibles', '`n` se declaró como entero; para quitarle los decimales usa `entero(...)`, o `redondear(...)` para redondearlo'],
  ['func f():\n    n: entero = "4"\n', 'tipos incompatibles', '`n` se declaró como entero; para convertir el texto en número usa `entero(...)`'],
  ['func g(a: entero):\n    pasar\nfunc f():\n    g(1, 2)\n', '`g` espera 1 argumento, pero recibe 2', null],
  ['func g(a: entero, b: entero):\n    pasar\nfunc f():\n    g(1)\n', '`g` espera 2 argumentos, pero recibe 1', null],
];
for (const [codigo, mensaje, nota] of PISTAS) {
  const e = compilar(`pista «${nota ?? mensaje}»`, [['a.rau', codigo]]).errores[0];
  comprobar(`pista «${nota ?? mensaje}»`, e !== undefined && (mensaje === null || e.mensaje === mensaje) && (nota === null ? !e.nota : e.nota === nota), JSON.stringify(e));
}
const vacio = compilar('proyecto vacío', []);
comprobar('un proyecto vacío compila', vacio.ok && vacio.archivos.length === 0);
// Tras los errores, el compilador sigue sirviendo.
const otraVez = compilar('proyecto otra vez', proyecto);
comprobar('después de los errores compila igual', otraVez.ok && iguales(otraVez.modulo, bien.modulo ?? []));

// Dar formato.
for (const [nombre, codigo] of [['desordenado', 'func  f( a:entero,b:entero )->entero:\n    devolver a+b\n\n\n\n\nx=f(1,2)\n'], ['con un error', 'func f(:\n'], ['vacío', '']]) {
  const f = enRau.formatear(codigo);
  if (enRust) {
    const g = enRust.formatear(codigo);
    comprobar(`formato de un texto ${nombre}: igual que el de Rust`, f.ok === g.ok && f.texto === g.texto, `\n  Rau:  ${JSON.stringify(f)}\n  Rust: ${JSON.stringify(g)}`);
  }
  comprobar(`formato de un texto ${nombre}`, f.ok === (nombre !== 'con un error') && (f.ok || f.texto !== ''), JSON.stringify(f));
}

// Algo grande: los módulos del propio compilador (sin su programa principal), que son un proyecto sin código suelto.
const carpeta = join(raiz, 'compilador');
const principales = ['orden.rau', 'rau.rau', 'web.rau', 'medir.rau'];
const modulos = [];
for (const nombre of (await readdir(carpeta)).sort()) {
  if (nombre.endsWith('.rau') && !principales.includes(nombre)) modulos.push([nombre, await readFile(join(carpeta, nombre), 'utf8')]);
}
const antes = performance.now();
const grande = compilar('el compilador', modulos);
const tardo = performance.now() - antes;
comprobar('los módulos del compilador compilan', grande.ok && WebAssembly.validate(grande.modulo ?? new Uint8Array()), JSON.stringify(grande.errores.slice(0, 3)));

// Muchas veces seguidas sobre la misma memoria.
for (let i = 0; i < 40; i++) {
  const r = enRau.compilar(i % 2 ? proyecto : [['a.rau', `func f() -> entero:\n    devolver "${i}"\n`]]);
  if (r.ok !== (i % 2 === 1) || (r.ok && !iguales(r.modulo, bien.modulo))) { comprobar(`compilar muchas veces (${i})`, false); break; }
}
comprobar('compilar muchas veces', true);

if (fallos.length > 0) {
  for (const f of fallos) console.error(`✘ ${f}`);
  console.error(`${fallos.length} de ${pruebas} comprobaciones fallaron`);
  process.exit(1);
}
console.log(`✔ ${pruebas} comprobaciones${enRust ? ', iguales que el compilador en Rust' : aviso || ' (sin el compilador en Rust para comparar)'}; el compilador (${modulos.length} módulos) en ${Math.round(tardo)} ms`);
