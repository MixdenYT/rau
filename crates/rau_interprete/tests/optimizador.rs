//! El optimizador de la HIR no puede cambiar lo que hace un programa, solo cómo de rápido lo hace.

use rau_semantica::hir::{Expr, Programa, Sent};

fn hir(src: &str, optimizar: bool) -> Programa {
    let ast = rau_sintaxis::analizar(src).unwrap_or_else(|d| panic!("{}", d.mensaje));
    let r = if optimizar { rau_semantica::comprobar(&ast) } else { rau_semantica::comprobar_sin_optimizar(&ast) };
    r.unwrap_or_else(|e| panic!("{}", e[0].mensaje))
}

/// Salida (o mensaje de error y su posición) de ejecutar con el JIT.
fn resultado(p: &Programa) -> Result<String, String> {
    let mut salida = Vec::new();
    rau_interprete::ejecutar_con(p, &mut salida, &mut "".as_bytes())
        .map(|_| String::from_utf8(salida).unwrap())
        .map_err(|e| format!("{} {:?}", e.0, e.1))
}

fn principal(p: &Programa) -> &[Sent] {
    &p.funciones[p.principal].cuerpo
}

#[test]
fn pliega_constantes() {
    let p = hir("imprimir(2 * 3 + 1, \"a\" + \"b\", no falso, 7 // 2, -(5), 7 % -3, 1.5 + 2.0, 3 < 4, verdadero y falso, texto(12), decimal(2))\n", true);
    let [Sent::Expr(Expr::Imprimir(args))] = principal(&p) else { panic!("{:?}", principal(&p)) };
    let esperado = [
        "Entero(7)", "Texto(\"ab\")", "Bool(true)", "Entero(3)", "Entero(-5)", "Entero(-2)", "Decimal(3.5)", "Bool(true)", "Bool(false)", "Texto(\"12\")", "Decimal(2.0)",
    ];
    assert_eq!(args.len(), esperado.len());
    for (a, e) in args.iter().zip(esperado) {
        assert_eq!(format!("{a:?}"), e);
    }
}

#[test]
fn las_constantes_con_nombre_tambien_se_pliegan() {
    let p = hir("const ANCHO = 4\nconst AREA = ANCHO * 3\nimprimir(AREA + 1)\n", true);
    let [Sent::Expr(Expr::Imprimir(args))] = principal(&p) else { panic!() };
    assert_eq!(format!("{:?}", args[0]), "Entero(13)");
}

#[test]
fn elimina_codigo_muerto() {
    let p = hir("si verdadero:\n    imprimir(1)\nsino:\n    imprimir(2)\nmientras falso:\n    imprimir(3)\nsi 1 > 2:\n    imprimir(4)\n", true);
    // Solo queda `imprimir(1)`.
    assert_eq!(principal(&p).len(), 1, "{:?}", principal(&p));
    let q = hir("func f() -> entero:\n    devolver 1\n    imprimir(9)\n    devolver 2\nmientras verdadero:\n    romper\n    imprimir(8)\nimprimir(f())\n", true);
    let f = &q.funciones[0].cuerpo;
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(resultado(&q).unwrap(), "1\n");
}

#[test]
fn no_pliega_lo_que_puede_fallar() {
    for (src, mensaje) in [
        ("imprimir(1 // 0)\n", "división entre cero"),
        ("imprimir(1 % 0)\n", "división entre cero"),
        ("imprimir(9223372036854775807 + 1)\n", "desbordamiento"),
        ("imprimir(-9223372036854775807 - 2)\n", "desbordamiento"),
        ("imprimir(-9223372036854775807 - 1 // -1)\n", ""),
        ("imprimir(1.0 / 0.0)\n", "división entre cero"),
        ("imprimir(entero(\"x\" + \"y\"))\n", ""),
    ] {
        let (a, b) = (resultado(&hir(src, true)), resultado(&hir(src, false)));
        assert_eq!(a, b, "{src}");
        if !mensaje.is_empty() {
            let e = a.unwrap_err();
            assert!(e.contains(mensaje) && e.contains("Some("), "{src}: {e}");
        }
    }
}

#[test]
fn el_optimizador_no_cambia_los_resultados() {
    let programas = [
        "x = 5\nsi x > 2 y verdadero:\n    imprimir(\"a\" + \"b\", x * (2 + 3))\nsino:\n    imprimir(0)\n",
        "para i en rango(3):\n    si i == 1:\n        continuar\n    imprimir(i, 10 - 4 * 2)\n",
        "func f(n: entero) -> entero:\n    si verdadero o n > 0:\n        devolver n * (1 + 1)\n    devolver 0\nimprimir(f(21), -(-7), 8 // -3, -8 // 3, -8 % 3, 8 % -3)\n",
        "i = 0\nmientras verdadero:\n    i += 1\n    si i >= 3:\n        romper\nimprimir(i)\n",
        "imprimir(texto(1 + 2) + \"!\", 1 == 1, falso != verdadero, 0.1 + 0.2, 2.0 * 3.0, 1.0 / 4.0)\n",
        "enumeracion C:\n    a\n    b\nsegun C.b:\n    caso C.a:\n        imprimir(1)\n    caso C.b:\n        imprimir(2)\n",
        "x = 1\nsi falso y x / 0 > 1:\n    imprimir(1)\nimprimir(verdadero o x // 0 > 1)\n",
        "s = \"\" + \"\"\nimprimir(largo(s), s + \"x\" + \"\")\n",
    ];
    for src in programas {
        let (a, b) = (resultado(&hir(src, true)), resultado(&hir(src, false)));
        assert!(a.is_ok(), "{src}: {a:?}");
        assert_eq!(a, b, "{src}");
    }
}

#[test]
fn los_ejemplos_dan_lo_mismo_optimizados_o_no() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ejemplos");
    for entrada in std::fs::read_dir(dir).unwrap() {
        let ruta = entrada.unwrap().path();
        let nombre = ruta.file_name().unwrap().to_string_lossy().to_string();
        // (`ventana_triangulo.rau` y `ventana_cubo.rau` llaman a DLL de Windows: solo corren como ejecutables, ver `docs/NATIVO.md`.)
        if nombre == "errores.rau" || nombre == "biblioteca.rau" || nombre == "ventana_triangulo.rau" || nombre == "ventana_cubo.rau" || ruta.extension().is_none_or(|e| e != "rau") {
            continue;
        }
        let src = std::fs::read_to_string(&ruta).unwrap();
        let leer = |k: &str| std::fs::read_to_string(std::path::Path::new(dir).join(k)).ok().map(|t| (k.to_string(), t));
        let (_, ast) = rau_sintaxis::modulos::cargar(&nombre, &nombre, src, &leer);
        let ast = ast.unwrap();
        let (a, b) = (
            resultado(&rau_semantica::comprobar(&ast).unwrap()),
            resultado(&rau_semantica::comprobar_sin_optimizar(&ast).unwrap()),
        );
        assert!(a.is_ok(), "{nombre}: {a:?}");
        assert_eq!(a, b, "{nombre}");
    }
}

/// Dar formato no puede cambiar lo que hace un programa, y dar formato dos veces es lo mismo que una.
#[test]
fn el_formateador_conserva_el_comportamiento_de_los_ejemplos() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ejemplos");
    let mut formateados = 0;
    for entrada in std::fs::read_dir(dir).unwrap() {
        let ruta = entrada.unwrap().path();
        let nombre = ruta.file_name().unwrap().to_string_lossy().to_string();
        if nombre == "errores.rau" || nombre == "biblioteca.rau" || ruta.extension().is_none_or(|e| e != "rau") {
            continue;
        }
        let src = std::fs::read_to_string(&ruta).unwrap();
        let nuevo = rau_sintaxis::formato::formatear(&src).unwrap_or_else(|d| panic!("{nombre}: {}", d.mensaje));
        assert_eq!(rau_sintaxis::formato::formatear(&nuevo).unwrap(), nuevo, "{nombre} no es idempotente");
        // Los ejemplos sin módulos se ejecutan con el texto original y con el formateado.
        if src.contains("importar") {
            continue;
        }
        let (a, b) = (resultado(&hir(&src, true)), resultado(&hir(&nuevo, true)));
        assert!(a.is_ok(), "{nombre}: {a:?}");
        assert_eq!(a, b, "{nombre}");
        formateados += 1;
    }
    assert!(formateados >= 10);
}

/// Llamadas a funciones que quedan en el código de nivel superior.
fn llamadas(p: &Programa) -> usize {
    principal(p).iter().map(|s| format!("{s:?}").matches("Llamar(").count()).sum()
}

#[test]
fn sustituye_las_llamadas_a_funciones_pequenas() {
    let src = "func cuadrado(x: entero) -> entero:\n    devolver x * x\nfunc par(n: entero) -> booleano:\n    devolver n % 2 == 0\nn = 7\nimprimir(cuadrado(n), cuadrado(3), par(n), par(10))\n";
    let (a, b) = (hir(src, true), hir(src, false));
    assert_eq!(llamadas(&a), 0, "{:?}", principal(&a));
    assert_eq!(llamadas(&b), 4);
    assert_eq!(resultado(&a).unwrap(), "49 9 falso verdadero\n");
    assert_eq!(resultado(&a), resultado(&b));
}

#[test]
fn no_sustituye_lo_que_cambiaria_el_orden_o_las_repeticiones() {
    // Argumentos con efectos o que pueden fallar, funciones con efectos, con llamadas o recursivas.
    let src = "func cuadrado(x: entero) -> entero:\n    devolver x * x\nfunc dos(s: texto) -> texto:\n    devolver s + s\nfunc cuenta(n: entero) -> entero:\n    si n == 0:\n        devolver 0\n    devolver 1 + cuenta(n - 1)\nfunc triple(n: entero) -> entero:\n    devolver cuadrado(n) * 3\nglobal veces = 0\nfunc paso() -> entero:\n    veces += 1\n    devolver veces\nimprimir(cuadrado(paso()), cuadrado(paso()), cuenta(5), triple(2), dos(texto(paso())))\n";
    let a = hir(src, true);
    // `cuadrado(paso())`, `cuenta` y `triple(2)` (su cuerpo llama a otra función) se quedan como llamadas.
    assert!(llamadas(&a) >= 5, "{:?}", principal(&a));
    assert_eq!(resultado(&a).unwrap(), "1 4 5 12 33\n");
    assert_eq!(resultado(&a), resultado(&hir(src, false)));
}

fn limpio(src: &str, optimizar: bool) -> Result<String, String> {
    let p = hir(src, optimizar);
    let mut salida = Vec::new();
    let r = rau_interprete::ejecutar(&p, &mut salida).map_err(|e| format!("{} {:?}", e.0, e.1));
    if r.is_ok() {
        assert_eq!(rau_interprete::objetos_vivos(), 0, "fugas en:\n{src}");
    }
    r.map(|_| String::from_utf8(salida).unwrap())
}

#[test]
fn el_inlining_no_cambia_los_resultados_ni_los_errores() {
    let programas = [
        // Textos: sin fugas y sin modificar al original.
        "func saludo(n: texto) -> texto:\n    devolver \"Hola \" + n + \"!\"\nfunc eco(s: texto) -> texto:\n    devolver s\nx = \"mundo\"\nt = saludo(x)\nz = eco(x)\nimprimir(t, z, saludo(\"a\"), x)\neco(x)\nsaludo(x)\n",
        // Decimales y conversiones.
        "func media(a: decimal, b: decimal) -> decimal:\n    devolver (a + b) / 2.0\nk = 3\nimprimir(media(1.0, 2.0), media(k, 5), media(1, 2))\n",
        // Listas, estructuras, diccionarios (solo lectura).
        "estructura P:\n    px: entero\n    py: entero\n    func suma(este) -> entero:\n        devolver este.px + este.py\nfunc primero(v: lista[entero]) -> entero:\n    devolver v[0]\nfunc cuantos(d: diccionario[texto, entero]) -> entero:\n    devolver largo(d)\nv = [4, 5]\np = P(1, 2)\nd = {\"a\": 1}\nimprimir(primero(v), p.suma(), cuantos(d), v, p, d)\n",
        // Enumeraciones y booleanos.
        "enumeracion C:\n    a\n    b\nfunc es_a(c: C) -> booleano:\n    devolver c == C.a\nfunc ambos(p: booleano, q: booleano) -> booleano:\n    devolver p y no q\nc = C.b\nimprimir(es_a(c), es_a(C.a), ambos(verdadero, falso), ambos(c == C.a, verdadero))\n",
        // Globales y constantes.
        "const K = 10\nglobal g = 5\nfunc suma_g(n: entero) -> entero:\n    devolver n + g + K\nfunc cambia():\n    g += 1\nfor_ = 0\nimprimir(suma_g(1))\ncambia()\nimprimir(suma_g(1))\n",
        // En bucles y condiciones.
        "func es_par(n: entero) -> booleano:\n    devolver n % 2 == 0\ntotal = 0\npara i en rango(20):\n    si es_par(i) y i > 3:\n        total += i\nmientras es_par(total):\n    total += 1\nimprimir(total)\n",
        // Matemáticas.
        "func hipot(a: decimal, b: decimal) -> decimal:\n    devolver raiz(a * a + b * b)\nfunc mayor(a: entero, b: entero) -> entero:\n    devolver maximo(a, b)\nimprimir(hipot(3.0, 4.0), mayor(3, 9), redondear(2.5), mayor(-1, -2))\n",
    ];
    for src in programas {
        let (a, b) = (limpio(src, true), limpio(src, false));
        assert!(a.is_ok(), "{src}: {a:?}");
        assert_eq!(a, b, "{src}");
    }
    // Los errores de la función aparecen con la misma posición dentro de ella.
    for src in [
        "func divide(a: entero, b: entero) -> entero:\n    devolver a // b\nz = 0\nimprimir(divide(1, z))\n",
        "func divide(a: entero, b: entero) -> entero:\n    devolver a // b\nimprimir(divide(1, 0))\n",
        "func grande(a: entero) -> entero:\n    devolver a * a\nn = 4000000000\nimprimir(grande(n))\n",
        "func elem(v: lista[entero], i: entero) -> entero:\n    devolver v[i]\nv = [1]\nimprimir(elem(v, 3))\n",
        "func raiz_de(x: decimal) -> decimal:\n    devolver raiz(x)\nimprimir(raiz_de(-4.0))\n",
        "func a_entero(x: decimal) -> entero:\n    devolver entero(x)\nimprimir(a_entero(1e30))\n",
    ] {
        let (a, b) = (limpio(src, true), limpio(src, false));
        let e = a.clone().unwrap_err();
        assert!(e.contains("Some("), "{src}: {e}");
        assert_eq!(a, b, "{src}");
    }
}

/// Objetos que se crean (`Estructura(…)`) en el código de nivel superior.
fn creados(p: &Programa) -> usize {
    principal(p).iter().map(|s| format!("{s:?}").matches("Nueva(").count()).sum()
}

const VECTOR: &str = "estructura V:\n    x: decimal\n    y: decimal\n    nombre: texto\nfunc restar(a: V, b: V) -> V:\n    devolver V(a.x - b.x, a.y - b.y, a.nombre + b.nombre)\nfunc ver(v: V):\n    imprimir(v)\nfunc otro() -> V:\n    v = V(7.0, 8.0, \"o\")\n    ver(v)\n    devolver v\n";

#[test]
fn los_objetos_que_no_salen_de_su_funcion_no_se_crean() {
    // `d` y `paso` solo se usan por sus campos (también al asignarlos y dentro de bucles): quedan en variables.
    let src = format!("{VECTOR}a = V(5.0, 7.0, \"a\")\nb = V(1.0, 2.0, \"b\")\ntotal = 0.0\npara i en rango(3):\n    d = restar(a, b)\n    paso = V(d.x * 0.5, d.y * 0.5, d.nombre + texto(i))\n    paso.x += 1\n    paso.nombre = paso.nombre + \"!\"\n    si i > 0:\n        total += paso.x + paso.y\n    imprimir(paso.nombre, d.x, paso.x)\nimprimir(total)\nver(a)\nver(b)\n");
    let (a, b) = (hir(&src, true), hir(&src, false));
    // Solo quedan `a` y `b`, que se pasan a funciones.
    assert_eq!((creados(&a), creados(&b)), (2, 3), "{:?}", principal(&a));
    assert_eq!(limpio(&src, true).unwrap(), "ab0! 4.0 3.0\nab1! 4.0 3.0\nab2! 4.0 3.0\n11.0\nV(x=5.0, y=7.0, nombre='a')\nV(x=1.0, y=2.0, nombre='b')\n");
    assert_eq!(limpio(&src, true), limpio(&src, false));
}

#[test]
fn los_objetos_que_salen_o_pueden_no_tener_valor_se_quedan_como_estan() {
    for (uso, crea) in [
        // Sale de la función: se pasa, se guarda, se imprime, se compara, se copia o se devuelve.
        ("v = V(1.0, 2.0, \"n\")\nver(v)\n", 1),
        ("v = V(1.0, 2.0, \"n\")\nl = [v]\nimprimir(l, v.x)\n", 1),
        ("v = V(1.0, 2.0, \"n\")\nimprimir(v, v == v)\n", 1),
        ("v = V(1.0, 2.0, \"n\")\nw = v\nw.x = 9\nimprimir(v.x)\n", 1),
        ("func crea() -> V:\n    v = V(1.0, 2.0, \"n\")\n    v.x = 3\n    devolver v\nimprimir(crea())\n", 0),
        // Recibe un objeto que no se crea ahí mismo.
        ("v = V(1.0, 2.0, \"n\")\nv = otro()\nimprimir(v.x)\n", 1),
        // Se usa fuera del bloque donde se crea: puede no tener valor.
        ("si largo(\"ab\") > 5:\n    v = V(1.0, 2.0, \"n\")\nimprimir(v.x)\n", 1),
        ("para i en rango(2):\n    si i == 1:\n        v = V(1.0, 2.0, \"n\")\n    imprimir(v.nombre)\n", 1),
    ] {
        let src = format!("{VECTOR}{uso}");
        assert_eq!(creados(&hir(&src, true)), crea, "{uso}");
        assert_eq!(limpio(&src, true), limpio(&src, false), "{uso}");
    }
}

#[test]
fn los_objetos_que_se_vuelven_a_crear_tampoco_necesitan_memoria() {
    // Una posición que se rehace en cada vuelta con funciones pequeñas (también con argumentos que son llamadas),
    // y valores que se cruzan (`v = V(v.y, v.x)`): todo queda en variables.
    let src = format!("{VECTOR}func por(a: V, k: decimal) -> V:\n    devolver V(a.x * k, a.y * k, a.nombre)\nfunc cuenta() -> decimal:\n    imprimir(\"cuenta\")\n    devolver 2.0\nvel = V(1.0, 0.5, \"v\")\npos = V(0.0, 0.0, \"p\")\npara i en rango(4):\n    pos = restar(pos, por(vel, cuenta()))\n    si i == 2:\n        pos = V(pos.y, pos.x, pos.nombre + \"!\")\nimprimir(pos.x, pos.y, pos.nombre, vel.x)\n");
    let (a, b) = (hir(&src, true), hir(&src, false));
    assert_eq!((creados(&a), creados(&b)), (0, 3), "{:?}", principal(&a));
    assert_eq!(limpio(&src, true).unwrap(), "cuenta\ncuenta\ncuenta\ncuenta\n-5.0 -7.0 pvvv!v 1.0\n");
    assert_eq!(limpio(&src, true), limpio(&src, false));
    // Los errores de los argumentos salen igual y en el mismo sitio.
    let falla = format!("{VECTOR}func por(a: V, k: decimal) -> V:\n    devolver V(a.x * k, a.y * k, a.nombre)\nceros = [0]\nvel = V(1.0, 0.5, \"v\")\npos = restar(vel, por(vel, 1 // ceros[0]))\nimprimir(pos.x)\n");
    assert!(limpio(&falla, true).unwrap_err().contains("división entre cero"));
    assert_eq!(limpio(&falla, true), limpio(&falla, false));
}
