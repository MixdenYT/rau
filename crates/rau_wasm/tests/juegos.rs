//! Clases de script, externas y `esperar` (docs/JUEGOS.md), con el motor de juguete `motor_pruebas.mjs` en Node.
//! Si no hay Node, las pruebas que lo necesitan no hacen nada. `RAU_NODE` elige el ejecutable de Node; las pruebas
//! de `esperar` necesitan JSPI (Node 25 o posterior) y sin él solo comprueban el error.

use std::process::Command;

/// La API de juguete que da `motor_pruebas.mjs`.
const MOTOR: &str = "\
externa tipo Nodo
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
";

fn node() -> Option<String> {
    let n = std::env::var("RAU_NODE").unwrap_or_else(|_| "node".into());
    Command::new(&n).arg("--version").output().ok().filter(|o| o.status.success()).map(|_| n)
}

fn compilar(src: &str) -> Result<Vec<u8>, String> {
    let ast = rau_sintaxis::analizar(src).map_err(|d| d.mensaje)?;
    let hir = rau_semantica::comprobar(&ast).map_err(|e| e.into_iter().map(|d| d.mensaje).collect::<Vec<_>>().join("\n"))?;
    rau_wasm::compilar(&hir)
}

/// Compila `MOTOR` + `src` y ejecuta el `escenario` (cuerpo de una función de JavaScript). Devuelve lo que pasó.
fn jugar(src: &str, escenario: &str) -> Option<String> {
    let node = node()?;
    let modulo = compilar(&format!("{MOTOR}{src}")).unwrap_or_else(|e| panic!("no compila:\n{e}"));
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("rau_juegos_{}_{n}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("juego.wasm"), modulo).unwrap();
    std::fs::write(d.join("escenario.mjs"), format!("export default async ({{ crear, evento, avanzar, salida, rau, nodos, teclas, informar, HAY_JSPI, recargar }}) => {{\n{escenario}\n}};\n")).unwrap();
    let motor = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/motor_pruebas.mjs");
    let out = Command::new(node).arg(motor).arg(d.join("juego.wasm")).arg(d.join("escenario.mjs")).output().unwrap();
    let _ = std::fs::remove_dir_all(&d);
    assert!(out.status.success(), "el motor falló:\n{}", String::from_utf8_lossy(&out.stderr));
    Some(String::from_utf8(out.stdout).unwrap())
}

fn error_de(src: &str, fragmento: &str) {
    let e = compilar(&format!("{MOTOR}{src}")).expect_err("se esperaba un error de compilación");
    assert!(e.contains(fragmento), "el error `{e}` no contiene `{fragmento}`");
}

#[test]
fn una_clase_con_campos_eventos_y_nombres_sin_prefijo() {
    let src = "\
clase Jugador extiende Personaje:
    exportar velocidad = 2.5
    monedas = 0
    nombre_corto: texto = \"j\"

    cuando empieza():
        imprimir(\"empieza\", nombre, velocidad, monedas)

    cuando se_actualiza(delta):
        x += velocidad * delta
        si se_pulsa(\"saltar\"):
            saltar()
            saltar(3)

    cuando toca(otro):
        si otro.es(\"moneda\"):
            monedas += 1
            otro.eliminar()
            sumar(10)

    cuando pulsa(\"menu\"):
        imprimir(\"menú\")

    func sumar(k: entero):
        puntos(k * monedas)
        imprimir(\"total\", monedas, yo.x)
";
    let escenario = "\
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
    ";
    let Some(r) = jugar(src, escenario) else { return };
    assert_eq!(r, "empieza heroe 4.0 0\nsalta heroe\nsalta heroe con 3\neliminado moneda\npuntos 10\ntotal 1 4.0\nmenú\nx 4 monedas 1 corto j\nvivos 0\n");
}

#[test]
fn externas_con_textos_listas_y_errores_del_anfitrion() {
    let src = "\
clase Contador extiende Nodo:
    cuando empieza():
        n = 0
        para e en grupo(\"enemigos\"):
            n += 1
            e.x = e.x + 1
        imprimir(\"enemigos\", n)
        nombre = nombre + \"!\"
        imprimir(nombre)
        imprimir(falla())
";
    let escenario = "\
        crear('a', null, { grupo: 'enemigos' });
        crear('b', null, { grupo: 'enemigos' });
        const c = crear('contador', 'Contador');
        evento('empieza');
        salida.push(`x ${nodos[0].x} ${nodos[1].x} nombre ${nodos[c].nombre}`);
    ";
    let Some(r) = jugar(src, escenario) else { return };
    let falla = format!("{MOTOR}{src}").rfind("falla()").unwrap();
    assert_eq!(r, format!("enemigos 2\ncontador!\nerror: el anfitrión no puede [{},{}]\nx 1 1 nombre contador!\nvivos 0\n", falla, falla + 7));
}

#[test]
fn esperar_dentro_de_eventos_sin_parar_el_juego() {
    let src = "\
clase Reloj extiende Nodo:
    vueltas = 0

    cuando empieza():
        imprimir(\"a\", nombre)
        esperar(1)
        imprimir(\"b\", nombre)
        pausa(2)
        imprimir(\"c\", nombre)

    cuando se_actualiza(delta):
        vueltas += 1

    func pausa(s: decimal):
        esperar(s)
        imprimir(\"tras la pausa\", vueltas)
";
    let escenario = "\
        crear('uno', 'Reloj');
        evento('empieza');
        if (!HAY_JSPI) return;
        crear('dos', 'Reloj');
        nodos[1].objeto && rau.llamar('Reloj.cuando.empieza#1', nodos[1].objeto);
        for (let i = 0; i < 4; i++) { evento('se_actualiza', 1); await avanzar(1); }
    ";
    let Some(r) = jugar(src, escenario) else { return };
    let jspi = Command::new(node().unwrap()).arg("-e").arg("process.exit(typeof WebAssembly.Suspending === 'function' ? 0 : 1)").status().unwrap().success();
    if jspi {
        assert_eq!(r, "a uno\na dos\nb uno\nb dos\ntras la pausa 3\nc uno\ntras la pausa 3\nc dos\nvivos 0\n");
    } else {
        assert!(r.starts_with("a uno\nerror: `esperar` necesita JSPI"), "{r}");
    }
}

#[test]
fn errores_de_compilacion_de_juegos() {
    error_de("clase A extiende Nodo:\n    cuando salta():\n        pasar\n", "el evento `salta` no existe");
    error_de("clase A extiende Nodo:\n    cuando toca(a, b):\n        pasar\n", "da 1 dato(s), pero aquí se nombran 2");
    error_de("clase A extiende Nodo:\n    exportar l = [1]\n", "solo se pueden exportar números, textos y booleanos");
    error_de("clase A extiende Nodo:\n    cuando empieza():\n        yo = yo\n", "`yo` no se puede cambiar");
    error_de("clase A extiende Texto:\n    x2 = 1\n", "no es un tipo del anfitrión");
    error_de("clase A extiende Nodo:\n    cuando empieza():\n        imprimir(yo)\n", "objeto del anfitrión");
    error_de("externa func se_pulsa(a: texto) -> booleano\n", "ya está declarada con 1 parámetro(s)");
    error_de("externa propiedad Cosa.x: decimal\n", "`Cosa` no es un tipo externo");
    error_de("clase A extiende Nodo:\n    cuando empieza():\n        yo.volar()\n", "el tipo `Nodo` no tiene el método `volar`");
    error_de("clase A extiende Nodo:\n    cuando empieza():\n        saltar()\n", "la función `saltar` no existe");
    error_de("clase A extiende Nodo:\n    cuando empieza():\n        x = \"a\"\n", "tipos incompatibles");
    error_de("clase A extiende Nodo:\n    v = 1\nx = A()\n", "se crea con el objeto del anfitrión al que se une");
    error_de("cuando empieza():\n    pasar\n", "solo puede ir dentro de una clase");
    error_de("x = se_pulsa(1)\n", "tipos incompatibles");
    error_de("clase A extiende Nodo:\n    si 1 > 0:\n        pasar\n", "solo caben campos, `cuando`, `func` y `pasar`");
    // Una clase vacía, como en Python.
    compilar(&format!("{MOTOR}clase Vacia extiende Nodo:\n    pasar\n")).unwrap();
}

#[test]
fn con_el_jit_las_externas_piden_webassembly() {
    let ast = rau_sintaxis::analizar(&format!("{MOTOR}imprimir(se_pulsa(\"a\"))\n")).unwrap();
    let hir = rau_semantica::comprobar(&ast).unwrap();
    let e = rau_interprete::ejecutar(&hir, &mut Vec::new()).expect_err("el JIT no tiene anfitrión");
    assert!(e.0.contains("rau wasm"), "{}", e.0);
}

#[test]
fn la_descripcion_del_juego_va_en_el_modulo() {
    let m = compilar(&format!("{MOTOR}clase A extiende Personaje:\n    exportar v = 1.5\n    cuando pulsa(\"x\"):\n        esperar(1)\n")).unwrap();
    let texto = String::from_utf8_lossy(&m);
    assert!(texto.contains(r#"{"nombre":"A","base":"Personaje","campos":[{"nombre":"v","tipo":"decimal","exportar":true}],"eventos":[{"evento":"pulsa","filtro":"x","exportacion":"A.cuando.pulsa#1","espera":true,"datos":["texto"]}],"funciones":[]}"#), "{texto}");
}

#[test]
fn el_anfitrion_llama_a_las_funciones_de_una_clase_por_su_nombre() {
    let src = "\
clase Enemigo extiende Nodo:
    vida = 100

    func recibir_dano(cantidad: entero, de: texto, quien: Nodo):
        vida -= cantidad
        imprimir(de, quien.nombre, vida)

    func sigue_vivo() -> booleano:
        devolver vida > 0

    func cuanta() -> decimal:
        devolver decimal(vida) / 2.0

    func etiqueta() -> texto:
        devolver \"no se llama desde fuera: devuelve un texto\"

    func lista(l: lista[entero]):
        imprimir(l)
";
    let m = compilar(&format!("{MOTOR}{src}")).unwrap();
    let texto = String::from_utf8_lossy(&m);
    assert!(texto.contains(r#""funciones":[{"nombre":"recibir_dano","exportacion":"Enemigo.func.recibir_dano","params":["entero","texto","Nodo"],"retorno":"nada","espera":false},{"nombre":"sigue_vivo","exportacion":"Enemigo.func.sigue_vivo","params":[],"retorno":"booleano","espera":false},{"nombre":"cuanta","exportacion":"Enemigo.func.cuanta","params":[],"retorno":"decimal","espera":false}]"#), "{texto}");
    let escenario = "\
        const e = crear('malo', 'Enemigo');
        const o = nodos[e].objeto, f = (n) => rau.exports[`Enemigo.func.${n}`];
        f('recibir_dano')(o, 30n, rau.textoNuevo('bala'), e);
        salida.push(`vivo ${f('sigue_vivo')(o)} mitad ${f('cuanta')(o)}`);
        f('recibir_dano')(o, 70n, rau.textoNuevo('bomba'), e);
        salida.push(`vivo ${f('sigue_vivo')(o)}`);
    ";
    let Some(r) = jugar(src, escenario) else { return };
    assert_eq!(r, "bala malo 70\nvivo 1 mitad 35\nbomba malo 0\nvivo 0\nvivos 0\n");
}

/// Las `global` de los scripts tienen su valor inicial desde que se carga el juego, sin que el anfitrión haga nada.
#[test]
fn las_globales_de_un_juego_se_inician_al_cargarlo() {
    let src = "\
global record = 10
global nombres: lista[texto] = [\"nadie\"]
global titulo = \"Partida \" + texto(record)

clase Marcador extiende Nodo:
    mejor = record * 2

    cuando empieza():
        agregar(nombres, nombre)
        record += 1
        imprimir(titulo, record, mejor, nombres)
";
    let escenario = "\
        crear('uno', 'Marcador');
        crear('dos', 'Marcador');
        evento('empieza');
    ";
    let Some(r) = jugar(src, escenario) else { return };
    assert!(r.starts_with("Partida 10 11 20 ['nadie', 'uno']\nPartida 10 12 20 ['nadie', 'uno', 'dos']\n"), "{r}");
}

/// La foto de la memoria: guarda el estado entero del juego (campos, listas, diccionarios y globales) y lo
/// restaura, en el mismo juego o en uno recién cargado que arranca de ella.
#[test]
fn una_foto_de_la_memoria_guarda_y_restaura_el_juego() {
    let src = "\
global total = 0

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
";
    let escenario = "\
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
    ";
    let Some(r) = jugar(src, escenario) else { return };
    assert_eq!(
        r,
        "3 30 4.0 ['uno1', 'dos2', 'tres3'] {'uno': 1, 'dos': 2, 'tres': 3}\n\
         2 20 2.0 ['uno1', 'dos2'] {'uno': 1, 'dos': 2}\n\
         3 30 4.0 ['uno1', 'dos2', 'cuatro3'] {'uno': 1, 'dos': 2, 'cuatro': 3}\n\
         2 20 2.0 ['uno1', 'dos2'] {'uno': 1, 'dos': 2}\n\
         3 30 4.0 ['uno1', 'dos2', 'cinco3'] {'uno': 1, 'dos': 2, 'cinco': 3}\n\
         foto de un tamaño razonable\n\
         esto no es una foto de memoria de Rau\n\
         la foto es de otro programa o de otro runtime\n\
         vivos 0\n"
    );
}
