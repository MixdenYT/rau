//! `ara --tiempo` separa las tres fases (ver `docs/AOT.md`) sin cambiar la salida del programa.

use std::process::Command;

#[test]
fn tiempo_muestra_las_tres_fases_y_no_toca_la_salida() {
    let carpeta = std::env::temp_dir().join(format!("ara_tiempo_{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let programa = carpeta.join("hola.ara");
    std::fs::write(&programa, "imprimir(\"hola\")\n").unwrap();
    let salida = Command::new(env!("CARGO_BIN_EXE_ara")).arg("--tiempo").arg(&programa).output().unwrap();
    std::fs::remove_dir_all(&carpeta).unwrap();
    assert!(salida.status.success());
    assert_eq!(String::from_utf8_lossy(&salida.stdout), "hola\n");
    let err = String::from_utf8_lossy(&salida.stderr);
    for fase in ["comprobación: ", "código máquina: ", "ejecución: "] {
        assert!(err.contains(fase), "falta `{fase}` en `{err}`");
    }
}
