//! La documentación no se queda atrás: cada función integrada aparece en la especificación (§7), en la guía,
//! en el resaltado de VS Code y en el de la web, y cada palabra reservada del lexer está en la especificación (§1.5).

use std::path::Path;

fn leer(ruta: &str) -> String {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(raiz.join(ruta)).unwrap_or_else(|e| panic!("no se pudo leer {ruta}: {e}"))
}

/// ¿Aparece `nombre` como palabra completa (sin letras, cifras ni `_` pegados)?
fn aparece(texto: &str, nombre: &str) -> bool {
    let es_parte = |c: char| c.is_alphanumeric() || c == '_';
    texto.match_indices(nombre).any(|(i, _)| {
        !texto[..i].chars().next_back().is_some_and(es_parte) && !texto[i + nombre.len()..].chars().next().is_some_and(es_parte)
    })
}

fn seccion<'a>(texto: &'a str, desde: &str, hasta: &str) -> &'a str {
    let i = texto.find(desde).unwrap_or_else(|| panic!("falta la sección `{desde}`"));
    let j = texto[i..].find(hasta).map_or(texto.len(), |j| i + j);
    &texto[i..j]
}

#[test]
fn cada_funcion_integrada_esta_documentada_y_resaltada() {
    let espec = leer("docs/ESPECIFICACION.md");
    let fuentes = [
        ("la especificación (§7)", seccion(&espec, "## 7.", "## 8.").to_string()),
        ("la guía", leer("docs/GUIA.md")),
        ("el resaltado de VS Code", leer("editores/vscode/syntaxes/rau.tmLanguage.json")),
        ("el resaltado de la web", leer("web/construir.rau")),
    ];
    let faltan: Vec<String> = rau_semantica::INTEGRADAS
        .iter()
        .flat_map(|n| fuentes.iter().filter(|(_, t)| !aparece(t, n)).map(move |(donde, _)| format!("`{n}` en {donde}")))
        .collect();
    assert!(faltan.is_empty(), "faltan: {}", faltan.join(", "));
}

#[test]
fn las_palabras_reservadas_del_lexer_estan_en_la_especificacion() {
    let lexer = leer("crates/rau_sintaxis/src/lexer.rs");
    let espec = leer("docs/ESPECIFICACION.md");
    let lista = seccion(&espec, "### 1.5", "### 1.6");
    // Las palabras clave del lexer son las claves de su tabla: `"palabra" => Token`.
    let palabras: Vec<&str> = lexer
        .split('"')
        .collect::<Vec<_>>()
        .windows(3)
        .filter(|w| w[2].trim_start().starts_with("=>") && !w[1].is_empty() && w[1].chars().all(|c| c.is_lowercase()))
        .map(|w| w[1])
        .collect();
    assert!(palabras.len() >= 20, "no se encontró la tabla de palabras clave: {palabras:?}");
    let faltan: Vec<&&str> = palabras.iter().filter(|p| !aparece(lista, p)).collect();
    assert!(faltan.is_empty(), "palabras reservadas sin documentar en §1.5: {faltan:?}");
}
