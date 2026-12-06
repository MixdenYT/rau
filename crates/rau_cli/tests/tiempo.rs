//! `rau --tiempo` separa las tres fases (ver `docs/AOT.md`) sin cambiar la salida del programa.

use std::process::Command;

#[test]
fn tiempo_muestra_las_tres_fases_y_no_toca_la_salida() {
    let carpeta = std::env::temp_dir().join(format!("rau_tiempo_{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let programa = carpeta.join("hola.rau");
    std::fs::write(&programa, "imprimir(\"hola\")\n").unwrap();
    let salida = Command::new(env!("CARGO_BIN_EXE_rau")).arg("--tiempo").arg(&programa).output().unwrap();
    std::fs::remove_dir_all(&carpeta).unwrap();
    assert!(salida.status.success());
    assert_eq!(String::from_utf8_lossy(&salida.stdout), "hola\n");
    let err = String::from_utf8_lossy(&salida.stderr);
    for fase in ["comprobación: ", "código máquina: ", "ejecución: "] {
        assert!(err.contains(fase), "falta `{fase}` en `{err}`");
    }
}

/// Un `paralelo para` da lo mismo con un hilo que con muchos (`RAU_HILOS`), también cuando falla.
#[test]
fn bucle_paralelo_da_lo_mismo_con_cualquier_numero_de_hilos() {
    let carpeta = std::env::temp_dir().join(format!("rau_paralelo_{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let cabecera = "func peso(n: entero) -> entero:\n    t = 0\n    para d en rango(1, n + 1):\n        si n % d == 0:\n            t += d\n    devolver t\nn = 5000\nr: lista[entero] = []\npara k en rango(n):\n    agregar(r, 0)\n";
    let final_ = "suma = 0\npara k en rango(n):\n    suma += r[k] * (k % 7)\nimprimir(suma)\n";
    for (nombre, cuerpo) in [("bien", "paralelo para i en rango(n):\n    r[i] = peso(i)\n"), ("falla", "paralelo para i en rango(n):\n    r[i] = peso(i) // (i - 3333) + 7 // (4000 - i)\n")] {
        let programa = carpeta.join(format!("{nombre}.rau"));
        std::fs::write(&programa, format!("{cabecera}{cuerpo}{final_}")).unwrap();
        let correr = |hilos: &str| {
            let s = Command::new(env!("CARGO_BIN_EXE_rau")).env("RAU_HILOS", hilos).env("NO_COLOR", "1").arg(&programa).output().unwrap();
            (s.status.success(), String::from_utf8_lossy(&s.stdout).to_string(), String::from_utf8_lossy(&s.stderr).to_string())
        };
        let uno = correr("1");
        assert_eq!(uno.0, nombre == "bien", "{uno:?}");
        if nombre == "falla" {
            // La primera vuelta que falla es la 3333 (la división de la columna 12), no la 4000.
            assert!(uno.2.contains("división entre cero") && uno.2.contains("falla.rau:12:12"), "{uno:?}");
        }
        for hilos in ["2", "3", "8", "64"] {
            assert_eq!(correr(hilos), uno, "con {hilos} hilos");
        }
    }
    std::fs::remove_dir_all(&carpeta).unwrap();
}
