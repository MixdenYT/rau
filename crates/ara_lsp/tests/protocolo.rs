//! Una sesión completa del protocolo: inicializar, abrir, editar, formatear, cerrar y apagar.

use lsp_server::{Connection, Message, Notification, Request, RequestId};
use serde_json::{json, Value};

fn notificar(c: &Connection, metodo: &str, params: Value) {
    c.sender.send(Message::Notification(Notification::new(metodo.into(), params))).unwrap();
}

fn siguiente(c: &Connection) -> Message {
    c.receiver.recv_timeout(std::time::Duration::from_secs(10)).expect("el servidor no respondió")
}

fn diagnosticos(c: &Connection, uri: &str) -> Vec<Value> {
    let Message::Notification(n) = siguiente(c) else { panic!("se esperaba una notificación") };
    assert_eq!(n.method, "textDocument/publishDiagnostics");
    assert_eq!(n.params["uri"], uri);
    n.params["diagnostics"].as_array().unwrap().clone()
}

#[test]
fn sesion_completa() {
    let (servidor, cliente) = Connection::memory();
    let hilo = std::thread::spawn(move || ara_lsp::servir(&servidor).unwrap());

    cliente.sender.send(Message::Request(Request::new(RequestId::from(1), "initialize".into(), json!({"capabilities": {}})))).unwrap();
    let Message::Response(r) = siguiente(&cliente) else { panic!() };
    let capacidades = r.response_result.unwrap()["capabilities"].clone();
    assert_eq!(capacidades["documentFormattingProvider"], true);
    assert_eq!(capacidades["definitionProvider"], true);
    notificar(&cliente, "initialized", json!({}));

    let uri = "file:///tmp/ara_lsp_prueba/programa.ara";
    notificar(&cliente, "textDocument/didOpen", json!({"textDocument": {"uri": uri, "languageId": "ara", "version": 1, "text": "x = 1\nt = x + \"a\"\n"}}));
    let d = diagnosticos(&cliente, uri);
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0]["range"]["start"], json!({"line": 1, "character": 4}));
    assert_eq!(d[0]["severity"], 1);
    assert_eq!(d[0]["source"], "ara");

    // Se corrige el error: ya no hay avisos.
    notificar(&cliente, "textDocument/didChange", json!({"textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": "x = 1   \nt = x + 2\n\n\n\n\n"}]}));
    assert!(diagnosticos(&cliente, uri).is_empty());

    // Dar formato al texto sin guardar.
    cliente.sender.send(Message::Request(Request::new(RequestId::from(2), "textDocument/formatting".into(), json!({"textDocument": {"uri": uri}, "options": {"tabSize": 4, "insertSpaces": true}})))).unwrap();
    let Message::Response(r) = siguiente(&cliente) else { panic!() };
    let ediciones = r.response_result.unwrap();
    assert_eq!(ediciones[0]["newText"], "x = 1\nt = x + 2\n");

    // Autocompletado: lo integrado y los nombres del documento, también con el texto a medias.
    let pedir = |id: i32| Message::Request(Request::new(RequestId::from(id), "textDocument/completion".into(), json!({"textDocument": {"uri": uri}, "position": {"line": 1, "character": 0}})));
    let etiquetas = |m: Message| -> Vec<String> {
        let Message::Response(r) = m else { panic!() };
        r.response_result.unwrap().as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap().to_string()).collect()
    };
    cliente.sender.send(pedir(10)).unwrap();
    let e = etiquetas(siguiente(&cliente));
    for esperado in ["x", "t", "imprimir", "si", "entero"] {
        assert!(e.contains(&esperado.to_string()), "falta {esperado}: {e:?}");
    }
    notificar(&cliente, "textDocument/didChange", json!({"textDocument": {"uri": uri, "version": 3}, "contentChanges": [{"text": "x = 1\nnuevo = 2\nimprimir(\"sin cerrar\n"}]}));
    assert_eq!(diagnosticos(&cliente, uri).len(), 1);
    cliente.sender.send(pedir(11)).unwrap();
    // El texto no se puede tokenizar: se conservan los nombres de la última versión buena.
    assert!(etiquetas(siguiente(&cliente)).contains(&"t".to_string()));
    notificar(&cliente, "textDocument/didChange", json!({"textDocument": {"uri": uri, "version": 4}, "contentChanges": [{"text": "x = 1   \nt = x + 2\n\n\n\n\n"}]}));
    assert!(diagnosticos(&cliente, uri).is_empty());

    // Ir a la definición: `x` en la línea 1 salta a su asignación; un número no salta a ningún sitio.
    let definicion = |id: i32, linea: u32, columna: u32| {
        cliente.sender.send(Message::Request(Request::new(RequestId::from(id), "textDocument/definition".into(), json!({"textDocument": {"uri": uri}, "position": {"line": linea, "character": columna}})))).unwrap();
        let Message::Response(r) = siguiente(&cliente) else { panic!() };
        r.response_result.unwrap()
    };
    let d = definicion(20, 1, 4);
    assert_eq!(d["uri"], uri);
    assert_eq!(d["range"], json!({"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 1}}));
    assert!(definicion(21, 1, 8).is_null());

    // Una petición desconocida recibe un error, no cuelga al servidor.
    cliente.sender.send(Message::Request(Request::new(RequestId::from(3), "textDocument/hover".into(), json!({})))).unwrap();
    let Message::Response(r) = siguiente(&cliente) else { panic!() };
    assert!(r.response_result.is_err());

    notificar(&cliente, "textDocument/didClose", json!({"textDocument": {"uri": uri}}));
    assert!(diagnosticos(&cliente, uri).is_empty());

    cliente.sender.send(Message::Request(Request::new(RequestId::from(4), "shutdown".into(), Value::Null))).unwrap();
    let Message::Response(r) = siguiente(&cliente) else { panic!() };
    assert!(r.response_result.is_ok());
    notificar(&cliente, "exit", Value::Null);
    hilo.join().unwrap();
}
