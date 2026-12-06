//! Proyectos con `ara.toml`: dependencias por ruta y por git, con el binario `ara` de verdad.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn ara(carpeta: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ara")).current_dir(carpeta).args(args).output().unwrap()
}

fn texto(b: &[u8]) -> String {
    String::from_utf8_lossy(b).to_string()
}

fn proyecto(nombre: &str) -> PathBuf {
    let c = std::env::temp_dir().join(format!("ara_cli_{}_{nombre}", std::process::id()));
    let _ = std::fs::remove_dir_all(&c);
    std::fs::create_dir_all(&c).unwrap();
    c
}

fn escribir(ruta: PathBuf, contenido: &str) {
    std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    std::fs::write(ruta, contenido).unwrap();
}

const MATES: &str = "func doble(n: entero) -> entero:\n    devolver n * 2\n";

#[test]
fn una_dependencia_por_ruta_se_importa_con_su_nombre() {
    let c = proyecto("ruta");
    escribir(c.join("mates/vectores.ara"), MATES);
    escribir(c.join("app/ara.toml"), "[dependencias]\nmates = { ruta = \"../mates\" }\n");
    escribir(c.join("app/src/principal.ara"), "importar mates.vectores\nimprimir(doble(21), vectores.doble(4))\n");
    // El `ara.toml` está en una carpeta superior al programa.
    let r = ara(&c.join("app"), &["src/principal.ara"]);
    assert!(r.status.success(), "{}", texto(&r.stderr));
    assert_eq!(texto(&r.stdout), "42 8\n");

    // Compilado, el ejecutable lleva dentro el módulo: funciona sin el proyecto.
    let r = ara(&c.join("app"), &["compilar", "src/principal.ara", "-o", "../suelto"]);
    assert!(r.status.success(), "{}", texto(&r.stderr));
    std::fs::remove_dir_all(c.join("mates")).unwrap();
    let r = Command::new(c.join("suelto")).current_dir(std::env::temp_dir()).output().unwrap();
    assert_eq!(texto(&r.stdout), "42 8\n", "{}", texto(&r.stderr));
}

#[test]
fn sin_la_dependencia_el_error_es_claro() {
    let c = proyecto("sin");
    escribir(c.join("principal.ara"), "importar mates.vectores\nimprimir(1)\n");
    let r = ara(&c, &["principal.ara"]);
    assert!(!r.status.success());
    assert!(texto(&r.stderr).contains("no se encontró el módulo"), "{}", texto(&r.stderr));
}

#[test]
fn un_manifiesto_roto_se_avisa() {
    let c = proyecto("roto");
    escribir(c.join("ara.toml"), "[dependencias]\nmates = { }\n");
    escribir(c.join("principal.ara"), "imprimir(1)\n");
    let r = ara(&c, &["principal.ara"]);
    assert!(!r.status.success());
    assert!(texto(&r.stderr).contains("necesita `ruta` o `git`"), "{}", texto(&r.stderr));
    let r = ara(&c, &["instalar"]);
    assert!(!r.status.success());
}

#[test]
fn instalar_descarga_de_git_y_el_programa_lo_usa() {
    if Command::new("git").arg("--version").output().is_err() {
        return;
    }
    let c = proyecto("git");
    escribir(c.join("repo/util.ara"), MATES);
    for args in [&["init", "--quiet"][..], &["add", "."], &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "--quiet", "-m", "uno"]] {
        let r = Command::new("git").current_dir(c.join("repo")).args(args).output().unwrap();
        assert!(r.status.success(), "{args:?}: {}", texto(&r.stderr));
    }
    // En Windows, `C:/…` lleva una barra más delante: `file:///C:/…`.
    let repo = c.join("repo").display().to_string().replace('\\', "/");
    let repo = if repo.starts_with('/') { repo } else { format!("/{repo}") };
    escribir(c.join("app/ara.toml"), &format!("[dependencias]\nlib = {{ git = \"file://{repo}\" }}\n"));
    escribir(c.join("app/principal.ara"), "importar lib.util\nimprimir(doble(5))\n");
    let r = ara(&c.join("app"), &["instalar"]);
    assert!(r.status.success(), "{}", texto(&r.stderr));
    assert!(texto(&r.stdout).contains("descargada"), "{}", texto(&r.stdout));
    let r = ara(&c.join("app"), &["principal.ara"]);
    assert_eq!(texto(&r.stdout), "10\n", "{}", texto(&r.stderr));
}
