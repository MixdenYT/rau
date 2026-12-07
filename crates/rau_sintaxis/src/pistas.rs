//! Pistas para los errores más comunes: palabras de otros lenguajes, erratas en un nombre, símbolos que Rau no usa.
//! (Lo mismo que `compilador/pistas.rau`: los dos compiladores tienen que dar las mismas.)

/// Cómo se escribe en Rau una palabra que empieza una sentencia en otros lenguajes; vacío si no es ninguna.
pub fn traduccion_de_sentencia(palabra: &str) -> &'static str {
    match palabra {
        "if" => "si",
        "elif" => "sino si",
        "else" => "sino",
        "while" => "mientras",
        "for" => "para",
        "def" | "function" | "fn" | "fun" | "funcion" | "función" => "func",
        "return" | "retornar" => "devolver",
        "break" => "romper",
        "continue" => "continuar",
        "pass" => "pasar",
        "import" => "importar",
        "struct" => "estructura",
        "enum" => "enumeracion",
        "match" | "switch" => "segun",
        "case" => "caso",
        _ => "",
    }
}

/// Cómo se escribe en Rau una palabra de otros lenguajes; vacío si no es ninguna.
pub fn traduccion(palabra: &str) -> &'static str {
    match palabra {
        "in" => "en",
        "and" => "y",
        "or" => "o",
        "not" => "no",
        "true" | "True" => "verdadero",
        "false" | "False" => "falso",
        "print" | "println" | "printf" | "echo" => "imprimir",
        "len" | "length" | "longitud" => "largo",
        "range" => "rango",
        "append" | "push" | "añadir" => "agregar",
        "int" => "entero",
        "float" | "double" => "decimal",
        "str" | "string" | "String" => "texto",
        "bool" => "booleano",
        "list" => "lista",
        "dict" => "diccionario",
        "sqrt" => "raiz",
        "input" => "leer",
        "min" => "minimo",
        "max" => "maximo",
        "pow" => "potencia",
        _ => traduccion_de_sentencia(palabra),
    }
}

/// La nota para una palabra de otro lenguaje, o `None`.
pub fn nota_de_traduccion(palabra: &str) -> Option<String> {
    if matches!(palabra, "null" | "None" | "nil" | "NULL" | "nulo" | "undefined") {
        return Some("Rau no tiene un valor nulo: una variable siempre tiene un valor de su tipo".into());
    }
    let t = traduccion(palabra);
    if t.is_empty() { None } else { Some(format!("en Rau, `{palabra}` se escribe `{t}`")) }
}

/// La distancia de edición (cambios, letras de más o de menos) entre dos nombres, byte a byte.
fn distancia(a: &[u8], b: &[u8]) -> usize {
    let mut fila: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut diagonal = fila[0];
        fila[0] = i;
        for j in 1..=b.len() {
            let arriba = fila[j];
            let cambio = diagonal + usize::from(a[i - 1] != b[j - 1]);
            fila[j] = cambio.min(arriba + 1).min(fila[j - 1] + 1);
            diagonal = arriba;
        }
    }
    fila[b.len()]
}

/// El nombre de `candidatos` que más se parece a `nombre` (una errata de una letra, o de dos si es largo); si
/// empatan, el primero por orden de bytes.
pub fn parecido<'a>(nombre: &str, candidatos: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let n = nombre.len();
    let limite = if n >= 6 { 2 } else if n >= 3 { 1 } else { 0 };
    let mut mejor: Option<(usize, &str)> = None;
    for c in candidatos {
        if c == nombre || c.is_empty() || !c.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric() || b >= 0x80) {
            continue;
        }
        if c.len().abs_diff(n) > limite {
            continue;
        }
        let d = distancia(nombre.as_bytes(), c.as_bytes());
        if d == 0 || d > limite {
            continue;
        }
        if mejor.is_none_or(|(md, mc)| d < md || (d == md && c.as_bytes() < mc.as_bytes())) {
            mejor = Some((d, c));
        }
    }
    mejor.map(|(_, c)| c.to_string())
}

/// La nota «¿quisiste decir…?», o `None`.
pub fn nota_de_parecido<'a>(nombre: &str, candidatos: impl IntoIterator<Item = &'a str>) -> Option<String> {
    parecido(nombre, candidatos).map(|c| format!("¿quisiste decir `{c}`?"))
}

/// Las funciones de Rau más usadas, para proponerlas ante una errata.
pub const FUNCIONES_COMUNES: &[&str] = &[
    "imprimir", "texto", "entero", "decimal", "rango", "largo", "agregar", "leer", "abs", "raiz", "potencia", "minimo", "maximo", "piso",
    "techo", "redondear", "sen", "cos", "tan", "leer_archivo", "escribir_archivo", "agregar_archivo", "existe_archivo", "mayusculas",
    "minusculas", "recortar", "contiene", "reemplazar", "dividir", "unir", "ordenar", "invertir", "sacar", "claves", "valores", "tiene",
    "quitar", "aleatorio", "aleatorio_entre", "ahora", "esperar", "salir", "letras", "empieza_con", "termina_con", "posicion", "subtexto", "insertar", "sublista", "repetir", "suma",
];

/// La palabra (letras ASCII) que empieza en `i`.
fn palabra_en(fuente: &[u8], mut i: usize) -> &[u8] {
    let ini = i;
    while i < fuente.len() && (fuente[i].is_ascii_alphabetic() || fuente[i] == b'_' || fuente[i] >= 0x80) {
        i += 1;
    }
    &fuente[ini..i]
}

/// La pista para un error de sintaxis en `ini..fin` de `fuente`, cuando el error no trae ya una nota.
pub fn pista_de_sintaxis(fuente: &str, ini: usize, fin: usize, mensaje: &str) -> Option<String> {
    let cs = fuente.as_bytes();
    let ini = ini.min(cs.len());
    let fin = fin.clamp(ini, cs.len());
    if mensaje.starts_with("carácter inesperado `;`") {
        return Some("en Rau las líneas no terminan en `;`: quítalo".into());
    }
    if mensaje.starts_with("carácter inesperado `&`") {
        return Some("en Rau, `&&` se escribe `y`".into());
    }
    if mensaje.starts_with("carácter inesperado `|`") {
        return Some("en Rau, `||` se escribe `o`".into());
    }
    if mensaje.starts_with("carácter inesperado `!`") {
        return Some("en Rau, `!` se escribe `no` (y «distinto de» es `!=`)".into());
    }
    if mensaje.starts_with("se esperaba una expresión") {
        if ini >= 1 && cs[ini - 1] == b'+' && cs.get(ini) == Some(&b'+') {
            return Some("para sumar 1 a una variable se escribe `x += 1`".into());
        }
        if ini >= 2 && cs[ini - 1] == b'-' && cs[ini - 2] == b'-' {
            return Some("para restar 1 a una variable se escribe `x -= 1`".into());
        }
    }
    let mut linea = ini;
    while linea > 0 && cs[linea - 1] != b'\n' {
        linea -= 1;
    }
    while linea < cs.len() && (cs[linea] == b' ' || cs[linea] == b'\t') {
        linea += 1;
    }
    if let Ok(primera) = std::str::from_utf8(palabra_en(cs, linea)) {
        let t = traduccion_de_sentencia(primera);
        if !t.is_empty() {
            return Some(format!("en Rau, `{primera}` se escribe `{t}`"));
        }
    }
    let trozo = &cs[ini..fin];
    if let Ok(palabra) = std::str::from_utf8(trozo) {
        if let Some(nota) = nota_de_traduccion(palabra) {
            return Some(nota);
        }
    }
    if mensaje.starts_with("se esperaba `]`") && trozo == b":" {
        return Some("Rau no tiene rebanadas `[a:b]`: usa `sublista(lista, a, b)` o, con un texto, `subtexto(texto, a, b)`".into());
    }
    if trozo == b"en" && !mensaje.starts_with("se esperaba `en`") {
        return Some("para saber si un valor está en una lista, un texto o un diccionario: `valor en coleccion`".into());
    }
    if mensaje.starts_with("se esperaba `en`") && trozo == b"," {
        return Some("`para` recorre con una sola variable: sobre un diccionario, `para clave en d:` y dentro `d[clave]`".into());
    }
    if mensaje.contains("antes del bloque") {
        if trozo == b"=" {
            return Some("para comparar dos valores se usa `==`; un solo `=` sirve para guardar un valor".into());
        }
        if trozo == b"{" {
            return Some("en Rau los bloques empiezan con `:` y sangría, sin llaves".into());
        }
        if mensaje.ends_with("un salto de línea") {
            return Some("falta `:` al final de la línea: lo que abre un bloque (`si`, `mientras`, `para`, `func`...) termina en `:`".into());
        }
    }
    if mensaje.starts_with("se esperaba `)`") {
        return Some("revisa que cada `(` tenga su `)`".into());
    }
    if mensaje.starts_with("se esperaba `]`") {
        return Some("revisa que cada `[` tenga su `]`".into());
    }
    None
}

/// «1 argumento», «2 argumentos», «3 valores»: un número con su nombre, en singular o en plural.
pub fn cuantos(n: usize, cosa: &str) -> String {
    if n == 1 {
        format!("1 {cosa}")
    } else if cosa.ends_with('r') {
        format!("{n} {cosa}es")
    } else {
        format!("{n} {cosa}s")
    }
}

/// La función de Rau que hace lo que en otros lenguajes es un método o un campo (`lista.append`, `texto.length`).
fn funcion_de_miembro(nombre: &str) -> &'static str {
    match nombre {
        "length" | "len" | "size" | "count" | "largo" | "longitud" => "largo",
        "append" | "push" | "add" | "agregar" | "añadir" => "agregar",
        "upper" | "toUpperCase" | "mayusculas" => "mayusculas",
        "lower" | "toLowerCase" | "minusculas" => "minusculas",
        "strip" | "trim" | "recortar" => "recortar",
        "replace" | "reemplazar" => "reemplazar",
        "split" | "dividir" => "dividir",
        "join" | "unir" => "unir",
        "sort" | "ordenar" => "ordenar",
        "reverse" | "invertir" => "invertir",
        "keys" | "claves" => "claves",
        "values" | "valores" => "valores",
        "pop" | "sacar" => "sacar",
        "contains" | "includes" | "contiene" => "contiene",
        "remove" | "quitar" => "quitar",
        _ => "",
    }
}

/// La nota para `valor.nombre` cuando el valor no es una estructura.
pub fn nota_de_miembro(nombre: &str) -> String {
    let f = funcion_de_miembro(nombre);
    if f.is_empty() {
        "en Rau las funciones llevan el valor entre paréntesis: `largo(lista)`, `agregar(lista, valor)`, `mayusculas(texto)`".into()
    } else {
        let resto = if matches!(f, "agregar" | "reemplazar" | "dividir" | "unir" | "contiene" | "quitar") { ", ..." } else { "" };
        format!("en Rau se escribe `{f}(valor{resto})` en vez de `valor.{nombre}`")
    }
}

/// Qué conversión hace falta cuando se esperaba un tipo básico y llega otro; vacío si no hay una directa.
/// Los tipos van como números: 2 entero, 3 decimal, 4 texto, 5 booleano (los de `compilador/tipos.rau`).
pub fn pista_de_conversion(esperado: u8, recibido: u8) -> &'static str {
    match (esperado, recibido) {
        (2, 3) => "para quitarle los decimales usa `entero(...)`, o `redondear(...)` para redondearlo",
        (2, 4) => "para convertir el texto en número usa `entero(...)`",
        (3, 4) => "para convertir el texto en número usa `decimal(...)`",
        (4, 2) | (4, 3) | (4, 5) => "para convertirlo en texto usa `texto(...)`, o insértalo en un texto: `\"{valor}\"`",
        _ => "",
    }
}
