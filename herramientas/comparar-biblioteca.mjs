// Prueba diferencial de la biblioteca de Rau en los dos runtimes, el de referencia en Rust y el escrito en Rau:
// genera programas al azar que llaman a las funciones integradas y a los operadores con valores de todo tipo, también
// los difíciles (enteros al límite, decimales enormes o diminutos, textos vacíos o con letras de varios bytes,
// índices fuera de rango…), y los ejecuta con los dos. Tienen que escribir lo mismo, acabar con el mismo error en
// el mismo sitio y dejar los mismos objetos vivos.
//
// Uso: node herramientas/comparar-biblioteca.mjs [casos] [semilla]      (por defecto, 300 programas)
// Antes: herramientas/compilador-rau.sh (el compilador para JavaScript, que es el que compila aquí)
//
// Con `--nativo` detrás compara otra pareja, con los mismos programas: la orden de Rust (`target/release/rau`, que
// los ejecuta con el JIT) contra la escrita en Rau (`target/rau-propio/rau`, que los traduce a código máquina
// propio). Tienen que escribir lo mismo y acabar con el mismo código de salida y el mismo error en la misma línea
// y columna.
import { readFile } from 'node:fs/promises';
import { writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { crearCompilador } from '../crates/rau_wasm/js/compilador.mjs';
import { cargar } from '../crates/rau_wasm/js/rau.mjs';

const raiz = join(dirname(fileURLToPath(import.meta.url)), '..');
const nativo = process.argv.includes('--nativo');
const numeros = process.argv.slice(2).filter((a) => a !== '--nativo');
const casos = Number(numeros[0] ?? 300);
let semilla = (Number(numeros[1] ?? 1) >>> 0) || 1;
const azar = (n) => {
  semilla ^= semilla << 13; semilla >>>= 0;
  semilla ^= semilla >>> 17;
  semilla ^= semilla << 5; semilla >>>= 0;
  return semilla % n;
};
const uno = (lista) => lista[azar(lista.length)];

const ENTEROS_TODOS = ['0', '1', '-1', '2', '3', '7', '10', '-5', '64', '65', '127', '128', '241', '255', '256', '1000', '-128', '65536', '128512', '1000000', '2147483648', '9223372036854775807', '-9223372036854775807', '(-9223372036854775807 - 1)'];
const DECIMALES_TODOS = ['0.0', '-0.0', '1.0', '0.5', '-0.5', '1.5', '2.5', '-2.5', '3.14159', '0.1', '1e10', '1e15', '1e16', '1e17', '1.5e-5', '1e-7', '1e300', '-1e300', '1e-320', '123456789.125', '9007199254740993.0', '0.30000000000000004', '9.223372036854775e18', '-9.3e18'];
const TEXTOS_TODOS = ['""', '"a"', '"hola"', '"Hola Mundo"', '"Ñandú"', '"ÁRBOL ñu"', '" x "', '"\\t fin\\n"', '"12"', '"-3"', '"+7"', '" 42 "', '"3.5"', '"-0.25"', '"1e5"', '".5"', '"5."', '"nan"', '"inf"', '"-Infinity"', '"0x10"', '"1_000"', '"99999999999999999999"', '"9223372036854775807"', '"a,b,,c"', '",,"', '"😀é"', '"日本語"', '"aaa"', '"ß"', '"ǆ"', '"%Y-%m-%d %H:%M:%S"', '"%A %j %u %B %z %%"', '"%q %"', '"UTC"', '"es"', '"{{}}"'];
// La mitad de los programas son «tranquilos»: con valores corrientes, para que lleguen al final sin fallar y
// ejerciten lo que viene después de la primera sentencia.
const ENTEROS_TRANQUILOS = ['0', '1', '2', '3', '7', '10', '-1', '-5', '65', '100'];
const DECIMALES_TRANQUILOS = ['0.0', '1.0', '0.5', '-0.5', '1.5', '2.5', '3.14159', '0.1', '100.0', '1e10'];
const TEXTOS_TRANQUILOS = ['""', '"a"', '"hola"', '"Hola Mundo"', '"Ñandú"', '"12"', '"-3"', '"3.5"', '"a,b,,c"', '"😀é"', '"%Y-%m-%d"'];
let ENTEROS = ENTEROS_TODOS, DECIMALES = DECIMALES_TODOS, TEXTOS = TEXTOS_TODOS;
/** Una expresión del tipo pedido: e(ntero), d(ecimal), t(exto), b(ooleano), E, D, T (listas) o M (diccionario). */
function expr(tipo, hondo, vars) {
  const propias = vars.filter((v) => v.tipo === tipo);
  if (propias.length > 0 && azar(3) === 0) return uno(propias).nombre;
  const x = (t) => expr(t, hondo - 1, vars);
  const hoja = hondo <= 0 || azar(4) === 0;
  switch (tipo) {
    case 'e':
      if (hoja) return uno(ENTEROS);
      return uno([
        () => `(${x('e')} ${uno(['+', '-', '*', '//', '%'])} ${x('e')})`,
        () => `abs(${x('e')})`, () => `minimo(${x('e')}, ${x('e')})`, () => `maximo(${x('e')}, ${x('e')})`,
        () => `potencia(${x('e')}, ${uno(['0', '1', '2', '3', '10', '62', '63', '64', '-1'])})`,
        () => `entero(${x('t')})`, () => `suma(${x('E')})`, () => `minimo(${x('E')})`, () => `maximo(${x('E')})`, () => `posicion(${x('t')}, ${x('t')})`, () => `entero(empieza_con(${x('t')}, ${x('t')}))`, () => `entero(termina_con(${x('t')}, ${x('t')}))`, () => `entero(${x('d')})`, () => `entero(${x('b')})`,
        () => `piso(${x('d')})`, () => `techo(${x('d')})`, () => `redondear(${x('d')})`,
        () => `largo(${x(uno(['t', 'E', 'T', 'M', 'D']))})`,
        () => `${x('E')}[${x('e')}]`, () => `${x('M')}[${x('t')}]`, () => `sacar(${x('E')})`,
        () => `crear_fecha(${uno(['2024', '1970', '1969', '1', '9999', '2023', '-1', '0'])}, ${uno(['1', '2', '12', '13', '0'])}, ${uno(['1', '28', '29', '30', '31', '32', '0'])}, ${uno(['0', '23', '24', '-1'])}, ${uno(['0', '59', '60'])}, ${uno(['0', '59', '60'])})`,
        () => `(-${x('e')})`,
        () => `doble(${x('e')})`, () => `sumar_lista(${x('E')})`, () => `${x('P')}.x`, () => `${x('P')}.otros[${x('e')}]`, () => `largo(${x('P')}.otros)`,
        () => `entero(color(${x('e')}))`, () => `${x('L')}[${x('e')}][${x('e')}]`, () => `largo(${x(uno(['L', 'N', 'Q']))})`, () => `${x('Q')}[${x('e')}].x`, () => `${x('C')}.punto.x`, () => `entero(${x('C')}.color)`, () => `suma(${x('L')}[${x('e')}])`, () => `hondo(${uno(['0', '5', '100', '9000', '11000', '-1'])})`, () => `mover(${x('P')}, ${x('e')}).x`,
      ])();
    case 'd':
      if (hoja) return uno(DECIMALES);
      return uno([
        () => `(${x('d')} ${uno(['+', '-', '*', '/', '//', '%'])} ${x('d')})`, () => `(${x('e')} / ${x('e')})`, () => `(${x('d')} ${uno(['+', '*', '-'])} ${x('e')})`,
        () => `decimal(${x('e')})`, () => `decimal(${x('t')})`, () => `decimal(${x('b')})`,
        () => `raiz(${x('d')})`, () => `abs(${x('d')})`, () => `potencia(${x('d')}, ${x('d')})`, () => `potencia(${x('e')}, ${x('d')})`, () => `potencia(${x('e')}, -${uno(['1', '2', '3'])})`,
        () => `minimo(${x('d')}, ${x('d')})`, () => `maximo(${x('d')}, ${x('e')})`,
        () => `${uno(['sen', 'cos', 'tan', 'asen', 'acos', 'atan'])}(${x('d')})`, () => `atan2(${x('d')}, ${x('d')})`,
        () => `${x('D')}[${x('e')}]`, () => uno(['PI', 'E']), () => `(-${x('d')})`, () => `${x('P')}.y`, () => `area(Forma.circulo(${x('d')}))`, () => `area(Forma.rect(${x('d')}, ${x('e')}))`, () => 'area(Forma.nada)', () => `${x('C')}.saldo`, () => `${x('C')}.ingresar(${x('d')})`, () => `${x('C')}.ultimo()`, () => `${x('Q')}[${x('e')}].y`,
      ])();
    case 't':
      if (hoja) return uno(TEXTOS);
      return uno([
        () => `texto(${x(uno(['e', 'd', 'b', 't', 'E', 'D', 'T', 'M']))})`,
        () => `(${x('t')} + ${x('t')})`, () => `mayusculas(${x('t')})`, () => `subtexto(${x('t')}, ${x('e')}, ${x('e')})`, () => `repetir(${x('t')}, ${uno([0, 1, 2, 3, -1])})`, () => `minusculas(${x('t')})`, () => `recortar(${x('t')})`,
        () => `reemplazar(${x('t')}, ${x('t')}, ${x('t')})`, () => `unir(${x('T')}, ${x('t')})`, () => `${x('T')}[${x('e')}]`,
        () => `"<{${x(uno(['e', 'd', 'b', 't', 'E']))}}|{${x(uno(['e', 'd', 't', 'T', 'D']))}}>"`,
        () => `texto_de_bytes(${x('E')}, ${x('e')}, ${x('e')})`, () => `texto_de_bytes(bytes(${x('t')}), ${uno(['0', '1', '2', '3'])}, ${uno(['0', '1', '2', '3', '4', '5', '6', '8'])})`,
        () => `formatear_fecha(${x('e')}, ${x('t')})`, () => `formatear_fecha_en(${x('e')}, ${x('t')}, ${uno(['0', '60', '-90', '720', '840', '841', '-721', '1440'])})`,
        () => `sacar(${x('T')})`,
        () => `mezcla(${x('t')}, ${uno(['0', '1', '3', '25', x('e')])})`, () => `${x('P')}.nombre`, () => `texto(${x('P')})`, () => `texto(color(${x('e')}))`,
        () => `texto(Forma.rect(${x('d')}, ${x('e')}))`, () => `texto([Forma.nada, Forma.circulo(${x('d')})])`, () => `texto([${x('P')}, ${x('P')}])`, () => `texto(${x(uno(['L', 'N', 'Q', 'C']))})`, () => `${x('N')}[${x('e')}]`, () => `${x('C')}.titular`, () => `${x('C')}.punto.nombre`,
      ])();
    case 'b':
      if (hoja) return uno(['verdadero', 'falso']);
      return uno([
        () => `(${x('e')} ${uno(['<', '>', '<=', '>=', '==', '!='])} ${x('e')})`, () => `(${x('d')} ${uno(['<', '>', '<=', '>=', '==', '!='])} ${x('d')})`,
        () => `(${x('t')} ${uno(['<', '>', '<=', '>=', '==', '!='])} ${x('t')})`, () => `(${x('E')} == ${x('E')})`, () => `(${x('T')} != ${x('T')})`,
        () => `contiene(${x('t')}, ${x('t')})`, () => `contiene(${x('E')}, ${x('e')})`, () => `contiene(${x('T')}, ${x('t')})`, () => `contiene(${x('D')}, ${x('d')})`,
        () => `tiene(${x('M')}, ${x('t')})`, () => `(no ${x('b')})`, () => `(${x('b')} ${uno(['y', 'o'])} ${x('b')})`,
        () => `es_letra(${x('e')})`, () => `es_alfanumerico(${x('e')})`, () => `(${x('d')} == ${x('e')})`,
        () => `(color(${x('e')}) == Color.${uno(['rojo', 'verde', 'azul'])})`, () => `(${x('P')} == ${x('P')})`, () => `(${x('L')} == ${x('L')})`, () => `(${x('Q')} != ${x('Q')})`, () => `tiene(${x('N')}, ${x('e')})`, () => `(${x('C')}.punto == ${x('P')})`,
      ])();
    case 'E':
      if (hoja) return `[${Array.from({ length: azar(5) }, () => uno(ENTEROS)).join(', ')}]`.replace('[]', 'bytes("")');
      return uno([() => `bytes(${x('t')})`, () => `(${x('E')} + ${x('E')})`, () => `valores(${x('M')})`, () => `[${x('e')}, ${x('e')}]`, () => `${x('L')}[${x('e')}]`, () => `claves(${x('N')})`, () => `${x('P')}.otros`])();
    case 'D':
      return `[${Array.from({ length: 1 + azar(4) }, () => (hoja ? uno(DECIMALES) : x('d'))).join(', ')}]`;
    case 'T':
      if (hoja) return `[${Array.from({ length: 1 + azar(4) }, () => uno(TEXTOS)).join(', ')}]`;
      return uno([() => `dividir(${x('t')}, ${x('t')})`, () => `letras(${x('t')})`, () => `sublista(${x('T')}, ${x('e')}, ${x('e')})`, () => `(${x('T')} + ${x('T')})`, () => `claves(${x('M')})`, () => `[${x('t')}, ${x('t')}]`])();
    case 'L':
      return `[${Array.from({ length: 1 + azar(3) }, () => x('E')).join(', ')}]`;
    case 'N':
      return `{${Array.from({ length: 1 + azar(3) }, () => `${uno(ENTEROS)}: ${hoja ? uno(TEXTOS) : x('t')}`).join(', ')}}`;
    case 'Q':
      return `[${Array.from({ length: 1 + azar(3) }, () => x('P')).join(', ')}]`;
    case 'C':
      return `cuenta(${hoja ? uno(TEXTOS) : x('t')}, ${uno(['0', '1', '3', '9'])}, ${hoja ? uno(DECIMALES) : x('d')})`;
    case 'P':
      return `Punto(${hoja ? uno(ENTEROS) : x('e')}, ${hoja ? uno(DECIMALES) : x('d')}, ${hoja ? uno(TEXTOS) : x('t')}, ${hoja ? '[1, 2]' : x('E')})`;
    default:
      return `{${Array.from({ length: 1 + azar(3) }, () => `${uno(TEXTOS)}: ${hoja ? uno(ENTEROS) : x('e')}`).join(', ')}}`;
  }
}

/** Un programa: unas cuantas variables y sentencias que las usan y las cambian. */
function programa() {
  const vars = [], lineas = [];
  [ENTEROS, DECIMALES, TEXTOS] = azar(2) ? [ENTEROS_TODOS, DECIMALES_TODOS, TEXTOS_TODOS] : [ENTEROS_TRANQUILOS, DECIMALES_TRANQUILOS, TEXTOS_TRANQUILOS];
  const n = 2 + azar(7);
  for (let i = 0; i < n; i++) {
    const hondo = 1 + azar(3);
    if (nativo && azar(8) === 0) {
      // Archivos (solo con las órdenes: en WebAssembly no los hay). `CARPETA` se cambia por una carpeta temporal.
      const ruta = `"CARPETA/${uno(['a.txt', 'b.txt', 'no/existe.txt', 'ñ.txt', ''])}"`;
      lineas.push(uno([
        () => `escribir_archivo(${ruta}, ${expr('t', hondo, vars)})`, () => `agregar_archivo(${ruta}, ${expr('t', 1, vars)})`,
        () => `imprimir(leer_archivo(${ruta}))`, () => `imprimir(existe_archivo(${ruta}), existe_archivo("CARPETA"))`,
        () => `imprimir(tamano_archivo(${ruta}))`, () => `imprimir(leer_bytes(${ruta}))`, () => `escribir_bytes(${ruta}, ${expr('E', 1, vars)})`,
        () => `borrar_archivo(${ruta})`, () => `crear_carpeta("CARPETA/${uno(['no', 'x/y/z', 'a.txt'])}")`, () => `imprimir(largo(dividir(leer_archivo(${ruta}), "\\n")))`,
        () => `imprimir(modificado_archivo(${ruta}) > 1700000000)`, () => `imprimir(largo(argumentos_del_programa()), entorno("RAU_NO_EXISTE"), entorno(""))`,
      ])());
      continue;
    }
    switch (azar(10)) {
      case 0: case 1: case 2: {
        const tipo = uno(['e', 'd', 't', 'b', 'E', 'D', 'T', 'M', 'P', 'L', 'N', 'Q', 'C']);
        const nombre = `v${vars.length}`;
        lineas.push(`${nombre} = ${expr(tipo, hondo, vars)}`);
        vars.push({ nombre, tipo });
        break;
      }
      case 3: {
        const listas = vars.filter((v) => 'EDT'.includes(v.tipo));
        if (listas.length === 0) { i--; if (azar(3) === 0) i++; break; }
        const l = uno(listas), elem = { E: 'e', D: 'd', T: 't' }[l.tipo];
        lineas.push(uno([
          () => `agregar(${l.nombre}, ${expr(elem, hondo, vars)})`, () => `${l.nombre}[${expr('e', 1, vars)}] = ${expr(elem, hondo, vars)}`,
          () => `ordenar(${l.nombre})`, () => `invertir(${l.nombre})`, () => `imprimir(sacar(${l.nombre}))`, () => `imprimir(sacar(${l.nombre}, ${expr('e', 1, vars)}))`, () => `insertar(${l.nombre}, ${expr('e', 1, vars)}, ${expr(elem, hondo, vars)})`,
          () => `para x en ${l.nombre}:\n    imprimir(x)`, () => `${l.nombre} += ${expr(l.tipo, 1, vars)}`,
        ])());
        break;
      }
      case 4: {
        const dics = vars.filter((v) => v.tipo === 'M');
        const anidadas = vars.filter((v) => 'LNQC'.includes(v.tipo));
        if (anidadas.length > 0 && azar(2) === 0) {
          const v = uno(anidadas), a = v.nombre;
          lineas.push({
            L: () => uno([`agregar(${a}[${expr('e', 0, vars)}], ${expr('e', 1, vars)})`, `${a}[${expr('e', 0, vars)}][${expr('e', 0, vars)}] ${uno(['=', '+=', '-=', '*='])} ${expr('e', 1, vars)}`, `agregar(${a}, ${expr('E', 1, vars)})`, `${a}[0] = ${a}[-1]`, `para fila en ${a}:\n    imprimir(suma(fila), fila)`]),
            N: () => uno([`${a}[${expr('e', 0, vars)}] = ${expr('t', 1, vars)}`, `quitar(${a}, ${expr('e', 0, vars)})`, `${a}[${expr('e', 0, vars)}] += ${expr('t', 0, vars)}`, `para k en ${a}:\n    imprimir(k, ${a}[k])`]),
            Q: () => uno([`agregar(${a}, ${expr('P', 1, vars)})`, `${a}[${expr('e', 0, vars)}].x += ${expr('e', 1, vars)}`, `${a}[${expr('e', 0, vars)}] = mover(${a}[${expr('e', 0, vars)}], 3)`, `para p en ${a}:\n    imprimir(p.nombre, p.x)`, `imprimir(sacar(${a}))`, `invertir(${a})`]),
            C: () => uno([`imprimir(${a}.ingresar(${expr('d', 1, vars)}))`, `${a}.saldo ${uno(['=', '+=', '-=', '*=', '/='])} ${expr('d', 1, vars)}`, `${a}.punto = ${expr('P', 1, vars)}`, `${a}.punto.x += 1`, `${a}.color = color(${expr('e', 0, vars)})`, `imprimir(${a}.punto)`]),
          }[v.tipo]());
          break;
        }
        const puntos = vars.filter((v) => v.tipo === 'P');
        if (puntos.length > 0 && azar(2) === 0) {
          const p = uno(puntos);
          lineas.push(uno([
            () => `${p.nombre}.x ${uno(['=', '+=', '*='])} ${expr('e', hondo, vars)}`, () => `${p.nombre}.nombre += ${expr('t', 1, vars)}`,
            () => `agregar(${p.nombre}.otros, ${expr('e', 1, vars)})`, () => `${p.nombre}.otros[${expr('e', 0, vars)}] = ${expr('e', 1, vars)}`,
            () => `${p.nombre} = mover(${p.nombre}, ${expr('e', 1, vars)})`, () => `${p.nombre}.y = ${expr('d', hondo, vars)}`,
          ])());
          break;
        }
        if (dics.length === 0) { lineas.push(`imprimir(${expr('M', hondo, vars)})`); break; }
        const d = uno(dics);
        lineas.push(uno([
          () => `${d.nombre}[${expr('t', 1, vars)}] = ${expr('e', hondo, vars)}`, () => `quitar(${d.nombre}, ${expr('t', 1, vars)})`,
          () => `para k en claves(${d.nombre}):\n    imprimir(k, ${d.nombre}[k])`, () => `${d.nombre}[${expr('t', 1, vars)}] += ${expr('e', 1, vars)}`,
        ])());
        break;
      }
      case 5: {
        const numeros = vars.filter((v) => 'edt'.includes(v.tipo));
        if (numeros.length === 0) { lineas.push(`imprimir(${expr('b', hondo, vars)})`); break; }
        const v = uno(numeros);
        lineas.push(`${v.nombre} ${v.tipo === 't' ? '+=' : uno(['+=', '-=', '*='])} ${expr(v.tipo, hondo, vars)}`);
        break;
      }
      case 6:
        lineas.push(`si ${expr('b', hondo, vars)}:\n    imprimir(${expr(uno(['e', 'd', 't']), hondo, vars)})\nsino:\n    imprimir(${expr(uno(['t', 'b', 'E']), hondo, vars)})`);
        break;
      case 7:
        if (azar(3) === 0) {
          const k = `k${lineas.length}`;
          lineas.push(`${k} = ${uno(['0', '-3', '2'])}\nmientras ${k} < ${uno(['3', '6', expr('e', 0, vars)])} y ${k} < 8:\n    ${k} += 1\n    si ${expr('b', 1, vars)}:\n        continuar\n    imprimir(${k}, ${expr(uno(['e', 'd', 't']), 1, vars)})`);
          break;
        }
        if (azar(3) === 0) {
          // Un bucle paralelo: da lo mismo que uno normal, también cuando una vuelta falla.
          const n = lineas.length, datos = `datos${n}`, salida = `salida${n}`;
          lineas.push(`${datos} = ${expr('E', 1, vars)}\n${salida}: lista[entero] = []\npara i en rango(largo(${datos})):\n    agregar(${salida}, 0)\nparalelo para i en rango(largo(${datos})):\n    ${salida}[i] = ${uno([`${datos}[i] * ${uno(ENTEROS)}`, `${uno(ENTEROS)} // ${datos}[i]`, `${datos}[i] % (i - ${uno(['0', '1', '2'])})`, `doble(${datos}[i]) + hondo(i)`, `${datos}[largo(${datos}) - 1 - i] - ${datos}[i]`, `${datos}[i + ${uno(['0', '1', '-1'])}]`])}\nimprimir(${salida})`);
          break;
        }
        lineas.push(`para i en rango(${azar(2) ? uno(['0', '1', '3', '-2', expr('e', 0, vars)]) : uno(['0', '1', '3', '-2', '7']) + ', ' + uno(['2', '5', '-1'])}):\n    imprimir(i, ${expr(uno(['e', 't']), 1, vars)})\n    si i > 3:\n        romper`);
        break;
      default:
        lineas.push(`imprimir(${Array.from({ length: 1 + azar(3) }, () => expr(uno(['e', 'd', 't', 'b', 'E', 'D', 'T', 'M']), hondo, vars)).join(', ')})`);
    }
  }
  for (const v of vars) lineas.push(`imprimir(${v.nombre})`);
  return lineas.join('\n') + '\n';
}

const compilador = await crearCompilador(await readFile(join(raiz, 'target/rau_compilador.wasm')));
const runtimes = [await readFile(join(raiz, 'crates/rau_wasm/runtime/rust/rau_runtime.wasm')), await readFile(join(raiz, 'crates/rau_wasm/runtime/rau_runtime.wasm'))].map((b) => new WebAssembly.Module(b));
// Lo que tienen todos los programas: una estructura, enumeraciones (una con datos) y funciones (una recursiva, otra
// que cambia lo que recibe, otra que falla a propósito).
const DEFINICIONES = `estructura Punto:
    x: entero
    y: decimal
    nombre: texto
    otros: lista[entero]

enumeracion Color:
    rojo
    verde
    azul

enumeracion Forma:
    circulo(radio: decimal)
    rect(ancho: decimal, alto: entero)
    nada

func doble(n: entero) -> entero:
    devolver n * 2

func mezcla(a: texto, n: entero) -> texto:
    si n <= 0 o n > 20:
        devolver a
    devolver mezcla(a + texto(n), n - 1)

func sumar_lista(xs: lista[entero]) -> entero:
    total = 0
    para x en xs:
        total += x
    devolver total

func area(f: Forma) -> decimal:
    segun f:
        caso Forma.circulo(r):
            devolver PI * r * r
        caso Forma.rect(a, b):
            devolver a * b
        caso Forma.nada:
            devolver 0.0

func color(n: entero) -> Color:
    si n % 3 == 0:
        devolver Color.rojo
    si n % 3 == 1:
        devolver Color.verde
    devolver Color.azul

func mover(p: Punto, n: entero) -> Punto:
    p.x += n
    agregar(p.otros, n // 2)
    devolver p

estructura Cuenta:
    titular: texto
    saldo: decimal
    movimientos: lista[decimal]
    punto: Punto
    color: Color

    func crear(este, titular: texto):
        este.titular = mayusculas(titular)

    func ingresar(este, cuanto: decimal) -> decimal:
        agregar(este.movimientos, cuanto)
        este.saldo += cuanto
        si este.saldo > 1e15:
            este.punto = Punto(largo(este.movimientos), este.saldo, este.titular, [])
        devolver este.saldo

    func ultimo(este) -> decimal:
        devolver este.movimientos[-1]

func cuenta(titular: texto, veces: entero, cuanto: decimal) -> Cuenta:
    c = Cuenta(titular)
    k = 0
    mientras k < veces y k < 5:
        k += 1
        si k == 2:
            continuar
        c.ingresar(cuanto * k)
    devolver c

func hondo(n: entero) -> entero:
    si n <= 0:
        devolver 0
    devolver 1 + hondo(n - 1)

`;
const MOTOR = 'externa tipo Nodo\nexterna evento empieza()\n' + DEFINICIONES;
// El programa, como el evento de una clase: así se puede llamar desde fuera.
const comoClase = (texto) => MOTOR + 'clase Programa extiende Nodo:\n    cuando empieza():\n' + texto.split('\n').map((l) => '        ' + l).join('\n') + '\n';
async function ejecutar(modulo, runtime) {
  let salida = '';
  try {
    const rau = await cargar(modulo, { runtime, ahora: () => 1700000000, escribir: (t) => { if (salida.length > 1e6) throw new Error('escribe demasiado'); salida += t; } });
    const objeto = rau.exports['Programa.crear'](0);
    rau.llamar(rau.juego.clases[0].eventos[0].exportacion, objeto);
    const error = rau.error();
    if (error) rau.limpiarError();
    return JSON.stringify({ salida, error, vivos: error ? null : rau.vivos() });
  } catch (e) {
    return JSON.stringify({ salida, excepcion: String(e).slice(0, 200) });
  }
}

// Con `--nativo`: lo que hace una orden `rau` con el programa: lo que escribe, su código de salida, el error y dónde.
const { spawnSync } = await import('node:child_process');
const { mkdtempSync, mkdirSync, rmSync } = await import('node:fs');
const { tmpdir } = await import('node:os');
const carpeta = nativo ? mkdtempSync(join(tmpdir(), 'rau_biblioteca_')) : null;
const ORDENES = [join(raiz, 'target/release/rau'), join(raiz, 'target/rau-propio/rau')];
function conLaOrden(orden, ruta) {
  const r = spawnSync(orden, [ruta], { encoding: 'utf8', timeout: 20000, maxBuffer: 1 << 26 });
  const errores = (r.stderr ?? '').replace(/\x1b\[[0-9;]*m/g, '');
  const mensaje = /error en ejecución: [^\n]*/.exec(errores)?.[0] ?? null;
  const donde = /programa\.rau:(\d+):(\d+)/.exec(errores)?.slice(1).join(':') ?? null;
  return JSON.stringify({ salida: r.stdout, codigo: r.status, senal: r.signal, error: mensaje && { mensaje, donde } });
}

let ejecutados = 0, conError = 0, distintos = 0, noCompilan = 0;
const errores = new Map();
for (let caso = 0; ejecutados < casos && caso < casos * 20; caso++) {
  const semillaDelCaso = semilla;
  const texto = programa();
  const r = compilador.compilar([['programa.rau', comoClase(texto)]]);
  if (!r.ok) {
    noCompilan++;
    if (process.env.RAU_VER_ERRORES && noCompilan <= Number(process.env.RAU_VER_ERRORES)) console.error(`no compila: ${r.errores[0].mensaje} (línea ${r.errores[0].linea - 4})\n${texto}`);
    continue;
  }
  let a, b;
  if (nativo) {
    const ruta = join(carpeta, 'programa.rau');
    // Cada orden, con su carpeta de archivos recién hecha (con el mismo nombre de largo, por si sale en un error).
    [a, b] = ORDENES.map((orden, k) => {
      const archivos = join(carpeta, `archivos${k}`);
      rmSync(archivos, { recursive: true, force: true });
      mkdirSync(archivos);
      writeFileSync(ruta, DEFINICIONES + texto.replaceAll('CARPETA', archivos));
      return conLaOrden(orden, ruta).replaceAll(archivos, 'CARPETA');
    });
  } else {
    const modulo = new WebAssembly.Module(r.modulo);
    [a, b] = [await ejecutar(modulo, runtimes[0]), await ejecutar(modulo, runtimes[1])];
  }
  ejecutados++;
  const error = JSON.parse(a).error;
  if (error) {
    conError++;
    const clase = error.mensaje.replace(/[0-9]+|`[^`]*`|"[^"]*"|'[^']*'/g, '#').slice(0, 60);
    errores.set(clase, (errores.get(clase) ?? 0) + 1);
  }
  if (a !== b) {
    distintos++;
    if (distintos <= Number(process.env.RAU_MOSTRAR ?? 5)) {
      let i = 0;
      while (i < a.length && a[i] === b[i]) i++;
      console.error(`✘ semilla ${semillaDelCaso}:\n${texto}  ${nativo ? 'JIT: ' : 'Rust:'} …${a.slice(Math.max(0, i - 80), i + 200)}\n  Rau:  …${b.slice(Math.max(0, i - 80), i + 200)}`);
      if (process.env.RAU_GUARDAR) writeFileSync(join(process.env.RAU_GUARDAR, `biblioteca${semillaDelCaso}.rau`), DEFINICIONES + texto);
    }
  }
}
if (process.env.RAU_VER_ERRORES) for (const [clase, n] of [...errores].sort((p, q) => q[1] - p[1])) console.error(`  ${n}  ${clase}`);
if (carpeta) rmSync(carpeta, { recursive: true, force: true });
console.log(`${ejecutados} programas ejecutados con ${nativo ? 'el JIT y en código máquina propio' : 'los dos runtimes'} (${conError} acaban en error, de ${errores.size} clases; ${noCompilan} generados no compilaban): ${distintos === 0 ? 'hacen lo mismo en todos' : `${distintos} distintos`}`);
process.exit(distintos ? 1 : 0);
