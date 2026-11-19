//! El runtime de WebAssembly escrito en Rust (`runtime/rust/ara_runtime.wasm`, la referencia del escrito en Ara) se
//! compila aparte con `herramientas/runtime-wasm.sh`.
//! Estas pruebas avisan si se queda viejo o no tiene lo que el compilador necesita.

/// FNV-1a de 64 bits sobre las fuentes del runtime, igual que `herramientas/runtime-wasm.sh`.
fn huella() -> String {
    let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../ara_runtime");
    let mut rutas: Vec<_> = std::fs::read_dir(format!("{base}/src")).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "rs")).collect();
    rutas.sort();
    rutas.push(format!("{base}/Cargo.toml").into());
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for r in rutas {
        for b in std::fs::read_to_string(r).unwrap().replace("\r\n", "\n").bytes() {
            h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

#[test]
fn runtime_al_dia() {
    let guardada = include_str!("../runtime/rust/huella.txt").trim();
    assert_eq!(guardada, huella(), "las fuentes de `ara_runtime` cambiaron: recompila el runtime de WebAssembly con `herramientas/runtime-wasm.sh`");
}

#[test]
fn el_runtime_tiene_lo_que_usa_el_compilador() {
    // Un programa con un poco de todo: si al runtime le faltara una función, `compilar` fallaría al buscarla.
    let src = "estructura P:\n    x: entero\nenumeracion C:\n    a\nd = {\"k\": [P(1)]}\nl = [C.a]\nimprimir(d, l, texto(1.5) + \"x\", largo(dividir(\"a,b\", \",\")))\n";
    let ast = ara_sintaxis::analizar(src).unwrap();
    let hir = ara_semantica::comprobar(&ast).unwrap();
    let m = ara_wasm::compilar(&hir).unwrap();
    assert!(m.starts_with(b"\0asm"));
    assert!(ara_wasm::integradas_del_sistema(&hir).is_empty());
}
