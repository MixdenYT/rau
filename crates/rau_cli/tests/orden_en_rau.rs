//! La orden `rau` escrita en Rau (`compilador/orden.rau`): compilada a código máquina propio no necesita Rust,
//! se compila a sí misma igual byte a byte y compila programas que hacen lo mismo que con el JIT.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn raiz() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn decodificar_base64(t: &str) -> Vec<u8> {
    let valor = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut r = Vec::new();
    for g in t.as_bytes().chunks(4) {
        let v: Vec<Option<u8>> = g.iter().map(|&c| valor(c)).collect();
        let (a, b) = (v[0].unwrap(), v[1].unwrap());
        r.push(a << 2 | b >> 4);
        if let Some(c) = v[2] {
            r.push((b & 15) << 4 | c >> 2);
            if let Some(d) = v[3] {
                r.push((c & 3) << 6 | d);
            }
        }
    }
    r
}

/// `compilador/runtime_incrustado.rau` lleva el runtime de consola de ahora (si no, `herramientas/runtime-rau.sh`
/// o `node herramientas/incrustar-runtime.mjs` lo ponen al día).
#[test]
fn el_runtime_incrustado_esta_al_dia() {
    let fuente = std::fs::read_to_string(raiz().join("compilador/runtime_incrustado.rau")).unwrap();
    for (nombre, archivo) in [("RUNTIME_SISTEMA", "crates/rau_wasm/runtime/rau_runtime_sistema.wasm"), ("RUNTIME_WEB", "crates/rau_wasm/runtime/rau_runtime.wasm"), ("CARGADOR", "crates/rau_wasm/js/rau.mjs")] {
        let b64 = fuente.split(&format!("const {nombre} = \"")).nth(1).and_then(|s| s.split('"').next()).unwrap_or_else(|| panic!("falta {nombre}"));
        // (El cargador, con los saltos de línea de este sistema: `git` puede haberlos cambiado.)
        let esperado = std::fs::read(raiz().join(archivo)).unwrap();
        let igual = decodificar_base64(b64) == esperado || String::from_utf8_lossy(&decodificar_base64(b64)).replace("\r\n", "\n") == String::from_utf8_lossy(&esperado).replace("\r\n", "\n");
        assert!(igual, "{nombre} incrustado está viejo: ejecuta `rau herramientas/incrustar_runtime.rau`");
    }
}

/// `runtime/firmas.txt` (con lo que se compila el runtime escrito en Rau sin tener el de Rust) dice lo mismo que el
/// runtime de referencia.
#[test]
fn las_firmas_del_runtime_estan_al_dia() {
    let salida = std::env::temp_dir().join(format!("rau_firmas_{}.txt", std::process::id()));
    for runtime in ["rau_runtime_sistema.wasm", "rau_runtime.wasm"] {
        let orden = format!("firmas_de {} {}\n", raiz().join("crates/rau_wasm/runtime/rust").join(runtime).display(), salida.display());
        let mut semilla = Command::new(env!("CARGO_BIN_EXE_rau")).arg(raiz().join("compilador/rau.rau")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        std::io::Write::write_all(&mut semilla.stdin.take().unwrap(), orden.as_bytes()).unwrap();
        assert!(String::from_utf8(semilla.wait_with_output().unwrap().stdout).unwrap().contains("hecho"));
        let (hay, esperado) = (std::fs::read_to_string(raiz().join("runtime/firmas.txt")).unwrap(), std::fs::read_to_string(&salida).unwrap());
        assert!(hay.replace("\r\n", "\n") == esperado, "runtime/firmas.txt no dice lo mismo que {runtime}: ejecuta `sh herramientas/runtime-wasm.sh`");
    }
    let _ = std::fs::remove_file(&salida);
}

/// Con `.exe` el compilador en Rau hace un ejecutable de Windows; sin él, de Linux.
#[allow(dead_code)]
const EXT: &str = if cfg!(windows) { ".exe" } else { "" };

fn ejecutar(c: &mut Command) -> String {
    let s = c.output().unwrap();
    assert!(s.status.success(), "{}", String::from_utf8_lossy(&s.stderr));
    String::from_utf8(s.stdout).unwrap().replace("\r\n", "\n")
}

/// Una sesión con un servidor de lenguaje: le manda los mensajes y devuelve todo lo que contesta.
#[allow(dead_code)]
fn sesion_lsp(c: &mut Command, mensajes: &[serde_json::Value]) -> Vec<serde_json::Value> {
    let mut p = c.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut entrada = p.stdin.take().unwrap();
    for m in mensajes {
        let cuerpo = m.to_string();
        std::io::Write::write_all(&mut entrada, format!("Content-Length: {}\r\n\r\n{cuerpo}", cuerpo.len()).as_bytes()).unwrap();
    }
    drop(entrada);
    let s = p.wait_with_output().unwrap();
    assert_eq!(s.status.code(), Some(0), "el servidor de lenguaje acabó mal");
    let (mut resto, mut respuestas) = (&s.stdout[..], Vec::new());
    while let Some(corte) = resto.windows(4).position(|w| w == b"\r\n\r\n") {
        let cabecera = String::from_utf8_lossy(&resto[..corte]).to_ascii_lowercase();
        let n: usize = cabecera.lines().find_map(|l| l.strip_prefix("content-length:")).expect("falta Content-Length").trim().parse().unwrap();
        respuestas.push(serde_json::from_slice(&resto[corte + 4..corte + 4 + n]).unwrap());
        resto = &resto[corte + 4 + n..];
    }
    respuestas
}

/// Lo que hace `herramientas/rau-propio.sh`: la semilla (el compilador en Rau bajo el JIT de Rust) hace `etapa1`;
/// `etapa1` se compila a sí misma (`etapa2`) y `etapa2` otra vez (`etapa3`), que tiene que salir igual.
#[test]
#[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
fn rau_sin_rust_se_compila_a_si_mismo_y_compila_programas() {
    let c = std::env::temp_dir().join(format!("rau_orden_en_rau_{}", std::process::id()));
    std::fs::create_dir_all(&c).unwrap();
    let runtime = raiz().join("crates/rau_wasm/runtime/rau_runtime_sistema.wasm");
    let orden = raiz().join("compilador/orden.rau");
    let (wasm, etapa1, etapa2, etapa3) = (c.join("orden.wasm"), c.join(format!("etapa1{EXT}")), c.join(format!("etapa2{EXT}")), c.join(format!("etapa3{EXT}")));
    let ordenes = format!(
        "runtime {r}\nwasm {o} {w}\nnativo {w} {r} {e}\n",
        r = runtime.display(),
        o = orden.display(),
        w = wasm.display(),
        e = etapa1.display()
    );
    let mut semilla = Command::new(env!("CARGO_BIN_EXE_rau")).arg(raiz().join("compilador/rau.rau")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    std::io::Write::write_all(&mut semilla.stdin.take().unwrap(), ordenes.as_bytes()).unwrap();
    let respuesta = String::from_utf8(semilla.wait_with_output().unwrap().stdout).unwrap();
    assert!(!respuesta.contains("error"), "{respuesta}");

    ejecutar(Command::new(&etapa1).arg("compilar").arg(&orden).arg("-o").arg(&etapa2));
    ejecutar(Command::new(&etapa2).arg("compilar").arg(&orden).arg("-o").arg(&etapa3));
    assert!(std::fs::read(&etapa2).unwrap() == std::fs::read(&etapa3).unwrap(), "la orden en Rau no se compila a sí misma igual");

    // Compila programas que dan lo mismo que con el JIT.
    for nombre in ["hola", "primos", "importar", "constantes"] {
        let programa = raiz().join(format!("ejemplos/{nombre}.rau"));
        let exe = c.join(format!("{nombre}{EXT}"));
        ejecutar(Command::new(&etapa3).arg("compilar").arg(&programa).arg("-o").arg(&exe));
        let jit = ejecutar(Command::new(env!("CARGO_BIN_EXE_rau")).arg(&programa));
        assert_eq!(ejecutar(&mut Command::new(&exe)), jit, "{nombre}");
    }

    // Los errores, con su archivo, su línea y el código subrayado.
    let s = Command::new(&etapa3).arg("comprobar").arg("ejemplos/errores.rau").current_dir(raiz()).output().unwrap();
    assert_eq!(s.status.code(), Some(1), "con errores sale con 1");
    // (Por la salida de errores; en Windows el código del sistema aún no la tiene y van a la normal.)
    let errores = String::from_utf8([s.stdout, s.stderr].concat()).unwrap().replace("\r\n", "\n");
    assert!(errores.contains("error: no se puede usar `+` entre texto y entero\n  --> ejemplos/errores.rau:6:10\n"), "{errores}");
    assert!(errores.contains("^^^^^^^^^^^^^^^ tipos incompatibles"), "{errores}");
    assert!(errores.contains("3 errores encontrados"), "{errores}");
    // Una función con nombre de integrada: un aviso al comprobar, y al ejecutar se usa la del programa.
    let propia = c.join("propia.rau");
    std::fs::write(&propia, "func largo(x: lista[entero]) -> entero:\n    devolver 42\n\nimprimir(largo([1]))\n").unwrap();
    let s = Command::new(&etapa3).arg("comprobar").arg(&propia).output().unwrap();
    assert_eq!(s.status.code(), Some(0), "un aviso no es un error");
    let avisos = String::from_utf8([s.stdout, s.stderr].concat()).unwrap().replace("\r\n", "\n");
    assert!(avisos.contains("aviso: `largo` también es una función integrada\n") && avisos.contains(":1:6\n") && avisos.contains("^^^^^ aquí se usa la del programa"), "{avisos}");
    // `imprimir_error` va a la salida de errores (en Windows el código del sistema aún no la tiene: va a la normal).
    let con_error = c.join("con_error.rau");
    std::fs::write(&con_error, "imprimir(\"a\")\nimprimir_error(\"por la de errores\")\nimprimir(\"b\")\n").unwrap();
    let s = Command::new(&etapa3).arg(&con_error).output().unwrap();
    #[cfg(target_os = "linux")]
    assert_eq!((String::from_utf8_lossy(&s.stdout).as_ref(), String::from_utf8_lossy(&s.stderr).as_ref()), ("a\nb\n", "por la de errores\n"));
    assert!(ejecutar(Command::new(&etapa3).arg("version")).contains("escrito en Rau"));
    assert_eq!(Command::new(&etapa3).arg("--nada").output().unwrap().status.code(), Some(2), "argumentos no válidos");
    #[cfg(target_os = "linux")]
    assert_eq!(Command::new(&etapa3).arg("no_existe.rau").output().unwrap().status.code(), Some(1), "un programa que no existe");

    // `salir(código)` en un ejecutable de código máquina propio y con el JIT: lo escrito antes sale y el código llega.
    let programa = c.join("salir.rau");
    std::fs::write(&programa, "imprimir(\"antes\")\nsalir(entero(argumentos_del_programa()[0]))\nimprimir(\"después\")\n").unwrap();
    let exe = c.join(format!("salir{EXT}"));
    ejecutar(Command::new(&etapa3).arg("compilar").arg(&programa).arg("-o").arg(&exe));
    for (dado, sale) in [("7", 7), ("0", 0), ("300", 44)] {
        for s in [Command::new(&exe).arg(dado).output().unwrap(), Command::new(env!("CARGO_BIN_EXE_rau")).arg(&programa).arg(dado).output().unwrap()] {
            assert_eq!((s.status.code(), String::from_utf8_lossy(&s.stdout).trim()), (Some(sale), "antes"));
        }
    }
    // `rau wasm`: el módulo, el runtime y el cargador, los mismos que deja la orden de Rust.
    let carpeta = c.join("w");
    let hola = raiz().join("ejemplos/hola.rau");
    ejecutar(Command::new(&etapa3).arg("wasm").arg(&hola).arg("-o").arg(&carpeta));
    assert!(std::fs::read(carpeta.join("rau_runtime.wasm")).unwrap() == std::fs::read(raiz().join("crates/rau_wasm/runtime/rau_runtime.wasm")).unwrap());
    assert!(std::fs::read(carpeta.join("programa.wasm")).unwrap().starts_with(b"\0asm"));
    assert!(carpeta.join("rau.mjs").is_file());

    // `rau formato`: lo mismo que el formateador de Rust, en todos los programas de ejemplo.
    for entrada in std::fs::read_dir(raiz().join("ejemplos")).unwrap() {
        let ruta = entrada.unwrap().path();
        if ruta.extension().is_some_and(|e| e == "rau") {
            let de_rust = Command::new(env!("CARGO_BIN_EXE_rau")).arg("formato").arg(&ruta).arg("--stdout").output().unwrap();
            let de_rau = Command::new(&etapa3).arg("formato").arg(&ruta).arg("--stdout").output().unwrap();
            assert_eq!(de_rust.status.success(), de_rau.status.success(), "{}", ruta.display());
            if de_rust.status.success() {
                assert_eq!(String::from_utf8_lossy(&de_rust.stdout).replace("\r\n", "\n"), String::from_utf8_lossy(&de_rau.stdout).replace("\r\n", "\n"), "{}", ruta.display());
            }
        }
    }
    let desordenado = c.join("formato.rau");
    std::fs::write(&desordenado, "si verdadero:\n\timprimir( 1 ,2 )   # dos\n").unwrap();
    assert_eq!(Command::new(&etapa3).arg("formato").arg(&desordenado).arg("--comprobar").output().unwrap().status.code(), Some(1));
    ejecutar(Command::new(&etapa3).arg("formato").arg(&desordenado));
    assert_eq!(std::fs::read_to_string(&desordenado).unwrap(), "si verdadero:\n    imprimir( 1, 2 )  # dos\n");

    // `rau programa.rau argumentos` (en Linux): lo compila a un ejecutable temporal, lo lanza y sale con su código.
    #[cfg(target_os = "linux")]
    for orden in [vec![], vec!["ejecutar"]] {
        let s = Command::new(&etapa3).args(&orden).arg(&programa).arg("9").output().unwrap();
        assert_eq!((s.status.code(), String::from_utf8_lossy(&s.stdout).trim()), (Some(9), "antes"));
    }
    // Las dependencias de `rau.toml` (en Linux, donde la orden en Rau sabe lanzar programas): una carpeta y un
    // repositorio de git, que `rau instalar` descarga; y el programa da lo mismo que con la orden de Rust.
    #[cfg(target_os = "linux")]
    if Command::new("git").arg("--version").output().is_ok_and(|s| s.status.success()) {
        let (app, mates, remoto) = (c.join("p/app"), c.join("p/mates"), c.join("p/remoto"));
        for carpeta in [&app, &mates, &remoto] {
            std::fs::create_dir_all(carpeta).unwrap();
        }
        std::fs::write(mates.join("vectores.rau"), "func suma(a: entero, b: entero) -> entero:\n    devolver a + b\n").unwrap();
        std::fs::write(remoto.join("saludo.rau"), "func hola(n: texto) -> texto:\n    devolver \"hola, {n}\"\n").unwrap();
        for args in [vec!["init", "-q"], vec!["add", "."], vec!["-c", "user.email=a@b.c", "-c", "user.name=Rau", "commit", "-q", "-m", "i"]] {
            ejecutar(Command::new("git").args(&args).current_dir(&remoto));
        }
        std::fs::write(app.join("rau.toml"), format!("# Un proyecto\n[dependencias]\nmates = {{ ruta = \"../mates\" }}\nutiles = {{ git = \"file://{}\" }}\n", remoto.display())).unwrap();
        std::fs::write(app.join("main.rau"), "importar mates.vectores\nimportar utiles.saludo\nimprimir(vectores.suma(2, 3), saludo.hola(\"Rau\"))\n").unwrap();
        let s = Command::new(&etapa3).arg("main.rau").current_dir(&app).output().unwrap();
        assert_eq!(s.status.code(), Some(1), "sin instalar, falta `utiles`");
        let instalado = ejecutar(Command::new(&etapa3).arg("instalar").current_dir(&app));
        assert!(instalado.contains("✔ mates (ruta ../mates)") && instalado.contains("✔ utiles descargada"), "{instalado}");
        assert!(ejecutar(Command::new(&etapa3).arg("instalar").current_dir(&app)).contains("• utiles ya está instalada"));
        assert_eq!(ejecutar(Command::new(&etapa3).arg("main.rau").current_dir(&app)), "5 hola, Rau\n");
        assert_eq!(ejecutar(Command::new(env!("CARGO_BIN_EXE_rau")).arg("main.rau").current_dir(&app)), "5 hola, Rau\n");
        std::fs::write(app.join("rau.toml"), "[dependencias]\nmates = 3\n").unwrap();
        let s = Command::new(&etapa3).arg("main.rau").current_dir(&app).output().unwrap();
        assert!(s.status.code() == Some(1) && String::from_utf8_lossy(&[s.stdout.clone(), s.stderr.clone()].concat()).contains("la dependencia `mates` debe ser"), "un rau.toml mal escrito");
    }
    // `rau lsp` (en Linux): la misma sesión con el servidor de Rust y con el escrito en Rau; contestan lo mismo.
    #[cfg(target_os = "linux")]
    {
        use serde_json::json;
        let carpeta = c.join("lsp");
        std::fs::create_dir_all(&carpeta).unwrap();
        std::fs::write(carpeta.join("mod.rau"), "func f() -> entero:\n    devolver \"a\"\n").unwrap();
        std::fs::write(carpeta.join("bien.rau"), "func doble(n: entero) -> entero:\n    devolver n * 2\n").unwrap();
        let uri = format!("file://{}/programa.rau", carpeta.display());
        let otro = format!("file://{}/con%20espacio.rau", carpeta.display());
        let grande = "const MAX = 3\nglobal total = 0\nenumeracion Color:\n    rojo\n    verde\nestructura Punto:\n    px: entero\n    func mover(este, dx: entero):\n        este.px += dx\nfunc doble(n: entero) -> entero:\n    y2 = n + 1\n    devolver n * 2 + y2\np = Punto(1)\nc = Color.verde\nañadir = 3\nimprimir(\"valor {añadir} {doble(MAX)}\", p.px)\np.mover(2)\n";
        let cambio = |version: i32, texto: &str| json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {"textDocument": {"uri": uri, "version": version}, "contentChanges": [{"text": texto}]}});
        let pedir = |id: i32, metodo: &str, de: &str, linea: i32, columna: i32| json!({"jsonrpc": "2.0", "id": id, "method": metodo, "params": {"textDocument": {"uri": de}, "position": {"line": linea, "character": columna}, "options": {"tabSize": 4, "insertSpaces": true}}});
        let mut mensajes = vec![
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"capabilities": {}}}),
            json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
            json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {"uri": uri, "languageId": "rau", "version": 1, "text": "x = 1\nt = x + \"a\"\n"}}}),
            cambio(2, "x = 1   \nt = x + 2\n\n\n\n\n"),
            pedir(2, "textDocument/formatting", &uri, 0, 0),
            pedir(3, "textDocument/completion", &uri, 1, 0),
            // A medias (no se puede ni tokenizar): se siguen sugiriendo los nombres de antes.
            cambio(3, "x = 1\nnueva = \"sin cerrar\nsi 1 +:\n"),
            pedir(4, "textDocument/completion", &uri, 1, 0),
            // Las columnas cuentan unidades UTF-16; los errores de un módulo salen al principio.
            cambio(4, "x = \"ñ😀\" + 1\n"),
            cambio(5, "importar mod\nimprimir(f())\n"),
            cambio(6, "importar bien\nimprimir(doble(2), bien.doble(3))\nimprimir(nada)\n"),
            cambio(7, "importar no_esta\n"),
            cambio(8, "si 1 +:\n    pasar\n"),
            // Un aviso (una función con nombre de integrada) junto a un error.
            cambio(80, "func largo(x: lista[entero]) -> entero:\n    devolver 1\nimprimir(largo([1]) + \"a\")\n"),
            cambio(9, grande),
            json!({"jsonrpc": "2.0", "id": "con texto", "method": "textDocument/completion", "params": {"textDocument": {"uri": uri}, "position": {"line": 0, "character": 0}}}),
            pedir(5, "textDocument/formatting", &uri, 0, 0),
            json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {"uri": otro, "languageId": "rau", "version": 1, "text": "a = [1, 2\n\tb = 2\n"}}}),
            pedir(6, "textDocument/formatting", &otro, 0, 0),
            pedir(7, "textDocument/formatting", "file:///no/abierto.rau", 0, 0),
            pedir(8, "textDocument/hover", &uri, 0, 0),
            pedir(9, "textDocument/completion", "file:///no/abierto.rau", 0, 0),
        ];
        // Ir a la definición desde cada sitio del programa.
        let mut id = 100;
        for (linea, texto) in grande.lines().enumerate() {
            for columna in 0..texto.encode_utf16().count() + 2 {
                mensajes.push(pedir(id, "textDocument/definition", &uri, linea as i32, columna as i32));
                id += 1;
            }
        }
        mensajes.push(pedir(id, "textDocument/definition", &uri, 99, 0));
        mensajes.push(json!({"jsonrpc": "2.0", "method": "textDocument/didClose", "params": {"textDocument": {"uri": uri}}}));
        mensajes.push(json!({"jsonrpc": "2.0", "id": 98, "method": "shutdown", "params": null}));
        mensajes.push(json!({"jsonrpc": "2.0", "method": "exit", "params": null}));
        let de_rust = sesion_lsp(Command::new(env!("CARGO_BIN_EXE_rau")).arg("lsp"), &mensajes);
        let de_rau = sesion_lsp(Command::new(&etapa3).arg("lsp"), &mensajes);
        // Todo menos `initialized` y `exit` tiene respuesta (o publica los errores).
        assert_eq!(de_rust.len(), mensajes.len() - 2);
        assert_eq!(de_rust.len(), de_rau.len());
        for (i, (a, b)) in de_rust.iter().zip(&de_rau).enumerate() {
            assert_eq!(a, b, "respuesta {i}");
        }
        assert!(de_rau.iter().any(|m| m["result"]["range"]["start"] == json!({"line": 9, "character": 5})), "salta a `doble`");
    }

    // Un error de ejecución dice dónde ocurrió (archivo, línea y columna, también en un módulo) y enseña el código;
    // si el archivo ya no está o cambió, solo el sitio.
    #[cfg(target_os = "linux")]
    {
        let app = c.join("falla");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join("main.rau"), "importar util\nimprimir(parte(10))\nñ = \"añó\"\nimprimir(ñ, \"→\", parte(largo(ñ) - 3))\n").unwrap();
        std::fs::write(app.join("util.rau"), "# utilidades\nfunc parte(n: entero) -> entero:\n    devolver 100 // n\n").unwrap();
        let exe = app.join("falla");
        ejecutar(Command::new(&etapa3).arg("compilar").arg("main.rau").arg("-o").arg(&exe).current_dir(&app));
        let correr = |orden: &mut Command| {
            let s = orden.output().unwrap();
            assert_eq!(s.status.code(), Some(1));
            assert_eq!(String::from_utf8_lossy(&s.stdout), "10\n");
            String::from_utf8_lossy(&s.stderr).to_string()
        };
        let completo = "error en ejecución: división entre cero\n  --> util.rau:3:14\n  |\n3 |     devolver 100 // n\n  |              ^^^^^^^^ falló aquí\n";
        assert_eq!(correr(Command::new(&exe).current_dir(&app)), completo);
        assert_eq!(correr(Command::new(&etapa3).arg("main.rau").current_dir(&app)), completo);
        let solo_sitio = "error en ejecución: división entre cero\n  --> util.rau:3:14\n";
        assert_eq!(correr(Command::new(&exe).current_dir(&c)), solo_sitio);
        std::fs::write(app.join("util.rau"), "# utilidades, cambiadas\nfunc parte(n: entero) -> entero:\n    devolver 100 // n\n").unwrap();
        assert_eq!(correr(Command::new(&exe).current_dir(&app)), solo_sitio);
        // Con letras de varios bytes delante, la columna cuenta caracteres.
        std::fs::write(app.join("ñ.rau"), "año = [1, 2]\nimprimir(10)\nimprimir(\"ñandú\", año[5])\n").unwrap();
        ejecutar(Command::new(&etapa3).arg("compilar").arg("ñ.rau").arg("-o").arg(&exe).current_dir(&app));
        let error = correr(Command::new(&exe).current_dir(&app));
        assert!(error.contains("\n  --> ñ.rau:3:19\n  |\n3 | imprimir(\"ñandú\", año[5])\n  |                   ^"), "{error}");
    }

    // El cliente HTTP de los ejecutables de Linux (lanza el `curl` del sistema) hace lo mismo que el del JIT.
    #[cfg(target_os = "linux")]
    if Command::new("curl").arg("--version").output().is_ok_and(|s| s.status.success()) {
        let url = format!("http://127.0.0.1:{}", servidor_eco());
        let libre = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let fuente = format!(
            r#"u = "{url}/api/x"
imprimir(http_pedir("POST", u, "hola ñ \"y\" más\ndos líneas", "Content-Type: text/plain; charset=utf-8\nX-Token: a\"b\\c\n"))
imprimir(http_pedir("PUT", u, "dos", "Content-Type: application/json"))
imprimir(http_pedir("PATCH", u, "tres", ""))
imprimir(http_pedir("GET", u, "ignorado", "X-Token:   zzz  "))
imprimir(http_pedir("DELETE", u, "ignorado", ""))
imprimir(http_obtener(u + "?a=1&b=2"))
imprimir("[" + http_obtener("{url}/mal") + "]", "[" + http_pedir("GET", "{url}/mal", "", "") + "]")
imprimir("[" + http_obtener("http://127.0.0.1:{libre}/") + "]", "[" + http_obtener("file:///etc/passwd") + "]", "[" + http_obtener("/etc/passwd") + "]", "[" + http_obtener("") + "]")
imprimir("[" + http_pedir("post", u, "x", "") + "]", "[" + http_pedir("TRACE", u, "x", "") + "]", "[" + http_pedir("GET", u, "", "sin dos puntos") + "]")
imprimir("[" + http_pedir("GET", u, "", "mal nombre: x") + "]", "[" + http_pedir("GET", "nada", "", "") + "]", "[" + http_pedir("", "", "", "") + "]")
"#
        );
        let programa = c.join("http.rau");
        std::fs::write(&programa, fuente).unwrap();
        let exe = c.join("http");
        ejecutar(Command::new(&etapa3).arg("compilar").arg(&programa).arg("-o").arg(&exe));
        let sin_proxy = |orden: &mut Command| {
            for v in ["http_proxy", "HTTP_PROXY", "https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"] {
                orden.env_remove(v);
            }
            ejecutar(orden)
        };
        let jit = sin_proxy(Command::new(env!("CARGO_BIN_EXE_rau")).arg(&programa));
        let esperado = "POST /api/x|text/plain; charset=utf-8|a\"b\\c|hola ñ \"y\" más\ndos líneas\nPUT /api/x|application/json|-|dos\nPATCH /api/x|-|-|tres\nGET /api/x|-|zzz|\nDELETE /api/x|-|-|\nGET /api/x?a=1&b=2|-|-|\n[] [no]\n[] [] [] []\n[] [] []\n[] [] []\n";
        assert_eq!(jit, esperado);
        assert_eq!(sin_proxy(&mut Command::new(&exe)), esperado);
        // No deja archivos temporales (las cabeceras pueden llevar claves) y sin `curl` devuelve "".
        let temporal = c.join("tmp");
        std::fs::create_dir_all(&temporal).unwrap();
        assert_eq!(sin_proxy(Command::new(&exe).env("TMPDIR", &temporal)), esperado);
        assert_eq!(std::fs::read_dir(&temporal).unwrap().count(), 0, "quedan archivos temporales");
        assert!(sin_proxy(Command::new(&exe).env("PATH", &temporal)).starts_with("\n\n\n\n\n\n[] []\n"));
    }
    // Un programa que llena y suelta una lista grande una y otra vez no pide cada vez memoria nueva.
    #[cfg(target_os = "linux")]
    {
        let programa = c.join("memoria.rau");
        std::fs::write(&programa, MEMORIA).unwrap();
        let exe = c.join("memoria");
        ejecutar(Command::new(&etapa3).arg("compilar").arg(&programa).arg("-o").arg(&exe));
        assert_eq!(ejecutar(&mut Command::new(&exe)), "60000000 60\nmemoria contenida\n");
    }

    // Los errores de archivos dicen el motivo, el mismo con el JIT que en el ejecutable; `decimal(booleano)` y
    // `potencia` con decimales dan lo mismo.
    #[cfg(target_os = "linux")]
    {
        let carpeta = c.join("archivos");
        std::fs::create_dir_all(&carpeta).unwrap();
        std::fs::write(carpeta.join("a.txt"), "hola").unwrap();
        std::fs::write(carpeta.join("mal.txt"), [0xff, 0xfe]).unwrap();
        let casos = [
            ("imprimir(leer_archivo(d + \"/nada.txt\"))", "no se pudo leer el archivo \"D/nada.txt\": no existe"),
            ("imprimir(leer_archivo(d))", "no se pudo leer el archivo \"D\": es una carpeta"),
            ("imprimir(leer_bytes(d + \"/\"))", "no se pudo leer el archivo \"D/\": es una carpeta"),
            ("imprimir(leer_archivo(d + \"/mal.txt\"))", "no se pudo leer el archivo \"D/mal.txt\": no es texto UTF-8 válido"),
            ("escribir_archivo(d, \"x\")", "no se pudo escribir el archivo \"D\": es una carpeta"),
            ("agregar_archivo(d + \"/no/b.txt\", \"x\")", "no se pudo escribir el archivo \"D/no/b.txt\": no existe la carpeta"),
            ("escribir_bytes(d + \"/a.txt/b\", [1])", "no se pudo escribir el archivo \"D/a.txt/b\": no existe la carpeta"),
            ("crear_carpeta(d + \"/a.txt\")", "no se pudo crear la carpeta \"D/a.txt\""),
            ("borrar_archivo(d + \"/nada.txt\")", "no se pudo borrar el archivo \"D/nada.txt\""),
            ("imprimir(decimal(largo(d) > 0) + potencia(2.5, 2.5), potencia(2147483648, 2.5))", "10.882117688026185 2.137099112502523e+23"),
            ("l = [largo(d)]\nimprimir(l[4])", "índice 4 fuera de rango: la lista tiene 1 elemento"),
            ("l = [largo(d), 2, 3]\nimprimir(l[3])", "índice 3 fuera de rango: la lista tiene 3 elementos"),
            ("l: lista[texto] = []\nimprimir(l[largo(d) - largo(d)])", "índice 0 fuera de rango: la lista está vacía"),
        ];
        for (k, (codigo, esperado)) in casos.iter().enumerate() {
            let programa = c.join(format!("archivos{k}.rau"));
            std::fs::write(&programa, format!("d = argumentos_del_programa()[0]\n{codigo}\n")).unwrap();
            let exe = c.join(format!("archivos{k}"));
            ejecutar(Command::new(&etapa3).arg("compilar").arg(&programa).arg("-o").arg(&exe));
            let esperado = esperado.replace('D', &carpeta.display().to_string());
            for (motor, s) in [("JIT", Command::new(env!("CARGO_BIN_EXE_rau")).arg(&programa).arg(&carpeta).output().unwrap()), ("nativo", Command::new(&exe).arg(&carpeta).output().unwrap())] {
                let todo = format!("{}{}", String::from_utf8_lossy(&s.stdout), String::from_utf8_lossy(&s.stderr));
                assert!(todo.contains(&esperado), "{motor}, `{codigo}`: se esperaba «{esperado}» en:\n{todo}");
            }
        }
    }

    // El compilador para JavaScript (`compilador/web.rau`): proyectos de varios archivos, errores situados y formato.
    // Si está `target/rau_web.wasm` (el de Rust, de `herramientas/compilador-wasm.sh`), compara con él byte a byte.
    #[cfg(target_os = "linux")]
    if Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success()) {
        let obra = c.join("web");
        ejecutar(Command::new(&etapa3).arg("wasm").arg(raiz().join("compilador/web.rau")).arg("-o").arg(&obra));
        let compilador = c.join("rau_compilador.wasm");
        ejecutar(Command::new(&etapa3).arg(raiz().join("herramientas/unir_wasm.rau")).arg(obra.join("programa.wasm")).arg(&runtime).arg(&compilador));
        let s = Command::new("node").arg(raiz().join("herramientas/probar-compilador-web.mjs")).arg(&compilador).output().unwrap();
        assert!(s.status.success(), "{}{}", String::from_utf8_lossy(&s.stdout), String::from_utf8_lossy(&s.stderr));
    }
    let _ = std::fs::remove_dir_all(c);
}

/// Llena y suelta una lista grande muchas veces y dice si la memoria se quedó contenida (lo mira en `/proc`).
#[cfg(target_os = "linux")]
#[allow(dead_code)]
const MEMORIA: &str = r#"# Llena y suelta una lista grande muchas veces: la memoria de una vez sirve para la siguiente.
guardados: lista[lista[entero]] = []
total = 0
para vez en rango(60):
    xs: lista[entero] = []
    para i en rango(1000000):
        agregar(xs, i)
    total += largo(xs)
    # Algo pequeño que se queda, reservado después de la lista grande.
    agregar(guardados, [vez])
imprimir(total, largo(guardados))
# Lo más que llegó a ocupar (Linux): con la memoria de cada vez perdida serían cientos de MiB.
para linea en dividir(leer_archivo("/proc/self/status"), "\n"):
    si contiene(linea, "VmHWM:"):
        partes = dividir(recortar(reemplazar(linea, "VmHWM:", "")), " ")
        si entero(partes[0]) < 100000:
            imprimir("memoria contenida")
        sino:
            imprimir("memoria: {linea}")
"#;

/// Un servidor HTTP que devuelve lo que le llega (`método ruta|content-type|x-token|cuerpo`), o un 404 en `/mal`.
#[cfg(target_os = "linux")]
#[allow(dead_code)]
fn servidor_eco() -> u16 {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let puerto = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let mut datos = Vec::new();
            let mut buf = [0u8; 4096];
            let (cabeza, mut cuerpo) = loop {
                let n = s.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break (String::new(), Vec::new());
                }
                datos.extend_from_slice(&buf[..n]);
                if let Some(i) = datos.windows(4).position(|w| w == b"\r\n\r\n") {
                    break (String::from_utf8_lossy(&datos[..i]).into_owned(), datos[i + 4..].to_vec());
                }
            };
            let valor = |nombre: &str| {
                let hallado = cabeza.lines().find(|l| l.to_lowercase().starts_with(&format!("{nombre}: ")));
                hallado.map_or_else(|| "-".to_string(), |l| l[nombre.len() + 2..].to_string())
            };
            let largo: usize = valor("content-length").parse().unwrap_or(0);
            while cuerpo.len() < largo {
                let n = s.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break;
                }
                cuerpo.extend_from_slice(&buf[..n]);
            }
            let primera = cabeza.lines().next().unwrap_or("").to_string();
            let (estado, respuesta) = if primera.contains(" /mal ") {
                ("404 Not Found", "no".to_string())
            } else {
                ("200 OK", format!("{}|{}|{}|{}", primera.rsplit_once(' ').map_or("", |p| p.0), valor("content-type"), valor("x-token"), String::from_utf8_lossy(&cuerpo)))
            };
            let _ = write!(s, "HTTP/1.1 {estado}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{respuesta}", respuesta.len());
        }
    });
    puerto
}
