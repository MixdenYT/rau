//! Las peticiones con cuerpo (`POST` con `Content-Length`) llegan enteras a `tcp_leer`, aunque el cuerpo
//! llegue en un paquete aparte.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

struct Servidor(Child);

impl Drop for Servidor {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

const ECO: &str = "s = tcp_escuchar(0)
imprimir(\"puerto {tcp_puerto(s)}\")
mientras verdadero:
    c = tcp_esperar(s, 1000)
    si c >= 0:
        p = tcp_leer(c)
        partes = dividir(p, \"\\r\\n\\r\\n\")
        tcp_enviar(c, \"HTTP/1.1 200 OK\\r\\nConnection: close\\r\\n\\r\\n[\" + partes[1] + \"]\")
        tcp_cerrar(c)
";

fn arrancar() -> (Servidor, u16) {
    let carpeta = std::env::temp_dir().join(format!("ara-cuerpo-{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    std::fs::write(carpeta.join("eco.ara"), ECO).unwrap();
    let mut hijo = Command::new(env!("CARGO_BIN_EXE_ara"))
        .arg("eco.ara")
        .current_dir(&carpeta)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let salida = hijo.stdout.take().unwrap();
    let servidor = Servidor(hijo);
    let mut linea = String::new();
    BufReader::new(salida).read_line(&mut linea).unwrap();
    let puerto = linea.trim().rsplit(' ').next().unwrap().parse().unwrap();
    (servidor, puerto)
}

fn enviar_en_dos_partes(puerto: u16, cabeza: &str, cuerpo: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", puerto)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    s.write_all(cabeza.as_bytes()).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    s.write_all(cuerpo.as_bytes()).unwrap();
    let mut r = String::new();
    s.read_to_string(&mut r).unwrap();
    r
}

#[test]
fn el_cuerpo_de_un_post_llega_entero() {
    let (_servidor, puerto) = arrancar();
    let cuerpo = "nombre\tLía\nidea\tun juego";
    let cabeza = format!("POST /api/idea HTTP/1.1\r\nHost: x\r\ncontent-length: {}\r\n\r\n", cuerpo.len());
    let r = enviar_en_dos_partes(puerto, &cabeza, cuerpo);
    assert!(r.ends_with(&format!("[{cuerpo}]")), "respuesta: {r}");
    // Sin Content-Length no se espera ningún cuerpo
    let r = enviar_en_dos_partes(puerto, "GET / HTTP/1.1\r\nHost: x\r\n\r\n", "");
    assert!(r.ends_with("[]"), "respuesta: {r}");
}
