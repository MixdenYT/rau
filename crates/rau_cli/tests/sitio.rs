//! La web de `sitio_mixden/`: el servidor escrito en Rau arranca y responde por HTTP.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};

/// El servidor en marcha y su salida (que sigue abierta: si se cerrara, al ejecutable nativo lo pararía la señal
/// de escribir en una tubería rota).
struct Servidor(Child, #[allow(dead_code)] BufReader<std::process::ChildStdout>);

impl Drop for Servidor {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn arrancar(carpeta: &str) -> (Servidor, u16) {
    arrancar_con(Command::new(env!("CARGO_BIN_EXE_rau")).arg("servidor.rau"), carpeta)
}

fn arrancar_con(orden: &mut Command, carpeta: &str) -> (Servidor, u16) {
    let mut hijo = orden
        .current_dir(carpeta)
        .env("PORT", "0")
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut salida = BufReader::new(hijo.stdout.take().unwrap());
    let mut linea = String::new();
    salida.read_line(&mut linea).unwrap();
    let servidor = Servidor(hijo, salida);
    let puerto = linea.trim().rsplit(' ').next().unwrap().parse().unwrap_or_else(|_| panic!("no se pudo leer el puerto de `{linea}`"));
    (servidor, puerto)
}

fn pedir_bytes(puerto: u16, peticion: &str) -> Vec<u8> {
    let mut s = TcpStream::connect(("127.0.0.1", puerto)).unwrap();
    s.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
    s.write_all(peticion.as_bytes()).unwrap();
    let mut r = Vec::new();
    s.read_to_end(&mut r).unwrap();
    r
}

/// Con pérdidas: si una ruta sirve un binario por error, la aserción dice cuál en vez de reventar aquí.
fn pedir(puerto: u16, peticion: &str) -> String {
    String::from_utf8_lossy(&pedir_bytes(puerto, peticion)).into_owned()
}

#[test]
fn el_servidor_en_rau_sirve_la_web() {
    let carpeta = concat!(env!("CARGO_MANIFEST_DIR"), "/../../sitio_mixden");
    let (_servidor, puerto) = arrancar(carpeta);
    comprobar_la_web(puerto);
}

/// El mismo servidor compilado a código máquina propio (con el compilador escrito en Rau): la red la hace el
/// runtime escrito en Rau con llamadas al sistema de Linux, sin nada de Rust.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn el_servidor_compilado_a_codigo_maquina_sirve_la_web() {
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let carpeta = raiz.join("sitio_mixden");
    let temporal = std::env::temp_dir().join(format!("rau_sitio_nativo_{}", std::process::id()));
    std::fs::create_dir_all(&temporal).unwrap();
    let (wasm, exe) = (temporal.join("servidor.wasm"), temporal.join("servidor"));
    let runtime = raiz.join("crates/rau_wasm/runtime/rau_runtime_sistema.wasm");
    let ordenes = format!("runtime {r}\nwasm {s} {w}\nnativo {w} {r} {e}\n", r = runtime.display(), s = carpeta.join("servidor.rau").display(), w = wasm.display(), e = exe.display());
    let mut semilla = Command::new(env!("CARGO_BIN_EXE_rau")).arg(raiz.join("compilador/rau.rau")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    semilla.stdin.take().unwrap().write_all(ordenes.as_bytes()).unwrap();
    let respuesta = String::from_utf8(semilla.wait_with_output().unwrap().stdout).unwrap();
    assert!(!respuesta.contains("error") && exe.is_file(), "{respuesta}");
    {
        let (_servidor, puerto) = arrancar_con(&mut Command::new(&exe), carpeta.to_str().unwrap());
        comprobar_la_web(puerto);
        // Varias conexiones a la vez, una de ellas lenta: no frena a las demás.
        let mut lenta = TcpStream::connect(("127.0.0.1", puerto)).unwrap();
        lenta.write_all(b"GET / HT").unwrap();
        assert!(pedir(puerto, "GET /estilo.css HTTP/1.1\r\n\r\n").contains("Content-Type: text/css"));
        lenta.write_all(b"TP/1.1\r\n\r\n").unwrap();
        let mut r = String::new();
        lenta.read_to_string(&mut r).unwrap();
        assert!(r.starts_with("HTTP/1.1 200 OK\r\n"), "{r}");
    }
    let _ = std::fs::remove_dir_all(&temporal);
}

fn comprobar_la_web(puerto: u16) {

    let inicio = pedir(puerto, "GET / HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(inicio.starts_with("HTTP/1.1 200 OK\r\n"), "{inicio}");
    assert!(inicio.contains("Content-Type: text/html; charset=utf-8\r\n") && inicio.contains("<title>Mixden</title>"), "{inicio}");
    assert!(pedir(puerto, "GET /estilo.css HTTP/1.1\r\n\r\n").contains("Content-Type: text/css"));
    assert!(pedir(puerto, "GET /proyectos?x=1 HTTP/1.1\r\n\r\n").contains("Falcon Engine"));
    // Una ruta que no existe, o que intenta salir de la carpeta, da la página 404.
    for ruta in ["/nada", "/../servidor.rau", "/publico/../servidor.rau"] {
        let r = pedir(puerto, &format!("GET {ruta} HTTP/1.1\r\n\r\n"));
        assert!(r.starts_with("HTTP/1.1 404 Not Found\r\n") && !r.contains("tcp_escuchar"), "{ruta}: {r}");
    }
    assert!(pedir(puerto, "POST / HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 405"));
    assert!(pedir(puerto, "basura\r\n\r\n").starts_with("HTTP/1.1 400"));
    let cabeza = pedir(puerto, "HEAD / HTTP/1.1\r\n\r\n");
    assert!(cabeza.starts_with("HTTP/1.1 200 OK") && cabeza.ends_with("\r\n\r\n"), "{cabeza}");
}

#[test]
fn sirve_archivos_binarios_y_rechaza_rutas_peligrosas() {
    let carpeta = std::env::temp_dir().join(format!("rau_sitio_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&carpeta);
    std::fs::create_dir_all(carpeta.join("publico/sub")).unwrap();
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/../../sitio_mixden/servidor.rau"), carpeta.join("servidor.rau")).unwrap();
    let datos: Vec<u8> = (0..=255u8).cycle().take(70_000).collect();
    std::fs::write(carpeta.join("publico/foto.PNG"), &datos).unwrap();
    std::fs::write(carpeta.join("publico/index.html"), "<h1>ñ</h1>").unwrap();
    std::fs::write(carpeta.join("publico/.secreto"), "no").unwrap();
    std::fs::write(carpeta.join("secreto.txt"), "fuera").unwrap();
    std::fs::write(carpeta.join("publico/sub/p.json"), "{}").unwrap();
    let (_servidor, puerto) = arrancar(carpeta.to_str().unwrap());

    let r = pedir_bytes(puerto, "GET /foto.PNG HTTP/1.1\r\n\r\n");
    let fin = r.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let cabecera = String::from_utf8_lossy(&r[..fin]).to_string();
    assert!(cabecera.contains("Content-Type: image/png\r\n") && cabecera.contains("Content-Length: 70000\r\n"), "{cabecera}");
    assert_eq!(&r[fin..], &datos[..], "la imagen no llegó igual");
    // El tamaño anunciado es en bytes: la ñ ocupa dos.
    assert!(pedir(puerto, "GET / HTTP/1.1\r\n\r\n").contains("Content-Length: 11\r\n"));
    assert!(pedir(puerto, "GET /sub/p.json HTTP/1.1\r\n\r\n").contains("application/json"));
    // Ninguna de estas rutas debe servir archivos, y el servidor sigue vivo después de todas.
    for ruta in ["/.secreto", "/../secreto.txt", "/sub", "/sub/", "//etc/passwd", "/%2e%2e/secreto.txt", "/a%00b", "/..%2fsecreto.txt", "/sub/..", "/foto.png"] {
        // En Windows y en macOS el disco no suele distinguir mayúsculas: ahí `/foto.png` es `foto.PNG`.
        if ruta == "/foto.png" && carpeta.join("publico/foto.png").exists() {
            continue;
        }
        let r = pedir(puerto, &format!("GET {ruta} HTTP/1.1\r\n\r\n"));
        assert!(r.starts_with("HTTP/1.1 404 Not Found\r\n") && !r.contains("fuera") && !r.contains("no\n"), "{ruta}: {r}");
    }
    assert!(pedir(puerto, "GET / HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 200 OK"));
    let _ = std::fs::remove_dir_all(&carpeta);
}
