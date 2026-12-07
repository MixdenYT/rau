// Prueba las clases de juego de Rau (`clase … extiende`, `externa`, `cuando`, `esperar`: ver docs/JUEGOS.md) con un
// motor de juguete: compila cada juego con el compilador para JavaScript (`target/rau_compilador.wasm`, de
// `herramientas/compilador-rau.sh`), lo carga con `runtime/js/rau.mjs` y mueve un escenario. Todo lo que pasa se
// apunta en `salida` y se compara con lo esperado.
//
// Uso: node herramientas/probar-juegos.mjs [rau_compilador.wasm]
// (`esperar` necesita JSPI, Node 25 o posterior: sin él solo se comprueba el error.)
import { readFile } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { crearCompilador } from '../runtime/js/compilador.mjs';
import { cargar, HAY_JSPI } from '../runtime/js/rau.mjs';

const raiz = join(dirname(fileURLToPath(import.meta.url)), '..');
const ruta = process.argv[2] ?? join(raiz, 'target/rau_compilador.wasm');
if (!existsSync(ruta)) {
  console.error(`no está ${ruta}: hazlo con herramientas/compilador-rau.sh`);
  process.exit(2);
}
const compilador = await crearCompilador(await readFile(ruta));

// La API que da el motor de juguete.
const MOTOR = `externa tipo Nodo
externa tipo Personaje extiende Nodo
externa propiedad Nodo.x: decimal
externa propiedad Nodo.nombre: texto
externa func Nodo.es(este, que: texto) -> booleano
externa func Nodo.eliminar(este)
externa func Personaje.saltar(este)
externa func Personaje.saltar(este, fuerza: decimal)
externa func se_pulsa(accion: texto) -> booleano
externa func grupo(nombre: texto) -> lista[Nodo]
externa func puntos(cuantos: entero)
externa func falla() -> entero
externa evento empieza()
externa evento se_actualiza(delta: decimal)
externa evento toca(otro: Nodo)
externa evento pulsa(accion: texto)
`;

let pruebas = 0;
const fallos = [];
const comprobar = (nombre, condicion, detalle = '') => {
  pruebas++;
  if (!condicion) fallos.push(`${nombre}${detalle ? `: ${detalle}` : ''}`);
};
const compilar = (codigo) => compilador.compilar([['juego.rau', MOTOR + codigo]]);
const igual = (nombre, salio, esperado) => comprobar(nombre, salio === esperado, `\n  salió:    ${JSON.stringify(salio)}\n  esperado: ${JSON.stringify(esperado)}`);

/** Compila el juego y mueve el `escenario` con el motor de juguete. Devuelve lo que pasó, o `null` si no compila. */
async function jugar(nombre, codigo, escenario) {
  const r = compilar(codigo);
  if (!r.ok) {
    comprobar(`${nombre}: compila`, false, JSON.stringify(r.errores.map((e) => e.mensaje)));
    return null;
  }
  const salida = [];
  const nodos = [];
  const teclas = new Set();
  let tiempo = 0;
  let esperas = [];
  const opciones = {
    runtime: compilador.runtime,
    escribir: (t) => salida.push(t.replace(/\n$/, '')),
    esperar: (s) => new Promise((resolver) => esperas.push({ fin: tiempo + s, resolver })),
    anfitrion: (rau) => ({
      'Nodo.x': (n) => nodos[n].x,
      'Nodo.x=': (n, v) => { nodos[n].x = v; },
      'Nodo.nombre': (n) => rau.textoNuevo(nodos[n].nombre),
      'Nodo.nombre=': (n, t) => { nodos[n].nombre = rau.leerTexto(t); },
      'Nodo.es': (n, t) => (nodos[n].nombre === rau.leerTexto(t) ? 1 : 0),
      'Nodo.eliminar': (n) => { nodos[n].eliminado = true; salida.push(`eliminado ${nodos[n].nombre}`); },
      'Personaje.saltar#1': (n) => salida.push(`salta ${nodos[n].nombre}`),
      'Personaje.saltar#2': (n, f) => salida.push(`salta ${nodos[n].nombre} con ${f}`),
      se_pulsa: (t) => (teclas.has(rau.leerTexto(t)) ? 1 : 0),
      grupo: (t) => rau.listaDeManejadores(nodos.map((n, i) => [n, i]).filter(([n]) => n.grupo === rau.leerTexto(t)).map(([, i]) => i)),
      puntos: (k) => { salida.push(`puntos ${k}`); },
      falla: () => { rau.fallar('el anfitrión no puede'); return 0n; },
    }),
  };
  let rau = await cargar(r.modulo, { ...opciones, foto: true });
  /** Vuelve a cargar el juego desde una foto de su memoria (los nodos del motor siguen siendo los mismos). */
  const recargar = async (foto) => {
    rau = await cargar(r.modulo, { ...opciones, foto });
    return rau;
  };

  const informar = () => {
    const e = rau.error();
    if (e) {
      salida.push(`error: ${e.mensaje} [${e.inicio},${e.fin}]`);
      rau.limpiarError();
    }
  };

  /** Crea un nodo y, si se da, el objeto de su clase. */
  const crear = (nombre, clase = null, extra = {}) => {
    const n = { nombre, x: 0, clase, objeto: null, ...extra };
    nodos.push(n);
    if (clase) {
      n.objeto = rau.exports[`${clase}.crear`](nodos.length - 1);
      informar();
    }
    return nodos.length - 1;
  };

  /** Lanza un evento a todos los nodos con clase que lo escuchan (los textos se pasan como textos de Rau). */
  const evento = (nombre, ...args) => {
    for (const n of nodos) {
      if (!n.objeto || n.eliminado) continue;
      const clase = rau.juego.clases.find((c) => c.nombre === n.clase);
      for (const ev of clase.eventos) {
        if (ev.evento !== nombre) continue;
        if (ev.filtro !== null && String(args[0]) !== ev.filtro) continue;
        const valores = args.map((a) => (typeof a === 'string' ? rau.textoNuevo(a) : a));
        const r = rau.llamar(ev.exportacion, n.objeto, ...valores);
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
  await escenario({ crear, evento, avanzar, salida, get rau() { return rau; }, nodos, teclas, informar, HAY_JSPI, recargar });
  for (const n of nodos) if (n.objeto) rau.exports[`${n.clase}.soltar`](n.objeto);
  salida.push(`vivos ${rau.vivos()}`);
  return salida.join('\n') + '\n';
}

{
  const nombre = 'una clase con campos eventos y nombres sin prefijo';
  const r = await jugar(nombre, `clase Jugador extiende Personaje:
    exportar velocidad = 2.5
    monedas = 0
    nombre_corto: texto = "j"

    cuando empieza():
        imprimir("empieza", nombre, velocidad, monedas)

    cuando se_actualiza(delta):
        x += velocidad * delta
        si se_pulsa("saltar"):
            saltar()
            saltar(3)

    cuando toca(otro):
        si otro.es("moneda"):
            monedas += 1
            otro.eliminar()
            sumar(10)

    cuando pulsa("menu"):
        imprimir("menú")

    func sumar(k: entero):
        puntos(k * monedas)
        imprimir("total", monedas, yo.x)
`, async ({ crear, evento, avanzar, salida, rau, nodos, teclas, informar, recargar }) => {
    const j = crear('heroe', 'Jugador');
    crear('moneda');
    rau.exports['Jugador.poner.velocidad'](nodos[j].objeto, 4);
    evento('empieza');
    evento('se_actualiza', 0.5);
    teclas.add('saltar');
    evento('se_actualiza', 0.5);
    evento('toca', 1);
    evento('pulsa', 'otra');
    evento('pulsa', 'menu');
    salida.push(`x ${nodos[j].x} monedas ${rau.exports['Jugador.leer.monedas'](nodos[j].objeto)} corto ${rau.leerTexto(rau.exports['Jugador.leer.nombre_corto'](nodos[j].objeto))}`);
  });
  if (r !== null) igual(nombre, r, 'empieza heroe 4.0 0\nsalta heroe\nsalta heroe con 3\neliminado moneda\npuntos 10\ntotal 1 4.0\nmenú\nx 4 monedas 1 corto j\nvivos 0\n');
}

{
  const nombre = 'externas con textos listas y errores del anfitrion';
  const r = await jugar(nombre, `clase Contador extiende Nodo:
    cuando empieza():
        n = 0
        para e en grupo("enemigos"):
            n += 1
            e.x = e.x + 1
        imprimir("enemigos", n)
        nombre = nombre + "!"
        imprimir(nombre)
        imprimir(falla())
`, async ({ crear, evento, avanzar, salida, rau, nodos, teclas, informar, recargar }) => {
    crear('a', null, { grupo: 'enemigos' });
    crear('b', null, { grupo: 'enemigos' });
    const c = crear('contador', 'Contador');
    evento('empieza');
    salida.push(`x ${nodos[0].x} ${nodos[1].x} nombre ${nodos[c].nombre}`);
  });
  // El error del anfitrión lleva la posición de la llamada dentro del programa.
  const falla = new TextEncoder().encode((MOTOR + `clase Contador extiende Nodo:
    cuando empieza():
        n = 0
        para e en grupo("enemigos"):
            n += 1
            e.x = e.x + 1
        imprimir("enemigos", n)
        nombre = nombre + "!"
        imprimir(nombre)
        imprimir(falla())
`).split('imprimir(falla())')[0]).length + 'imprimir('.length;
  if (r !== null) igual(nombre, r, `enemigos 2\ncontador!\nerror: el anfitrión no puede [${falla},${falla + 7}]\nx 1 1 nombre contador!\nvivos 0\n`);
}

{
  const nombre = 'esperar dentro de eventos sin parar el juego';
  const r = await jugar(nombre, `clase Reloj extiende Nodo:
    vueltas = 0

    cuando empieza():
        imprimir("a", nombre)
        esperar(1)
        imprimir("b", nombre)
        pausa(2)
        imprimir("c", nombre)

    cuando se_actualiza(delta):
        vueltas += 1

    func pausa(s: decimal):
        esperar(s)
        imprimir("tras la pausa", vueltas)
`, async ({ crear, evento, avanzar, salida, rau, nodos, teclas, informar, recargar }) => {
    crear('uno', 'Reloj');
    evento('empieza');
    if (!HAY_JSPI) return;
    crear('dos', 'Reloj');
    nodos[1].objeto && rau.llamar('Reloj.cuando.empieza#1', nodos[1].objeto);
    for (let i = 0; i < 4; i++) { evento('se_actualiza', 1); await avanzar(1); }
  });
  if (r !== null && HAY_JSPI) igual(nombre, r, 'a uno\na dos\nb uno\nb dos\ntras la pausa 3\nc uno\ntras la pausa 3\nc dos\nvivos 0\n');
  if (r !== null && !HAY_JSPI) comprobar(`${nombre} (sin JSPI: solo el error)`, r.startsWith('a uno\nerror: `esperar` necesita JSPI'), JSON.stringify(r));
}

// Los errores de compilación propios de los juegos.
for (const [codigo, fragmento] of [
  ["clase A extiende Nodo:\n    cuando salta():\n        pasar\n", "el evento `salta` no existe"],
  ["clase A extiende Nodo:\n    cuando toca(a, b):\n        pasar\n", "da 1 dato, pero aquí se nombran 2"],
  ["clase A extiende Nodo:\n    exportar l = [1]\n", "solo se pueden exportar números, textos y booleanos"],
  ["clase A extiende Nodo:\n    cuando empieza():\n        yo = yo\n", "`yo` no se puede cambiar"],
  ["clase A extiende Texto:\n    x2 = 1\n", "no es un tipo del anfitrión"],
  ["clase A extiende Nodo:\n    cuando empieza():\n        imprimir(yo)\n", "objeto del anfitrión"],
  ["externa func se_pulsa(a: texto) -> booleano\n", "ya está declarada con 1 parámetro"],
  ["externa propiedad Cosa.x: decimal\n", "`Cosa` no es un tipo externo"],
  ["clase A extiende Nodo:\n    cuando empieza():\n        yo.volar()\n", "el tipo `Nodo` no tiene el método `volar`"],
  ["clase A extiende Nodo:\n    cuando empieza():\n        saltar()\n", "la función `saltar` no existe"],
  ["clase A extiende Nodo:\n    cuando empieza():\n        x = \"a\"\n", "tipos incompatibles"],
  ["clase A extiende Nodo:\n    v = 1\n\nfunc f():\n    x = A()\n", "se crea con el objeto del anfitrión al que se une"],
  ["cuando empieza():\n    pasar\n", "solo puede ir dentro de una clase"],
  ["func f():\n    x = se_pulsa(1)\n", "tipos incompatibles"],
  ["clase A extiende Nodo:\n    si 1 > 0:\n        pasar\n", "solo caben campos, `cuando`, `func` y `pasar`"],
]) {
  const r = compilar(codigo);
  comprobar(`el error «${fragmento}»`, !r.ok && r.errores.some((e) => e.mensaje.includes(fragmento)), JSON.stringify(r.errores.map((e) => e.mensaje)));
}
comprobar('una clase vacía compila', compilar('clase Vacia extiende Nodo:\n    pasar\n').ok);

// La descripción del juego (clases, campos, eventos y funciones) va dentro del módulo.
const textoDe = (modulo) => new TextDecoder('utf-8', { fatal: false }).decode(modulo ?? new Uint8Array());
{
  const r = compilar('clase A extiende Personaje:\n    exportar v = 1.5\n    cuando pulsa("x"):\n        esperar(1)\n');
  comprobar('la descripción del juego va en el módulo', textoDe(r.modulo).includes('{"nombre":"A","base":"Personaje","campos":[{"nombre":"v","tipo":"decimal","exportar":true}],"eventos":[{"evento":"pulsa","filtro":"x","exportacion":"A.cuando.pulsa#1","espera":true,"datos":["texto"]}],"funciones":[]}'), JSON.stringify(r.errores));
}

{
  const nombre = 'el anfitrion llama a las funciones de una clase por su nombre';
  const r = await jugar(nombre, `clase Enemigo extiende Nodo:
    vida = 100

    func recibir_dano(cantidad: entero, de: texto, quien: Nodo):
        vida -= cantidad
        imprimir(de, quien.nombre, vida)

    func sigue_vivo() -> booleano:
        devolver vida > 0

    func cuanta() -> decimal:
        devolver decimal(vida) / 2.0

    func etiqueta() -> texto:
        devolver "no se llama desde fuera: devuelve un texto"

    func lista(l: lista[entero]):
        imprimir(l)
`, async ({ crear, evento, avanzar, salida, rau, nodos, teclas, informar, recargar }) => {
    const e = crear('malo', 'Enemigo');
    const o = nodos[e].objeto, f = (n) => rau.exports[`Enemigo.func.${n}`];
    f('recibir_dano')(o, 30n, rau.textoNuevo('bala'), e);
    salida.push(`vivo ${f('sigue_vivo')(o)} mitad ${f('cuanta')(o)}`);
    f('recibir_dano')(o, 70n, rau.textoNuevo('bomba'), e);
    salida.push(`vivo ${f('sigue_vivo')(o)}`);
  });
  if (r !== null) igual(nombre, r, 'bala malo 70\nvivo 1 mitad 35\nbomba malo 0\nvivo 0\nvivos 0\n');
  comprobar(`${nombre}: la descripción`, textoDe(compilar(`clase Enemigo extiende Nodo:
    vida = 100

    func recibir_dano(cantidad: entero, de: texto, quien: Nodo):
        vida -= cantidad
        imprimir(de, quien.nombre, vida)

    func sigue_vivo() -> booleano:
        devolver vida > 0

    func cuanta() -> decimal:
        devolver decimal(vida) / 2.0

    func etiqueta() -> texto:
        devolver "no se llama desde fuera: devuelve un texto"

    func lista(l: lista[entero]):
        imprimir(l)
`).modulo).includes('"funciones":[{"nombre":"recibir_dano","exportacion":"Enemigo.func.recibir_dano","params":["entero","texto","Nodo"],"retorno":"nada","espera":false},{"nombre":"sigue_vivo","exportacion":"Enemigo.func.sigue_vivo","params":[],"retorno":"booleano","espera":false},{"nombre":"cuanta","exportacion":"Enemigo.func.cuanta","params":[],"retorno":"decimal","espera":false}]'));
}

{
  const nombre = 'las globales de un juego se inician al cargarlo';
  const r = await jugar(nombre, `global record = 10
global nombres: lista[texto] = ["nadie"]
global titulo = "Partida " + texto(record)

clase Marcador extiende Nodo:
    mejor = record * 2

    cuando empieza():
        agregar(nombres, nombre)
        record += 1
        imprimir(titulo, record, mejor, nombres)
`, async ({ crear, evento, avanzar, salida, rau, nodos, teclas, informar, recargar }) => {
    crear('uno', 'Marcador');
    crear('dos', 'Marcador');
    evento('empieza');
  });
  if (r !== null) comprobar(nombre, r.startsWith("Partida 10 11 20 ['nadie', 'uno']\nPartida 10 12 20 ['nadie', 'uno', 'dos']\n"), JSON.stringify(r));
}

{
  const nombre = 'una foto de la memoria guarda y restaura el juego';
  const r = await jugar(nombre, `global total = 0

clase Contador extiende Nodo:
    cuenta = 0
    media = 0.5
    nombres: lista[texto] = []
    por_nombre: diccionario[texto, entero] = {}

    cuando pulsa(accion):
        cuenta += 1
        total += 10
        media = media * 2.0
        agregar(nombres, accion + texto(cuenta))
        por_nombre[accion] = cuenta

    cuando empieza():
        imprimir(cuenta, total, media, nombres, por_nombre)
`, async ({ crear, evento, avanzar, salida, rau, nodos, teclas, informar, recargar }) => {
    crear('a', 'Contador');
    evento('pulsa', 'uno');
    evento('pulsa', 'dos');
    const foto = rau.foto();
    evento('pulsa', 'tres');
    evento('empieza');
    rau.restaurar(foto);
    evento('empieza');
    evento('pulsa', 'cuatro');
    evento('empieza');
    const otro = await recargar(foto);
    evento('empieza');
    evento('pulsa', 'cinco');
    evento('empieza');
    salida.push(`foto de ${foto.length > 1000 && foto.length < 100000 ? 'un tamaño razonable' : foto.length + ' bytes'}`);
    for (const mala of [new Uint8Array(40), foto.map((b, i) => (i === 25 ? b ^ 1 : b))]) {
    try { otro.restaurar(mala); } catch (e) { salida.push(e.message); }
    }
  });
  if (r !== null) igual(nombre, r, [
    "3 30 4.0 ['uno1', 'dos2', 'tres3'] {'uno': 1, 'dos': 2, 'tres': 3}",
    "2 20 2.0 ['uno1', 'dos2'] {'uno': 1, 'dos': 2}",
    "3 30 4.0 ['uno1', 'dos2', 'cuatro3'] {'uno': 1, 'dos': 2, 'cuatro': 3}",
    "2 20 2.0 ['uno1', 'dos2'] {'uno': 1, 'dos': 2}",
    "3 30 4.0 ['uno1', 'dos2', 'cinco3'] {'uno': 1, 'dos': 2, 'cinco': 3}",
    'foto de un tamaño razonable',
    'esto no es una foto de memoria de Rau',
    'la foto es de otro programa o de otro runtime',
    'vivos 0',
    '',
  ].join('\n'));
}

if (fallos.length > 0) {
  for (const f of fallos) console.error(`✘ ${f}`);
  console.error(`${fallos.length} de ${pruebas} comprobaciones de juegos fallaron`);
  process.exit(1);
}
console.log(`✔ ${pruebas} comprobaciones de juegos${HAY_JSPI ? '' : ' (sin JSPI: `esperar` solo da su error)'}`);
