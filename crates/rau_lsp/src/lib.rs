//! Servidor de lenguaje (LSP) mínimo de Rau: publica los errores de compilación mientras se escribe
//! y ofrece dar formato al documento. Habla por la entrada y salida estándar (`rau lsp`).

mod definicion;

use rau_sintaxis::lexer::{tokenizar, Tok};
use rau_sintaxis::{formato, modulos, Diagnostico};
use lsp_server::{Connection, ErrorCode, Message, Notification, Request, RequestId, Response};
use lsp_types::{
    CompletionItem, CompletionItemKind, GotoDefinitionParams, GotoDefinitionResponse, Location, CompletionOptions, CompletionParams, CompletionResponse, Diagnostic, DiagnosticSeverity, DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams,
    DocumentFormattingParams, OneOf, Position, PublishDiagnosticsParams, Range, ServerCapabilities, TextDocumentSyncCapability,
    TextDocumentSyncKind, TextEdit, Uri,
};
use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::str::FromStr;

type Resultado<T> = Result<T, Box<dyn Error + Sync + Send>>;

/// Un documento abierto: su texto y los nombres que definía la última vez que se pudo tokenizar
/// (mientras se escribe, el texto suele estar a medias y no se puede analizar).
struct Documento {
    texto: String,
    simbolos: Vec<(String, CompletionItemKind)>,
}

impl Documento {
    fn nuevo(texto: String, anterior: Option<&Documento>) -> Self {
        let simbolos = simbolos(&texto).or_else(|| anterior.map(|d| d.simbolos.clone())).unwrap_or_default();
        Documento { texto, simbolos }
    }
}

/// Posición LSP (línea y columna en unidades UTF-16) de un desplazamiento en bytes.
fn posicion(texto: &str, desplazamiento: usize) -> Position {
    let mut fin = desplazamiento.min(texto.len());
    while !texto.is_char_boundary(fin) {
        fin -= 1;
    }
    let antes = &texto[..fin];
    let linea = antes.matches('\n').count();
    let inicio = antes.rfind('\n').map_or(0, |i| i + 1);
    Position::new(linea as u32, antes[inicio..].encode_utf16().count() as u32)
}

/// Desplazamiento en bytes de una posición LSP (línea y columna en unidades UTF-16); el final de la línea si la columna se pasa.
fn desplazamiento(texto: &str, p: Position) -> usize {
    let inicio = texto.split_inclusive('\n').take(p.line as usize).map(str::len).sum::<usize>();
    let linea = texto[inicio..].split('\n').next().unwrap_or("");
    let mut unidades = 0;
    for (i, c) in linea.char_indices() {
        if unidades >= p.character {
            return inicio + i;
        }
        unidades += c.len_utf16() as u32;
    }
    inicio + linea.len()
}

fn aviso(fuentes: &modulos::Fuentes, clave: &str, texto: &str, d: &Diagnostico, gravedad: DiagnosticSeverity) -> Diagnostic {
    let mut mensaje = d.mensaje.clone();
    if !d.etiqueta.is_empty() && d.etiqueta != d.mensaje {
        mensaje = format!("{mensaje} ({})", d.etiqueta);
    }
    if let Some(nota) = &d.nota {
        mensaje = format!("{mensaje}\n{nota}");
    }
    // Un error de otro archivo (un módulo importado) se muestra al principio de este.
    let rango = match fuentes.localizar(&d.span) {
        Some((f, r)) if f.clave == clave => Range::new(posicion(texto, r.start), posicion(texto, r.end)),
        Some((f, _)) => {
            mensaje = format!("en `{}`: {mensaje}", f.nombre);
            Range::default()
        }
        None => Range::default(),
    };
    Diagnostic { range: rango, severity: Some(gravedad), source: Some("rau".into()), message: mensaje, ..Default::default() }
}

/// Todos los errores del documento `clave` (con su texto actual); `leer` busca los módulos que importe.
pub fn diagnosticar(clave: &str, nombre: &str, texto: &str, leer: modulos::Lector) -> Vec<Diagnostic> {
    let (fuentes, ast) = modulos::cargar(clave, nombre, texto.to_string(), leer);
    let (errores, avisos) = match ast {
        Err(d) => (vec![d], Vec::new()),
        Ok(a) => (rau_semantica::comprobar(&a).err().unwrap_or_default(), rau_semantica::avisos(&a)),
    };
    errores.iter().map(|d| aviso(&fuentes, clave, texto, d, DiagnosticSeverity::ERROR))
        .chain(avisos.iter().map(|d| aviso(&fuentes, clave, texto, d, DiagnosticSeverity::WARNING)))
        .collect()
}

/// Ruta del disco de un `file:///…` (con los `%xx` decodificados).
fn ruta_de_uri(uri: &str) -> Option<PathBuf> {
    let resto = uri.strip_prefix("file://")?;
    let mut bytes = Vec::with_capacity(resto.len());
    let b = resto.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| resto.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(v) => {
                bytes.push(v);
                i += 3;
            }
            None => {
                bytes.push(b[i]);
                i += 1;
            }
        }
    }
    let mut ruta = String::from_utf8(bytes).ok()?;
    // `/C:/carpeta` → `C:/carpeta` en Windows.
    if ruta.len() > 2 && ruta.as_bytes()[0] == b'/' && ruta.as_bytes()[2] == b':' {
        ruta.remove(0);
    }
    Some(PathBuf::from(ruta))
}

/// Errores del documento abierto en `uri`; los módulos se buscan junto a su archivo.
fn diagnosticar_uri(uri: &str, texto: &str) -> Vec<Diagnostic> {
    let ruta = ruta_de_uri(uri);
    let carpeta = ruta.as_deref().and_then(Path::parent).map(Path::to_path_buf);
    let nombre = ruta.as_deref().and_then(Path::file_name).map_or_else(|| "documento.rau".into(), |n| n.to_string_lossy().to_string());
    let manifiesto = carpeta.as_deref().and_then(|c| rau_paquetes::Manifiesto::buscar(c).ok().flatten());
    let leer = |k: &str| match rau_paquetes::leer_de_carpeta(carpeta.as_ref()?, k) {
        Some((p, t)) => Some((p.display().to_string(), t)),
        None => manifiesto.as_ref().and_then(|m| m.leer_modulo(k)),
    };
    diagnosticar(&nombre, &nombre, texto, &leer)
}

fn publicar(c: &Connection, uri: &str, diagnosticos: Vec<Diagnostic>) -> Resultado<()> {
    let params = PublishDiagnosticsParams { uri: Uri::from_str(uri)?, diagnostics: diagnosticos, version: None };
    let n = Notification::new("textDocument/publishDiagnostics".into(), params);
    c.sender.send(Message::Notification(n))?;
    Ok(())
}

const PALABRAS_CLAVE: &[&str] = &[
    "const", "global", "importar", "func", "estructura", "enumeracion", "segun", "caso", "devolver", "si", "sino", "mientras", "para", "en",
    "romper", "continuar", "pasar", "verdadero", "falso", "y", "o", "no", "externa", "clase", "extiende", "cuando", "exportar",
];
const TIPOS: &[&str] = &["entero", "decimal", "texto", "booleano", "lista", "diccionario"];

/// Los nombres que define el documento: funciones, estructuras, enumeraciones, constantes, globales y
/// variables (también parámetros y campos). `None` si el texto no se puede ni tokenizar.
fn simbolos(texto: &str) -> Option<Vec<(String, CompletionItemKind)>> {
    let toks = tokenizar(texto).ok()?;
    let mut vistos = HashSet::new();
    let mut salida = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        let Tok::Ident(nombre) = &t.tok else { continue };
        let previo = i.checked_sub(1).map(|j| &toks[j].tok);
        let tipo = match previo {
            Some(Tok::Func) => CompletionItemKind::FUNCTION,
            Some(Tok::Estructura | Tok::Clase) => CompletionItemKind::STRUCT,
            // `externa func f`, `externa tipo T`, `cuando evento`: lo da el anfitrión.
            Some(Tok::Ident(p)) if p == "tipo" && i >= 2 && toks[i - 2].tok == Tok::Externa => CompletionItemKind::INTERFACE,
            Some(Tok::Extiende) => CompletionItemKind::INTERFACE,
            Some(Tok::Enumeracion) => CompletionItemKind::ENUM,
            Some(Tok::Const) => CompletionItemKind::CONSTANT,
            // Un `.` delante indica un campo o método de otro objeto, no un nombre propio.
            Some(Tok::Punto) => continue,
            // `nombre =`, `nombre += …` o `nombre: tipo`: una variable, un parámetro o un campo.
            _ if matches!(
                toks.get(i + 1).map(|s| &s.tok),
                Some(Tok::Igual | Tok::MasIgual | Tok::MenosIgual | Tok::PorIgual | Tok::EntreIgual | Tok::DosPuntos)
            ) => CompletionItemKind::VARIABLE,
            _ if matches!(previo, Some(Tok::Global)) => CompletionItemKind::VARIABLE,
            _ => continue,
        };
        if vistos.insert(nombre.clone()) {
            salida.push((nombre.clone(), tipo));
        }
    }
    Some(salida)
}

fn sugerencias(simbolos: &[(String, CompletionItemKind)]) -> Vec<CompletionItem> {
    let item = |etiqueta: &str, tipo| CompletionItem { label: etiqueta.to_string(), kind: Some(tipo), ..Default::default() };
    let propios: HashSet<&str> = simbolos.iter().map(|(n, _)| n.as_str()).collect();
    let mut v: Vec<CompletionItem> = simbolos.iter().map(|(n, k)| item(n, *k)).collect();
    let fijos = PALABRAS_CLAVE.iter().map(|p| (*p, CompletionItemKind::KEYWORD))
        .chain(TIPOS.iter().map(|t| (*t, CompletionItemKind::CLASS)))
        .chain(rau_semantica::INTEGRADAS.iter().map(|f| (*f, CompletionItemKind::FUNCTION)))
        .chain(["PI", "E"].into_iter().map(|c| (c, CompletionItemKind::CONSTANT)));
    v.extend(fijos.filter(|(n, _)| !propios.contains(n)).map(|(n, k)| item(n, k)));
    v
}

fn formatear(texto: &str) -> Vec<TextEdit> {
    match formato::formatear(texto) {
        Ok(nuevo) if nuevo != texto => vec![TextEdit::new(Range::new(Position::new(0, 0), posicion(texto, texto.len())), nuevo)],
        // Ya tiene formato, o el programa tiene errores y no se toca.
        _ => Vec::new(),
    }
}

fn responder(c: &Connection, id: RequestId, resultado: Result<serde_json::Value, String>) -> Resultado<()> {
    let r = match resultado {
        Ok(v) => Response::new_ok(id, v),
        Err(m) => Response::new_err(id, ErrorCode::MethodNotFound as i32, m),
    };
    c.sender.send(Message::Response(r))?;
    Ok(())
}

fn solicitud(c: &Connection, docs: &HashMap<String, Documento>, req: Request) -> Resultado<()> {
    let resultado = match req.method.as_str() {
        "textDocument/formatting" => {
            let p: DocumentFormattingParams = serde_json::from_value(req.params)?;
            let ediciones = docs.get(p.text_document.uri.as_str()).map(|d| formatear(&d.texto)).unwrap_or_default();
            Ok(serde_json::to_value(ediciones)?)
        }
        "textDocument/definition" => {
            let p: GotoDefinitionParams = serde_json::from_value(req.params)?;
            let uri = p.text_document_position_params.text_document.uri;
            let destino = docs.get(uri.as_str()).and_then(|d| {
                let desplazamiento = desplazamiento(&d.texto, p.text_document_position_params.position);
                definicion::buscar(&d.texto, desplazamiento).map(|r| Range::new(posicion(&d.texto, r.start), posicion(&d.texto, r.end)))
            });
            Ok(serde_json::to_value(destino.map(|rango| GotoDefinitionResponse::Scalar(Location::new(uri, rango))))?)
        }
        "textDocument/completion" => {
            let p: CompletionParams = serde_json::from_value(req.params)?;
            let propios = docs.get(p.text_document_position.text_document.uri.as_str()).map_or(&[][..], |d| &d.simbolos);
            Ok(serde_json::to_value(CompletionResponse::Array(sugerencias(propios)))?)
        }
        otro => Err(format!("`{otro}` no está soportado")),
    };
    responder(c, req.id, resultado)
}

fn notificacion(c: &Connection, docs: &mut HashMap<String, Documento>, n: Notification) -> Resultado<()> {
    match n.method.as_str() {
        "textDocument/didOpen" => {
            let p: DidOpenTextDocumentParams = serde_json::from_value(n.params)?;
            let (uri, texto) = (p.text_document.uri.to_string(), p.text_document.text);
            publicar(c, &uri, diagnosticar_uri(&uri, &texto))?;
            docs.insert(uri, Documento::nuevo(texto, None));
        }
        "textDocument/didChange" => {
            let p: DidChangeTextDocumentParams = serde_json::from_value(n.params)?;
            // Sincronización completa: el último cambio trae el texto entero.
            if let Some(cambio) = p.content_changes.into_iter().last() {
                let uri = p.text_document.uri.to_string();
                publicar(c, &uri, diagnosticar_uri(&uri, &cambio.text))?;
                let nuevo = Documento::nuevo(cambio.text, docs.get(&uri));
                docs.insert(uri, nuevo);
            }
        }
        "textDocument/didClose" => {
            let p: DidCloseTextDocumentParams = serde_json::from_value(n.params)?;
            let uri = p.text_document.uri.to_string();
            docs.remove(&uri);
            publicar(c, &uri, Vec::new())?;
        }
        _ => {}
    }
    Ok(())
}

/// Atiende a un cliente hasta que pida cerrar.
pub fn servir(c: &Connection) -> Resultado<()> {
    let capacidades = ServerCapabilities {
        text_document_sync: Some(TextDocumentSyncCapability::Kind(TextDocumentSyncKind::FULL)),
        document_formatting_provider: Some(OneOf::Left(true)),
        completion_provider: Some(CompletionOptions::default()),
        definition_provider: Some(OneOf::Left(true)),
        ..Default::default()
    };
    c.initialize(serde_json::to_value(capacidades)?)?;
    let mut docs = HashMap::new();
    for mensaje in &c.receiver {
        match mensaje {
            Message::Request(req) => {
                if c.handle_shutdown(&req)? {
                    return Ok(());
                }
                solicitud(c, &docs, req)?;
            }
            Message::Notification(n) => notificacion(c, &mut docs, n)?,
            Message::Response(_) => {}
        }
    }
    Ok(())
}

/// El servidor por la entrada y salida estándar, como lo lanzan los editores.
pub fn servir_stdio() -> Resultado<()> {
    let (conexion, hilos) = Connection::stdio();
    servir(&conexion)?;
    drop(conexion);
    hilos.join()?;
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn sin_modulos(_: &str) -> Option<(String, String)> {
        None
    }

    #[test]
    fn un_programa_correcto_no_tiene_avisos() {
        assert!(diagnosticar("a.rau", "a.rau", "x = 1\nimprimir(x)\n", &sin_modulos).is_empty());
    }

    #[test]
    fn el_error_de_tipos_apunta_a_su_sitio() {
        let d = diagnosticar("a.rau", "a.rau", "x = 1\nt = x + \"a\"\n", &sin_modulos);
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].range.start.line, d[0].range.start.character), (1, 4));
        assert_eq!(d[0].range.end.line, 1);
        assert!(d[0].message.contains("texto"), "{}", d[0].message);
    }

    #[test]
    fn los_errores_de_sintaxis_tambien_se_publican() {
        let d = diagnosticar("a.rau", "a.rau", "si 1 +:\n    pasar\n", &sin_modulos);
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].range.start.line, 0);
    }

    #[test]
    fn las_columnas_cuentan_unidades_utf16() {
        // «ñ» ocupa 2 bytes en UTF-8 y 1 unidad en UTF-16; el emoji, 4 bytes y 2 unidades.
        let texto = "x = \"ñ😀\" + 1\n";
        let d = diagnosticar("a.rau", "a.rau", texto, &sin_modulos);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].range.start, Position::new(0, 4));
        assert_eq!(d[0].range.end, Position::new(0, 13));
    }

    #[test]
    fn los_errores_de_un_modulo_salen_al_principio_con_su_nombre() {
        let leer = |k: &str| (k == "mod.rau").then(|| ("mod.rau".to_string(), "func f() -> entero:\n    devolver \"a\"\n".to_string()));
        let d = diagnosticar("a.rau", "a.rau", "importar mod\nimprimir(f())\n", &leer);
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].range, Range::default());
        assert!(d[0].message.starts_with("en `mod.rau`"), "{}", d[0].message);
    }

    #[test]
    fn las_palabras_clave_de_la_lista_son_las_del_lexer() {
        for p in PALABRAS_CLAVE {
            assert!(tokenizar(p).unwrap()[0].tok.es_palabra_clave(), "`{p}` no es una palabra clave");
        }
        // Y no falta ninguna: probamos cada palabra de la gramática de la especificación.
        let reservadas = "const global importar func estructura enumeracion segun caso devolver si sino mientras para en romper continuar pasar verdadero falso y o no externa clase extiende cuando exportar";
        assert_eq!(reservadas.split(' ').collect::<Vec<_>>(), PALABRAS_CLAVE);
    }

    #[test]
    fn encuentra_los_nombres_del_documento() {
        let texto = "const MAXIMO = 3\nglobal total = 0\nestructura Punto:\n    px: entero\n    func mover(este, dx: entero):\n        este.px += dx\nenumeracion Color:\n    rojo\nfunc doble(n: entero) -> entero:\n    resultado = n * 2\n    devolver resultado\np = Punto(1)\np.px = 4\n";
        let s: HashMap<_, _> = simbolos(texto).unwrap().into_iter().collect();
        for (nombre, tipo) in [
            ("MAXIMO", CompletionItemKind::CONSTANT), ("total", CompletionItemKind::VARIABLE), ("Punto", CompletionItemKind::STRUCT),
            ("px", CompletionItemKind::VARIABLE), ("mover", CompletionItemKind::FUNCTION), ("dx", CompletionItemKind::VARIABLE),
            ("Color", CompletionItemKind::ENUM), ("doble", CompletionItemKind::FUNCTION), ("n", CompletionItemKind::VARIABLE),
            ("resultado", CompletionItemKind::VARIABLE), ("p", CompletionItemKind::VARIABLE),
        ] {
            assert_eq!(s.get(nombre), Some(&tipo), "{nombre}");
        }
        assert!(!s.contains_key("este"), "`este.px` es un campo, no un nombre propio");
    }

    #[test]
    fn las_sugerencias_incluyen_lo_integrado_y_no_repiten_lo_propio() {
        let propios = vec![("imprimir".to_string(), CompletionItemKind::FUNCTION), ("mio".to_string(), CompletionItemKind::VARIABLE)];
        let v = sugerencias(&propios);
        let etiquetas: Vec<&str> = v.iter().map(|i| i.label.as_str()).collect();
        for esperado in ["mio", "si", "mientras", "entero", "raiz", "leer_archivo", "PI"] {
            assert!(etiquetas.contains(&esperado), "falta {esperado}");
        }
        assert_eq!(etiquetas.iter().filter(|e| **e == "imprimir").count(), 1);
    }

    #[test]
    fn convierte_posiciones_en_los_dos_sentidos() {
        let texto = "ab\nñ😀x\n\nfin";
        for desplazamiento_esperado in [0, 1, 2, 3, 5, 9, 10, 11, 12, 14] {
            let p = posicion(texto, desplazamiento_esperado);
            assert_eq!(desplazamiento(texto, p), desplazamiento_esperado, "{p:?}");
        }
        // Una columna que se pasa de la línea cae al final de la línea.
        assert_eq!(desplazamiento("abc\nd", Position::new(0, 99)), 3);
        assert_eq!(desplazamiento("abc\nd", Position::new(7, 0)), 5);
    }

    #[test]
    fn decodifica_las_rutas_de_los_uri() {
        assert_eq!(ruta_de_uri("file:///home/a%20b/x.rau"), Some(PathBuf::from("/home/a b/x.rau")));
        assert_eq!(ruta_de_uri("file:///C:/rau/x.rau"), Some(PathBuf::from("C:/rau/x.rau")));
        assert_eq!(ruta_de_uri("untitled:Sin-titulo"), None);
    }

    #[test]
    fn el_formato_cubre_todo_el_documento() {
        let e = formatear("x   = 1\nsi x == 1:\n  imprimir( x )\n");
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].range, Range::new(Position::new(0, 0), Position::new(3, 0)));
        assert!(formatear(&e[0].new_text).is_empty());
        assert!(formatear("si 1 +:\n").is_empty());
    }
}
