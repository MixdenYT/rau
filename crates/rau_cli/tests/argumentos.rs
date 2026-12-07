//! `argumentos_del_programa()`: lo que va detrás del programa en la línea de órdenes, igual con el JIT, con un
//! ejecutable de `rau compilar` y (en Windows y Linux x64) con un ejecutable de código máquina propio (`compilador/nativo.rau`).

use std::path::{Path, PathBuf};
use std::process::Command;

const PROGRAMA: &str = "a = argumentos_del_programa()\nimprimir(largo(a))\npara x en a:\n    imprimir(\"[\" + x + \"]\")\n";

/// Argumentos con todo lo raro: espacios, uno vacío, comillas, barras, acentos y cosas que parecen opciones.
const RAROS: &[&str] = &["uno", "dos tres", "", "a\\\"b", "c d\\", "x\"y\"z", "ñandú", "--tiempo", "-x", "e\"\"f", "\\"];

fn rau() -> Command {
    Command::new(env!("CARGO_BIN_EXE_rau"))
}

fn salida(c: &mut Command) -> String {
    let s = c.output().unwrap();
    assert!(s.status.success(), "{}", String::from_utf8_lossy(&s.stderr));
    String::from_utf8(s.stdout).unwrap().replace("\r\n", "\n")
}

fn esperado(args: &[&str]) -> String {
    let mut s = format!("{}\n", args.len());
    for a in args {
        s += &format!("[{a}]\n");
    }
    s
}

fn carpeta(nombre: &str) -> PathBuf {
    let c = std::env::temp_dir().join(format!("rau_argumentos_{nombre}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&c);
    std::fs::create_dir_all(&c).unwrap();
    std::fs::write(c.join("args.rau"), PROGRAMA).unwrap();
    c
}

#[test]
fn con_el_jit_y_con_rau_compilar() {
    let c = carpeta("jit");
    let programa = c.join("args.rau");
    assert_eq!(salida(rau().arg(&programa).args(RAROS)), esperado(RAROS));
    assert_eq!(salida(rau().arg("ejecutar").arg(&programa).args(["a", "b"])), esperado(&["a", "b"]));
    assert_eq!(salida(rau().arg(&programa)), esperado(&[]));
    // `--tiempo` delante es de `rau`; el programa no lo ve.
    assert_eq!(salida(rau().arg("--tiempo").arg(&programa).arg("z")), esperado(&["z"]));

    let exe = c.join(if cfg!(windows) { "args.exe" } else { "args" });
    salida(rau().arg("compilar").arg(&programa).arg("-o").arg(&exe));
    assert_eq!(salida(Command::new(&exe).args(RAROS)), esperado(RAROS));
    let _ = std::fs::remove_dir_all(c);
}

/// El ejecutable que hace el compilador escrito en Rau recibe la línea de órdenes de Windows y la separa él mismo
/// (`runtime/archivos.rau`), o lee `/proc/self/cmdline` en Linux: tiene que dar lo mismo que la biblioteca
/// estándar de Rust.
#[test]
#[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
fn con_codigo_maquina_propio() {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let c = carpeta("nativo");
    let runtime = raiz.join("crates/rau_wasm/runtime/rau_runtime_sistema.wasm");
    let (wasm, exe) = (c.join("args.wasm"), c.join(if cfg!(windows) { "args.exe" } else { "args" }));
    let ordenes = format!(
        "runtime {}\nwasm {} {}\nnativo {} {} {}\n",
        runtime.display(),
        c.join("args.rau").display(),
        wasm.display(),
        wasm.display(),
        runtime.display(),
        exe.display()
    );
    let mut hijo = rau()
        .arg(raiz.join("compilador/rau.rau"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(&mut hijo.stdin.take().unwrap(), ordenes.as_bytes()).unwrap();
    let respuesta = String::from_utf8(hijo.wait_with_output().unwrap().stdout).unwrap();
    assert!(!respuesta.contains("error"), "{respuesta}");
    assert_eq!(salida(Command::new(&exe).args(RAROS)), esperado(RAROS));
    assert_eq!(salida(&mut Command::new(&exe)), esperado(&[]));
    let _ = std::fs::remove_dir_all(c);
}
