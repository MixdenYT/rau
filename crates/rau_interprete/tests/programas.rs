//! Pruebas de extremo a extremo: código fuente → salida impresa.
//!
//! Cada programa que se ejecuta con el JIT se ejecuta también compilado a WebAssembly (con Node, si está
//! instalado; `RAU_SIN_WASM=1` lo desactiva) y las dos ejecuciones deben dar la misma salida, el mismo error en la
//! misma posición y ninguna fuga.

mod wasm {
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::OnceLock;

    /// La carpeta con el runtime, el cargador y un pequeño programa de Node que ejecuta un módulo y lo cuenta todo.
    fn carpeta() -> Option<&'static PathBuf> {
        static CARPETA: OnceLock<Option<PathBuf>> = OnceLock::new();
        CARPETA.get_or_init(|| {
            if std::env::var_os("RAU_SIN_WASM").is_some() || Command::new("node").arg("--version").output().is_err() {
                return None;
            }
            let d = std::env::temp_dir().join(format!("rau_wasm_pruebas_{}", std::process::id()));
            std::fs::create_dir_all(&d).ok()?;
            std::fs::write(d.join("rau_runtime.wasm"), rau_wasm::RUNTIME).ok()?;
            std::fs::write(d.join("rau.mjs"), rau_wasm::CARGADOR).ok()?;
            let correr = "import { ejecutar } from './rau.mjs';\n\
                import { readFileSync } from 'node:fs';\n\
                let salida = '';\n\
                const runtime = readFileSync(new URL('./rau_runtime.wasm', import.meta.url));\n\
                const r = await ejecutar(readFileSync(process.argv[2]), { runtime, escribir: (t) => { salida += t; } });\n\
                const e = r.error ?? { mensaje: '', inicio: '', fin: '' };\n\
                process.stdout.write([r.vivos, r.error ? 1 : 0, e.inicio ?? '', e.fin ?? '', e.mensaje, salida].join('\\0'));\n";
            std::fs::write(d.join("correr.mjs"), correr).ok()?;
            Some(d)
        }).as_ref()
    }

    /// Ejecuta `hir` compilado a WebAssembly y comprueba que hace lo mismo que el JIT.
    pub fn comparar(hir: &rau_semantica::hir::Programa, salida_jit: &[u8], r_jit: &Result<(), rau_interprete::ErrorEjecucion>) {
        // Con archivos, red o `esperar`, WebAssembly falla a propósito (no tiene sistema): no hay nada que comparar.
        let Some(d) = carpeta().filter(|_| rau_wasm::integradas_del_sistema(hir).is_empty()) else { return };
        let modulo = rau_wasm::compilar(hir).unwrap_or_else(|e| panic!("no se pudo compilar a WebAssembly: {e}"));
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let archivo = d.join(format!("p{}.wasm", N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::write(&archivo, &modulo).unwrap();
        let out = Command::new("node").arg("--stack-size=7800").arg(d.join("correr.mjs")).arg(&archivo).output().expect("node");
        let _ = std::fs::remove_file(&archivo);
        assert!(out.status.success(), "WebAssembly: node falló:\n{}", String::from_utf8_lossy(&out.stderr));
        let texto = String::from_utf8(out.stdout).unwrap();
        let partes: Vec<&str> = texto.splitn(6, '\0').collect();
        let [vivos, hay_error, inicio, fin, mensaje, salida] = partes[..] else { panic!("salida inesperada de node: {texto:?}") };
        assert_eq!(salida, String::from_utf8_lossy(salida_jit), "WebAssembly imprime otra cosa que el JIT");
        match r_jit {
            Ok(()) => {
                assert_eq!(hay_error, "0", "WebAssembly falla y el JIT no: {mensaje}");
                assert_eq!(vivos, "0", "WebAssembly dejó objetos sin liberar");
            }
            Err(e) => {
                assert_eq!(hay_error, "1", "el JIT falla ({}) y WebAssembly no", e.0);
                assert_eq!(mensaje, e.0, "WebAssembly da otro error que el JIT");
                let pos = (!inicio.is_empty()).then(|| inicio.parse::<usize>().unwrap()..fin.parse::<usize>().unwrap());
                assert_eq!(pos, e.1, "WebAssembly sitúa el error en otro sitio que el JIT ({})", e.0);
            }
        }
    }
}

fn correr_con(src: &str, con_jit: bool) -> Result<String, String> {
    let src = src.to_string();
    // Pila grande, como el ejecutable `rau`, para probar el límite de recursión.
    std::thread::Builder::new().stack_size(512 << 20).spawn(move || {
        let ast = rau_sintaxis::analizar(&src).map_err(|d| d.mensaje)?;
        let hir = rau_semantica::comprobar(&ast).map_err(|e| e.into_iter().map(|d| d.mensaje).collect::<Vec<_>>().join("\n"))?;
        let mut salida = Vec::new();
        if con_jit {
            let r = rau_interprete::ejecutar(&hir, &mut salida);
            if r.is_ok() {
                assert_eq!(rau_interprete::objetos_vivos(), 0, "el JIT dejó textos o listas sin liberar");
            }
            wasm::comparar(&hir, &salida, &r);
            r
        } else {
            rau_interprete::ejecutar_sin_jit(&hir, &mut salida)
        }.map_err(|e| e.0)?;
        Ok(String::from_utf8(salida).unwrap())
    }).unwrap().join().unwrap()
}

/// Ejecuta con JIT y sin JIT, y exige que ambos den exactamente el mismo resultado.
fn correr(src: &str) -> Result<String, String> {
    let (jit, interpretado) = (correr_con(src, true), correr_con(src, false));
    // Los mensajes pueden variar en el detalle (p. ej. el valor exacto): se comparan las 4 primeras palabras.
    let normalizar = |r: &Result<String, String>| r.clone().map_err(|e| e.split_whitespace().take(4).collect::<Vec<_>>().join(" "));
    assert_eq!(normalizar(&jit), normalizar(&interpretado), "el JIT y las closures dan resultados distintos");
    jit
}

fn ok(src: &str) -> String {
    correr(src).unwrap_or_else(|e| panic!("falló:\n{e}"))
}

fn error_contiene(src: &str, fragmento: &str) {
    let e = correr(src).expect_err("se esperaba un error");
    assert!(e.contains(fragmento), "el error `{e}` no contiene `{fragmento}`");
}

/// Una función del programa puede llamarse como una integrada: se usa la del programa (con un aviso), para que
/// añadir integradas no rompa programas. Las que son parte del lenguaje siguen reservadas.
#[test]
fn funciones_propias_con_nombre_de_integrada() {
    let src = "func largo(x: lista[entero]) -> entero:\n    devolver 42\n\nfunc abs(n: entero) -> entero:\n    devolver n * 2\n\nfunc claves() -> texto:\n    devolver \"mías\"\n\nimprimir(largo([1, 2, 3]), abs(-4), claves(), maximo(1, 2))\npara i en rango(largo([])):\n    imprimir(i)\n    romper\n";
    assert_eq!(ok_jit(src), "42 -8 mías 2\n0\n");
    let ast = rau_sintaxis::analizar(src).unwrap();
    let avisos: Vec<String> = rau_semantica::avisos(&ast).into_iter().map(|d| d.mensaje).collect();
    assert_eq!(avisos, ["`largo` también es una función integrada", "`abs` también es una función integrada", "`claves` también es una función integrada"]);
    assert!(rau_semantica::avisos(&rau_sintaxis::analizar("func f():\n    pasar\n").unwrap()).is_empty());
    for fija in rau_semantica::INTEGRADAS_FIJAS {
        error_jit(&format!("func {fija}(x: entero):\n    pasar\n"), "función integrada");
    }
    error_jit("estructura abs:\n    n: entero\n", "integrad");
}

/// `imprimir_error` no escribe en la salida normal (va a la de errores). No se compara con WebAssembly: allí, sin
/// salida de errores, sí va a la normal.
#[test]
fn imprimir_error_no_va_a_la_salida_normal() {
    let ast = rau_sintaxis::analizar("imprimir(\"a\")\nimprimir_error(\"esto es un aviso de la prueba {1 + 1}\")\nimprimir(\"b\")\n").unwrap();
    let hir = rau_semantica::comprobar(&ast).map_err(|e| e[0].mensaje.clone()).unwrap();
    let mut salida = Vec::new();
    rau_interprete::ejecutar(&hir, &mut salida).map_err(|e| e.0).unwrap();
    assert_eq!(String::from_utf8(salida).unwrap(), "a\nb\n");
    error_jit("imprimir_error(1)\n", "tipos incompatibles");
    error_jit("imprimir_error(\"a\", \"b\")\n", "espera 1 argumento");
}

/// El recolector de ciclos: los datos que se apuntan en círculo se liberan (con `liberar_ciclos()`, solos al crear
/// muchos y al terminar), lo que sigue en uso no se toca, y no queda nada vivo al acabar. Igual con el JIT y en WebAssembly.
#[test]
fn los_ciclos_se_liberan() {
    let src = include_str!("../../../ejemplos/ciclos.rau");
    let esperado = "nada que liberar: 0\nsala 0 → sala 1 · ramas: 2\nliberados: 153\notra vez: 0\nsala 0 → sala 2\n30000 puertas; quedaban menos de 200000 objetos: verdadero\nliberados: 2 · puertas de la casa: 2\n";
    assert_eq!(ok_jit(src), esperado);
    // Ciclos solo de objetos, a través de un diccionario y de una enumeración con datos; y basura que cuelga de un ciclo.
    let src = "estructura Par:\n    nombre: texto\n    otro: lista[Par]\n    notas: diccionario[texto, Par]\n    etiquetas: lista[texto]\nenumeracion Arbol:\n    hoja\n    nodo(hijos: lista[Arbol], nombre: texto)\nfunc lio(n: entero):\n    a = Par(\"a{n}\", [], {}, [\"x{n}\", \"y\"])\n    b = Par(\"b{n}\", [a], {}, [])\n    agregar(a.otro, b)\n    a.notas[\"yo\"] = a\n    b.notas[\"el\"] = a\n    hijos: lista[Arbol] = [Arbol.hoja]\n    t = Arbol.nodo(hijos, \"raíz {n}\")\n    agregar(hijos, t)\npara i en rango(3):\n    lio(i)\nimprimir(liberar_ciclos())\nlio(9)\nvivo = Par(\"vivo\", [], {}, [\"z\"])\nagregar(vivo.otro, vivo)\nimprimir(liberar_ciclos(), vivo.otro[0].otro[0].nombre, vivo.etiquetas)\n";
    let salida = ok_jit(src);
    assert!(salida.ends_with(" vivo ['z']\n"), "{salida}");
    let cuentas: Vec<i64> = salida.split_whitespace().filter_map(|p| p.parse().ok()).collect();
    assert_eq!(cuentas[0], cuentas[1] * 3, "{salida}");
    assert!(cuentas[1] >= 8, "{salida}");
    error_jit("liberar_ciclos(1)\n", "espera 0 argumentos");
    error_jit("x: texto = liberar_ciclos()\n", "tipos incompatibles");
}

#[test]
fn recursion_fibonacci() {
    let src = "func fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\nimprimir(fib(20))\n";
    assert_eq!(ok(src), "6765\n");
}

#[test]
fn funciones_se_pueden_usar_antes_de_definirse() {
    assert_eq!(ok("imprimir(doble(4))\nfunc doble(x: entero) -> entero:\n    devolver x * 2\n"), "8\n");
}

#[test]
fn aritmetica_con_semantica_de_python() {
    assert_eq!(ok("imprimir(7 / 2, 7 // 2, -7 // 2, -7 % 3, 7 % -3, 2 + 0.5)\n"), "3.5 3 -4 2 -2 2.5\n");
}

#[test]
fn sino_si_y_bucles() {
    let src = "\
total = 0
para i en rango(10):
    si i == 3:
        continuar
    sino si i == 7:
        romper
    total += i
imprimir(total)
n = 0
mientras verdadero:
    n += 1
    si n >= 5:
        romper
imprimir(n)
";
    assert_eq!(ok(src), "18\n5\n");
}

#[test]
fn textos_y_conversiones() {
    let src = "a = \"año \" + texto(2026)\nimprimir(a, entero(\" 42 \") + 1, decimal(\"1.5\"), entero(3.9), texto(verdadero))\n";
    assert_eq!(ok(src), "año 2026 43 1.5 3 verdadero\n");
}

#[test]
fn promocion_entero_a_decimal() {
    assert_eq!(ok("x: decimal = 3\nx += 1\nimprimir(x)\n"), "4.0\n");
}

#[test]
fn error_tipos_texto_mas_entero() {
    error_contiene("imprimir(\"a\" + 1)\n", "no se puede usar `+` entre texto y entero");
}

#[test]
fn error_variable_cambia_de_tipo() {
    error_contiene("x = 1\nx = \"hola\"\n", "tipos incompatibles");
}

#[test]
fn error_variable_no_definida() {
    error_contiene("imprimir(z)\n", "la variable `z` no está definida");
}

#[test]
fn error_falta_devolver() {
    error_contiene("func f(x: entero) -> entero:\n    si x > 0:\n        devolver 1\n", "puede terminar sin devolver");
}

#[test]
fn error_condicion_no_booleana() {
    error_contiene("si 1:\n    pasar\n", "la condición debe ser booleano");
}

#[test]
fn error_sangria_inesperada() {
    error_contiene("x = 1\n    y = 2\n", "sangría inesperada");
}

#[test]
fn error_division_entre_cero_en_ejecucion() {
    error_contiene("a = 0\nimprimir(10 // a)\n", "división entre cero");
}

#[test]
fn error_desbordamiento_detectado() {
    error_contiene("x = 9223372036854775807\nx += 1\n", "desbordamiento");
}

#[test]
fn numeros_en_el_jit() {
    let src = "\
func f(n: entero, x: decimal, b: booleano) -> decimal:
    total = 0.0
    para i en rango(n):
        si i % 2 == 0 y b:
            total += x * i
        sino si no b o i == 3:
            total -= 1
        sino:
            continuar
    devolver total + decimal(n // 3) + decimal(-7 % 3) + decimal(entero(2.9))

func g(a: entero, c: entero) -> entero:
    mientras a > c:
        a -= c
        si a == 1:
            romper
    devolver a * -1

imprimir(f(10, 0.5, verdadero), f(5, 1.0, falso), g(17, 5), g(10, 3))
imprimir(7 // -2, 7 % -2, -7 // 2, 2.5 // 1.0, -2.5 % 2.0)
";
    assert_eq!(ok(src), "16.0 0.0 -2 -1\n-4 -1 -4 2.0 1.5\n");
}

#[test]
fn errores_en_el_jit() {
    error_contiene("func d(a: entero, b: entero) -> entero:\n    devolver a // b\nimprimir(d(1, 0))\n", "división entre cero");
    error_contiene("func s(a: entero) -> entero:\n    devolver a * a\nimprimir(s(4000000000))\n", "desbordamiento");
    error_contiene("func r(n: entero) -> entero:\n    devolver r(n + 1)\nimprimir(r(0))\n", "demasiada recursión");
    error_contiene("func c(x: decimal) -> entero:\n    devolver entero(x / 0.0000000000000000000001)\nimprimir(c(1.0))\n", "convertir");
}

#[test]
fn textos_en_el_jit() {
    let src = "\
func saludo(nombre: texto, veces: entero) -> texto:
    s = \"\"
    para i en rango(veces):
        s = s + nombre
        si i < veces - 1:
            s += \"-\"
    devolver \"¡\" + s + \"!\"

func mayor(a: texto, b: texto) -> texto:
    si a > b:
        devolver a
    devolver b

x = saludo(\"rau\", 3)
imprimir(x, mayor(\"pera\", \"manzana\"), x == \"¡rau-rau-rau!\", texto(2.5) + texto(falso))
z = x
x = \"otro\"
imprimir(z, x, entero(\"42\") + 1, decimal(\" 1.5 \"))
saludo(\"descartado\", 2)
";
    assert_eq!(ok(src), "¡rau-rau-rau! pera verdadero 2.5falso\n¡rau-rau-rau! otro 43 1.5\n");
}

#[test]
fn error_texto_a_entero_en_el_jit() {
    error_contiene("func f(s: texto) -> entero:\n    devolver entero(s)\nimprimir(f(\"hola\"))\n", "no se puede convertir el texto \"hola\"");
}

#[test]
fn ejemplos_del_repositorio_compilan() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ejemplos");
    for entrada in std::fs::read_dir(dir).unwrap() {
        let ruta = entrada.unwrap().path();
        let nombre = ruta.file_name().unwrap().to_string_lossy().to_string();
        if nombre == "errores.rau" || ruta.extension().is_none_or(|e| e != "rau") {
            continue;
        }
        let src = std::fs::read_to_string(&ruta).unwrap();
        let leer = |k: &str| std::fs::read_to_string(std::path::Path::new(dir).join(k)).ok().map(|t| (k.to_string(), t));
        let (_, ast) = rau_sintaxis::modulos::cargar(&nombre, &nombre, src, &leer);
        let ast = ast.unwrap_or_else(|d| panic!("{nombre}: {}", d.mensaje));
        assert!(rau_semantica::comprobar(&ast).is_ok(), "{nombre} tiene errores de tipos");
    }
}

/// Los errores de ejecución del JIT señalan el trozo de código que falló.
#[test]
fn errores_de_ejecucion_tienen_posicion() {
    let casos = [
        ("a = 0\nimprimir(10 // a)\n", "10 // a"),
        ("x = 9223372036854775807\nx += 1\n", "x += 1"),
        ("s = \"hola\"\nimprimir(entero(s))\n", "entero(s)"),
        ("x = -9223372036854775807 - 1\nimprimir(-x)\n", "-x"),
        ("func r(n: entero) -> entero:\n    devolver r(n + 1)\nimprimir(r(0))\n", "r"),
    ];
    for (src, esperado) in casos {
        let ast = rau_sintaxis::analizar(src).unwrap();
        let hir = rau_semantica::comprobar(&ast).unwrap();
        let rau_interprete::ErrorEjecucion(msg, pos) = rau_interprete::ejecutar(&hir, &mut Vec::new()).unwrap_err();
        let pos = pos.unwrap_or_else(|| panic!("`{msg}` no tiene posición"));
        assert_eq!(&src[pos.clone()], esperado, "posición equivocada para `{msg}`");
    }
}

#[test]
fn interpolacion_de_texto() {
    let src = "\
nombre = \"Lucía\"
edad = 25
func doble(x: entero) -> entero:
    devolver x * 2
imprimir(\"Hola {nombre}, tienes {edad} años\")
imprimir(\"{edad}{edad}|{ doble(edad) + 1 }|{edad >= 18}|{edad / 2}\")
imprimir(\"{{llaves}} {\"{nombre}\"} '{nombre}'\")
imprimir('{nombre}')
s = \"\"
para i en rango(3):
    s += \"[{i}]\"
imprimir(s)
";
    assert_eq!(ok(src), "Hola Lucía, tienes 25 años\n2525|51|verdadero|12.5\n{llaves} Lucía 'Lucía'\nLucía\n[0][1][2]\n");
}

#[test]
fn entero_y_decimal_solo_convierten_numeros_textos_y_booleanos() {
    // Antes `entero(lista)` daba la dirección de la lista, y `decimal(estructura)` tiraba el compilador.
    error_contiene("x = entero([1])\n", "`entero` no puede convertir un valor de tipo lista[entero]");
    error_contiene("estructura P:\n    x: entero\n\nd = decimal(P(1))\n", "`decimal` no puede convertir un valor de tipo P");
    error_contiene("x = entero({\"a\": 1})\n", "no puede convertir");
    error_contiene("enumeracion Color:\n    rojo\n    verde\n\nd = decimal(Color.verde)\n", "`decimal` no puede convertir un valor de tipo Color");
    assert_eq!(correr("enumeracion Color:\n    rojo\n    verde\n\nimprimir(entero(Color.verde), entero(verdadero), decimal(falso), entero(\"7\"), decimal(2))\n"), Ok("1 1 0.0 7 2.0\n".to_string()));
}

#[test]
fn un_metodo_recibe_el_objeto() {
    // Antes un `crear()` sin parámetros tiraba el compilador, y un método sin `este` recibía el objeto como si
    // fuera su primer parámetro, fuera del tipo que fuera.
    error_contiene("estructura P:\n    x: entero\n\n    func crear():\n        pasar\n\np = P()\n", "el método `P.crear` debe recibir el objeto");
    error_contiene("estructura P:\n    x: entero\n\n    func doble(n: entero) -> entero:\n        devolver n * 2\n\np = P(1)\nimprimir(p.doble())\n", "el método `P.doble` debe recibir el objeto");
    assert_eq!(correr_con("estructura P:\n    x: entero\n\n    func doble(yo: P) -> entero:\n        devolver yo.x * 2\n\nimprimir(P(4).doble())\n", true), Ok("8\n".to_string()));
}

#[test]
fn una_lista_vacia_toma_el_tipo_del_contenedor_al_guardarla() {
    assert_eq!(correr_con("d: diccionario[texto, lista[entero]] = {}\nd[\"a\"] = []\nagregar(d[\"a\"], 1)\nxs = [[1]]\nxs[0] = []\nimprimir(d, xs)\n", true), Ok("{'a': [1]} [[]]\n".to_string()));
}

#[test]
fn errores_de_interpolacion() {
    error_contiene("imprimir(\"a {}\")\n", "expresión vacía");
    error_contiene("imprimir(\"a {1 2}\")\n", "se esperaba `}`");
    error_contiene("imprimir(\"a {\")\n", "falta cerrar la llave");
    error_contiene("imprimir(\"a }\")\n", "sin pareja");
    error_contiene("imprimir(\"a {z}\")\n", "la variable `z` no está definida");
    error_contiene("imprimir(\"{imprimir(1)}\")\n", "no acepta `nada`");
}

#[test]
fn decimales_se_imprimen_como_en_python() {
    assert_eq!(ok("imprimir(1e21, 1.5e-7, 0.0001, 0.00001, 123456789012345.0, 1e16, -0.0, 2.5e3, 1 / 3)\n"),
        "1e+21 1.5e-07 0.0001 1e-05 123456789012345.0 1e+16 -0.0 2500.0 0.3333333333333333\n");
    assert_eq!(ok("x = 1e308\nimprimir(x * 10, -x * 10)\n"), "inf -inf\n");
}

#[test]
fn conversion_de_decimal_a_entero_en_los_limites() {
    assert_eq!(ok("imprimir(entero(9.2e18), entero(-9223372036854775808.0), entero(-2.9), entero(2.9))\n"),
        "9200000000000000000 -9223372036854775808 -2 2\n");
    error_contiene("imprimir(entero(9223372036854775808.0))\n", "convertir");
    error_contiene("imprimir(entero(-9.3e18))\n", "convertir");
    error_contiene("x = 1e308\nimprimir(entero(x * 10 - x * 10))\n", "convertir");
}

#[test]
fn textos_compartidos_no_se_modifican_y_no_hay_fugas() {
    let src = "\
s = \"a\"
t = s
t = t + \"b\"
imprimir(s, t)
u = s + s
u += u
imprimir(u)
func eco(x: texto) -> texto:
    devolver x
w = eco(s)
w += \"z\"
imprimir(s, w)
func buscar(n: entero) -> texto:
    acumulado = \"\"
    para i en rango(n):
        parcial = \"p{i}\"
        si i == 1:
            continuar
        si i == 3:
            devolver acumulado + parcial
        acumulado += parcial
    devolver acumulado
imprimir(buscar(10), buscar(2))
k = 0
mientras verdadero:
    marca = \"vuelta {k}\"
    k += 1
    si k == 2:
        continuar
    si k > 3:
        romper
    imprimir(marca)
imprimir(\"b\" < \"a\" y \"x\" == \"x\", \"{s}{s}\" == \"aa\")
";
    assert_eq!(ok(src), "a ab\naaaa\na az\np0p2p3 p0\nvuelta 0\nvuelta 2\nfalso verdadero\n");
}

// ---------- Listas (solo las ejecuta el JIT: el motor de referencia no las soporta) ----------

fn ok_jit(src: &str) -> String {
    correr_con(src, true).unwrap_or_else(|e| panic!("falló:\n{e}"))
}

fn error_jit(src: &str, fragmento: &str) {
    let e = correr_con(src, true).expect_err("se esperaba un error");
    assert!(e.contains(fragmento), "el error `{e}` no contiene `{fragmento}`");
}

#[test]
fn listas_basicas() {
    let src = "\
a = [3, 1, 4, 1, 5]
imprimir(a, largo(a), a[0], a[-1], a[-5])
a[1] = 10
a[2] += 100
a[3] *= 7
agregar(a, 9)
imprimir(a)
total = 0
para n en a:
    total += n
imprimir(\"total: {total}\")
d = [1, 2.5, 3]
imprimir(d, d[0] * 2)
t = [\"ana\", \"o'b\"]
agregar(t, \"eva\")
t[0] = t[0] + \"!\"
imprimir(t, \"{t[1]} {largo(t)}\")
v: lista[entero] = []
agregar(v, 7)
imprimir(v, [verdadero, falso], texto([1, 2]), largo(v))
";
    assert_eq!(ok_jit(src), "[3, 1, 4, 1, 5] 5 3 5 3\n[3, 10, 104, 7, 5, 9]\ntotal: 138\n[1.0, 2.5, 3.0] 2.0\n['ana!', 'o\\'b', 'eva'] o'b 3\n[7] [verdadero, falso] [1, 2] 1\n");
}

#[test]
fn listas_son_referencias_compartidas() {
    let src = "\
a = [1, 2]
b = a
agregar(b, 3)
b[0] = 99
imprimir(a, b)
func tocar(xs: lista[entero]):
    xs[0] = -1
    agregar(xs, 4)
tocar(a)
imprimir(a)
func nueva(n: entero) -> lista[entero]:
    r: lista[entero] = []
    para i en rango(n):
        agregar(r, i * i)
    devolver r
imprimir(nueva(5), largo(nueva(3)), nueva(4)[2])
";
    assert_eq!(ok_jit(src), "[99, 2, 3] [99, 2, 3]\n[-1, 2, 3, 4]\n[0, 1, 4, 9, 16] 3 4\n");
}

#[test]
fn listas_sin_fugas_en_todos_los_caminos() {
    // `ok_jit` ya exige que no quede ni un texto ni una lista vivos al terminar.
    let src = "\
func buscar(xs: lista[texto], objetivo: texto) -> entero:
    para i en rango(largo(xs)):
        si xs[i] == objetivo:
            devolver i
    devolver -1
func primera_larga(xs: lista[texto]) -> texto:
    para x en xs:
        si x == \"c\":
            devolver x + \"!\"
    devolver \"\"
palabras = [\"a\", \"b\", \"c\", \"d\"]
imprimir(buscar(palabras, \"c\"), buscar(palabras, \"z\"), primera_larga(palabras))
acum: lista[texto] = []
para i en rango(1000):
    agregar(acum, \"n{i}\")
    si i == 3:
        continuar
    si i > 500:
        romper
imprimir(largo(acum), acum[500])
grupo = [[1][0], [2, 3][1]]
copia = palabras
copia = [\"x\"]
copia[0] = copia[0] + copia[0]
para p en palabras:
    para q en copia:
        pasar
imprimir(grupo, copia, palabras)
vacia: lista[entero] = []
imprimir(vacia, largo(vacia))
";
    assert_eq!(ok_jit(src), "2 -1 c!\n502 n500\n[1, 3] ['xx'] ['a', 'b', 'c', 'd']\n[] 0\n");
}

#[test]
fn listas_crecen_mientras_se_recorren_y_son_grandes() {
    let src = "\
a = [1, 2, 3]
para x en a:
    si x < 3:
        agregar(a, x + 10)
imprimir(a)
b: lista[entero] = []
para i en rango(200000):
    agregar(b, i)
s = 0
para x en b:
    s += x
imprimir(s, largo(b), b[199999])
";
    assert_eq!(ok_jit(src), "[1, 2, 3, 11, 12]\n19999900000 200000 199999\n");
}

#[test]
fn errores_de_listas_en_ejecucion() {
    error_jit("a = [1, 2, 3]\nimprimir(a[3])\n", "índice 3 fuera de rango: la lista tiene 3");
    error_jit("a = [1, 2, 3]\nimprimir(a[-4])\n", "índice -4 fuera de rango");
    error_jit("a = [1, 2, 3]\na[5] = 1\n", "índice 5 fuera de rango");
    error_jit("a = [1]\na[2] += 1\n", "índice 2 fuera de rango");
    error_jit("a = [9223372036854775807]\na[0] += 1\n", "desbordamiento");
    error_jit("a = [1]\na[0] //= 0\n", "");
    error_jit("si falso:\n    xs = [1]\nagregar(xs, 1)\n", "no se ha creado todavía");
}

#[test]
fn errores_de_listas_al_comprobar() {
    error_jit("a = []\n", "no se puede saber el tipo de una lista vacía");
    error_jit("a = [1, \"x\"]\n", "tipos incompatibles");
    error_jit("a = [1.5]\nb = a[0]\nb = \"x\"\n", "tipos incompatibles");
    error_jit("a = [Nada]\n", "no está definida");
    error_jit("a = [1]\nimprimir(a[\"0\"])\n", "el índice de una lista debe ser entero");
    error_jit("x = 5\nimprimir(x[0])\n", "no se puede indexar un valor de tipo entero");
    error_jit("a = [1]\nagregar(a, \"x\")\n", "tipos incompatibles");
    error_jit("agregar(5, 1)\n", "necesita una lista");
    error_jit("a = [1]\na = [\"x\"]\n", "tipos incompatibles");
    error_jit("a: lista[entero] = [1.5]\n", "tipos incompatibles");
    assert_eq!(ok_jit("a: lista[lista[entero]] = []\nimprimir(a)\n"), "[]\n");
    error_jit("a: lista[nada] = []\n", "tipo desconocido");
    error_jit("imprimir(largo(5))\n", "solo funciona con textos, listas y diccionarios");
    error_jit("para x en 5:\n    pasar\n", "solo funciona con `rango(...)`, una lista o un diccionario");
    error_jit("f(1) = 2\n", "no se puede asignar a esta expresión");
}

#[test]
fn listas_con_posicion_en_el_error() {
    let src = "a = [1, 2]\nimprimir(a[7])\n";
    let ast = rau_sintaxis::analizar(src).unwrap();
    let hir = rau_semantica::comprobar(&ast).unwrap();
    let rau_interprete::ErrorEjecucion(_, pos) = rau_interprete::ejecutar(&hir, &mut Vec::new()).unwrap_err();
    assert_eq!(&src[pos.unwrap()], "a[7]");
}

// ---------- Estructuras (también solo en el JIT) ----------

#[test]
fn estructuras_basicas() {
    let src = "\
estructura Persona:
    nombre: texto
    edad: entero
    altura: decimal
    activa: booleano
    notas: lista[entero]

p = Persona(\"Ana\", 30, 1.7, verdadero, [7, 9])
imprimir(p)
imprimir(p.nombre, p.edad, p.altura, p.activa, p.notas)
p.edad += 1
p.nombre = p.nombre + \"!\"
p.notas[0] = 10
agregar(p.notas, 5)
p.activa = falso
imprimir(\"{p}\")
imprimir(\"{p.nombre} tiene {p.edad}\")
";
    assert_eq!(ok_jit(src), "Persona(nombre='Ana', edad=30, altura=1.7, activa=verdadero, notas=[7, 9])\nAna 30 1.7 verdadero [7, 9]\nPersona(nombre='Ana!', edad=31, altura=1.7, activa=falso, notas=[10, 9, 5])\nAna! tiene 31\n");
}

#[test]
fn estructuras_metodos_y_referencias_compartidas() {
    let src = "\
estructura Contador:
    n: entero

    func subir(este, k: entero):
        este.n += k

    func doble(este) -> entero:
        devolver este.n * 2

    func nuevo_con(este, k: entero) -> Contador:
        devolver Contador(este.n + k)

func sumar(c: Contador) -> entero:
    c.subir(1)
    devolver c.n

a = Contador(1)
b = a
b.subir(10)
imprimir(a.n, b.n, a.doble(), sumar(a), a.n)
c = a.nuevo_con(100)
imprimir(c.n, a.n, c.nuevo_con(1).doble())
b = Contador(0)
imprimir(a.n, b.n)
";
    assert_eq!(ok_jit(src), "11 11 22 12 12\n112 12 226\n12 0\n");
}

#[test]
fn estructuras_anidadas_y_listas_de_estructuras() {
    let src = "\
estructura Punto:
    c: entero
    f: entero
estructura Caja:
    sup: Punto
    inf: Punto
    etiquetas: lista[texto]

cj = Caja(Punto(0, 0), Punto(5, 5), [\"a\"])
cj.inf.c = 9
cj.sup = Punto(1, 1)
cj.sup.f += 4
agregar(cj.etiquetas, \"b\")
imprimir(cj)
ps = [Punto(1, 2), Punto(3, 4)]
agregar(ps, Punto(5, 6))
ps[0].c = 100
ps[1] = Punto(7, 8)
total = 0
para p en ps:
    total += p.c + p.f
imprimir(ps, largo(ps), total, ps[-1].f)
";
    assert_eq!(ok_jit(src), "Caja(sup=Punto(c=1, f=5), inf=Punto(c=9, f=5), etiquetas=['a', 'b'])\n[Punto(c=100, f=2), Punto(c=7, f=8), Punto(c=5, f=6)] 3 128 6\n");
}

#[test]
fn estructuras_sin_fugas_en_todos_los_caminos() {
    // `ok_jit` exige que no quede nada vivo al terminar.
    let src = "\
estructura Nodo:
    valor: texto
    hijos: lista[entero]
estructura Par:
    a: Nodo
    b: Nodo

func crear(i: entero) -> Nodo:
    devolver Nodo(\"n{i}\", [i])
func elegir(p: Par, primero: booleano) -> Nodo:
    si primero:
        devolver p.a
    devolver p.b
func buscar(xs: lista[Nodo], v: texto) -> entero:
    para i en rango(largo(xs)):
        si xs[i].valor == v:
            devolver i
    devolver -1

acum: lista[Nodo] = []
para i en rango(200):
    agregar(acum, crear(i))
    si i == 3:
        continuar
    si i > 150:
        romper
p = Par(crear(1), crear(2))
x = elegir(p, verdadero)
x = elegir(p, falso)
p.a = crear(7)
p = Par(crear(8), crear(9))
crear(5)
imprimir(crear(6).valor, buscar(acum, \"n40\"), buscar(acum, \"zz\"), x.valor, largo(acum))
acum[0] = crear(99)
acum[1].valor = \"cambiado\"
copia = acum
copia = [crear(0)]
imprimir(acum[0].valor, acum[1].valor, copia[0].hijos)
";
    assert_eq!(ok_jit(src), "n6 40 -1 n2 152\nn99 cambiado [0]\n");
}

#[test]
fn estructuras_variable_sin_valor() {
    let src = "\
estructura P:
    x: entero
si falso:
    p = P(1)
imprimir(p.x)
";
    // Declarar la variable en una rama que no se ejecuta es un error en tiempo de comprobación o de ejecución.
    let e = correr_con(src, true).expect_err("se esperaba un error");
    assert!(e.contains("no se ha creado todavía") || e.contains("todavía no tiene valor"), "{e}");
}

#[test]
fn estructuras_errores_al_comprobar() {
    let base = "estructura P:\n    x: entero\n    n: texto\n\n    func m(este, k: entero) -> entero:\n        devolver este.x + k\n\n";
    let con = |resto: &str| format!("{base}{resto}");
    error_jit(&con("p = P(1)\n"), "tiene 2 campos");
    error_jit(&con("p = P(1, 2)\n"), "tipos incompatibles");
    error_jit(&con("p = P(1, \"a\")\nimprimir(p.z)\n"), "no tiene el campo `z`");
    error_jit(&con("p = P(1, \"a\")\np.z = 3\n"), "no tiene el campo `z`");
    error_jit(&con("p = P(1, \"a\")\np.x = \"hola\"\n"), "tipos incompatibles");
    error_jit(&con("p = P(1, \"a\")\np.q(1)\n"), "no tiene el método `q`");
    error_jit(&con("p = P(1, \"a\")\np.m()\n"), "espera 1 argumento, pero recibe 0");
    error_jit(&con("p = P(1, \"a\")\np.m(\"x\")\n"), "tipos incompatibles");
    error_jit(&con("p = P(1, \"a\")\np = 5\n"), "tipos incompatibles");
    error_jit(&con("p = P(1, \"a\")\nimprimir(p < p)\n"), "no se puede usar `<`");
    error_jit(&con("x = 5\nimprimir(x.z)\n"), "solo las estructuras tienen campos");
    error_jit(&con("x = 5\nx.m()\n"), "solo las estructuras tienen métodos");
    error_jit(&con("q: Q = P(1, \"a\")\n"), "tipo desconocido");
    error_jit("estructura A:\n    x: entero\nestructura A:\n    z: entero\n", "ya está definida");
    error_jit("estructura A:\n    x: entero\n    x: entero\n", "repetido");
    error_jit("estructura A:\n    b: B\n", "tipo desconocido");
    error_jit("estructura A:\n    x: entero\nfunc A() -> entero:\n    devolver 1\n", "ya es el nombre de una estructura");
    error_jit("estructura A:\n    a: A\n", "contiene");
}

#[test]
fn estructuras_con_posicion_en_el_error() {
    let src = "estructura P:\n    x: entero\nsi falso:\n    p = P(1)\nimprimir(1)\nimprimir(p.x)\n";
    let ast = rau_sintaxis::analizar(src).unwrap();
    let hir = rau_semantica::comprobar(&ast).unwrap();
    let rau_interprete::ErrorEjecucion(_, pos) = rau_interprete::ejecutar(&hir, &mut Vec::new()).unwrap_err();
    assert_eq!(&src[pos.unwrap()], "p.x");
}

#[test]
fn estructuras_metodos_sobre_temporales_campos_y_elementos() {
    let src = "\
estructura P:
    x: entero
    xs: lista[entero]

    func mover(este, d: entero) -> P:
        este.x += d
        devolver este
    func lista(este) -> lista[entero]:
        devolver este.xs
    func suma(este) -> entero:
        t = este.x
        para v en este.xs:
            t += v
        devolver t
estructura Q:
    p: P
    ps: lista[P]

func cuenta(n: entero) -> entero:
    si n == 0:
        devolver P(0, [1]).suma()
    devolver cuenta(n - 1) + P(n, [n]).mover(1).suma()

imprimir(P(1, [2, 3]).suma(), P(1, []).mover(5).x, P(4, [1]).lista()[0])
q = Q(P(1, [1]), [P(2, [2]), P(3, [3])])
q.p.mover(10).mover(1)
q.ps[1].mover(100)
agregar(q.ps[0].xs, 9)
agregar(q.p.lista(), 8)
imprimir(q.p.x, q.ps[1].x, q.ps[0].xs, q.p.xs, texto(q.p) + \"!\")
imprimir(cuenta(50))
";
    assert_eq!(ok_jit(src), "6 6 1\n12 103 [2, 9] [1, 8] P(x=12, xs=[1, 8])!\n2601\n");
}

// ---------- Enumeraciones y `segun` (solo en el JIT) ----------

#[test]
fn enumeraciones_basicas() {
    let src = "\
enumeracion Color:
    rojo
    verde
    azul
estructura Luz:
    color: Color
    n: entero
func otro(c: Color) -> Color:
    si c == Color.rojo:
        devolver Color.azul
    devolver Color.rojo
c = Color.verde
imprimir(c, c == Color.verde, c != Color.verde, otro(c), otro(Color.rojo), texto(c) + \"!\")
l = Luz(Color.azul, 1)
l.color = otro(l.color)
imprimir(l, \"{l.color} {c}\")
d = c
d = Color.azul
imprimir(c, d, c == d)
";
    assert_eq!(ok_jit(src), "Color.verde verdadero falso Color.rojo Color.azul Color.verde!\nLuz(color=Color.rojo, n=1) Color.rojo Color.verde\nColor.verde Color.azul falso\n");
}

#[test]
fn segun_con_enteros_textos_y_booleanos() {
    let src = "\
func nombre(n: entero) -> texto:
    segun n:
        caso 1:
            devolver \"uno\"
        caso 2, 3:
            devolver \"dos o tres\"
        sino:
            devolver \"otro\"
func saludo(s: texto) -> entero:
    segun s + \"!\":
        caso \"hola!\":
            devolver 1
        caso \"adios!\", \"chao!\":
            devolver 2
    devolver 0
total = 0
para i en rango(6):
    segun i:
        caso 1:
            continuar
        caso 4:
            romper
        sino:
            total += i
    segun i % 2 == 0:
        caso verdadero:
            total += 100
        caso falso:
            total += 1000
imprimir(nombre(1), nombre(3), nombre(9), saludo(\"hola\"), saludo(\"chao\"), saludo(\"x\"), total)
";
    // i=0: +0 +100; i=1: continuar (no suma el segundo segun); i=2: +2 +100; i=3: +3 +1000; i=4: romper.
    assert_eq!(ok_jit(src), "uno dos o tres otro 1 2 0 1205\n");
}

#[test]
fn segun_exhaustivo_cuenta_como_devolver_y_no_pierde_memoria() {
    let src = "\
enumeracion Estado:
    a
    b
    c
estructura Obj:
    e: Estado
    nombre: texto
func letra(e: Estado) -> texto:
    segun e:
        caso Estado.a:
            devolver \"A\"
        caso Estado.b, Estado.c:
            devolver \"BC\"
func descripcion(ob: Obj) -> texto:
    segun ob.nombre + \"-\" + letra(ob.e):
        caso \"x-A\":
            devolver \"primero\"
        sino:
            devolver ob.nombre
os = [Obj(Estado.a, \"x\"), Obj(Estado.b, \"y\"), Obj(Estado.c, \"x\")]
para ob en os:
    imprimir(descripcion(ob), letra(ob.e))
";
    assert_eq!(ok_jit(src), "primero A\ny BC\nx BC\n");
}

#[test]
fn enumeraciones_errores_al_comprobar() {
    let base = "enumeracion C:\n    a\n    b\nenumeracion D:\n    a\n";
    let con = |resto: &str| format!("{base}{resto}");
    error_jit(&con("c = C.z\n"), "no tiene la variante `z`");
    error_jit(&con("c = C\n"), "no está definida");
    error_jit(&con("c = C.a\nimprimir(c < C.b)\n"), "no se puede usar `<`");
    error_jit(&con("imprimir(C.a == D.a)\n"), "no se puede usar `==`");
    error_jit(&con("imprimir(C.a == 0)\n"), "no se puede usar `==`");
    error_jit(&con("c = C.a\nc = D.a\n"), "tipos incompatibles");
    error_jit(&con("c = C.a\nsegun c:\n    caso C.a:\n        pasar\n"), "no cubre todas las variantes");
    error_jit(&con("c = C.a\nsegun c:\n    caso C.a:\n        pasar\n    caso C.b, C.a:\n        pasar\n"), "ya tiene un caso");
    error_jit(&con("c = C.a\nsegun c:\n    caso 1:\n        pasar\n    sino:\n        pasar\n"), "no se puede usar `==`");
    error_jit(&con("segun 1:\n    caso \"a\":\n        pasar\n"), "no se puede usar `==`");
    error_jit(&con("func f(c: C) -> entero:\n    segun c:\n        caso C.a:\n            devolver 1\n"), "no cubre todas");
    error_jit(&con("func f(n: entero) -> entero:\n    segun n:\n        caso 1:\n            devolver 1\n"), "puede terminar sin devolver");
    error_jit(&con("func f(n: entero) -> entero:\n    segun n:\n        caso 1:\n            devolver 1\n        caso 2:\n            pasar\n        sino:\n            devolver 3\n"), "puede terminar sin devolver");
    error_jit("enumeracion C:\n    a\nenumeracion C:\n    b\n", "ya está definida");
    error_jit("enumeracion C:\n    a\n    a\n", "está repetida");
    error_jit("enumeracion C:\n    a\nestructura C:\n    x: entero\n", "ya es el nombre de una enumeración");
    error_jit("enumeracion C:\n    a\nfunc C() -> entero:\n    devolver 1\n", "ya es el nombre");
    assert_eq!(ok_jit("enumeracion C:\n    a\nx: lista[C] = []\nagregar(x, C.a)\nimprimir(x)\n"), "[C.a]\n");
    error_jit("enumeracion texto:\n    a\n", "nombre integrado");
}

#[test]
fn enumeraciones_errores_de_sintaxis() {
    error_jit("enumeracion C:\n    pasar\n", "nombre de una variante");
    error_jit("enumeracion C:\nx = 1\n", "variantes");
    error_jit("enumeracion C:\n    a b\n", "final de la línea");
    error_jit("x = 1\nsegun x:\n    pasar\n", "solo caben `caso` y `sino`");
    error_jit("x = 1\nsegun x:\n    sino:\n        pasar\n    caso 1:\n        pasar\n", "después de `sino`");
    error_jit("x = 1\nsegun x:\n    sino:\n        pasar\n", "al menos un `caso`");
    error_jit("x = 1\nsegun x\n    caso 1:\n        pasar\n", "`:`");
}

#[test]
fn una_variable_puede_tapar_el_nombre_de_una_enumeracion() {
    let src = "enumeracion C:\n    a\nestructura P:\n    a: entero\nC = P(5)\nimprimir(C.a)\n";
    assert_eq!(ok_jit(src), "5\n");
}

// ---------- Módulos (`importar`) ----------

/// Carga un programa de varios archivos en memoria (el primero es el principal) y lo ejecuta con el JIT.
/// Devuelve la salida, o el error con el nombre del archivo donde ocurrió.
fn correr_modulos(archivos: &[(&str, &str)]) -> Result<String, String> {
    let leer = |k: &str| archivos.iter().find(|(c, _)| *c == k).map(|(c, t)| (c.to_string(), t.to_string()));
    let (clave, texto) = archivos[0];
    let (fuentes, ast) = rau_sintaxis::modulos::cargar(clave, clave, texto.to_string(), &leer);
    let donde = |d: &rau_sintaxis::Diagnostico| {
        let (f, r) = fuentes.localizar(&d.span).expect("el error debe caer en algún archivo");
        format!("{}: {} [{}]", f.nombre, d.mensaje, &f.texto[r])
    };
    let ast = ast.map_err(|d| donde(&d))?;
    let hir = rau_semantica::comprobar(&ast).map_err(|e| e.iter().map(&donde).collect::<Vec<_>>().join("\n"))?;
    let mut salida = Vec::new();
    rau_interprete::ejecutar(&hir, &mut salida).map_err(|e| {
        let d = rau_sintaxis::Diagnostico::new(e.0, e.1.expect("el error debe tener posición"), "");
        donde(&d)
    })?;
    assert_eq!(rau_interprete::objetos_vivos(), 0, "el JIT dejó textos o listas sin liberar");
    Ok(String::from_utf8(salida).unwrap())
}

#[test]
fn segun_cuenta_las_variantes_escritas_con_su_modulo() {
    // Antes `caso colores.Color.rojo:` no contaba como cubierta y el `segun` daba «no cubre todas las variantes».
    let r = correr_modulos(&[
        ("main.rau", "importar colores\nc = colores.Color.verde\nsegun c:\n    caso colores.Color.rojo:\n        imprimir(\"r\")\n    caso colores.Color.verde:\n        imprimir(\"v\")\n"),
        ("colores.rau", "enumeracion Color:\n    rojo\n    verde\n"),
    ]);
    assert_eq!(r, Ok("v\n".to_string()));
}

#[test]
fn importar_junta_funciones_estructuras_y_enumeraciones() {
    let r = correr_modulos(&[
        ("main.rau", "importar formas\nimportar util.mates\nc = Cuadrado(3)\nimprimir(c.area(), doble(4), tam(c), Tam.grande)\n"),
        ("formas.rau", "importar util.mates\nestructura Cuadrado:\n    lado: entero\n    func area(este) -> entero:\n        devolver doble(este.lado) * este.lado\nenumeracion Tam:\n    chico\n    grande\nfunc tam(c: Cuadrado) -> Tam:\n    si c.area() > 10:\n        devolver Tam.grande\n    devolver Tam.chico\n"),
        ("util/mates.rau", "func doble(n: entero) -> entero:\n    devolver n * 2\n"),
    ]);
    assert_eq!(r.unwrap(), "18 8 Tam.grande Tam.grande\n");
}

#[test]
fn importar_admite_ciclos_y_repeticiones() {
    let r = correr_modulos(&[
        ("main.rau", "importar a\nimportar b\nimportar a\nimprimir(fa(3))\n"),
        ("a.rau", "importar b\nfunc fa(n: entero) -> entero:\n    si n == 0:\n        devolver 0\n    devolver 1 + fb(n - 1)\n"),
        ("b.rau", "importar a\nimportar main\nfunc fb(n: entero) -> entero:\n    si n == 0:\n        devolver 0\n    devolver 1 + fa(n - 1)\n"),
    ]);
    assert_eq!(r.unwrap(), "3\n");
}

#[test]
fn importar_errores_indican_el_archivo_correcto() {
    let main = "importar m\nimprimir(f(1))\n";
    let e = correr_modulos(&[("main.rau", main), ("m.rau", "func f(n: entero) -> entero:\n    devolver n + \"x\"\n")]).unwrap_err();
    assert!(e.starts_with("m.rau: no se puede usar `+` entre entero y texto") && e.ends_with("[n + \"x\"]"), "{e}");
    let e = correr_modulos(&[("main.rau", main), ("m.rau", "func f(n: entero) -> entero:\n    devolver n // 0\n")]).unwrap_err();
    assert!(e.starts_with("m.rau: división entre cero") && e.ends_with("[n // 0]"), "{e}");
    // Un error del principal, con módulos antes en el mapa de posiciones.
    let e = correr_modulos(&[("main.rau", "importar m\nimprimir(f(\"a\"))\n"), ("m.rau", "func f(n: entero) -> entero:\n    devolver n\n")]).unwrap_err();
    assert!(e.starts_with("main.rau: tipos incompatibles") && e.ends_with("[\"a\"]"), "{e}");
    // Un error de sintaxis en un módulo.
    let e = correr_modulos(&[("main.rau", main), ("m.rau", "func f(n entero):\n    pasar\n")]).unwrap_err();
    assert!(e.starts_with("m.rau: "), "{e}");
}

#[test]
fn importar_errores_de_carga() {
    let e = correr_modulos(&[("main.rau", "importar a.b\n")]).unwrap_err();
    assert!(e.starts_with("main.rau: no se encontró el módulo `a.b`") && e.ends_with("[importar a.b]"), "{e}");
    let e = correr_modulos(&[("main.rau", "importar m\n"), ("m.rau", "x = 1\n")]).unwrap_err();
    assert!(e.starts_with("m.rau: un módulo solo puede tener"), "{e}");
    let e = correr_modulos(&[("main.rau", "importar m\nfunc f() -> entero:\n    devolver 2\n"), ("m.rau", "func f() -> entero:\n    devolver 1\n")]).unwrap_err();
    assert!(e.starts_with("main.rau: la función `f` ya está definida"), "{e}");
    error_jit("func f():\n    importar m\n", "solo puede ir en el nivel superior");
    error_jit("importar 5\n", "nombre del módulo");
    error_jit("importar a.\n", "nombre del módulo");
}

// ---------- Constantes ----------

#[test]
fn constantes_en_todo_el_programa() {
    let src = "\
const ANCHO = 4
const ALTO = 3
const AREA = ANCHO * ALTO + 1
const PI: decimal = 3
const NOMBRE = \"Rau\"
const SALUDO = \"Hola, {NOMBRE} {AREA}\"
const SI = verdadero
const NEG = -ANCHO
func f(n: entero) -> entero:
    devolver n * AREA
func g() -> texto:
    segun SI:
        caso verdadero:
            devolver SALUDO + \"!\"
        sino:
            devolver \"\"
imprimir(AREA, f(2), PI, SALUDO, g(), NEG, no SI)
total = 0
para i en rango(ANCHO):
    total += i * ALTO
imprimir(total, NOMBRE + NOMBRE)
";
    assert_eq!(ok(src), "13 26 3.0 Hola, Rau 13 Hola, Rau 13! -4 falso\n18 RauRau\n");
}

#[test]
fn constantes_de_enumeracion_y_de_modulos() {
    let r = correr_modulos(&[
        ("main.rau", "importar config\nimprimir(MAXIMO, MODO, doble())\n"),
        ("config.rau", "enumeracion M:\n    a\n    b\nconst MAXIMO = 10\nconst MODO = M.b\nfunc doble() -> entero:\n    devolver MAXIMO * 2\n"),
    ]);
    assert_eq!(r.unwrap(), "10 M.b 20\n");
}

#[test]
fn constantes_errores() {
    error_contiene("const A = 1\nA = 2\n", "es una constante y no se puede cambiar");
    error_contiene("const A = 1\nA += 2\n", "es una constante y no se puede cambiar");
    error_contiene("const A = 1\nfunc f():\n    A = 2\nf()\n", "es una constante y no se puede cambiar");
    error_contiene("func f() -> entero:\n    devolver 1\nconst A = f()\n", "no puede depender de esto");
    error_contiene("x = 1\nconst A = x\n", "no puede depender de esto");
    error_contiene("const A = [1]\n", "no puede depender de esto");
    error_contiene("const A = B\nconst B = 1\n", "no puede depender de esto");
    error_contiene("const A = 1\nconst A = 2\n", "ya está definido");
    error_contiene("const A: texto = 1\n", "tipos incompatibles");
    error_contiene("const A: Nada = 1\n", "tipo desconocido");
    error_contiene("const A = 1\nfunc A() -> entero:\n    devolver 1\n", "ya es el nombre");
    error_contiene("const imprimir = 1\n", "nombre integrado");
    error_contiene("const A\n", "le falta su valor");
    error_contiene("func f():\n    const X = 1\n", "solo puede ir en el nivel superior");
    error_contiene("const A = 1 + \"x\"\n", "no se puede usar `+`");
}

// ---------- Biblioteca estándar: matemáticas y entrada ----------

#[test]
fn matematicas() {
    let src = "\
imprimir(abs(-5), abs(-2.5), abs(3), raiz(16), raiz(2), potencia(2, 10), potencia(2.0, -1), potencia(2, 0.5), potencia(0, 0))
imprimir(minimo(3, 7), maximo(3, 7), minimo(1, 2.5), maximo(1, 2.5), minimo(-0.0, 0.0), maximo(2.0, 2))
imprimir(piso(2.7), techo(2.1), redondear(2.5), redondear(3.5), redondear(-2.5), piso(-2.1), techo(-2.9), piso(5), redondear(7))
imprimir(PI, E, PI * 2, raiz(PI * PI))
x = 10
imprimir(raiz(x) * raiz(x) > 9.99, potencia(x, 3) + 1, abs(x - 20), maximo(x, abs(-x * 2)))
";
    assert_eq!(ok(src), "5 2.5 3 4.0 1.4142135623730951 1024 0.5 1.4142135623730951 1\n3 7 1.0 2.5 -0.0 2.0\n2 3 2 4 -2 -3 -2 5 7\n3.141592653589793 2.718281828459045 6.283185307179586 3.141592653589793\nverdadero 1001 10 20\n");
}

#[test]
fn trigonometria() {
    // La de fdlibm (crate `libm`) en el JIT y en las closures; la misma, portada a Rau, en el runtime de WebAssembly.
    let src = "\
imprimir(sen(0), cos(0), tan(0), sen(PI / 6), cos(PI / 3), sen(PI / 2), cos(PI), tan(PI / 4))
imprimir(sen(1e10), cos(1e10), tan(1e10), sen(1e300), cos(-1e300), tan(-1e300))
imprimir(sen(-0.5), cos(-2), tan(-3), sen(-0.0), cos(1e-30), tan(1e22))
imprimir(asen(1), acos(-1), atan(1), asen(0.5), acos(0.5), atan(-1e20), asen(2), acos(-0.75), atan(0.6))
imprimir(atan2(1, 1), atan2(1, -1), atan2(-1, -1), atan2(-1, 1), atan2(0, 1), atan2(0.0, -1), atan2(-0.0, -1), atan2(0, 0), atan2(1, 0), atan2(-1, 0))
x = 0.0
s = 0.0
para i en rango(1000):
    s += sen(x) * cos(x) - tan(x / 4.0) + atan2(x, 1.0 - x)
    x += 0.37
imprimir(s)

func seno(grados: decimal) -> decimal:
    devolver sen(grados * PI / 180.0)

imprimir(seno(30))
";
    assert_eq!(
        ok(src),
        "0.0 1.0 0.0 0.49999999999999994 0.5000000000000001 1.0 -1.0 0.9999999999999999\n\
         -0.4875060250875107 0.873119622676856 -0.5583496378112418 -0.8178819121159085 -0.5753861119575491 -1.4214488238747245\n\
         -0.479425538604203 -0.4161468365471424 0.1425465430742778 -0.0 1.0 -1.628778225606899\n\
         1.5707963267948966 3.141592653589793 0.7853981633974483 0.5235987755982989 1.0471975511965979 -1.5707963267948966 nan 2.4188584057763776 0.5404195002705842\n\
         0.7853981633974483 2.356194490192345 -2.356194490192345 -0.7853981633974483 0.0 3.141592653589793 -3.141592653589793 0.0 1.5707963267948966 -1.5707963267948966\n\
         3544.669346927149\n0.49999999999999994\n"
    );
    error_contiene("imprimir(atan2(1))\n", "espera 2 argumentos, pero recibe 1");
    error_contiene("imprimir(sen(\"x\"))\n", "solo funciona con números");
}

#[test]
fn matematicas_errores() {
    error_contiene("imprimir(raiz(-1))\n", "no existe la raíz cuadrada real de -1.0");
    error_contiene("imprimir(potencia(2, -1))\n", "exponente que no sea negativo");
    error_contiene("imprimir(potencia(2, 64))\n", "desbordamiento");
    error_contiene("imprimir(potencia(10, 1000000000000))\n", "desbordamiento");
    error_contiene("imprimir(potencia(-8.0, 0.5))\n", "no es un número real");
    error_contiene("imprimir(potencia(0.0, -1.0))\n", "división entre cero");
    error_contiene("imprimir(abs(-9223372036854775807 - 1))\n", "desbordamiento");
    error_contiene("imprimir(piso(1e30))\n", "no se puede convertir");
    error_contiene("imprimir(redondear(0.0 / 0.0))\n", "división entre cero");
    error_contiene("imprimir(abs(\"x\"))\n", "solo funciona con números");
    error_contiene("imprimir(raiz(1, 2))\n", "espera 1 argumento, pero recibe 2");
    error_contiene("imprimir(minimo(1))\n", "`minimo` espera 2 números o una lista de números");
    error_contiene("imprimir(minimo(1, 2, 3))\n", "espera 2 argumentos, pero recibe 3");
    error_contiene("imprimir(potencia(2))\n", "espera 2 argumentos, pero recibe 1");
}

#[test]
fn las_constantes_estandar_se_pueden_redefinir() {
    assert_eq!(ok("const PI = 3\nimprimir(PI, E > 2.7)\n"), "3 verdadero\n");
}

/// Ejecuta con la entrada dada (en los dos motores) y devuelve la salida.
fn correr_con_entrada(src: &str, entrada: &str) -> String {
    let ast = rau_sintaxis::analizar(src).unwrap();
    let hir = rau_semantica::comprobar(&ast).unwrap();
    let (mut jit, mut closures) = (Vec::new(), Vec::new());
    rau_interprete::ejecutar_con(&hir, &mut jit, &mut entrada.as_bytes()).unwrap();
    rau_interprete::ejecutar_sin_jit_con(&hir, &mut closures, &mut entrada.as_bytes()).unwrap();
    assert_eq!(rau_interprete::objetos_vivos(), 0);
    assert_eq!(jit, closures, "el JIT y las closures dan resultados distintos");
    String::from_utf8(jit).unwrap()
}

#[test]
fn leer_de_la_entrada() {
    let src = "\
nombre = leer(\"Nombre: \")
edad = entero(leer())
imprimir(\"Hola {nombre}, tendrás {edad + 1}\")
sobra = leer()
imprimir(\"[{sobra}]\", largo_de(leer()))
func largo_de(t: texto) -> entero:
    devolver 7
resto = leer(\"fin\")
";
    assert_eq!(correr_con_entrada(src, "Ana\r\n41\nlinea\n"), "Nombre: Hola Ana, tendrás 42\n[linea] 7\nfin");
    // Al acabarse la entrada, `leer` devuelve un texto vacío.
    assert_eq!(correr_con_entrada("a = leer()\nb = leer()\nimprimir(\"[{a}][{b}]\")\n", "uno"), "[uno][]\n");
}

#[test]
fn leer_la_entrada_por_bytes() {
    // Hasta `n` bytes, tal cual (también medio carácter o un salto de línea); vacía cuando se acaba o si `n` no es positivo.
    let src = "a = leer_entrada(3)\nb = leer_entrada(0)\nlinea = leer()\nc = leer_entrada(100)\nimprimir(a, b, linea, c, leer_entrada(5), leer_entrada(-1))\n";
    // (Solo con el JIT: el motor de referencia no tiene listas.)
    let hir = rau_semantica::comprobar(&rau_sintaxis::analizar(src).unwrap()).unwrap();
    let mut salida = Vec::new();
    rau_interprete::ejecutar_con(&hir, &mut salida, &mut "añb\nc\r\n".as_bytes()).unwrap();
    assert_eq!(rau_interprete::objetos_vivos(), 0);
    assert_eq!(String::from_utf8(salida).unwrap(), "[97, 195, 177] [] b [99, 13, 10] [] []\n");
}

#[test]
fn leer_errores() {
    error_contiene("x = leer(5)\n", "debe ser un texto");
    error_contiene("x = leer(\"a\", \"b\")\n", "como máximo 1 argumento");
    // Convertir lo leído a número sin que lo sea falla con la posición de la conversión.
    let ast = rau_sintaxis::analizar("n = entero(leer())\n").unwrap();
    let hir = rau_semantica::comprobar(&ast).unwrap();
    let e = rau_interprete::ejecutar_con(&hir, &mut Vec::new(), &mut "hola\n".as_bytes()).unwrap_err();
    assert!(e.0.contains("no se puede convertir el texto \"hola\" a entero"), "{}", e.0);
}

// ---------- Biblioteca estándar: textos, archivos y listas ----------

#[test]
fn funciones_de_texto() {
    let src = "\
t = \"  Hola, Mundo  \"
imprimir(largo(t), largo(\"ñandú\"), largo(\"\"), \"[\" + recortar(t) + \"]\", mayusculas(t), minusculas(\"ÁÉ\"))
imprimir(contiene(t, \"Mundo\"), contiene(t, \"x\"), contiene(\"abc\", \"\"), reemplazar(\"a-b-c\", \"-\", \"+\"), reemplazar(\"aaa\", \"a\", \"\"))
total = 0
para i en rango(300):
    total += largo(mayusculas(\"x{i}\"))
imprimir(total)
";
    assert_eq!(ok(src), "15 5 0 [Hola, Mundo]   HOLA, MUNDO   áé\nverdadero falso verdadero a+b+c \n1090\n");
}

#[test]
fn dividir_unir_y_funciones_de_listas() {
    let src = "\
partes = dividir(\"uno,dos,,tres\", \",\")
imprimir(partes, largo(partes), unir(partes, \" | \"), unir([\"a\"], \"-\"), unir(dividir(\"\", \",\"), \",\"))
nums = [5, 3, 9, 1]
ordenar(nums)
imprimir(nums, contiene(nums, 9), contiene(nums, 4))
invertir(nums)
ultimo = sacar(nums)
imprimir(nums, ultimo)
dec = [2.5, -1.0, 2.25]
ordenar(dec)
palabras = [\"pera\", \"Manzana\", \"ñu\", \"banana\"]
ordenar(palabras)
bools = [verdadero, falso, verdadero]
ordenar(bools)
imprimir(dec, palabras, bools, contiene(palabras, \"ñu\" + \"\"), contiene(dec, 2.25), contiene(bools, falso))
p = sacar(palabras)
imprimir(p, palabras)
vacia: lista[entero] = []
ordenar(vacia)
invertir(vacia)
imprimir(vacia, contiene(vacia, 1))
";
    assert_eq!(
        ok_jit(src),
        "['uno', 'dos', '', 'tres'] 4 uno | dos |  | tres a \n[1, 3, 5, 9] verdadero falso\n[9, 5, 3] 1\n[-1.0, 2.25, 2.5] ['Manzana', 'banana', 'pera', 'ñu'] [falso, verdadero, verdadero] verdadero verdadero verdadero\nñu ['Manzana', 'banana', 'pera']\n[] falso\n"
    );
}

#[test]
fn empieza_con_termina_con_y_posicion() {
    let src = "\
imprimir(empieza_con(\"año nuevo\", \"añ\"), empieza_con(\"a\", \"ab\"), empieza_con(\"x\", \"\"), termina_con(\"año nuevo\", \"evo\"), termina_con(\"o\", \"año\"))
imprimir(posicion(\"año ñu\", \"ñu\"), posicion(\"abc\", \"z\"), posicion(\"abc\", \"\"), posicion(\"€😀x\", \"x\"))
imprimir(subtexto(\"hola\", 1, 3) + \"|\" + subtexto(\"año €😀\", 1, 5) + \"|\" + subtexto(\"año €😀\", 4, 99) + \"|\" + subtexto(\"hola\", 3, 1) + \"|\" + subtexto(\"hola\", -5, 4) + \"|\" + subtexto(\"hola\", 9, 12) + \"|\" + subtexto(\"\", 0, 2))
";
    let esperado = "verdadero falso verdadero verdadero falso\n4 -1 0 2\nol|ño €|€😀||hola||\n";
    assert_eq!(ok_jit(src), esperado);
    error_contiene("imprimir(empieza_con(\"a\", 1))\n", "tipos incompatibles");
    assert_eq!(ok_jit("imprimir(repetir(\"añ\", 3) + \"|\" + repetir(\"x\", 0) + \"|\" + repetir(\"x\", -2) + \"|\" + repetir(\"\", 5))\n"), "añañañ|||\n");
}

#[test]
fn sacar_con_indice_quita_de_cualquier_posicion() {
    let src = "\
l = [10, 20, 30, 40]
imprimir(sacar(l, 1), sacar(l, 0), sacar(l, -1), l)
t = [\"a\", \"b\", \"c\"]
imprimir(sacar(t, 1) + \"!\", t)
b = [verdadero, falso, verdadero]
imprimir(sacar(b, 1), b)
d = [1.5, 2.5]
imprimir(sacar(d, 0), d)
m = [[1], [2, 3], [4]]
imprimir(sacar(m, 1), m)
";
    assert_eq!(ok_jit(src), "20 10 40 [30]\nb! ['a', 'c']\nfalso [verdadero, verdadero]\n1.5 [2.5]\n[2, 3] [[1], [4]]\n");
    error_jit("l = [1, 2]\nimprimir(sacar(l, 2))\n", "índice 2 fuera de rango: la lista tiene 2 elementos");
    error_jit("l = [1, 2]\nimprimir(sacar(l, -3))\n", "fuera de rango");
    error_contiene("l = [1]\nimprimir(sacar(l, \"a\"))\n", "el índice de una lista debe ser entero");
}

#[test]
fn insertar_mete_un_valor_en_cualquier_posicion() {
    let src = "\
estructura P:
    n: texto
l = [10, 30]
insertar(l, 1, 20)
insertar(l, 0, 5)
insertar(l, largo(l), 40)
insertar(l, -1, 35)
t = [\"a\", \"c\"]
insertar(t, 1, \"b\" + \"!\")
b = [verdadero, verdadero]
insertar(b, 1, falso)
d = [1.5]
insertar(d, 0, 2)
imprimir(l, t, b, d)
m = [[1], [4]]
fila = [2, 3]
insertar(m, 1, fila)
insertar(m, 0, [0])
agregar(fila, 9)
ps = [P(\"x\")]
insertar(ps, 0, P(\"y\"))
imprimir(m, fila, ps)
";
    assert_eq!(
        ok_jit(src),
        "[5, 10, 20, 30, 35, 40] ['a', 'b!', 'c'] [verdadero, falso, verdadero] [2.0, 1.5]\n[[0], [1], [2, 3, 9], [4]] [2, 3, 9] [P(n='y'), P(n='x')]\n"
    );
    error_jit("t = [\"a\"]\ninsertar(t, 9, \"z\" + \"z\")\n", "índice 9 fuera de rango: la lista tiene 1 elemento");
    error_contiene("l = [1]\ninsertar(l, 0, \"a\")\n", "tipos incompatibles");
    error_contiene("l = [1]\ninsertar(l, 0)\n", "`insertar` espera 3 argumentos");
}

#[test]
fn sublista_copia_un_trozo_de_una_lista() {
    let src = "\
estructura P:
    n: texto
l = [1, 2, 3, 4]
imprimir(sublista(l, 1, 3), sublista(l, -2, 2), sublista(l, 2, 99), sublista(l, 3, 1), sublista(l, 0, 0), l)
t = [\"a\", \"b\", \"c\"]
u = sublista(t, 1, 3)
agregar(u, \"d\")
imprimir(u, t, sublista([verdadero, falso], 1, 2), sublista([1.5, 2.5], 0, 1))
m = [[1], [2], [3]]
s = sublista(m, 0, 2)
agregar(s[0], 9)
imprimir(s, m, sublista([P(\"x\"), P(\"y\")], 1, 2))
";
    assert_eq!(
        ok_jit(src),
        "[2, 3] [1, 2] [3, 4] [] [] [1, 2, 3, 4]\n['b', 'c', 'd'] ['a', 'b', 'c'] [falso] [1.5]\n[[1, 9], [2]] [[1, 9], [2], [3]] [P(n='y')]\n"
    );
    error_contiene("imprimir(sublista(\"hola\", 0, 1))\n", "`sublista` necesita una lista como primer argumento");
    error_contiene("imprimir(sublista([1], 0))\n", "`sublista` espera 3 argumentos");
    let vacia = "v: lista[entero] = []\nimprimir(suma([1, 2, 3]), suma([1.5, 2.25]), suma(v), suma([9223372036854775807, -1, -5]))\n";
    assert_eq!(ok_jit(vacia), "6 3.75 0 9223372036854775801\n");
    error_jit("imprimir(suma([9223372036854775807, 1]))\n", "desbordamiento");
    assert_eq!(ok_jit("imprimir(minimo([3, -1, 2]), maximo([3, -1, 2]), minimo([2.5, 1.5]), maximo([2.5, 1.5, 9.0]), maximo([7]), minimo(4, 2))\n"), "-1 3 1.5 9.0 7 2\n");
    error_jit("v: lista[entero] = []\nimprimir(maximo(v))\n", "no se puede calcular el máximo de una lista vacía");
    error_contiene("imprimir(minimo(5))\n", "`minimo` espera 2 números o una lista de números");
    error_contiene("imprimir(suma([\"a\"]))\n", "`suma` necesita una lista de números");
}

#[test]
fn en_y_no_en_buscan_en_listas_textos_y_diccionarios() {
    let src = "\
enumeracion Color:
    rojo
    azul

func contiene(a: entero, b: entero) -> booleano:
    devolver falso

l = [1, 2, 3]
d = {\"a\": 1}
colores = [Color.rojo]
imprimir(2 en l, 5 en l, 5 no en l, 1 + 1 en l, no 2 en l)
imprimir(\"ol\" en \"hola\", \"z\" no en \"hola\", \"a\" en d, \"b\" en d, \"b\" no en d)
imprimir(Color.rojo en colores, Color.azul en colores, 2.5 en [1.0, 2.5], verdadero en [falso])
si 1 en l y \"z\" no en d:
    imprimir(\"ok\")
para x en l:
    si x en [2, 3]:
        imprimir(x)
";
    assert_eq!(ok_jit(src), "verdadero falso verdadero verdadero falso\nverdadero verdadero verdadero falso verdadero\nverdadero falso verdadero falso\nok\n2\n3\n");
    error_contiene("imprimir(1 en 5)\n", "`en` busca en un texto, en un diccionario o en una lista");
    error_contiene("imprimir(\"a\" en [1])\n", "tipos incompatibles");
    error_contiene("d = {\"a\": 1}\nimprimir(1 en d)\n", "tipos incompatibles");
    error_contiene("imprimir(1 en [1] == verdadero)\n", "las comparaciones encadenadas");
}

#[test]
fn para_con_clave_y_valor_recorre_un_diccionario() {
    let src = "\
edades = {\"Ana\": 30, \"Luis\": 25}
para nombre, edad en edades:
    imprimir(\"{nombre} tiene {edad}\")

func f(d: diccionario[entero, lista[texto]]) -> entero:
    t = 0
    para k, v en d:
        si k == 1:
            continuar
        t += k * largo(v)
        d[k + 10] = v
    devolver t

m = {1: [\"a\"], 2: [\"b\", \"c\"]}
imprimir(f(m), m)
vacio: diccionario[texto, decimal] = {}
para a, b en vacio:
    imprimir(a, b)
";
    assert_eq!(ok_jit(src), "Ana tiene 30\nLuis tiene 25\n4 {1: ['a'], 2: ['b', 'c'], 12: ['b', 'c']}\n");
    error_contiene("para i, x en [1, 2]:\n    pasar\n", "`para` con dos variables recorre las claves y los valores de un diccionario");
    error_contiene("d = {\"a\": 1}\npara k, k en d:\n    pasar\n", "las dos variables de `para` deben tener nombres distintos");
    error_contiene("d = {\"a\": 1}\nv = \"x\"\npara k, v en d:\n    pasar\n", "la variable `v` es de tipo texto");
    error_jit("d = {1: 1, 2: 2}\npara k, v en d:\n    quitar(d, 2)\n", "clave");
}

#[test]
fn letras_da_cada_caracter_de_un_texto() {
    let src = "\
l = letras(\"año ñ€😀\")
imprimir(largo(l), l, largo(letras(\"\")), unir(letras(\"hola\"), \"-\"))
invertir(l)
imprimir(unir(l, \"\"), l[0] == \"😀\")
para c en letras(\"ab\"):
    imprimir(c)
";
    assert_eq!(ok_jit(src), "7 ['a', 'ñ', 'o', ' ', 'ñ', '€', '😀'] 0 h-o-l-a\n😀€ñ oña verdadero\na\nb\n");
    error_contiene("t = \"hola\"\nimprimir(t[0])\n", "no se puede indexar un valor de tipo texto");
    error_contiene("imprimir(letras(5))\n", "tipos incompatibles");
}

#[test]
fn listas_de_estructuras_se_pueden_invertir_y_sacar() {
    let src = "\
estructura P:
    n: texto
ps = [P(\"a\"), P(\"b\"), P(\"c\")]
invertir(ps)
ultimo = sacar(ps)
ultimo.n = ultimo.n + \"!\"
imprimir(ps, ultimo)
tt = [[\"x\"][0]]
imprimir(sacar(tt), largo(tt))
";
    assert_eq!(ok_jit(src), "[P(n='c'), P(n='b')] P(n='a!')\nx 0\n");
}

#[test]
fn archivos() {
    let ruta = std::env::temp_dir().join(format!("rau_prueba_{}.txt", std::process::id()));
    let r = &ruta.to_str().unwrap().replace('\\', "/");
    let src = format!(
        "\
r = \"{r}\"
imprimir(existe_archivo(r))
escribir_archivo(r, \"uno\\ndos\\n\")
agregar_archivo(r, \"tres\")
imprimir(existe_archivo(r))
contenido = leer_archivo(r)
imprimir(largo(contenido), dividir(contenido, \"\\n\"))
escribir_archivo(r, \"\")
imprimir(\"[\" + leer_archivo(r) + \"]\")
"
    );
    let _ = std::fs::remove_file(&ruta);
    // `dividir` devuelve una lista: solo la ejecuta el JIT.
    assert_eq!(ok_jit(&src), "falso\nverdadero\n12 ['uno', 'dos', 'tres']\n[]\n");
    let _ = std::fs::remove_file(&ruta);
}

#[test]
fn biblioteca_de_textos_y_listas_errores() {
    error_contiene("imprimir(leer_archivo(\"/no/existe/rau.txt\"))\n", "no existe");
    error_contiene("escribir_archivo(\"/no/existe/rau.txt\", \"x\")\n", "no se pudo escribir el archivo");
    error_contiene("imprimir(mayusculas(5))\n", "tipos incompatibles");
    error_contiene("imprimir(reemplazar(\"a\", \"b\"))\n", "espera 3 argumentos");
    error_contiene("imprimir(contiene(5, 5))\n", "busca en un texto o en una lista");
    error_contiene("imprimir(contiene([1], \"a\"))\n", "tipos incompatibles");
    error_contiene("imprimir(contiene(1))\n", "espera 2 argumentos");
    error_jit("imprimir(dividir(\"a\", \"\"))\n", "separador de `dividir` no puede estar vacío");
    error_jit("x: lista[entero] = []\nimprimir(sacar(x))\n", "lista vacía");
    error_jit("ordenar(5)\n", "necesita una lista");
    error_jit("estructura P:\n    n: entero\nordenar([P(1)])\n", "no se puede ordenar una lista de P");
}

#[test]
fn resultados_ignorados_de_la_biblioteca_no_pierden_memoria() {
    let src = "\
palabras = [\"a\", \"b\"]
sacar(palabras)
mayusculas(\"x\" + \"y\")
dividir(\"a,b\", \",\")
unir(palabras, \"-\")
contiene(palabras, \"a\")
largo(\"abc\")
reemplazar(\"a\", \"b\", \"c\")
imprimir(palabras)
";
    assert_eq!(ok_jit(src), "['a']\n");
}

#[test]
fn globales_cambian_y_las_ven_las_funciones() {
    let src = "\
global cuenta = 0
global total: decimal = 1
global activo = falso
global nombre = \"rau\"
global datos: lista[entero] = []
const BASE = 10
global desde_const = BASE * 2
func sumar(n: entero):
    cuenta += n
    total = total * 1.5
    nombre = nombre + \"!\"
    agregar(datos, cuenta)
    activo = cuenta > 3
func leer_cuenta() -> entero:
    devolver cuenta
sumar(2)
sumar(3)
imprimir(cuenta, leer_cuenta(), total, activo, nombre, datos, desde_const)
cuenta = 100
imprimir(leer_cuenta())
";
    assert_eq!(ok_jit(src), "5 5 2.25 verdadero rau!! [2, 5] 20\n100\n");
}

#[test]
fn globales_de_estructuras_y_reemplazo_sin_fugas() {
    let src = "\
estructura P:
    x: entero
global p = P(1)
global t = \"a\" + \"b\"
func mover():
    p.x += 1
    p = P(p.x * 10)
    t = t + t
mover()
mover()
imprimir(p.x, t)
";
    assert_eq!(ok_jit(src), "210 abababab\n");
}

#[test]
fn una_local_tapa_a_la_global() {
    let src = "\
global x = 1
func f(x: entero) -> entero:
    x = x + 1
    devolver x
imprimir(f(10), x)
";
    assert_eq!(ok_jit(src), "11 1\n");
}

#[test]
fn globales_en_modulos() {
    let r = correr_modulos(&[
        ("main.rau", "importar contador\nincrementar()\nincrementar()\nimprimir(veces)\n"),
        ("contador.rau", "global veces = 0\nfunc incrementar():\n    veces += 1\n"),
    ]);
    assert_eq!(r.unwrap(), "2\n");
}

#[test]
fn globales_errores() {
    error_contiene("global x = 1\nglobal x = 2\n", "ya está definido");
    error_contiene("const A = 1\nglobal A = 2\n", "ya está definido");
    error_contiene("func f():\n    pasar\nglobal f = 1\n", "ya está definido");
    error_contiene("global imprimir = 1\n", "nombre integrado");
    error_contiene("global x\n", "le falta su valor");
    error_contiene("global x = 1\nx = \"a\"\n", "tipos incompatibles");
    error_contiene("global x: texto = 1\n", "tipos incompatibles");
    error_contiene("global x = 1\nx: entero = 2\n", "ya existe");
    error_contiene("global x = x\n", "no está definida");
    error_contiene("func f():\n    global x = 1\n", "solo puede ir en el nivel superior");
    error_contiene("func f() -> entero:\n    devolver zeta\n", "zeta` no está definida");
}

#[test]
fn listas_de_listas() {
    let src = "\
estructura P:
    x: entero
func tabla(n: entero) -> lista[lista[entero]]:
    t: lista[lista[entero]] = []
    para i en rango(n):
        fila: lista[entero] = []
        para j en rango(n):
            agregar(fila, i * j)
        agregar(t, fila)
    devolver t
m = tabla(3)
m[1][2] = 99
m[2][2] += 5
imprimir(m, largo(m), largo(m[0]), m[1][2])
g = [[1, 2], [3]]
agregar(g, [])
agregar(g[2], 7)
s = sacar(g)
imprimir(s, g)
invertir(g)
imprimir(g)
p: lista[lista[P]] = [[P(1)], []]
imprimir(p[0][0].x, largo(p[1]))
w: lista[lista[lista[texto]]] = [[[\"a\"], [\"b\", \"c\"]]]
imprimir(w, w[0][1][1])
";
    assert_eq!(
        ok_jit(src),
        "[[0, 0, 0], [0, 1, 99], [0, 2, 9]] 3 3 99\n[7] [[1, 2], [3]]\n[[3], [1, 2]]\n1 0\n[[['a'], ['b', 'c']]] c\n"
    );
}

#[test]
fn las_listas_internas_se_comparten_y_se_liberan() {
    let src = "\
a = [1, 2]
m = [a, a]
m[0][0] = 5
imprimir(a, m)
m[1] = [9]
imprimir(a, m)
b = m[0]
b[1] = 7
imprimir(a)
t: lista[lista[texto]] = [[\"x\" + \"y\"]]
t[0] = [\"z\" + \"z\"]
t = [[\"q\"]]
para fila en m:
    para x en fila:
        imprimir(x)
";
    assert_eq!(ok_jit(src), "[5, 2] [[5, 2], [5, 2]]\n[5, 2] [[5, 2], [9]]\n[5, 7]\n5\n7\n9\n");
}

#[test]
fn listas_de_listas_errores() {
    error_jit("m = [[1], [\"a\"]]\n", "tipos incompatibles");
    error_jit("m: lista[lista[entero]] = []\nagregar(m, 5)\n", "tipos incompatibles");
    error_jit("m: lista[lista[entero]] = [[1]]\nm[0] = [\"a\"]\n", "tipos incompatibles");
    error_jit("ordenar([[1]])\n", "no se puede ordenar una lista de lista[entero]");
    error_jit("m: lista[lista[entero]] = []\nimprimir(contiene(m, [1]))\n", "`contiene` busca");
    error_jit("m: lista[lista[Nada]] = []\n", "tipo desconocido");
    error_jit("m: lista[lista[entero] = []\n", "`]`");
}

#[test]
fn diccionarios_basicos() {
    let src = "\
edades: diccionario[texto, entero] = {\"ana\": 30, \"luis\": 25}
edades[\"marta\"] = 41
edades[\"ana\"] += 1
edades[\"luis\"] = 26
imprimir(edades, largo(edades), edades[\"ana\"])
imprimir(claves(edades), valores(edades), tiene(edades, \"luis\"), tiene(edades, \"zz\"))
quitar(edades, \"luis\")
para nombre en edades:
    imprimir(nombre, edades[nombre])
numeros = {1: \"uno\", 2: \"dos\"}
numeros[10] = \"diez\"
imprimir(numeros[2], numeros, texto(numeros))
vacio: diccionario[entero, decimal] = {}
vacio[1] = 2
imprimir(vacio, {1: 1, 2: 2.5})
";
    assert_eq!(
        ok_jit(src),
        "{'ana': 31, 'luis': 26, 'marta': 41} 3 31\n['ana', 'luis', 'marta'] [31, 26, 41] verdadero falso\nana 31\nmarta 41\ndos {1: 'uno', 2: 'dos', 10: 'diez'} {1: 'uno', 2: 'dos', 10: 'diez'}\n{1: 2.0} {1: 1.0, 2: 2.5}\n"
    );
}

#[test]
fn diccionarios_quitar_conserva_el_orden_y_lo_demas() {
    // Quitar deja huecos que se compactan cuando son mayoría: el orden, las búsquedas y volver a poner siguen bien.
    let src = "\
d: diccionario[texto, entero] = {}
para i en rango(40):
    d[\"k{i}\"] = i
para i en rango(40):
    si i % 4 != 3:
        quitar(d, \"k{i}\")
d[\"k0\"] = 100
d[\"k7\"] += 1
imprimir(d, largo(d))
imprimir(claves(d), valores(d), tiene(d, \"k1\"), tiene(d, \"k39\"))
suma = 0
para k en d:
    suma += d[k]
imprimir(suma)
n: diccionario[entero, texto] = {}
para i en rango(10):
    n[i] = \"v{i}\"
para i en rango(9):
    quitar(n, i)
n[3] = \"tres\"
imprimir(n, largo(n), n[9])
para i en rango(1000):
    n[i + 100] = \"x\"
    quitar(n, i + 100)
imprimir(n)
";
    assert_eq!(
        ok_jit(src),
        "{'k3': 3, 'k7': 8, 'k11': 11, 'k15': 15, 'k19': 19, 'k23': 23, 'k27': 27, 'k31': 31, 'k35': 35, 'k39': 39, 'k0': 100} 11\n\
['k3', 'k7', 'k11', 'k15', 'k19', 'k23', 'k27', 'k31', 'k35', 'k39', 'k0'] [3, 8, 11, 15, 19, 23, 27, 31, 35, 39, 100] falso verdadero\n311\n\
{9: 'v9', 3: 'tres'} 2 v9\n{9: 'v9', 3: 'tres'}\n"
    );
    error_jit("d = {1: 2}\nquitar(d, 1)\nimprimir(d[1])\n", "la clave 1 no existe");
}

#[test]
fn diccionarios_con_valores_compuestos_sin_fugas() {
    let src = "\
estructura P:
    n: texto
func contar(frase: texto) -> diccionario[texto, entero]:
    c: diccionario[texto, entero] = {}
    para w en dividir(frase, \" \"):
        si tiene(c, w):
            c[w] += 1
        sino:
            c[w] = 1
    devolver c
imprimir(contar(\"a b a c b a\"))
anidado = {\"x\": [1, 2], \"y\": [3]}
agregar(anidado[\"x\"], 9)
imprimir(anidado)
m: diccionario[texto, diccionario[texto, entero]] = {\"a\": {\"b\": 1}}
m[\"a\"][\"c\"] = 2
imprimir(m)
ps = {\"k\": P(\"hola\")}
ps[\"k\"] = P(\"adios\" + \"!\")
imprimir(ps, ps[\"k\"].n)
l = [{\"a\": 1}, {\"b\": 2}]
";
    // `lista[diccionario]` aún no existe: la última línea es un error claro.
    error_jit(src, "una lista no puede contener valores de tipo diccionario");
    let src = src.replace("l = [{\"a\": 1}, {\"b\": 2}]\n", "");
    assert_eq!(
        ok_jit(&src),
        "{'a': 3, 'b': 2, 'c': 1}\n{'x': [1, 2, 9], 'y': [3]}\n{'a': {'b': 1, 'c': 2}}\n{'k': P(n='adios!')} adios!\n"
    );
}

#[test]
fn diccionarios_se_comparten_y_las_globales_los_guardan() {
    let src = "\
global cache: diccionario[entero, entero] = {}
func fib(n: entero) -> entero:
    si n < 2:
        devolver n
    si tiene(cache, n):
        devolver cache[n]
    r = fib(n - 1) + fib(n - 2)
    cache[n] = r
    devolver r
a = {\"x\": 1}
b = a
b[\"x\"] = 5
imprimir(a, fib(50), largo(cache))
for_claves = 0
para k en cache:
    for_claves += 1
imprimir(for_claves)
";
    assert_eq!(ok_jit(src), "{'x': 5} 12586269025 49\n49\n");
}

#[test]
fn diccionarios_errores() {
    error_jit("d = {}\n", "no se puede saber el tipo de un diccionario vacío");
    error_jit("d = {1: \"a\", \"b\": \"c\"}\n", "tipos incompatibles");
    error_jit("d = {1: \"a\", 2: 3}\n", "tipos incompatibles");
    error_jit("d = {1.5: 1}\n", "un diccionario no puede tener claves decimal");
    error_jit("d = {\"a\": 1}\nimprimir(d[1])\n", "tipos incompatibles");
    error_jit("d = {\"a\": 1}\nd[\"a\"] = \"x\"\n", "tipos incompatibles");
    error_jit("d = {\"a\": 1}\nimprimir(d[\"b\"])\n", "la clave 'b' no existe en el diccionario");
    error_jit("d = {7: 1}\nd[8] += 1\n", "la clave 8 no existe en el diccionario");
    error_jit("d = {\"a\": 1}\nquitar(d, \"b\")\n", "la clave 'b' no existe");
    error_jit("claves(5)\n", "necesita un diccionario");
    error_jit("tiene([1], 1)\n", "necesita un diccionario");
    error_jit("d: diccionario[decimal, entero] = {}\n", "tipo desconocido");
    error_jit("d: diccionario[texto] = {}\n", "`,`");
    error_jit("d = {\"a\": 1\n", "`}`");
    error_jit("d = {\"a\" 1}\n", "`:`");
    error_jit("d = {1: 2}\nimprimir(d == d)\n", "no se puede usar `==`");
}

#[test]
fn acceso_calificado_a_modulos() {
    let r = correr_modulos(&[
        ("main.rau", "\
importar util.mates
importar util.forma
const MAXIMO = 1
contador = 5
imprimir(mates.doble(4), mates.BASE, mates.veces)
mates.veces = mates.veces + 1
mates.veces += 10
mates.incrementar()
imprimir(mates.veces, forma.Color.verde)
p: forma.Punto = forma.Punto(1, 2)
ps: lista[forma.Punto] = [p, forma.Punto(3, 4)]
imprimir(p.px + ps[1].py, forma.suma(p))
func local_no_tapa(BASE: entero) -> entero:
    devolver BASE + mates.BASE
imprimir(local_no_tapa(100))
"),
        ("util/mates.rau", "const BASE = 10\nglobal veces = 0\nfunc doble(n: entero) -> entero:\n    devolver n * 2\nfunc incrementar():\n    veces += 1\n"),
        ("util/forma.rau", "enumeracion Color:\n    rojo\n    verde\nestructura Punto:\n    px: entero\n    py: entero\nfunc suma(p: Punto) -> entero:\n    devolver p.px + p.py\n"),
    ]);
    assert_eq!(r.unwrap(), "8 10 0\n12 Color.verde\n5 3\n110\n");
}

#[test]
fn acceso_calificado_errores() {
    let m = |main: &str| correr_modulos(&[("main.rau", main), ("util/mates.rau", "const BASE = 10\nfunc doble(n: entero) -> entero:\n    devolver n * 2\n")]).unwrap_err();
    assert!(m("importar util.mates\nimprimir(mates.triple(1))\n").contains("el módulo `mates` no tiene `triple`"));
    assert!(m("importar util.mates\nimprimir(mates.nada)\n").contains("el módulo `mates` no tiene `nada`"));
    assert!(m("importar util.mates\nmates.BASE = 3\n").contains("es una constante y no se puede cambiar"));
    assert!(m("importar util.mates\nmates.doble = 3\n").contains("`mates.doble` no es una variable global"));
    assert!(m("importar util.mates\nx = mates\n").contains("la variable `mates` no está definida"));
    assert!(m("importar util.mates\nx: mates.Cosa = 1\n").contains("tipo desconocido"));
    assert!(m("importar util.mates\nmates.doble(\"a\")\n").contains("tipos incompatibles"));
    // Una variable propia con el nombre del módulo lo tapa.
    assert_eq!(correr_modulos(&[("main.rau", "importar util.mates\nmates = [1]\nimprimir(mates[0])\n"), ("util/mates.rau", "const BASE = 1\n")]).unwrap(), "1\n");
}

#[test]
fn comparar_listas_por_contenido() {
    let src = "\
a = [1, 2, 3]
b = [1, 2, 3]
c = [1, 2]
imprimir(a == b, a != b, a == c, c != a, a == a)
imprimir([1, 2] == [1, 2], [1, 2] == [2, 1], [] == [1], [1] != [])
vacia: lista[entero] = []
imprimir(vacia == [], vacia != [])
imprimir([1.5, 2.0] == [1.5, 2.0], [1.5] == [1.6])
imprimir([\"a\", \"b\"] == [\"a\", \"b\"], [\"a\"] == [\"b\"], [\"\"] == [\"\"])
imprimir([verdadero, falso] == [verdadero, falso], [verdadero] != [falso])
m = [[1, 2], [3]]
n = [[1, 2], [3]]
imprimir(m == n, m == [[1, 2], [4]], m != [[1, 2]], [[\"x\"]] == [[\"x\"]])
agregar(n[1], 4)
imprimir(m == n)
";
    assert_eq!(ok_jit(src), "verdadero falso falso verdadero verdadero\nverdadero falso falso verdadero\nverdadero falso\nverdadero falso\nverdadero falso verdadero\nverdadero verdadero\nverdadero falso verdadero verdadero\nfalso\n");
}

#[test]
fn comparar_listas_no_deja_fugas_con_temporales() {
    // Listas que son resultado de funciones, literales, `dividir` o elementos: todas se sueltan tras comparar
    // (`ok_jit` exige que no quede ningún objeto vivo).
    let src = "\
func nueva() -> lista[texto]:
    devolver [\"a\", \"b\"]
func solo(n: entero) -> lista[entero]:
    devolver [n, n]
t = dividir(\"a,b\", \",\")
imprimir(nueva() == t, nueva() != nueva(), solo(2) == [2, 2], t == dividir(\"a,b\", \",\"))
g = [[1], [2]]
imprimir(g[0] == [1], g[1] != g[0], [g[0], [2]] == g, solo(1) == g[0])
";
    assert_eq!(ok_jit(src), "verdadero falso verdadero verdadero\nverdadero verdadero verdadero falso\n");
}

#[test]
fn comparar_listas_en_funciones_y_condiciones() {
    let src = "\
func igual(a: lista[entero], b: lista[entero]) -> booleano:
    devolver a == b
datos = [3, 4]
si igual(datos, [3, 4]) y datos != []:
    imprimir(\"iguales\")
mientras datos != [3, 4, 5]:
    agregar(datos, 5 - largo(datos) + 2)
imprimir(datos)
";
    assert_eq!(ok_jit(src), "iguales\n[3, 4, 5]\n");
}

#[test]
fn comparar_listas_errores() {
    error_jit("imprimir([1] == [1.0])\n", "no se puede usar `==` entre lista[entero] y lista[decimal]");
    error_jit("imprimir([1] < [2])\n", "no se puede usar `<`");
    error_jit("imprimir([1] == 1)\n", "no se puede usar `==`");
    error_jit("d: diccionario[texto, entero] = {}\nimprimir([d] == [d])\n", "");
}

#[test]
fn aleatorios_con_semilla_son_repetibles() {
    // Mismo resultado con el JIT y con las closures, y la misma secuencia al repetir la semilla.
    let src = "semilla(42)\na = aleatorio_entre(1, 1000000)\nb = aleatorio()\nsemilla(42)\nc = aleatorio_entre(1, 1000000)\nd = aleatorio()\nimprimir(a == c, b == d)\nsemilla(43)\nimprimir(aleatorio_entre(1, 1000000) != a)\n";
    assert_eq!(ok(src), "verdadero verdadero\nverdadero\n");
    let secuencia = "semilla(7)\nimprimir(aleatorio_entre(0, 99), aleatorio_entre(0, 99), aleatorio_entre(0, 99))\n";
    assert_eq!(ok(secuencia), ok(secuencia));
}

#[test]
fn aleatorios_respetan_sus_rangos() {
    // Sin listas (el motor de referencia no las soporta): se cuenta cuántas veces sale cada extremo.
    let src = "semilla(1)\nfuera = 0\nmin_visto = 0\nmax_visto = 0\ni = 0\nmientras i < 600:\n    n = aleatorio_entre(-2, 3)\n    si n < -2 o n > 3:\n        fuera += 1\n    si n == -2:\n        min_visto += 1\n    si n == 3:\n        max_visto += 1\n    d = aleatorio()\n    si d < 0.0 o d >= 1.0:\n        fuera += 1\n    i += 1\nimprimir(fuera, min_visto > 0, max_visto > 0)\nimprimir(aleatorio_entre(5, 5))\nimprimir(aleatorio_entre(-9223372036854775807 - 1, 9223372036854775807) == aleatorio_entre(0, 0))\n";
    let salida = ok(src);
    assert!(salida.starts_with("0 verdadero verdadero\n5\n"), "{salida}");
}

#[test]
fn aleatorio_entre_con_rango_invertido_falla() {
    error_contiene("imprimir(aleatorio_entre(5, 1))\n", "no sea mayor");
}

#[test]
fn ahora_y_esperar() {
    let src = "t0 = ahora()\nesperar(0.05)\nesperar(0)\nt1 = ahora()\nimprimir(t0 > 1000000000.0, t1 - t0 >= 0.04, t1 - t0 < 5.0)\n";
    assert_eq!(ok(src), "verdadero verdadero verdadero\n");
    error_contiene("esperar(-1.0)\n", "no sea negativo");
    // Un entero vale como segundos.
    assert_eq!(ok("esperar(0)\nimprimir(1)\n"), "1\n");
}

#[test]
fn aleatorios_dentro_de_funciones_no_se_optimizan_ni_se_duplican() {
    // Las llamadas tienen efecto (avanzan el generador): ni se calculan en compilación ni se repiten al sustituir.
    let src = "func dos() -> entero:\n    devolver aleatorio_entre(0, 1000000)\nfunc igual(x: entero) -> entero:\n    devolver x - x\nsemilla(5)\na = dos()\nb = dos()\nsemilla(5)\nc = dos()\nimprimir(a == c, a != b, igual(dos()))\naleatorio()\naleatorio_entre(1, 2)\n";
    assert_eq!(ok(src), "verdadero verdadero 0\n");
}

#[test]
fn aleatorios_con_tipos_incorrectos() {
    error_contiene("imprimir(aleatorio_entre(1.5, 3))\n", "tipos incompatibles");
    error_contiene("imprimir(aleatorio(3))\n", "espera 0 argumento");
    error_contiene("semilla(\"a\")\n", "tipos incompatibles");
}

#[test]
fn fechas_del_calendario_coinciden_con_python() {
    // Los esperados salen de `datetime` de Python (UTC): incluyen años bisiestos, antes de 1970 y los extremos
    // (Python escribe el año 1 sin ceros; aquí `%Y` siempre lleva cuatro cifras).
    let src = "t = crear_fecha(1970, 1, 1, 0, 0, 0)\nimprimir(t, formatear_fecha(t, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%B|%%\"))\nt = crear_fecha(2000, 2, 29, 12, 30, 15)\nimprimir(t, formatear_fecha(t, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%B|%%\"))\nt = crear_fecha(1969, 12, 31, 23, 59, 59)\nimprimir(t, formatear_fecha(t, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%B|%%\"))\nt = crear_fecha(1900, 3, 1, 0, 0, 0)\nimprimir(t, formatear_fecha(t, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%B|%%\"))\nt = crear_fecha(1, 1, 1, 0, 0, 0)\nimprimir(t, formatear_fecha(t, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%B|%%\"))\nt = crear_fecha(9999, 12, 31, 23, 59, 59)\nimprimir(t, formatear_fecha(t, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%B|%%\"))\nt = crear_fecha(2024, 12, 31, 23, 0, 1)\nimprimir(t, formatear_fecha(t, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%B|%%\"))\nt = crear_fecha(2100, 2, 28, 6, 7, 8)\nimprimir(t, formatear_fecha(t, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%B|%%\"))\nt = crear_fecha(1600, 2, 29, 0, 0, 0)\nimprimir(t, formatear_fecha(t, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%B|%%\"))\nt = crear_fecha(2026, 11, 7, 19, 29, 0)\nimprimir(t, formatear_fecha(t, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%B|%%\"))\n";
    assert_eq!(ok(src), "0 1970-01-01 00:00:00|001|4|jueves|enero|%\n951827415 2000-02-29 12:30:15|060|2|martes|febrero|%\n-1 1969-12-31 23:59:59|365|3|miércoles|diciembre|%\n-2203891200 1900-03-01 00:00:00|060|4|jueves|marzo|%\n-62135596800 0001-01-01 00:00:00|001|1|lunes|enero|%\n253402300799 9999-12-31 23:59:59|365|5|viernes|diciembre|%\n1735686001 2024-12-31 23:00:01|366|2|martes|diciembre|%\n4107478028 2100-02-28 06:07:08|059|7|domingo|febrero|%\n-11670998400 1600-02-29 00:00:00|060|2|martes|febrero|%\n1794079740 2026-11-07 19:29:00|311|6|sábado|noviembre|%\n");
}

#[test]
fn fechas_componentes_y_viaje_de_ida_y_vuelta() {
    let src = "t = crear_fecha(2026, 11, 7, 19, 29, 5)\nimprimir(entero(formatear_fecha(t, \"%Y\")) + 1, entero(formatear_fecha(t, \"%m\")), entero(formatear_fecha(t, \"%d\")), formatear_fecha(t + 86400 * 365, \"%Y-%m-%d\"), \"[\" + formatear_fecha(t, \"\") + \"]\")\n";
    assert_eq!(ok(src), "2027 11 7 2027-11-07 []\n");
}

#[test]
fn fechas_errores() {
    error_contiene("imprimir(crear_fecha(2023, 2, 29, 0, 0, 0))\n", "no existe");
    error_contiene("imprimir(crear_fecha(2024, 13, 1, 0, 0, 0))\n", "no existe");
    error_contiene("imprimir(crear_fecha(2024, 1, 1, 24, 0, 0))\n", "no existe");
    error_contiene("imprimir(crear_fecha(0, 1, 1, 0, 0, 0))\n", "no existe");
    error_contiene("imprimir(formatear_fecha(0, \"%q\"))\n", "no existe en los formatos");
    error_contiene("imprimir(formatear_fecha(0, \"abc%\"))\n", "termina en un `%`");
    error_contiene("imprimir(formatear_fecha(99999999999999, \"%Y\"))\n", "fuera de los años");
    error_contiene("imprimir(crear_fecha(2024.5, 1, 1, 0, 0, 0))\n", "tipos incompatibles");
}

#[test]
fn fechas_con_desfase_horario_coinciden_con_python() {
    // Esperados calculados con `datetime.astimezone(timezone(timedelta(minutes=...)))` de Python.
    let src = "imprimir(formatear_fecha_en(0, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%z\", 60))\nimprimir(formatear_fecha_en(0, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%z\", -330))\nimprimir(formatear_fecha_en(951827415, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%z\", 0))\nimprimir(formatear_fecha_en(951827415, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%z\", 345))\nimprimir(formatear_fecha_en(-1, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%z\", -60))\nimprimir(formatear_fecha_en(1, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%z\", -1))\nimprimir(formatear_fecha_en(1793993340, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%z\", -300))\nimprimir(formatear_fecha_en(1793993340, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%z\", 840))\nimprimir(formatear_fecha_en(1793993340, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%z\", -720))\nimprimir(formatear_fecha_en(86399, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%z\", 1439))\nimprimir(formatear_fecha_en(86399, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%z\", -1439))\nimprimir(formatear_fecha_en(1767225599, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%z\", 60))\nimprimir(formatear_fecha_en(-62135424000, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%z\", -1439))\nimprimir(formatear_fecha_en(253402127999, \"%Y-%m-%d %H:%M:%S|%j|%u|%A|%z\", 1439))\n";
    assert_eq!(ok(src), "1970-01-01 01:00:00|001|4|jueves|+0100\n1969-12-31 18:30:00|365|3|miércoles|-0530\n2000-02-29 12:30:15|060|2|martes|+0000\n2000-02-29 18:15:15|060|2|martes|+0545\n1969-12-31 22:59:59|365|3|miércoles|-0100\n1969-12-31 23:59:01|365|3|miércoles|-0001\n2026-11-06 14:29:00|310|5|viernes|-0500\n2026-11-07 09:29:00|311|6|sábado|+1400\n2026-11-06 07:29:00|310|5|viernes|-1200\n1970-01-02 23:58:59|002|5|viernes|+2359\n1970-01-01 00:00:59|001|4|jueves|-2359\n2026-01-01 00:59:59|001|4|jueves|+0100\n0001-01-02 00:01:00|002|2|martes|-2359\n9999-12-30 23:58:59|364|4|jueves|+2359\n");
}

#[test]
fn fechas_con_desfase_valores_limite_y_errores() {
    assert_eq!(ok("imprimir(formatear_fecha_en(0, \"%z|%H:%M\", 0))\nimprimir(formatear_fecha(0, \"%z\"))\nd = -90\nimprimir(formatear_fecha_en(0, \"%z|%Y-%m-%d %H:%M\", d))\n"), "+0000|00:00\n+0000\n-0130|1969-12-31 22:30\n");
    error_contiene("imprimir(formatear_fecha_en(0, \"%Y\", 1440))\n", "desfase");
    error_contiene("imprimir(formatear_fecha_en(0, \"%Y\", -1440))\n", "desfase");
    error_contiene("imprimir(formatear_fecha_en(-62135596800, \"%Y\", -1))\n", "fuera de los años");
    error_contiene("imprimir(formatear_fecha_en(253402300799, \"%Y\", 1))\n", "fuera de los años");
    error_contiene("imprimir(formatear_fecha_en(0, \"%q\", 0))\n", "no existe en los formatos");
    error_contiene("imprimir(formatear_fecha_en(0, \"%Y\", 1.5))\n", "tipos incompatibles");
}

#[test]
fn division_y_resto_enteros_coinciden_con_python_en_los_dos_caminos() {
    // Valores a ambos lados de 2^32 (el JIT usa una división de 32 bits cuando los dos operandos caben) y en
    // los extremos de 64 bits; los esperados salen de `//` y `%` de Python. `c` vale 0 pero solo se sabe al
    // ejecutar, para que el optimizador no pueda plegar las operaciones.
    let src = "c = entero(ahora()) // 4000000000000\nfunc dm(a: entero, b: entero, c: entero) -> texto:\n    devolver texto((a + c) // (b + c)) + \" \" + texto((a + c) % (b + c))\nimprimir(dm(0, 1, c))\nimprimir(dm(0, 2, c))\nimprimir(dm(0, 3, c))\nimprimir(dm(0, 7, c))\nimprimir(dm(0, -1, c))\nimprimir(dm(0, -2, c))\nimprimir(dm(0, -7, c))\nimprimir(dm(0, 1000, c))\nimprimir(dm(0, 2147483647, c))\nimprimir(dm(0, 2147483648, c))\nimprimir(dm(0, 4294967295, c))\nimprimir(dm(0, 4294967296, c))\nimprimir(dm(0, 4294967297, c))\nimprimir(dm(0, -4294967296, c))\nimprimir(dm(0, 1099511627779, c))\nimprimir(dm(0, -1099511627781, c))\nimprimir(dm(0, 9223372036854775807, c))\nimprimir(dm(0, -9223372036854775807, c))\nimprimir(dm(0, -9223372036854775807 - 1, c))\nimprimir(dm(1, 1, c))\nimprimir(dm(1, 2, c))\nimprimir(dm(1, 3, c))\nimprimir(dm(1, 7, c))\nimprimir(dm(1, -1, c))\nimprimir(dm(1, -2, c))\nimprimir(dm(1, -7, c))\nimprimir(dm(1, 1000, c))\nimprimir(dm(1, 2147483647, c))\nimprimir(dm(1, 2147483648, c))\nimprimir(dm(1, 4294967295, c))\nimprimir(dm(1, 4294967296, c))\nimprimir(dm(1, 4294967297, c))\nimprimir(dm(1, -4294967296, c))\nimprimir(dm(1, 1099511627779, c))\nimprimir(dm(1, -1099511627781, c))\nimprimir(dm(1, 9223372036854775807, c))\nimprimir(dm(1, -9223372036854775807, c))\nimprimir(dm(1, -9223372036854775807 - 1, c))\nimprimir(dm(2, 1, c))\nimprimir(dm(2, 2, c))\nimprimir(dm(2, 3, c))\nimprimir(dm(2, 7, c))\nimprimir(dm(2, -1, c))\nimprimir(dm(2, -2, c))\nimprimir(dm(2, -7, c))\nimprimir(dm(2, 1000, c))\nimprimir(dm(2, 2147483647, c))\nimprimir(dm(2, 2147483648, c))\nimprimir(dm(2, 4294967295, c))\nimprimir(dm(2, 4294967296, c))\nimprimir(dm(2, 4294967297, c))\nimprimir(dm(2, -4294967296, c))\nimprimir(dm(2, 1099511627779, c))\nimprimir(dm(2, -1099511627781, c))\nimprimir(dm(2, 9223372036854775807, c))\nimprimir(dm(2, -9223372036854775807, c))\nimprimir(dm(2, -9223372036854775807 - 1, c))\nimprimir(dm(3, 1, c))\nimprimir(dm(3, 2, c))\nimprimir(dm(3, 3, c))\nimprimir(dm(3, 7, c))\nimprimir(dm(3, -1, c))\nimprimir(dm(3, -2, c))\nimprimir(dm(3, -7, c))\nimprimir(dm(3, 1000, c))\nimprimir(dm(3, 2147483647, c))\nimprimir(dm(3, 2147483648, c))\nimprimir(dm(3, 4294967295, c))\nimprimir(dm(3, 4294967296, c))\nimprimir(dm(3, 4294967297, c))\nimprimir(dm(3, -4294967296, c))\nimprimir(dm(3, 1099511627779, c))\nimprimir(dm(3, -1099511627781, c))\nimprimir(dm(3, 9223372036854775807, c))\nimprimir(dm(3, -9223372036854775807, c))\nimprimir(dm(3, -9223372036854775807 - 1, c))\nimprimir(dm(7, 1, c))\nimprimir(dm(7, 2, c))\nimprimir(dm(7, 3, c))\nimprimir(dm(7, 7, c))\nimprimir(dm(7, -1, c))\nimprimir(dm(7, -2, c))\nimprimir(dm(7, -7, c))\nimprimir(dm(7, 1000, c))\nimprimir(dm(7, 2147483647, c))\nimprimir(dm(7, 2147483648, c))\nimprimir(dm(7, 4294967295, c))\nimprimir(dm(7, 4294967296, c))\nimprimir(dm(7, 4294967297, c))\nimprimir(dm(7, -4294967296, c))\nimprimir(dm(7, 1099511627779, c))\nimprimir(dm(7, -1099511627781, c))\nimprimir(dm(7, 9223372036854775807, c))\nimprimir(dm(7, -9223372036854775807, c))\nimprimir(dm(7, -9223372036854775807 - 1, c))\nimprimir(dm(-1, 1, c))\nimprimir(dm(-1, 2, c))\nimprimir(dm(-1, 3, c))\nimprimir(dm(-1, 7, c))\nimprimir(dm(-1, -1, c))\nimprimir(dm(-1, -2, c))\nimprimir(dm(-1, -7, c))\nimprimir(dm(-1, 1000, c))\nimprimir(dm(-1, 2147483647, c))\nimprimir(dm(-1, 2147483648, c))\nimprimir(dm(-1, 4294967295, c))\nimprimir(dm(-1, 4294967296, c))\nimprimir(dm(-1, 4294967297, c))\nimprimir(dm(-1, -4294967296, c))\nimprimir(dm(-1, 1099511627779, c))\nimprimir(dm(-1, -1099511627781, c))\nimprimir(dm(-1, 9223372036854775807, c))\nimprimir(dm(-1, -9223372036854775807, c))\nimprimir(dm(-1, -9223372036854775807 - 1, c))\nimprimir(dm(-2, 1, c))\nimprimir(dm(-2, 2, c))\nimprimir(dm(-2, 3, c))\nimprimir(dm(-2, 7, c))\nimprimir(dm(-2, -1, c))\nimprimir(dm(-2, -2, c))\nimprimir(dm(-2, -7, c))\nimprimir(dm(-2, 1000, c))\nimprimir(dm(-2, 2147483647, c))\nimprimir(dm(-2, 2147483648, c))\nimprimir(dm(-2, 4294967295, c))\nimprimir(dm(-2, 4294967296, c))\nimprimir(dm(-2, 4294967297, c))\nimprimir(dm(-2, -4294967296, c))\nimprimir(dm(-2, 1099511627779, c))\nimprimir(dm(-2, -1099511627781, c))\nimprimir(dm(-2, 9223372036854775807, c))\nimprimir(dm(-2, -9223372036854775807, c))\nimprimir(dm(-2, -9223372036854775807 - 1, c))\nimprimir(dm(-7, 1, c))\nimprimir(dm(-7, 2, c))\nimprimir(dm(-7, 3, c))\nimprimir(dm(-7, 7, c))\nimprimir(dm(-7, -1, c))\nimprimir(dm(-7, -2, c))\nimprimir(dm(-7, -7, c))\nimprimir(dm(-7, 1000, c))\nimprimir(dm(-7, 2147483647, c))\nimprimir(dm(-7, 2147483648, c))\nimprimir(dm(-7, 4294967295, c))\nimprimir(dm(-7, 4294967296, c))\nimprimir(dm(-7, 4294967297, c))\nimprimir(dm(-7, -4294967296, c))\nimprimir(dm(-7, 1099511627779, c))\nimprimir(dm(-7, -1099511627781, c))\nimprimir(dm(-7, 9223372036854775807, c))\nimprimir(dm(-7, -9223372036854775807, c))\nimprimir(dm(-7, -9223372036854775807 - 1, c))\nimprimir(dm(1000, 1, c))\nimprimir(dm(1000, 2, c))\nimprimir(dm(1000, 3, c))\nimprimir(dm(1000, 7, c))\nimprimir(dm(1000, -1, c))\nimprimir(dm(1000, -2, c))\nimprimir(dm(1000, -7, c))\nimprimir(dm(1000, 1000, c))\nimprimir(dm(1000, 2147483647, c))\nimprimir(dm(1000, 2147483648, c))\nimprimir(dm(1000, 4294967295, c))\nimprimir(dm(1000, 4294967296, c))\nimprimir(dm(1000, 4294967297, c))\nimprimir(dm(1000, -4294967296, c))\nimprimir(dm(1000, 1099511627779, c))\nimprimir(dm(1000, -1099511627781, c))\nimprimir(dm(1000, 9223372036854775807, c))\nimprimir(dm(1000, -9223372036854775807, c))\nimprimir(dm(1000, -9223372036854775807 - 1, c))\nimprimir(dm(2147483647, 1, c))\nimprimir(dm(2147483647, 2, c))\nimprimir(dm(2147483647, 3, c))\nimprimir(dm(2147483647, 7, c))\nimprimir(dm(2147483647, -1, c))\nimprimir(dm(2147483647, -2, c))\nimprimir(dm(2147483647, -7, c))\nimprimir(dm(2147483647, 1000, c))\nimprimir(dm(2147483647, 2147483647, c))\nimprimir(dm(2147483647, 2147483648, c))\nimprimir(dm(2147483647, 4294967295, c))\nimprimir(dm(2147483647, 4294967296, c))\nimprimir(dm(2147483647, 4294967297, c))\nimprimir(dm(2147483647, -4294967296, c))\nimprimir(dm(2147483647, 1099511627779, c))\nimprimir(dm(2147483647, -1099511627781, c))\nimprimir(dm(2147483647, 9223372036854775807, c))\nimprimir(dm(2147483647, -9223372036854775807, c))\nimprimir(dm(2147483647, -9223372036854775807 - 1, c))\nimprimir(dm(2147483648, 1, c))\nimprimir(dm(2147483648, 2, c))\nimprimir(dm(2147483648, 3, c))\nimprimir(dm(2147483648, 7, c))\nimprimir(dm(2147483648, -1, c))\nimprimir(dm(2147483648, -2, c))\nimprimir(dm(2147483648, -7, c))\nimprimir(dm(2147483648, 1000, c))\nimprimir(dm(2147483648, 2147483647, c))\nimprimir(dm(2147483648, 2147483648, c))\nimprimir(dm(2147483648, 4294967295, c))\nimprimir(dm(2147483648, 4294967296, c))\nimprimir(dm(2147483648, 4294967297, c))\nimprimir(dm(2147483648, -4294967296, c))\nimprimir(dm(2147483648, 1099511627779, c))\nimprimir(dm(2147483648, -1099511627781, c))\nimprimir(dm(2147483648, 9223372036854775807, c))\nimprimir(dm(2147483648, -9223372036854775807, c))\nimprimir(dm(2147483648, -9223372036854775807 - 1, c))\nimprimir(dm(4294967295, 1, c))\nimprimir(dm(4294967295, 2, c))\nimprimir(dm(4294967295, 3, c))\nimprimir(dm(4294967295, 7, c))\nimprimir(dm(4294967295, -1, c))\nimprimir(dm(4294967295, -2, c))\nimprimir(dm(4294967295, -7, c))\nimprimir(dm(4294967295, 1000, c))\nimprimir(dm(4294967295, 2147483647, c))\nimprimir(dm(4294967295, 2147483648, c))\nimprimir(dm(4294967295, 4294967295, c))\nimprimir(dm(4294967295, 4294967296, c))\nimprimir(dm(4294967295, 4294967297, c))\nimprimir(dm(4294967295, -4294967296, c))\nimprimir(dm(4294967295, 1099511627779, c))\nimprimir(dm(4294967295, -1099511627781, c))\nimprimir(dm(4294967295, 9223372036854775807, c))\nimprimir(dm(4294967295, -9223372036854775807, c))\nimprimir(dm(4294967295, -9223372036854775807 - 1, c))\nimprimir(dm(4294967296, 1, c))\nimprimir(dm(4294967296, 2, c))\nimprimir(dm(4294967296, 3, c))\nimprimir(dm(4294967296, 7, c))\nimprimir(dm(4294967296, -1, c))\nimprimir(dm(4294967296, -2, c))\nimprimir(dm(4294967296, -7, c))\nimprimir(dm(4294967296, 1000, c))\nimprimir(dm(4294967296, 2147483647, c))\nimprimir(dm(4294967296, 2147483648, c))\nimprimir(dm(4294967296, 4294967295, c))\nimprimir(dm(4294967296, 4294967296, c))\nimprimir(dm(4294967296, 4294967297, c))\nimprimir(dm(4294967296, -4294967296, c))\nimprimir(dm(4294967296, 1099511627779, c))\nimprimir(dm(4294967296, -1099511627781, c))\nimprimir(dm(4294967296, 9223372036854775807, c))\nimprimir(dm(4294967296, -9223372036854775807, c))\nimprimir(dm(4294967296, -9223372036854775807 - 1, c))\nimprimir(dm(4294967297, 1, c))\nimprimir(dm(4294967297, 2, c))\nimprimir(dm(4294967297, 3, c))\nimprimir(dm(4294967297, 7, c))\nimprimir(dm(4294967297, -1, c))\nimprimir(dm(4294967297, -2, c))\nimprimir(dm(4294967297, -7, c))\nimprimir(dm(4294967297, 1000, c))\nimprimir(dm(4294967297, 2147483647, c))\nimprimir(dm(4294967297, 2147483648, c))\nimprimir(dm(4294967297, 4294967295, c))\nimprimir(dm(4294967297, 4294967296, c))\nimprimir(dm(4294967297, 4294967297, c))\nimprimir(dm(4294967297, -4294967296, c))\nimprimir(dm(4294967297, 1099511627779, c))\nimprimir(dm(4294967297, -1099511627781, c))\nimprimir(dm(4294967297, 9223372036854775807, c))\nimprimir(dm(4294967297, -9223372036854775807, c))\nimprimir(dm(4294967297, -9223372036854775807 - 1, c))\nimprimir(dm(-4294967296, 1, c))\nimprimir(dm(-4294967296, 2, c))\nimprimir(dm(-4294967296, 3, c))\nimprimir(dm(-4294967296, 7, c))\nimprimir(dm(-4294967296, -1, c))\nimprimir(dm(-4294967296, -2, c))\nimprimir(dm(-4294967296, -7, c))\nimprimir(dm(-4294967296, 1000, c))\nimprimir(dm(-4294967296, 2147483647, c))\nimprimir(dm(-4294967296, 2147483648, c))\nimprimir(dm(-4294967296, 4294967295, c))\nimprimir(dm(-4294967296, 4294967296, c))\nimprimir(dm(-4294967296, 4294967297, c))\nimprimir(dm(-4294967296, -4294967296, c))\nimprimir(dm(-4294967296, 1099511627779, c))\nimprimir(dm(-4294967296, -1099511627781, c))\nimprimir(dm(-4294967296, 9223372036854775807, c))\nimprimir(dm(-4294967296, -9223372036854775807, c))\nimprimir(dm(-4294967296, -9223372036854775807 - 1, c))\nimprimir(dm(1099511627779, 1, c))\nimprimir(dm(1099511627779, 2, c))\nimprimir(dm(1099511627779, 3, c))\nimprimir(dm(1099511627779, 7, c))\nimprimir(dm(1099511627779, -1, c))\nimprimir(dm(1099511627779, -2, c))\nimprimir(dm(1099511627779, -7, c))\nimprimir(dm(1099511627779, 1000, c))\nimprimir(dm(1099511627779, 2147483647, c))\nimprimir(dm(1099511627779, 2147483648, c))\nimprimir(dm(1099511627779, 4294967295, c))\nimprimir(dm(1099511627779, 4294967296, c))\nimprimir(dm(1099511627779, 4294967297, c))\nimprimir(dm(1099511627779, -4294967296, c))\nimprimir(dm(1099511627779, 1099511627779, c))\nimprimir(dm(1099511627779, -1099511627781, c))\nimprimir(dm(1099511627779, 9223372036854775807, c))\nimprimir(dm(1099511627779, -9223372036854775807, c))\nimprimir(dm(1099511627779, -9223372036854775807 - 1, c))\nimprimir(dm(-1099511627781, 1, c))\nimprimir(dm(-1099511627781, 2, c))\nimprimir(dm(-1099511627781, 3, c))\nimprimir(dm(-1099511627781, 7, c))\nimprimir(dm(-1099511627781, -1, c))\nimprimir(dm(-1099511627781, -2, c))\nimprimir(dm(-1099511627781, -7, c))\nimprimir(dm(-1099511627781, 1000, c))\nimprimir(dm(-1099511627781, 2147483647, c))\nimprimir(dm(-1099511627781, 2147483648, c))\nimprimir(dm(-1099511627781, 4294967295, c))\nimprimir(dm(-1099511627781, 4294967296, c))\nimprimir(dm(-1099511627781, 4294967297, c))\nimprimir(dm(-1099511627781, -4294967296, c))\nimprimir(dm(-1099511627781, 1099511627779, c))\nimprimir(dm(-1099511627781, -1099511627781, c))\nimprimir(dm(-1099511627781, 9223372036854775807, c))\nimprimir(dm(-1099511627781, -9223372036854775807, c))\nimprimir(dm(-1099511627781, -9223372036854775807 - 1, c))\nimprimir(dm(9223372036854775807, 1, c))\nimprimir(dm(9223372036854775807, 2, c))\nimprimir(dm(9223372036854775807, 3, c))\nimprimir(dm(9223372036854775807, 7, c))\nimprimir(dm(9223372036854775807, -1, c))\nimprimir(dm(9223372036854775807, -2, c))\nimprimir(dm(9223372036854775807, -7, c))\nimprimir(dm(9223372036854775807, 1000, c))\nimprimir(dm(9223372036854775807, 2147483647, c))\nimprimir(dm(9223372036854775807, 2147483648, c))\nimprimir(dm(9223372036854775807, 4294967295, c))\nimprimir(dm(9223372036854775807, 4294967296, c))\nimprimir(dm(9223372036854775807, 4294967297, c))\nimprimir(dm(9223372036854775807, -4294967296, c))\nimprimir(dm(9223372036854775807, 1099511627779, c))\nimprimir(dm(9223372036854775807, -1099511627781, c))\nimprimir(dm(9223372036854775807, 9223372036854775807, c))\nimprimir(dm(9223372036854775807, -9223372036854775807, c))\nimprimir(dm(9223372036854775807, -9223372036854775807 - 1, c))\nimprimir(dm(-9223372036854775807, 1, c))\nimprimir(dm(-9223372036854775807, 2, c))\nimprimir(dm(-9223372036854775807, 3, c))\nimprimir(dm(-9223372036854775807, 7, c))\nimprimir(dm(-9223372036854775807, -1, c))\nimprimir(dm(-9223372036854775807, -2, c))\nimprimir(dm(-9223372036854775807, -7, c))\nimprimir(dm(-9223372036854775807, 1000, c))\nimprimir(dm(-9223372036854775807, 2147483647, c))\nimprimir(dm(-9223372036854775807, 2147483648, c))\nimprimir(dm(-9223372036854775807, 4294967295, c))\nimprimir(dm(-9223372036854775807, 4294967296, c))\nimprimir(dm(-9223372036854775807, 4294967297, c))\nimprimir(dm(-9223372036854775807, -4294967296, c))\nimprimir(dm(-9223372036854775807, 1099511627779, c))\nimprimir(dm(-9223372036854775807, -1099511627781, c))\nimprimir(dm(-9223372036854775807, 9223372036854775807, c))\nimprimir(dm(-9223372036854775807, -9223372036854775807, c))\nimprimir(dm(-9223372036854775807, -9223372036854775807 - 1, c))\nimprimir(dm(-9223372036854775807 - 1, 1, c))\nimprimir(dm(-9223372036854775807 - 1, 2, c))\nimprimir(dm(-9223372036854775807 - 1, 3, c))\nimprimir(dm(-9223372036854775807 - 1, 7, c))\nimprimir(dm(-9223372036854775807 - 1, -2, c))\nimprimir(dm(-9223372036854775807 - 1, -7, c))\nimprimir(dm(-9223372036854775807 - 1, 1000, c))\nimprimir(dm(-9223372036854775807 - 1, 2147483647, c))\nimprimir(dm(-9223372036854775807 - 1, 2147483648, c))\nimprimir(dm(-9223372036854775807 - 1, 4294967295, c))\nimprimir(dm(-9223372036854775807 - 1, 4294967296, c))\nimprimir(dm(-9223372036854775807 - 1, 4294967297, c))\nimprimir(dm(-9223372036854775807 - 1, -4294967296, c))\nimprimir(dm(-9223372036854775807 - 1, 1099511627779, c))\nimprimir(dm(-9223372036854775807 - 1, -1099511627781, c))\nimprimir(dm(-9223372036854775807 - 1, 9223372036854775807, c))\nimprimir(dm(-9223372036854775807 - 1, -9223372036854775807, c))\nimprimir(dm(-9223372036854775807 - 1, -9223372036854775807 - 1, c))\n";
    assert_eq!(ok(src), "0 0\n0 0\n0 0\n0 0\n0 0\n0 0\n0 0\n0 0\n0 0\n0 0\n0 0\n0 0\n0 0\n0 0\n0 0\n0 0\n0 0\n0 0\n0 0\n1 0\n0 1\n0 1\n0 1\n-1 0\n-1 -1\n-1 -6\n0 1\n0 1\n0 1\n0 1\n0 1\n0 1\n-1 -4294967295\n0 1\n-1 -1099511627780\n0 1\n-1 -9223372036854775806\n-1 -9223372036854775807\n2 0\n1 0\n0 2\n0 2\n-2 0\n-1 0\n-1 -5\n0 2\n0 2\n0 2\n0 2\n0 2\n0 2\n-1 -4294967294\n0 2\n-1 -1099511627779\n0 2\n-1 -9223372036854775805\n-1 -9223372036854775806\n3 0\n1 1\n1 0\n0 3\n-3 0\n-2 -1\n-1 -4\n0 3\n0 3\n0 3\n0 3\n0 3\n0 3\n-1 -4294967293\n0 3\n-1 -1099511627778\n0 3\n-1 -9223372036854775804\n-1 -9223372036854775805\n7 0\n3 1\n2 1\n1 0\n-7 0\n-4 -1\n-1 0\n0 7\n0 7\n0 7\n0 7\n0 7\n0 7\n-1 -4294967289\n0 7\n-1 -1099511627774\n0 7\n-1 -9223372036854775800\n-1 -9223372036854775801\n-1 0\n-1 1\n-1 2\n-1 6\n1 0\n0 -1\n0 -1\n-1 999\n-1 2147483646\n-1 2147483647\n-1 4294967294\n-1 4294967295\n-1 4294967296\n0 -1\n-1 1099511627778\n0 -1\n-1 9223372036854775806\n0 -1\n0 -1\n-2 0\n-1 0\n-1 1\n-1 5\n2 0\n1 0\n0 -2\n-1 998\n-1 2147483645\n-1 2147483646\n-1 4294967293\n-1 4294967294\n-1 4294967295\n0 -2\n-1 1099511627777\n0 -2\n-1 9223372036854775805\n0 -2\n0 -2\n-7 0\n-4 1\n-3 2\n-1 0\n7 0\n3 -1\n1 0\n-1 993\n-1 2147483640\n-1 2147483641\n-1 4294967288\n-1 4294967289\n-1 4294967290\n0 -7\n-1 1099511627772\n0 -7\n-1 9223372036854775800\n0 -7\n0 -7\n1000 0\n500 0\n333 1\n142 6\n-1000 0\n-500 0\n-143 -1\n1 0\n0 1000\n0 1000\n0 1000\n0 1000\n0 1000\n-1 -4294966296\n0 1000\n-1 -1099511626781\n0 1000\n-1 -9223372036854774807\n-1 -9223372036854774808\n2147483647 0\n1073741823 1\n715827882 1\n306783378 1\n-2147483647 0\n-1073741824 -1\n-306783379 -6\n2147483 647\n1 0\n0 2147483647\n0 2147483647\n0 2147483647\n0 2147483647\n-1 -2147483649\n0 2147483647\n-1 -1097364144134\n0 2147483647\n-1 -9223372034707292160\n-1 -9223372034707292161\n2147483648 0\n1073741824 0\n715827882 2\n306783378 2\n-2147483648 0\n-1073741824 0\n-306783379 -5\n2147483 648\n1 1\n1 0\n0 2147483648\n0 2147483648\n0 2147483648\n-1 -2147483648\n0 2147483648\n-1 -1097364144133\n0 2147483648\n-1 -9223372034707292159\n-1 -9223372034707292160\n4294967295 0\n2147483647 1\n1431655765 0\n613566756 3\n-4294967295 0\n-2147483648 -1\n-613566757 -4\n4294967 295\n2 1\n1 2147483647\n1 0\n0 4294967295\n0 4294967295\n-1 -1\n0 4294967295\n-1 -1095216660486\n0 4294967295\n-1 -9223372032559808512\n-1 -9223372032559808513\n4294967296 0\n2147483648 0\n1431655765 1\n613566756 4\n-4294967296 0\n-2147483648 0\n-613566757 -3\n4294967 296\n2 2\n2 0\n1 1\n1 0\n0 4294967296\n-1 0\n0 4294967296\n-1 -1095216660485\n0 4294967296\n-1 -9223372032559808511\n-1 -9223372032559808512\n4294967297 0\n2147483648 1\n1431655765 2\n613566756 5\n-4294967297 0\n-2147483649 -1\n-613566757 -2\n4294967 297\n2 3\n2 1\n1 2\n1 1\n1 0\n-2 -4294967295\n0 4294967297\n-1 -1095216660484\n0 4294967297\n-1 -9223372032559808510\n-1 -9223372032559808511\n-4294967296 0\n-2147483648 0\n-1431655766 2\n-613566757 3\n4294967296 0\n2147483648 0\n613566756 -4\n-4294968 704\n-3 2147483645\n-2 0\n-2 4294967294\n-1 0\n-1 1\n1 0\n-1 1095216660483\n0 -4294967296\n-1 9223372032559808511\n0 -4294967296\n0 -4294967296\n1099511627779 0\n549755813889 1\n366503875926 1\n157073089682 5\n-1099511627779 0\n-549755813890 -1\n-157073089683 -2\n1099511627 779\n512 515\n512 3\n256 259\n256 3\n255 4294967044\n-257 -4294967293\n1 0\n-1 -2\n0 1099511627779\n-1 -9223370937343148028\n-1 -9223370937343148029\n-1099511627781 0\n-549755813891 1\n-366503875927 0\n-157073089683 0\n1099511627781 0\n549755813890 -1\n157073089683 0\n-1099511628 219\n-513 2147483130\n-513 2147483643\n-257 4294967034\n-257 4294967291\n-256 251\n256 -5\n-2 1099511627777\n1 0\n-1 9223370937343148026\n0 -1099511627781\n0 -1099511627781\n9223372036854775807 0\n4611686018427387903 1\n3074457345618258602 1\n1317624576693539401 0\n-9223372036854775807 0\n-4611686018427387904 -1\n-1317624576693539401 0\n9223372036854775 807\n4294967298 1\n4294967295 2147483647\n2147483648 2147483647\n2147483647 4294967295\n2147483647 2147483648\n-2147483648 -1\n8388607 1099486461954\n-8388608 -41943041\n1 0\n-1 0\n-1 -1\n-9223372036854775807 0\n-4611686018427387904 1\n-3074457345618258603 2\n-1317624576693539401 0\n9223372036854775807 0\n4611686018427387903 -1\n1317624576693539401 0\n-9223372036854776 193\n-4294967299 2147483646\n-4294967296 1\n-2147483649 2147483648\n-2147483648 1\n-2147483648 2147483649\n2147483647 -4294967295\n-8388608 25165825\n8388607 -1099469684740\n-1 0\n1 0\n0 -9223372036854775807\n-9223372036854775808 0\n-4611686018427387904 0\n-3074457345618258603 1\n-1317624576693539402 6\n4611686018427387904 0\n1317624576693539401 -1\n-9223372036854776 192\n-4294967299 2147483645\n-4294967296 0\n-2147483649 2147483647\n-2147483648 0\n-2147483648 2147483648\n2147483648 0\n-8388608 25165824\n8388607 -1099469684741\n-2 9223372036854775806\n1 -1\n1 0\n");
    let d = "c = entero(ahora()) // 4000000000000\nfunc d(a: entero, b: entero, c: entero) -> entero:\n    devolver (a + c) // (b + c) + (a + c) % (b + c)\n";
    error_contiene(&format!("{d}imprimir(d(-9223372036854775807 - 1, -1, c))\n"), "desbordamiento");
    error_contiene(&format!("{d}imprimir(d(5, 0, c))\n"), "cero");
    error_contiene(&format!("{d}imprimir(d(-5, 0, c))\n"), "cero");
}

#[test]
fn division_y_resto_por_constantes_coinciden_con_python() {
    // Con un divisor constante (positivo o negativo, pequeño o de 64 bits) el JIT no comprueba nada y deja
    // que Cranelift use una multiplicación: el resultado debe seguir siendo el de Python.
    let src = "c = entero(ahora()) // 4000000000000\nfunc f0(a: entero) -> texto:\n    devolver texto(a // 1) + \" \" + texto(a % 1)\nfunc f1(a: entero) -> texto:\n    devolver texto(a // 2) + \" \" + texto(a % 2)\nfunc f2(a: entero) -> texto:\n    devolver texto(a // 3) + \" \" + texto(a % 3)\nfunc f3(a: entero) -> texto:\n    devolver texto(a // (-2)) + \" \" + texto(a % (-2))\nfunc f4(a: entero) -> texto:\n    devolver texto(a // (-3)) + \" \" + texto(a % (-3))\nfunc f5(a: entero) -> texto:\n    devolver texto(a // 7) + \" \" + texto(a % 7)\nfunc f6(a: entero) -> texto:\n    devolver texto(a // 1000) + \" \" + texto(a % 1000)\nfunc f7(a: entero) -> texto:\n    devolver texto(a // (-1000)) + \" \" + texto(a % (-1000))\nfunc f8(a: entero) -> texto:\n    devolver texto(a // 4294967301) + \" \" + texto(a % 4294967301)\nfunc f9(a: entero) -> texto:\n    devolver texto(a // (-9223372036854775807 - 1)) + \" \" + texto(a % (-9223372036854775807 - 1))\nfunc f10(a: entero) -> texto:\n    devolver texto(a // 9223372036854775807) + \" \" + texto(a % 9223372036854775807)\nimprimir(f0(0 + c))\nimprimir(f0(1 + c))\nimprimir(f0(2 + c))\nimprimir(f0(3 + c))\nimprimir(f0(7 + c))\nimprimir(f0(-1 + c))\nimprimir(f0(-2 + c))\nimprimir(f0(-7 + c))\nimprimir(f0(1000 + c))\nimprimir(f0(-1001 + c))\nimprimir(f0(4294967296 + c))\nimprimir(f0(9223372036854775807 + c))\nimprimir(f0(-9223372036854775807 + c))\nimprimir(f0(-9223372036854775807 - 1 + c))\nimprimir(f1(0 + c))\nimprimir(f1(1 + c))\nimprimir(f1(2 + c))\nimprimir(f1(3 + c))\nimprimir(f1(7 + c))\nimprimir(f1(-1 + c))\nimprimir(f1(-2 + c))\nimprimir(f1(-7 + c))\nimprimir(f1(1000 + c))\nimprimir(f1(-1001 + c))\nimprimir(f1(4294967296 + c))\nimprimir(f1(9223372036854775807 + c))\nimprimir(f1(-9223372036854775807 + c))\nimprimir(f1(-9223372036854775807 - 1 + c))\nimprimir(f2(0 + c))\nimprimir(f2(1 + c))\nimprimir(f2(2 + c))\nimprimir(f2(3 + c))\nimprimir(f2(7 + c))\nimprimir(f2(-1 + c))\nimprimir(f2(-2 + c))\nimprimir(f2(-7 + c))\nimprimir(f2(1000 + c))\nimprimir(f2(-1001 + c))\nimprimir(f2(4294967296 + c))\nimprimir(f2(9223372036854775807 + c))\nimprimir(f2(-9223372036854775807 + c))\nimprimir(f2(-9223372036854775807 - 1 + c))\nimprimir(f3(0 + c))\nimprimir(f3(1 + c))\nimprimir(f3(2 + c))\nimprimir(f3(3 + c))\nimprimir(f3(7 + c))\nimprimir(f3(-1 + c))\nimprimir(f3(-2 + c))\nimprimir(f3(-7 + c))\nimprimir(f3(1000 + c))\nimprimir(f3(-1001 + c))\nimprimir(f3(4294967296 + c))\nimprimir(f3(9223372036854775807 + c))\nimprimir(f3(-9223372036854775807 + c))\nimprimir(f3(-9223372036854775807 - 1 + c))\nimprimir(f4(0 + c))\nimprimir(f4(1 + c))\nimprimir(f4(2 + c))\nimprimir(f4(3 + c))\nimprimir(f4(7 + c))\nimprimir(f4(-1 + c))\nimprimir(f4(-2 + c))\nimprimir(f4(-7 + c))\nimprimir(f4(1000 + c))\nimprimir(f4(-1001 + c))\nimprimir(f4(4294967296 + c))\nimprimir(f4(9223372036854775807 + c))\nimprimir(f4(-9223372036854775807 + c))\nimprimir(f4(-9223372036854775807 - 1 + c))\nimprimir(f5(0 + c))\nimprimir(f5(1 + c))\nimprimir(f5(2 + c))\nimprimir(f5(3 + c))\nimprimir(f5(7 + c))\nimprimir(f5(-1 + c))\nimprimir(f5(-2 + c))\nimprimir(f5(-7 + c))\nimprimir(f5(1000 + c))\nimprimir(f5(-1001 + c))\nimprimir(f5(4294967296 + c))\nimprimir(f5(9223372036854775807 + c))\nimprimir(f5(-9223372036854775807 + c))\nimprimir(f5(-9223372036854775807 - 1 + c))\nimprimir(f6(0 + c))\nimprimir(f6(1 + c))\nimprimir(f6(2 + c))\nimprimir(f6(3 + c))\nimprimir(f6(7 + c))\nimprimir(f6(-1 + c))\nimprimir(f6(-2 + c))\nimprimir(f6(-7 + c))\nimprimir(f6(1000 + c))\nimprimir(f6(-1001 + c))\nimprimir(f6(4294967296 + c))\nimprimir(f6(9223372036854775807 + c))\nimprimir(f6(-9223372036854775807 + c))\nimprimir(f6(-9223372036854775807 - 1 + c))\nimprimir(f7(0 + c))\nimprimir(f7(1 + c))\nimprimir(f7(2 + c))\nimprimir(f7(3 + c))\nimprimir(f7(7 + c))\nimprimir(f7(-1 + c))\nimprimir(f7(-2 + c))\nimprimir(f7(-7 + c))\nimprimir(f7(1000 + c))\nimprimir(f7(-1001 + c))\nimprimir(f7(4294967296 + c))\nimprimir(f7(9223372036854775807 + c))\nimprimir(f7(-9223372036854775807 + c))\nimprimir(f7(-9223372036854775807 - 1 + c))\nimprimir(f8(0 + c))\nimprimir(f8(1 + c))\nimprimir(f8(2 + c))\nimprimir(f8(3 + c))\nimprimir(f8(7 + c))\nimprimir(f8(-1 + c))\nimprimir(f8(-2 + c))\nimprimir(f8(-7 + c))\nimprimir(f8(1000 + c))\nimprimir(f8(-1001 + c))\nimprimir(f8(4294967296 + c))\nimprimir(f8(9223372036854775807 + c))\nimprimir(f8(-9223372036854775807 + c))\nimprimir(f8(-9223372036854775807 - 1 + c))\nimprimir(f9(0 + c))\nimprimir(f9(1 + c))\nimprimir(f9(2 + c))\nimprimir(f9(3 + c))\nimprimir(f9(7 + c))\nimprimir(f9(-1 + c))\nimprimir(f9(-2 + c))\nimprimir(f9(-7 + c))\nimprimir(f9(1000 + c))\nimprimir(f9(-1001 + c))\nimprimir(f9(4294967296 + c))\nimprimir(f9(9223372036854775807 + c))\nimprimir(f9(-9223372036854775807 + c))\nimprimir(f9(-9223372036854775807 - 1 + c))\nimprimir(f10(0 + c))\nimprimir(f10(1 + c))\nimprimir(f10(2 + c))\nimprimir(f10(3 + c))\nimprimir(f10(7 + c))\nimprimir(f10(-1 + c))\nimprimir(f10(-2 + c))\nimprimir(f10(-7 + c))\nimprimir(f10(1000 + c))\nimprimir(f10(-1001 + c))\nimprimir(f10(4294967296 + c))\nimprimir(f10(9223372036854775807 + c))\nimprimir(f10(-9223372036854775807 + c))\nimprimir(f10(-9223372036854775807 - 1 + c))\n";
    assert_eq!(ok(src), "0 0\n1 0\n2 0\n3 0\n7 0\n-1 0\n-2 0\n-7 0\n1000 0\n-1001 0\n4294967296 0\n9223372036854775807 0\n-9223372036854775807 0\n-9223372036854775808 0\n0 0\n0 1\n1 0\n1 1\n3 1\n-1 1\n-1 0\n-4 1\n500 0\n-501 1\n2147483648 0\n4611686018427387903 1\n-4611686018427387904 1\n-4611686018427387904 0\n0 0\n0 1\n0 2\n1 0\n2 1\n-1 2\n-1 1\n-3 2\n333 1\n-334 1\n1431655765 1\n3074457345618258602 1\n-3074457345618258603 2\n-3074457345618258603 1\n0 0\n-1 -1\n-1 0\n-2 -1\n-4 -1\n0 -1\n1 0\n3 -1\n-500 0\n500 -1\n-2147483648 0\n-4611686018427387904 -1\n4611686018427387903 -1\n4611686018427387904 0\n0 0\n-1 -2\n-1 -1\n-1 0\n-3 -2\n0 -1\n0 -2\n2 -1\n-334 -2\n333 -2\n-1431655766 -2\n-3074457345618258603 -2\n3074457345618258602 -1\n3074457345618258602 -2\n0 0\n0 1\n0 2\n0 3\n1 0\n-1 6\n-1 5\n-1 0\n142 6\n-143 0\n613566756 4\n1317624576693539401 0\n-1317624576693539401 0\n-1317624576693539402 6\n0 0\n0 1\n0 2\n0 3\n0 7\n-1 999\n-1 998\n-1 993\n1 0\n-2 999\n4294967 296\n9223372036854775 807\n-9223372036854776 193\n-9223372036854776 192\n0 0\n-1 -999\n-1 -998\n-1 -997\n-1 -993\n0 -1\n0 -2\n0 -7\n-1 0\n1 -1\n-4294968 -704\n-9223372036854776 -193\n9223372036854775 -807\n9223372036854775 -808\n0 0\n0 1\n0 2\n0 3\n0 7\n-1 4294967300\n-1 4294967299\n-1 4294967294\n0 1000\n-1 4294966300\n0 4294967296\n2147483645 2147483662\n-2147483646 2147483639\n-2147483646 2147483638\n0 0\n-1 -9223372036854775807\n-1 -9223372036854775806\n-1 -9223372036854775805\n-1 -9223372036854775801\n0 -1\n0 -2\n0 -7\n-1 -9223372036854774808\n0 -1001\n-1 -9223372032559808512\n-1 -1\n0 -9223372036854775807\n1 0\n0 0\n0 1\n0 2\n0 3\n0 7\n-1 9223372036854775806\n-1 9223372036854775805\n-1 9223372036854775800\n0 1000\n-1 9223372036854774806\n0 4294967296\n1 0\n-1 0\n-2 9223372036854775806\n");
    // Las constantes 0 y -1 siguen comprobándose.
    error_contiene("c = entero(ahora()) // 4000000000000\nfunc f(a: entero) -> entero:\n    devolver a % 0\nimprimir(f(5 + c))\n", "cero");
    error_contiene("c = entero(ahora()) // 4000000000000\nfunc f(a: entero) -> entero:\n    devolver a // -1\nimprimir(f(-9223372036854775807 - 1 + c))\n", "desbordamiento");
}

#[test]
fn agregar_en_linea_y_al_ampliar_la_lista() {
    // Se cruzan muchas ampliaciones de capacidad (escritura en línea y llamada al runtime), con enteros,
    // decimales y textos (que deben liberarse), y agregar a una lista sin crear sigue siendo un error.
    let src = "n: lista[entero] = []\nd: lista[decimal] = []\nt: lista[texto] = []\npara i en rango(1000):\n    agregar(n, i * i)\n    agregar(d, i / 2)\n    agregar(t, \"x\" + texto(i))\nsuma = 0\npara v en n:\n    suma += v\nimprimir(largo(n), suma, d[999], t[0], t[999], largo(t))\n";
    assert_eq!(ok_jit(src), "1000 332833500 499.5 x0 x999 1000\n");
}

#[test]
fn concatenar_listas_crea_una_lista_nueva() {
    // Con números, textos, booleanos, estructuras y listas de listas; con temporales (que deben soltarse:
    // `ok_jit` exige que no quede nada vivo) y sin tocar las listas originales.
    let src = "\
estructura P:
    x: entero
func pares() -> lista[entero]:
    devolver [2, 4]
a = [1, 2]
b = [3]
c = a + b
agregar(a, 9)
imprimir(c, a, b, a + a, [] + b, b + [], pares() + pares())
imprimir([1.5] + [2.0], [\"x\", \"y\"] + dividir(\"z,w\", \",\"), [verdadero] + [falso])
t = [\"uno\"]
u = t + t + [\"dos\"]
t[0] = \"cambiado\"
imprimir(u, t)
ps = [P(1)] + [P(2), P(3)]
ps[0].x = 10
imprimir(ps, largo(ps))
m = [[1], [2]] + [[3, 4]]
agregar(m[0], 5)
imprimir(m, m + m == [[1, 5], [2], [3, 4], [1, 5], [2], [3, 4]])
si falso:
    sin_crear = [1]
imprimir(sin_crear + [7])
";
    assert_eq!(
        ok_jit(src),
        "[1, 2, 3] [1, 2, 9] [3] [1, 2, 9, 1, 2, 9] [3] [3] [2, 4, 2, 4]\n[1.5, 2.0] ['x', 'y', 'z', 'w'] [verdadero, falso]\n['uno', 'uno', 'dos'] ['cambiado']\n[P(x=10), P(x=2), P(x=3)] 3\n[[1, 5], [2], [3, 4]] verdadero\n[7]\n"
    );
}

#[test]
fn mas_igual_con_listas_las_amplia_en_el_sitio() {
    // Como `extend` en Python: quien comparte la lista ve el cambio. También con campos, índices, globales y `a += a`.
    let src = "\
estructura Caja:
    cosas: lista[texto]
global g = [1]
func crecer():
    g += [2, 3]
a = [1, 2]
alias = a
a += [3]
a += a
imprimir(a, alias)
c = Caja([\"a\"])
c.cosas += [\"b\"]
m = [[1], [2]]
m[1] += [20, 30]
crecer()
imprimir(c, m, g)
n = 0
copia = a
a = a + [0]
imprimir(largo(a), largo(copia))
";
    assert_eq!(
        ok_jit(src),
        "[1, 2, 3, 1, 2, 3] [1, 2, 3, 1, 2, 3]\nCaja(cosas=['a', 'b']) [[1], [2, 20, 30]] [1, 2, 3]\n7 6\n"
    );
}

#[test]
fn concatenar_listas_errores() {
    error_jit("imprimir([1] + [1.0])\n", "no se puede usar `+` entre lista[entero] y lista[decimal]");
    error_jit("imprimir([1] + 1)\n", "no se puede usar `+`");
    error_jit("imprimir([1] - [1])\n", "no se puede usar `-`");
    error_jit("a = [1]\na += [\"x\"]\n", "no se puede usar `+`");
    error_jit("a = [1]\na *= [2]\n", "no se puede usar `*`");
    error_jit("si falso:\n    xs = [1]\nxs += [1]\n", "no se ha creado todavía");
}

#[test]
fn comparar_estructuras_campo_a_campo() {
    // Como las `dataclass` de Python: dos objetos del mismo tipo son iguales si lo son todos sus campos, a fondo
    // (estructuras dentro de estructuras, listas, textos, decimales, enumeraciones). Sin fugas con temporales.
    let src = "\
enumeracion Color:
    rojo
    azul
estructura Punto:
    x: entero
    z: decimal
estructura Figura:
    nombre: texto
    color: Color
    puntos: lista[Punto]
    centro: Punto
func origen() -> Punto:
    devolver Punto(0, 0.0)
a = Punto(1, 2.5)
b = Punto(1, 2.5)
imprimir(a == b, a != b, a == Punto(1, 2.0), a == a, origen() == Punto(0, 0.0), origen() != origen())
f = Figura(\"t\", Color.rojo, [a, b], origen())
g = Figura(\"t\", Color.rojo, [Punto(1, 2.5), Punto(1, 2.5)], Punto(0, 0.0))
imprimir(f == g, [f] == [g], [a, b] == [b, a], [[a]] == [[Punto(1, 2.5)]])
g.color = Color.azul
imprimir(f == g)
g.color = Color.rojo
g.puntos[1].x = 7
imprimir(f == g, f.puntos[1] == b)
g.puntos[1].x = 1
g.centro.z = 0.5
imprimir(f != g)
si a == b y [a] != []:
    imprimir(\"iguales\")
";
    assert_eq!(ok_jit(src), "verdadero falso falso verdadero verdadero falso\nverdadero verdadero verdadero verdadero\nfalso\nfalso verdadero\nverdadero\niguales\n");
}

#[test]
fn comparar_estructuras_que_se_contienen_por_listas() {
    // Una estructura puede contenerse a sí misma a través de una lista (un árbol); con datos circulares la
    // comparación es un error, no un desbordamiento de pila.
    let arbol = "\
estructura Nodo:
    valor: entero
    hijos: lista[Nodo]
a = Nodo(1, [Nodo(2, []), Nodo(3, [Nodo(4, [])])])
b = Nodo(1, [Nodo(2, []), Nodo(3, [Nodo(4, [])])])
imprimir(a == b)
b.hijos[1].hijos[0].valor = 5
imprimir(a == b)
";
    assert_eq!(ok_jit(arbol), "verdadero\nfalso\n");
    let circular = "\
estructura Nodo:
    valor: entero
    hijos: lista[Nodo]
a = Nodo(1, [])
agregar(a.hijos, a)
b = Nodo(1, [])
agregar(b.hijos, b)
imprimir(a == a)
imprimir(a == b)
";
    let e = correr_con(circular, true).expect_err("se esperaba un error");
    assert!(e.contains("demasiado profunda"), "{e}");
}

#[test]
fn comparar_estructuras_errores() {
    let p = "estructura P:\n    a: entero\nestructura Q:\n    a: entero\n";
    error_jit(&format!("{p}imprimir(P(1) == Q(1))\n"), "no se puede usar `==` entre P y Q");
    error_jit(&format!("{p}imprimir(P(1) < P(2))\n"), "no se puede usar `<`");
    error_jit(&format!("{p}imprimir(P(1) == 1)\n"), "no se puede usar `==`");
    error_jit("estructura D:\n    d: diccionario[texto, entero]\nimprimir(D({}) == D({}))\n", "no se puede usar `==` entre D y D");
    error_jit(&format!("{p}si falso:\n    x = P(1)\nimprimir(x == P(1))\n"), "todavía no tiene valor");
}

#[test]
fn listas_y_diccionarios_de_enumeraciones() {
    // Las variantes se imprimen con su nombre también dentro de listas, diccionarios, estructuras y listas de listas.
    let src = "\
enumeracion Color:
    rojo
    verde
    azul
estructura Semaforo:
    luces: lista[Color]
func calidos() -> lista[Color]:
    devolver [Color.rojo]
func cuenta(cs: lista[Color], buscado: Color) -> entero:
    n = 0
    para c en cs:
        si c == buscado:
            n += 1
    devolver n
cs = [Color.rojo, Color.azul]
agregar(cs, Color.verde)
cs[1] = Color.rojo
imprimir(cs, largo(cs), cs[0], texto(cs), cuenta(cs, Color.rojo))
vacia: lista[Color] = []
imprimir(vacia, vacia == [], cs == [Color.rojo, Color.rojo, Color.verde], calidos() + [Color.azul])
cs += calidos()
imprimir(contiene(cs, Color.verde), contiene(vacia, Color.azul), sacar(cs), cs)
invertir(cs)
para c en cs:
    segun c:
        caso Color.rojo:
            imprimir(\"R\")
        sino:
            imprimir(c)
s = Semaforo([Color.verde, Color.rojo])
m = [[Color.azul], []]
agregar(m[1], Color.verde)
imprimir(s, s == Semaforo([Color.verde, Color.rojo]), m)
d: diccionario[texto, Color] = {\"cielo\": Color.azul}
d[\"hoja\"] = Color.verde
imprimir(d, d[\"cielo\"], valores(d))
";
    assert_eq!(
        ok_jit(src),
        "[Color.rojo, Color.rojo, Color.verde] 3 Color.rojo [Color.rojo, Color.rojo, Color.verde] 2\n\
         [] verdadero verdadero [Color.rojo, Color.azul]\n\
         verdadero falso Color.rojo [Color.rojo, Color.rojo, Color.verde]\n\
         Color.verde\nR\nR\n\
         Semaforo(luces=[Color.verde, Color.rojo]) verdadero [[Color.azul], [Color.verde]]\n\
         {'cielo': Color.azul, 'hoja': Color.verde} Color.azul [Color.azul, Color.verde]\n"
    );
}

#[test]
fn listas_de_enumeraciones_errores() {
    let e = "enumeracion Color:\n    rojo\nenumeracion Forma:\n    bola\n";
    error_jit(&format!("{e}cs = [Color.rojo, Forma.bola]\n"), "");
    error_jit(&format!("{e}cs = [Color.rojo]\nagregar(cs, 1)\n"), "");
    error_jit(&format!("{e}cs = [Color.rojo]\nordenar(cs)\n"), "no se puede ordenar una lista de Color");
    error_jit(&format!("{e}imprimir([Color.rojo] == [Forma.bola])\n"), "no se puede usar `==`");
    error_jit(&format!("{e}imprimir(contiene([Color.rojo], Forma.bola))\n"), "");
    error_jit(&format!("{e}cs: lista[Color] = [1]\n"), "");
}

#[test]
fn listas_vacias_dentro_de_un_literal_toman_el_tipo_de_las_demas() {
    assert_eq!(ok_jit("m = [[], [1], []]\nagregar(m[0], 5)\nimprimir(m, [[\"a\"], []] == [[\"a\"], []])\n"), "[[5], [1], []] verdadero\n");
    error_jit("m = [[], []]\n", "no se puede saber el tipo de una lista vacía");
}

#[test]
fn constructores_propios_con_crear() {
    // Con `crear`, `Nombre(...)` recibe sus argumentos (como `__init__`): los campos empiezan con su valor inicial
    // y `crear` los rellena o calcula. Las listas y diccionarios iniciales son nuevos en cada objeto.
    let src = "\
enumeracion Nivel:
    bajo
    alto
estructura Punto:
    x: entero
    y_: entero
estructura Cuenta:
    titular: texto
    saldo: decimal
    movimientos: lista[decimal]
    etiquetas: diccionario[texto, entero]
    activa: booleano
    nivel: Nivel
    origen: Punto
    func crear(este, titular: texto):
        este.titular = mayusculas(titular)
        este.activa = verdadero
    func ingresar(este, cantidad: decimal):
        agregar(este.movimientos, cantidad)
        este.saldo += cantidad
estructura Rect:
    ancho: entero
    alto: entero
    area: entero
    func crear(este, lado: entero):
        este.ancho = lado
        este.alto = lado
        este.area = lado * lado
a = Cuenta(\"ana\")
b = Cuenta(\"luis\")
a.ingresar(10)
a.etiquetas[\"x\"] = 1
imprimir(a.titular, a.saldo, a.movimientos, a.etiquetas, a.activa, a.nivel)
imprimir(b)
imprimir(Rect(3), Rect(2) == Rect(2), [Rect(1)])
b.origen = Punto(1, 2)
imprimir(b.origen.x)
";
    assert_eq!(
        ok_jit(src),
        "ANA 10.0 [10.0] {'x': 1} verdadero Nivel.bajo\n\
         Cuenta(titular='LUIS', saldo=0.0, movimientos=[], etiquetas={}, activa=verdadero, nivel=Nivel.bajo, origen=<sin valor>)\n\
         Rect(ancho=3, alto=3, area=9) verdadero [Rect(ancho=1, alto=1, area=1)]\n1\n"
    );
}

#[test]
fn constructores_propios_errores() {
    let r = "estructura R:\n    a: entero\n    func crear(este, a: entero):\n        este.a = a\n";
    error_jit(&format!("{r}imprimir(R(1, 2))\n"), "`R` espera 1 argumento, pero recibe 2");
    error_jit(&format!("{r}imprimir(R(\"x\"))\n"), "tipos incompatibles");
    error_jit("estructura R:\n    a: entero\n    func crear(este) -> entero:\n        devolver 1\n", "el constructor `crear` no devuelve nada");
    // Un campo de estructura que `crear` no rellena queda sin valor: usarlo es un error de ejecución.
    error_jit("estructura P:\n    x: entero\nestructura Q:\n    p: P\n    func crear(este):\n        pasar\nimprimir(Q().p.x)\n", "todavía no tiene valor");
}

#[test]
fn enumeraciones_con_datos() {
    // Variantes con y sin datos; `segun` que toma los datos (o los ignora con `_` o sin paréntesis); `==` por
    // contenido; dentro de listas, estructuras y diccionarios; textos y listas como datos (sin fugas).
    let src = "\
enumeracion Forma:
    circulo(radio: decimal)
    rect(ancho: decimal, alto: decimal)
    texto_libre(contenido: texto, marcas: lista[entero])
    vacia
estructura Capa:
    nombre: texto
    forma: Forma
func area(f: Forma) -> decimal:
    segun f:
        caso Forma.circulo(r):
            devolver 3.0 * r * r
        caso Forma.rect(a, b):
            devolver a * b
        caso Forma.texto_libre, Forma.vacia:
            devolver 0.0
func describir(f: Forma) -> texto:
    segun f:
        caso Forma.texto_libre(t, _):
            devolver \"texto: {t}\"
        sino:
            devolver \"forma de area {area(f)}\"
c = Forma.circulo(2)
formas = [c, Forma.rect(2.0, 3.5), Forma.vacia, Forma.texto_libre(\"hola\", [1, 2])]
imprimir(formas)
para f en formas:
    imprimir(area(f), describir(f))
imprimir(c == Forma.circulo(2.0), c != Forma.circulo(1.0), Forma.vacia == Forma.vacia, c == Forma.vacia)
imprimir(Capa(\"fondo\", Forma.rect(1, 1)), \"{c}\", texto(Forma.vacia))
d: diccionario[texto, Forma] = {\"a\": Forma.vacia}
d[\"b\"] = Forma.circulo(0.5)
imprimir(d)
segun formas[3]:
    caso Forma.texto_libre(t, ms):
        agregar(ms, 3)
        imprimir(t, ms)
    sino:
        pasar
imprimir(formas[3])
";
    assert_eq!(
        ok_jit(src),
        "[Forma.circulo(radio=2.0), Forma.rect(ancho=2.0, alto=3.5), Forma.vacia, Forma.texto_libre(contenido='hola', marcas=[1, 2])]\n\
         12.0 forma de area 12.0\n7.0 forma de area 7.0\n0.0 forma de area 0.0\n0.0 texto: hola\n\
         verdadero verdadero verdadero falso\n\
         Capa(nombre='fondo', forma=Forma.rect(ancho=1.0, alto=1.0)) Forma.circulo(radio=2.0) Forma.vacia\n\
         {'a': Forma.vacia, 'b': Forma.circulo(radio=0.5)}\n\
         hola [1, 2, 3]\nForma.texto_libre(contenido='hola', marcas=[1, 2, 3])\n"
    );
}

#[test]
fn enumeraciones_con_datos_errores() {
    let f = "enumeracion F:\n    c(r: decimal)\n    v\n";
    error_jit(&format!("{f}x = F.c()\n"), "lleva 1 dato (r), pero recibe 0");
    error_jit(&format!("{f}x = F.c\n"), "lleva 1 dato");
    error_jit(&format!("{f}x = F.v(1)\n"), "no lleva datos");
    error_jit(&format!("{f}x = F.c(\"a\")\n"), "tipos incompatibles");
    error_jit(&format!("{f}x = F.z\n"), "no tiene la variante `z`");
    error_jit(&format!("{f}x = F(1.0)\n"), "es una enumeración: se crea con una de sus variantes");
    error_jit(&format!("{f}x = F.v\nimprimir(x.r)\n"), "sus datos no se leen con `.`");
    error_jit(&format!("{f}x = F.v\nx.algo()\n"), "no tiene métodos");
    error_jit(&format!("{f}x = F.v\nsegun x:\n    caso F.c(r):\n        pasar\n"), "no cubre todas las variantes");
    error_jit(&format!("{f}x = F.v\nsegun x:\n    caso F.c(r, s):\n        pasar\n    sino:\n        pasar\n"), "pero el patrón nombra 2");
    error_jit(&format!("{f}x = F.v\nsegun x:\n    caso F.c(1.0):\n        pasar\n    sino:\n        pasar\n"), "solo van nombres de variables");
    error_jit(&format!("{f}x = F.v\nsegun x:\n    caso F.c(r), F.v:\n        pasar\n"), "varias variantes no puede tomar sus datos");
    error_jit(&format!("{f}x = F.v\nsegun x:\n    caso F.v:\n        pasar\n    caso F.v:\n        pasar\n    sino:\n        pasar\n"), "ya tiene un caso");
    error_jit(&format!("{f}x = F.v\nsegun x:\n    caso 3:\n        pasar\n    sino:\n        pasar\n"), "cada caso es una de sus variantes");
    error_jit(&format!("{f}r = 1\nx = F.v\nsegun x:\n    caso F.c(r):\n        pasar\n    sino:\n        pasar\n"), "ya existe y es de tipo entero");
    error_jit(&format!("{f}imprimir(F.v < F.v)\n"), "no se puede usar `<`");
    error_jit("enumeracion F:\n    c()\n", "tiene paréntesis pero ningún dato");
    error_jit("enumeracion F:\n    c(r)\n", "le falta el tipo");
    error_jit("enumeracion F:\n    c(r: entero, r: entero)\n", "está repetido");
    error_jit("enumeracion F:\n    c(otra: F)\n", "se contiene a sí misma");
    error_jit("estructura F:\n    a: entero\nenumeracion F:\n    c(r: entero)\n", "ya es el nombre de una estructura");
}

/// Leer `objeto.campo` sin contar referencias (`expr_prestada_si`) solo es seguro si nada cambia el campo mientras
/// se usa: aquí, cada caso en el que algo podría cambiarlo o soltarlo. Sin fugas y con la misma salida en los tres.
#[test]
fn campos_prestados_con_alias() {
    let src = "\
estructura Caja:
    xs: lista[entero]
    ts: lista[texto]
    hijo: lista[Caja]

    func cambiar(este) -> entero:
        este.xs = [7, 8, 9]
        devolver 1

    func vaciar(este) -> entero:
        este.ts = []
        devolver 0

c = Caja([1, 2, 3], [\"a\", \"b\"], [])
imprimir(c.xs[c.cambiar()])
imprimir(largo(c.xs), c.xs[0] + c.xs[2])
agregar(c.xs, c.xs[1] * 10)
c.xs[0] = c.xs[3] + largo(c.xs)
c.xs += c.xs
imprimir(c.xs, c.xs == c.xs, c.xs + c.xs == c.xs)
c.ts[0] = c.ts[1] + \"!\"
imprimir(c.ts)
imprimir(largo(c.ts) + c.vaciar(), largo(c.ts))
";
    let src = format!("{src}\
agregar(c.hijo, Caja([5], [\"x\"], []))
agregar(c.hijo[0].hijo, Caja([6], [], []))
imprimir(c.hijo[0].hijo[0].xs[0] + c.hijo[0].xs[0])
c.hijo[0] = c.hijo[0].hijo[0]
imprimir(c.hijo[0].xs, contiene(c.xs, c.xs[0]))
c.hijo = []
imprimir(largo(c.hijo))
");
    assert_eq!(
        ok_jit(&src),
        "2\n3 16\n[84, 8, 9, 80, 84, 8, 9, 80] verdadero falso\n['b!', 'b']\n2 0\n11\n[6] verdadero\n0\n"
    );
}

#[test]
fn campo_prestado_fuera_de_rango_no_pierde_memoria() {
    error_jit("estructura C:\n    xs: lista[texto]\nc = C([\"a\"])\nimprimir(c.xs[3])\n", "fuera de rango");
}

// ---------- Bucles paralelos ----------

/// Lo común de las pruebas: una lista de entrada y otra de salida de `n` elementos.
const PARALELO: &str = "\
func collatz(n: entero) -> entero:
    pasos = 0
    mientras n != 1:
        si n % 2 == 0:
            n = n // 2
        sino:
            n = 3 * n + 1
        pasos += 1
    devolver pasos
func fib(n: entero) -> entero:
    si n < 2:
        devolver n
    devolver fib(n - 1) + fib(n - 2)
func baja(n: entero) -> entero:
    si n <= 0:
        devolver 0
    devolver 1 + baja(n - 1)
n = 3000
xs: lista[decimal] = []
ys: lista[decimal] = []
es: lista[entero] = []
bs: lista[booleano] = []
para k en rango(n):
    agregar(xs, k * 0.5)
    agregar(ys, 0.0)
    agregar(es, 0)
    agregar(bs, falso)
";

#[test]
fn bucle_paralelo_da_lo_mismo_que_en_orden() {
    // Funciones (también recursivas), bucles dentro, `continuar`, varias listas de salida, decimales y booleanos,
    // leer cualquier posición de las listas en las que no se escribe y `lista[i] += …`.
    let cuerpo = "\
factor = 2.0
i = 77
paralelo para i en rango(1, n):
    es[i] = collatz(i) + fib(i % 15) + baja(i * 3) - i * 3
    si i % 3 == 0:
        continuar
    suma = 0.0
    para j en rango(i - 2, i + 3):
        si j >= 0 y j < largo(xs):
            suma += xs[j] * factor
    ys[i] = suma
    ys[i] += xs[n - 1 - i]
    j = i
    mientras j > 0:
        j = j // 2
        ys[i] += 1
    bs[i] = es[i] % 2 == 0 o no (xs[i] > 10.0)
total = 0.0
pares = 0
largo_mayor = 0
para k en rango(n):
    total += ys[k]
    largo_mayor = maximo(largo_mayor, es[k])
    si bs[k]:
        pares += 1
imprimir(total, pares, largo_mayor, es[0], ys[0], bs[0], es[27], ys[2999], i)
paralelo para i en rango(0):
    es[i] = 1 // 0
paralelo para i en rango(5, 2):
    es[i] = 1 // 0
paralelo para i en rango(2):
    es[i] = -1
imprimir(es[0], es[1], es[2])
";
    let paralelo = ok_jit(&format!("{PARALELO}{cuerpo}"));
    // El mismo programa con bucles normales (las variables del bucle paralelo son solo suyas: `i` sigue en 77).
    let en_orden = ok_jit(&format!("{PARALELO}{}", cuerpo.replace("paralelo para i ", "para ii ").replace("es[i]", "es[ii]").replace("ys[i]", "ys[ii]").replace("bs[i]", "bs[ii]").replace("xs[i]", "xs[ii]").replace("(i)", "(ii)").replace("(i %", "(ii %").replace("si i %", "si ii %").replace("(i - 2, i + 3)", "(ii - 2, ii + 3)").replace("n - 1 - i]", "n - 1 - ii]").replace("j = i\n", "j = ii\n")));
    assert_eq!(paralelo, en_orden);
    assert!(paralelo.ends_with(" 77\n-1 -1 2\n"), "{paralelo}");
}

#[test]
fn bucle_paralelo_da_el_primer_error_como_en_orden() {
    // Fallan varias vueltas, en hilos distintos y con errores distintos: cuenta la primera.
    for (cuerpo, mensaje, trozo) in [
        ("    es[i] = 100 // (i - 900) + entero(xs[i + 2000])\n", "división entre cero", "100 // (i - 900)"),
        ("    es[i] = es[i] + entero(xs[i + 50]) + 100 // (2900 - i)\n", "división entre cero", "100 // (2900 - i)"),
        ("    ys[i] = xs[i * 3]\n", "fuera de rango", "xs[i * 3]"),
        ("    es[i] = baja(i * 5)\n", "demasiada recursión", "baja"),
        ("    es[i] = fib(20) * 9000000000000000 * (i - 40)\n", "desbordamiento", ""),
    ] {
        let src = format!("{PARALELO}paralelo para i en rango(n):\n{cuerpo}");
        let hir = rau_semantica::comprobar(&rau_sintaxis::analizar(&src).unwrap()).unwrap();
        let mut salida = Vec::new();
        let r = rau_interprete::ejecutar(&hir, &mut salida);
        wasm::comparar(&hir, &salida, &r);
        let rau_interprete::ErrorEjecucion(msg, pos) = r.unwrap_err();
        assert!(msg.contains(mensaje), "{msg}");
        if !trozo.is_empty() {
            assert_eq!(&src[pos.clone().unwrap()], trozo, "{msg}");
        }
        // En orden da exactamente el mismo error.
        let en_orden = src.replace("paralelo para", "para");
        let hir = rau_semantica::comprobar(&rau_sintaxis::analizar(&en_orden).unwrap()).unwrap();
        let rau_interprete::ErrorEjecucion(msg2, pos2) = rau_interprete::ejecutar(&hir, &mut Vec::new()).unwrap_err();
        // (Lo que está después de la palabra `paralelo` queda 9 bytes antes en el programa en orden.)
        let corte = src.find("paralelo para").unwrap();
        let movida = pos2.map(|p| if p.start >= corte { p.start + "paralelo ".len() } else { p.start });
        assert_eq!((msg, pos.map(|p| p.start)), (msg2, movida), "{cuerpo}");
    }
}

#[test]
fn bucle_paralelo_con_la_misma_lista_bajo_dos_nombres_va_en_orden() {
    // `otra` es la misma lista que `es`: cada vuelta lee lo que escribió la anterior, así que solo sale bien en orden.
    let src = format!("{PARALELO}otra = es\nparalelo para i en rango(1, n):\n    es[i] = otra[i - 1] + 1\nimprimir(es[1], es[1500], es[2999])\n");
    assert_eq!(ok_jit(&src), "1 1500 2999\n");
}

#[test]
fn bucle_paralelo_rechaza_lo_que_no_se_puede_repartir() {
    for (cuerpo, error) in [
        ("    ys[0] = xs[i]\n", "solo se puede escribir en `ys[i]`"),
        ("    ys[i] = ys[i - 1] + 1.0\n", "de `ys` solo se puede leer `ys[i]`"),
        ("    n = n + 1\n", "cambia `n`, que es de fuera del bucle"),
        ("    imprimir(i)\n", "no se puede imprimir"),
        ("    agregar(es, i)\n", "solo se pueden hacer cuentas con números"),
        ("    t = texto(i)\n", "solo se pueden hacer cuentas con números"),
        ("    si i > 3:\n        romper\n", "`romper` no se puede usar"),
        ("    i = 3\n", "no se puede cambiar `i`"),
        ("    para k en rango(3):\n        ys[i] = 1.0\n", "la variable `k` de este bucle ya existe fuera"),
        ("    para x en xs:\n        ys[i] = x\n", "solo se pueden hacer cuentas con números"),
        ("    si xs[i] > 3.0:\n        v = 2.0\n    ys[i] = v\n", "`v` puede no tener valor en esta vuelta"),
        ("    mientras ys[i] < 3.0:\n        w = 1.0\n        ys[i] += w\n    ys[i] = w\n", "`w` puede no tener valor"),
        ("    paralelo para j en rango(3):\n        ys[j] = 1.0\n", "un bucle paralelo no puede ir dentro de otro"),
        ("    es[i] = ruidosa(i)\n", "llama a `ruidosa`, que hace algo más que cuentas"),
        ("    es[i] = indirecta(i)\n", "llama a `indirecta`, que hace algo más que cuentas"),
        ("    es[i] = cuenta_global\n", "no se pueden usar variables globales"),
    ] {
        let src = format!("global cuenta_global = 0\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n{PARALELO}paralelo para i en rango(n):\n{cuerpo}");
        error_jit(&src, error);
    }
    error_jit(&format!("{PARALELO}paralelo para x en xs:\n    ys[0] = x\n"), "`paralelo para` solo recorre `rango(...)`");
    error_jit(&format!("{PARALELO}paralelo para i en rango(n):\n    ys[i] = 1.0\nimprimir(i)\n"), "la variable `i` no está definida");
    // `paralelo` sigue valiendo como nombre.
    assert_eq!(ok("paralelo = 3\nimprimir(paralelo + 1)\n"), "4\n");
}

// ---------- Bytes y caracteres ----------

#[test]
fn bytes_y_caracteres() {
    let src = "\
b = bytes(\"año ñ€ a\")
imprimir(b, largo(b))
imprimir(texto_de_bytes(b, 0, 4), texto_de_bytes(b, 5, 10), texto_de_bytes(b, 0, 0) == \"\", bytes(\"\"))
imprimir(es_letra(241), es_letra(48), es_alfanumerico(48), es_letra(95), es_letra(-1), es_alfanumerico(178), es_letra(1114112))
l = [72, 111]
agregar(l, 108)
imprimir(texto_de_bytes(l, 0, largo(l)) + \"a\", texto_de_bytes([0, 9, 65], 2, 3))
";
    assert_eq!(
        ok_jit(src),
        "[97, 195, 177, 111, 32, 195, 177, 226, 130, 172, 32, 97] 12\naño ñ€ verdadero []\nverdadero falso verdadero falso falso verdadero falso\nHola A\n"
    );
    // Sin listas, también en el motor de referencia.
    assert_eq!(ok("imprimir(es_letra(241), es_alfanumerico(57), es_letra(57))\n"), "verdadero verdadero falso\n");
    error_jit("imprimir(texto_de_bytes(bytes(\"ñ\"), 0, 1))\n", "no son UTF-8 válido");
    error_jit("imprimir(texto_de_bytes([300], 0, 1))\n", "300 no es un byte");
    error_jit("imprimir(texto_de_bytes([-1], 0, 1))\n", "-1 no es un byte");
    error_jit("imprimir(texto_de_bytes([65], 0, 2))\n", "no está dentro de la lista");
    error_jit("imprimir(texto_de_bytes([65], 1, 0))\n", "no está dentro de la lista");
    error_jit("imprimir(bytes(5))\n", "tipos incompatibles");
    error_jit("imprimir(es_letra(\"a\"))\n", "tipos incompatibles");
}

#[test]
fn archivos_binarios() {
    let ruta = std::env::temp_dir().join(format!("rau_prueba_{}.bin", std::process::id()));
    let r = &ruta.to_str().unwrap().replace('\\', "/");
    let src = format!("r = \"{r}\"\nescribir_bytes(r, [0, 255, 10, 65, 195])\nb = leer_bytes(r)\nimprimir(b, largo(b), tamano_archivo(r))\nescribir_bytes(r, [])\nimprimir(leer_bytes(r))\n");
    assert_eq!(ok_jit(&src), "[0, 255, 10, 65, 195] 5 5\n[]\n");
    assert_eq!(std::fs::read(&ruta).unwrap(), b"");
    error_jit(&format!("escribir_bytes(\"{r}\", [1, 256])\n"), "256 no es un byte");
    let _ = std::fs::remove_file(&ruta);
    error_jit("imprimir(leer_bytes(\"/no/existe/rau.bin\"))\n", "no existe");
    error_jit("escribir_bytes(\"/no/existe/rau.bin\", [1])\n", "no se pudo escribir el archivo");
}
