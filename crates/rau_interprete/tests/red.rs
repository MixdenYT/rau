//! La red de la biblioteca: un servidor escrito en Rau atiende a un cliente de Rust, con el JIT y con las closures.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

fn ejecutar(src: &str, con_jit: bool) -> Result<String, String> {
    let src = src.to_string();
    std::thread::spawn(move || {
        let ast = rau_sintaxis::analizar(&src).map_err(|d| d.mensaje)?;
        let hir = rau_semantica::comprobar(&ast).map_err(|e| e.into_iter().map(|d| d.mensaje).collect::<Vec<_>>().join("\n"))?;
        let mut salida = Vec::new();
        if con_jit {
            let r = rau_interprete::ejecutar(&hir, &mut salida);
            if r.is_ok() {
                assert_eq!(rau_interprete::objetos_vivos(), 0, "el JIT dejó textos sin liberar");
            }
            r
        } else {
            rau_interprete::ejecutar_sin_jit(&hir, &mut salida)
        }
        .map_err(|e| e.0)?;
        Ok(String::from_utf8(salida).unwrap())
    })
    .join()
    .unwrap()
}

/// Espera a que el servidor escriba su puerto, se conecta, manda `peticion` y devuelve todo lo que responde.
fn cliente(ruta: std::path::PathBuf, peticion: &'static str) -> std::thread::JoinHandle<String> {
    let bytes = cliente_bytes(ruta, peticion);
    std::thread::spawn(move || String::from_utf8_lossy(&bytes.join().unwrap()).into_owned())
}

fn cliente_bytes(ruta: std::path::PathBuf, peticion: &'static str) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let limite = Instant::now() + Duration::from_secs(10);
        let puerto: u16 = loop {
            if let Ok(t) = std::fs::read_to_string(&ruta) {
                if let Ok(p) = t.trim().parse() {
                    break p;
                }
            }
            assert!(Instant::now() < limite, "el servidor no publicó su puerto");
            std::thread::sleep(Duration::from_millis(10));
        };
        let mut s = TcpStream::connect(("127.0.0.1", puerto)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        s.write_all(peticion.as_bytes()).unwrap();
        if peticion.is_empty() {
            s.shutdown(std::net::Shutdown::Write).unwrap();
        }
        let mut respuesta = Vec::new();
        s.read_to_end(&mut respuesta).unwrap();
        respuesta
    })
}

#[test]
fn un_servidor_en_rau_responde_a_un_cliente() {
    for con_jit in [true, false] {
        let ruta = std::env::temp_dir().join(format!("rau_red_{}_{con_jit}.txt", std::process::id()));
        let _ = std::fs::remove_file(&ruta);
        let src = format!(
            "servidor = tcp_escuchar(0)\nescribir_archivo(\"{}\", texto(tcp_puerto(servidor)))\nc = tcp_aceptar(servidor)\npeticion = tcp_leer(c)\ntcp_enviar(c, \"eco: \" + peticion + \"ñ\")\ntcp_cerrar(c)\ntcp_cerrar(servidor)\nimprimir(largo(peticion))\n",
            ruta.display().to_string().replace('\\', "/")
        );
        let c = cliente(ruta.clone(), "GET / HTTP/1.1\r\nHost: x\r\n\r\n");
        let salida = ejecutar(&src, con_jit).unwrap();
        assert_eq!(salida, "27\n");
        assert_eq!(c.join().unwrap(), "eco: GET / HTTP/1.1\r\nHost: x\r\n\r\nñ");
        let _ = std::fs::remove_file(&ruta);
    }
}

#[test]
fn un_cliente_que_se_va_sin_hablar_no_rompe_al_servidor() {
    let ruta = std::env::temp_dir().join(format!("rau_red_mudo_{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&ruta);
    let src = format!(
        "servidor = tcp_escuchar(0)\nescribir_archivo(\"{}\", texto(tcp_puerto(servidor)))\nc = tcp_aceptar(servidor)\npeticion = tcp_leer(c)\ntcp_enviar(c, \"hola\")\ntcp_cerrar(c)\nimprimir(\"[\" + peticion + \"]\")\n",
        ruta.display().to_string().replace('\\', "/")
    );
    let c = cliente(ruta.clone(), "");
    // El cliente cierra su lado de escritura sin enviar nada: el servidor lee "" y envía igualmente.
    assert_eq!(ejecutar(&src, true).unwrap(), "[]\n");
    let _ = c.join();
    let _ = std::fs::remove_file(&ruta);
}

#[test]
fn errores_de_la_red() {
    for (src, esperado) in [
        ("imprimir(tcp_leer(99))\n", "no existe"),
        ("tcp_enviar(-1, \"x\")\n", "no existe"),
        ("tcp_cerrar(7)\n", "no existe"),
        ("imprimir(tcp_aceptar(3))\n", "no es un servidor"),
        ("imprimir(tcp_escuchar(70000))\n", "no es válido"),
        ("imprimir(tcp_escuchar(-1))\n", "no es válido"),
    ] {
        for con_jit in [true, false] {
            let e = ejecutar(src, con_jit).expect_err(src);
            assert!(e.contains(esperado), "{src}: {e}");
        }
    }
}

#[test]
fn una_conexion_cerrada_no_se_puede_reutilizar_y_el_puerto_ocupado_se_avisa() {
    let src = "s = tcp_escuchar(0)\np = tcp_puerto(s)\nimprimir(p > 0)\notro = tcp_escuchar(p)\n";
    let e = ejecutar(src, true).expect_err("el puerto está ocupado");
    assert!(e.contains("no se pudo escuchar"), "{e}");
    let e = ejecutar("s = tcp_escuchar(0)\ntcp_cerrar(s)\nimprimir(tcp_puerto(s))\n", false).expect_err("ya cerrado");
    assert!(e.contains("no es un servidor"), "{e}");
}

#[test]
fn entorno_lee_variables() {
    // PATH existe en todos los sistemas donde se prueba; la otra no.
    for con_jit in [true, false] {
        let r = ejecutar("imprimir(largo(entorno(\"PATH\")) > 0, entorno(\"RAU_ESTA_NO_EXISTE\") == \"\")\n", con_jit).unwrap();
        assert_eq!(r, "verdadero verdadero\n");
    }
}

#[test]
fn se_envian_archivos_binarios_tal_cual() {
    let base = format!("rau_red_bin_{}", std::process::id());
    let binario = std::env::temp_dir().join(format!("{base}.bin"));
    let datos: Vec<u8> = (0..=255u8).cycle().take(100_000).collect();
    std::fs::write(&binario, &datos).unwrap();
    let ruta = std::env::temp_dir().join(format!("{base}.txt"));
    let _ = std::fs::remove_file(&ruta);
    let src = format!(
        "servidor = tcp_escuchar(0)\nescribir_archivo(\"{}\", texto(tcp_puerto(servidor)))\nc = tcp_aceptar(servidor)\ntcp_leer(c)\nn = tamano_archivo(\"{}\")\ntcp_enviar(c, texto(n) + \":\")\ntcp_enviar_archivo(c, \"{}\")\ntcp_cerrar(c)\n",
        ruta.display().to_string().replace('\\', "/"), binario.display().to_string().replace('\\', "/"), binario.display().to_string().replace('\\', "/")
    );
    let c = cliente_bytes(ruta.clone(), "GET / HTTP/1.1\r\n\r\n");
    ejecutar(&src, true).unwrap();
    let recibido = c.join().unwrap();
    assert!(recibido.starts_with(b"100000:"), "{:?}", &recibido[..20]);
    assert_eq!(&recibido[7..], &datos[..], "los bytes no llegaron iguales");
    let _ = std::fs::remove_file(&ruta);
    let e = ejecutar("imprimir(tamano_archivo(\"/no/existe/rau.bin\"))\n", false).expect_err("no existe");
    assert!(e.contains("no existe"), "{e}");
    let e = ejecutar(&format!("imprimir(tamano_archivo(\"{}\"))\n", std::env::temp_dir().display().to_string().replace('\\', "/")), true).expect_err("es una carpeta");
    assert!(e.contains("no es un archivo"), "{e}");
    let _ = std::fs::remove_file(&binario);
}

/// Un servidor HTTP mínimo de Rust: responde a cada conexión con la respuesta que toca según la ruta pedida.
fn servidor_http() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let puerto = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let mut s = s;
            let mut buf = [0u8; 2048];
            let n = s.read(&mut buf).unwrap_or(0);
            let linea = String::from_utf8_lossy(&buf[..n]).lines().next().unwrap_or("").to_string();
            let (estado, cuerpo) = if linea.contains("/bien") { ("200 OK", "hola ñ desde http") } else { ("404 Not Found", "no") };
            let _ = write!(s, "HTTP/1.1 {estado}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{cuerpo}", cuerpo.len());
        }
    });
    puerto
}

#[test]
fn http_obtener_devuelve_el_cuerpo_o_vacio() {
    let puerto = servidor_http();
    // Un puerto en el que no escucha nadie: se reserva y se suelta.
    let libre = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let src = format!(
        "imprimir(\"[\" + http_obtener(\"http://127.0.0.1:{puerto}/bien\") + \"]\")\nimprimir(\"[\" + http_obtener(\"http://127.0.0.1:{puerto}/mal\") + \"]\")\nimprimir(\"[\" + http_obtener(\"http://127.0.0.1:{libre}/\") + \"]\")\nimprimir(\"[\" + http_obtener(\"esto no es una direccion\") + \"]\")\nimprimir(\"[\" + http_obtener(\"file:///etc/passwd\") + \"]\")\nimprimir(\"[\" + http_obtener(\"\") + \"]\")\n"
    );
    for con_jit in [true, false] {
        assert_eq!(ejecutar(&src, con_jit).unwrap(), "[hola ñ desde http]\n[]\n[]\n[]\n[]\n[]\n", "jit={con_jit}");
    }
}

#[test]
fn modificado_archivo_da_segundos_desde_1970() {
    let f = std::env::temp_dir().join(format!("rau_mod_{}.txt", std::process::id()));
    std::fs::write(&f, "x").unwrap();
    let src = format!("m = modificado_archivo(\"{}\")\nimprimir(m > 1700000000, tamano_archivo(\"{}\"))\n", f.display().to_string().replace('\\', "/"), f.display().to_string().replace('\\', "/"));
    for con_jit in [true, false] {
        assert_eq!(ejecutar(&src, con_jit).unwrap(), "verdadero 1\n");
    }
    let e = ejecutar("imprimir(modificado_archivo(\"/no/existe/rau\"))\n", true).expect_err("no existe");
    assert!(e.contains("no existe"), "{e}");
    let _ = std::fs::remove_file(&f);
}

#[test]
fn se_envian_archivos_comprimidos_en_gzip() {
    use flate2::read::GzDecoder;
    let base = format!("rau_red_gz_{}", std::process::id());
    let f = std::env::temp_dir();
    // Texto repetitivo (comprime mucho), bytes aleatorios (casi no comprimen) y un archivo vacío.
    let texto: Vec<u8> = "<p>hola ñandú</p>\n".repeat(5000).into_bytes();
    let mut x = 12345u64;
    let azar: Vec<u8> = (0..30_000).map(|_| { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (x >> 33) as u8 }).collect();
    for (nombre, datos) in [("texto", texto), ("azar", azar), ("vacio", Vec::new())] {
        let archivo = f.join(format!("{base}_{nombre}.dat"));
        std::fs::write(&archivo, &datos).unwrap();
        let puerto = f.join(format!("{base}_{nombre}.txt"));
        let _ = std::fs::remove_file(&puerto);
        let src = format!(
            "servidor = tcp_escuchar(0)\nescribir_archivo(\"{}\", texto(tcp_puerto(servidor)))\nc = tcp_aceptar(servidor)\ntcp_leer(c)\ntcp_enviar_archivo_gzip(c, \"{}\")\ntcp_cerrar(c)\n",
            puerto.display().to_string().replace('\\', "/"), archivo.display().to_string().replace('\\', "/")
        );
        for con_jit in [true, false] {
            let _ = std::fs::remove_file(&puerto);
            let c = cliente_bytes(puerto.clone(), "GET / HTTP/1.1\r\n\r\n");
            ejecutar(&src, con_jit).unwrap();
            let recibido = c.join().unwrap();
            let mut descomprimido = Vec::new();
            GzDecoder::new(&recibido[..]).read_to_end(&mut descomprimido).unwrap_or_else(|e| panic!("{nombre}: gzip no válido: {e}"));
            assert_eq!(descomprimido, datos, "{nombre}: el contenido no es igual (jit={con_jit})");
            if nombre == "texto" {
                assert!(recibido.len() < datos.len() / 20, "el texto repetitivo debería comprimir mucho: {}", recibido.len());
            }
        }
        let _ = std::fs::remove_file(&archivo);
        let _ = std::fs::remove_file(&puerto);
    }
    let e = ejecutar("s = tcp_escuchar(0)\ntcp_enviar_archivo_gzip(s, \"/no/existe/rau\")\n", true).expect_err("no es una conexión");
    assert!(e.contains("no existe o ya se cerró"), "{e}");
}

/// Un servidor HTTP que responde con un resumen de lo que recibió: método, ruta, cabeceras elegidas y cuerpo.
fn servidor_eco() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let puerto = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let mut datos = Vec::new();
            let mut buf = [0u8; 4096];
            let (cabeza, mut cuerpo) = loop {
                let n = s.read(&mut buf).unwrap_or(0);
                if n == 0 { break (String::new(), Vec::new()); }
                datos.extend_from_slice(&buf[..n]);
                if let Some(i) = datos.windows(4).position(|w| w == b"\r\n\r\n") {
                    break (String::from_utf8_lossy(&datos[..i]).into_owned(), datos[i + 4..].to_vec());
                }
            };
            let valor = |nombre: &str| cabeza.lines().find_map(|l| l.to_lowercase().strip_prefix(&format!("{nombre}: ")).map(str::to_string)).unwrap_or_else(|| "-".into());
            let largo: usize = valor("content-length").parse().unwrap_or(0);
            while cuerpo.len() < largo {
                let n = s.read(&mut buf).unwrap_or(0);
                if n == 0 { break; }
                cuerpo.extend_from_slice(&buf[..n]);
            }
            let primera = cabeza.lines().next().unwrap_or("").to_string();
            let respuesta = format!("{}|{}|{}|{}", primera.rsplit_once(' ').map_or("", |p| p.0), valor("content-type"), valor("x-token"), String::from_utf8_lossy(&cuerpo));
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{respuesta}", respuesta.len());
        }
    });
    puerto
}

#[test]
fn http_pedir_envia_metodo_cuerpo_y_cabeceras() {
    let p = servidor_eco();
    let url = format!("http://127.0.0.1:{p}/api/x");
    let src = format!(
        "h = \"Content-Type: text/plain; charset=utf-8\\nX-Token: abc\\n\"\nimprimir(http_pedir(\"POST\", \"{url}\", \"hola ñ\", h))\nimprimir(http_pedir(\"PUT\", \"{url}\", \"dos\", \"Content-Type: application/json\"))\nimprimir(http_pedir(\"PATCH\", \"{url}\", \"tres\", \"\"))\nimprimir(http_pedir(\"GET\", \"{url}\", \"ignorado\", \"X-Token:   zzz  \"))\nimprimir(http_pedir(\"DELETE\", \"{url}\", \"ignorado\", \"\"))\nimprimir(http_obtener(\"{url}\"))\n"
    );
    let esperado = "POST /api/x|text/plain; charset=utf-8|abc|hola ñ\nPUT /api/x|application/json|-|dos\nPATCH /api/x|-|-|tres\nGET /api/x|-|zzz|\nDELETE /api/x|-|-|\nGET /api/x|-|-|\n";
    for con_jit in [true, false] {
        assert_eq!(ejecutar(&src, con_jit).unwrap(), esperado, "jit={con_jit}");
    }
}

#[test]
fn http_pedir_con_datos_no_validos_devuelve_vacio() {
    let p = servidor_eco();
    let url = format!("http://127.0.0.1:{p}/");
    // Método en minúsculas o desconocido, cabecera sin `:` o con un nombre imposible, y un destino que no es una dirección.
    let src = format!(
        "imprimir(\"[\" + http_pedir(\"post\", \"{url}\", \"x\", \"\") + \"]\")\nimprimir(\"[\" + http_pedir(\"TRACE\", \"{url}\", \"x\", \"\") + \"]\")\nimprimir(\"[\" + http_pedir(\"GET\", \"{url}\", \"\", \"sin dos puntos\") + \"]\")\nimprimir(\"[\" + http_pedir(\"GET\", \"{url}\", \"\", \"mal nombre: x\") + \"]\")\nimprimir(\"[\" + http_pedir(\"GET\", \"nada\", \"\", \"\") + \"]\")\nimprimir(\"[\" + http_pedir(\"\", \"\", \"\", \"\") + \"]\")\n"
    );
    for con_jit in [true, false] {
        assert_eq!(ejecutar(&src, con_jit).unwrap(), "[]\n[]\n[]\n[]\n[]\n[]\n", "jit={con_jit}");
    }
}

/// Lee el puerto que publica el servidor en `ruta`.
fn puerto_publicado(ruta: &std::path::Path) -> u16 {
    let limite = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(p) = std::fs::read_to_string(ruta).unwrap_or_default().trim().parse() {
            return p;
        }
        assert!(Instant::now() < limite, "el servidor no publicó su puerto");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn leer_todo(s: &mut TcpStream) -> String {
    let mut r = String::new();
    s.read_to_string(&mut r).unwrap();
    r
}

#[test]
fn tcp_esperar_atiende_varias_conexiones_sin_que_una_lenta_frene_a_las_demas() {
    for con_jit in [true, false] {
        let ruta = std::env::temp_dir().join(format!("rau_red_esperar_{}_{con_jit}.txt", std::process::id()));
        let _ = std::fs::remove_file(&ruta);
        let src = format!(
            "s = tcp_escuchar(0)\nimprimir(tcp_esperar(s, 0))\nescribir_archivo(\"{}\", texto(tcp_puerto(s)))\natendidas = 0\nvueltas = 0\nmientras atendidas < 4:\n    c = tcp_esperar(s, 50)\n    si c < 0:\n        vueltas = vueltas + 1\n    sino:\n        p = tcp_leer(c)\n        nombre = \"muda\"\n        si contiene(p, \"/lenta \"):\n            nombre = \"lenta\"\n        sino si contiene(p, \"/a \"):\n            nombre = \"a\"\n        sino si contiene(p, \"/b \"):\n            nombre = \"b\"\n        tcp_enviar(c, \"ok \" + nombre)\n        tcp_cerrar(c)\n        imprimir(\"[\" + nombre + \"]\")\n        atendidas = atendidas + 1\nimprimir(vueltas > 0)\n",
            ruta.display().to_string().replace('\\', "/")
        );
        let servidor = std::thread::spawn(move || ejecutar(&src, con_jit));
        let p = puerto_publicado(&ruta);
        // La lenta se conecta primero y manda solo la mitad de la petición.
        let mut lenta = TcpStream::connect(("127.0.0.1", p)).unwrap();
        lenta.write_all(b"GET /lenta HTTP/1.1\r\n").unwrap();
        std::thread::sleep(Duration::from_millis(100));
        // Una conexión que se cierra sin hablar se entrega al momento con la petición vacía.
        let muda = TcpStream::connect(("127.0.0.1", p)).unwrap();
        muda.shutdown(std::net::Shutdown::Write).unwrap();
        let mut rapidas: Vec<TcpStream> = ["/a", "/b"].iter().map(|r| {
            let mut s = TcpStream::connect(("127.0.0.1", p)).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            write!(s, "GET {r} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
            s
        }).collect();
        // Las rápidas se responden mientras la lenta sigue a medias.
        let respuestas: Vec<String> = rapidas.iter_mut().map(leer_todo).collect();
        assert_eq!(respuestas, ["ok a", "ok b"], "jit={con_jit}");
        lenta.write_all(b"Host: x\r\n\r\n").unwrap();
        lenta.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        assert_eq!(leer_todo(&mut lenta), "ok lenta");
        drop(muda);
        let salida = servidor.join().unwrap().unwrap();
        let lineas: Vec<&str> = salida.lines().collect();
        assert_eq!(lineas[0], "-1", "nadie se había conectado aún");
        let mut atendidas = lineas[1..5].to_vec();
        assert_eq!(atendidas.pop(), Some("[lenta]"), "la lenta va la última: {salida}");
        atendidas.sort_unstable();
        assert_eq!(atendidas, ["[a]", "[b]", "[muda]"]);
        assert_eq!(lineas[5], "verdadero");
        let _ = std::fs::remove_file(&ruta);
    }
}

#[test]
fn tcp_esperar_y_tcp_aceptar_conviven_y_los_errores_se_avisan() {
    let ruta = std::env::temp_dir().join(format!("rau_red_mezcla_{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&ruta);
    // Tras usar `tcp_esperar`, `tcp_aceptar` sigue bloqueándose como siempre en el mismo servidor.
    let src = format!(
        "s = tcp_escuchar(0)\nimprimir(tcp_esperar(s, 10))\nescribir_archivo(\"{}\", texto(tcp_puerto(s)))\nc = tcp_aceptar(s)\nimprimir(dividir(tcp_leer(c), \"\\r\\n\")[0])\ntcp_enviar(c, \"hola\")\ntcp_cerrar(c)\ntcp_cerrar(s)\n",
        ruta.display().to_string().replace('\\', "/")
    );
    let c = cliente(ruta.clone(), "GET /x HTTP/1.1\r\n\r\n");
    assert_eq!(ejecutar(&src, true).unwrap(), "-1\nGET /x HTTP/1.1\n");
    assert_eq!(c.join().unwrap(), "hola");
    let _ = std::fs::remove_file(&ruta);
    for (src, esperado) in [
        ("s = tcp_escuchar(0)\nimprimir(tcp_esperar(s, -1))\n", "no es un tiempo de espera válido"),
        ("s = tcp_escuchar(0)\nimprimir(tcp_esperar(s, 3600001))\n", "no es un tiempo de espera válido"),
        ("imprimir(tcp_esperar(42, 0))\n", "no es un servidor"),
        ("s = tcp_escuchar(0)\ntcp_cerrar(s)\nimprimir(tcp_esperar(s, 0))\n", "no es un servidor"),
    ] {
        for con_jit in [true, false] {
            let e = ejecutar(src, con_jit).expect_err(src);
            assert!(e.contains(esperado), "{src}: {e}");
        }
    }
}

#[test]
fn con_tcp_esperar_un_cliente_que_no_lee_no_frena_a_los_demas() {
    for con_jit in [true, false] {
        let base = std::env::temp_dir().join(format!("rau_red_cola_{}_{con_jit}", std::process::id()));
        let (ruta_puerto, ruta_grande) = (base.with_extension("puerto"), base.with_extension("bin"));
        let _ = std::fs::remove_file(&ruta_puerto);
        // 4 MiB, justo el límite de la cola (`MAXIMO_COLA`): lo que los búferes del sistema no absorban cabe
        // siempre en la cola, absorban lo que absorban, así que con colas el servidor no se bloquea nunca. Sin colas
        // se bloquea en cuanto los búferes absorben menos de 4 MiB (unos 3,7 MiB en un Linux, mucho menos en
        // Windows). Con más de 4 MiB la prueba dependía de cuánto absorbe cada sistema: en el runner de Linux del CI
        // absorbía menos de lo previsto, la cola se llenaba y el envío esperaba los 2 s de `TIEMPO_MAXIMO`.
        let mib = 4u32;
        let grande: Vec<u8> = (0..mib << 20).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
        std::fs::write(&ruta_grande, &grande).unwrap();
        let src = r#"s = tcp_escuchar(0)
escribir_archivo("PUERTO", texto(tcp_puerto(s)))
atendidas = 0
vueltas = 0
mientras atendidas < 3 o vueltas < 100:
    c = tcp_esperar(s, 20)
    si c < 0:
        si atendidas >= 3:
            vueltas = vueltas + 1
    sino:
        p = tcp_leer(c)
        si contiene(p, "/grande "):
            tcp_enviar(c, "HTTP/1.0 200 OK\r\n\r\n")
            tcp_enviar_archivo(c, "GRANDE")
        sino:
            tcp_enviar(c, "ok")
        tcp_cerrar(c)
        atendidas = atendidas + 1
tcp_cerrar(s)
imprimir(atendidas)
"#
        .replace("PUERTO", &ruta_puerto.display().to_string().replace('\\', "/"))
        .replace("GRANDE", &ruta_grande.display().to_string().replace('\\', "/"));
        let servidor = std::thread::spawn(move || ejecutar(&src, con_jit));
        let p = puerto_publicado(&ruta_puerto);
        // El primero pide el archivo grande y no lee nada todavía.
        let mut lento = TcpStream::connect(("127.0.0.1", p)).unwrap();
        lento.write_all(b"GET /grande HTTP/1.1\r\n\r\n").unwrap();
        std::thread::sleep(Duration::from_millis(200));
        let inicio = Instant::now();
        for _ in 0..2 {
            let mut s = TcpStream::connect(("127.0.0.1", p)).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            s.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
            assert_eq!(leer_todo(&mut s), "ok", "jit={con_jit}");
        }
        // Antes, el envío al cliente que no lee bloqueaba al servidor hasta 2 s.
        assert!(inicio.elapsed() < Duration::from_millis(1000), "los demás esperaron {:?} (jit={con_jit})", inicio.elapsed());
        // Ahora lee el lento: le llega todo, en orden, mientras el servidor sigue en `tcp_esperar`.
        lento.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut recibido = Vec::new();
        lento.read_to_end(&mut recibido).unwrap();
        let cabecera = b"HTTP/1.0 200 OK\r\n\r\n";
        assert_eq!(&recibido[..cabecera.len()], cabecera);
        assert!(recibido[cabecera.len()..] == grande[..], "el archivo llegó incompleto o desordenado: {} bytes (jit={con_jit})", recibido.len() - cabecera.len());
        assert_eq!(servidor.join().unwrap().unwrap(), "3\n");
        let _ = std::fs::remove_file(&ruta_puerto);
        let _ = std::fs::remove_file(&ruta_grande);
    }
}

#[test]
fn una_conexion_cerrada_con_envio_pendiente_se_termina_de_enviar_al_cerrar_el_servidor() {
    let base = std::env::temp_dir().join(format!("rau_red_cierre_{}", std::process::id()));
    let (ruta_puerto, ruta_grande) = (base.with_extension("puerto"), base.with_extension("bin"));
    let _ = std::fs::remove_file(&ruta_puerto);
    let grande = vec![b'x'; 7 << 20]; // más de lo que absorben los búferes del sistema
    std::fs::write(&ruta_grande, &grande).unwrap();
    // Atiende una petición, cierra la conexión con la respuesta aún en la cola y cierra el servidor sin volver a
    // `tcp_esperar`: el cierre del servidor tiene que terminar de enviarla.
    let src = r#"s = tcp_escuchar(0)
escribir_archivo("PUERTO", texto(tcp_puerto(s)))
c = -1
mientras c < 0:
    c = tcp_esperar(s, 100)
tcp_leer(c)
tcp_enviar_archivo(c, "GRANDE")
tcp_cerrar(c)
tcp_cerrar(s)
imprimir("fin")
"#
    .replace("PUERTO", &ruta_puerto.display().to_string().replace('\\', "/"))
    .replace("GRANDE", &ruta_grande.display().to_string().replace('\\', "/"));
    let servidor = std::thread::spawn(move || ejecutar(&src, true));
    let p = puerto_publicado(&ruta_puerto);
    let mut s = TcpStream::connect(("127.0.0.1", p)).unwrap();
    s.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
    std::thread::sleep(Duration::from_millis(300));
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut recibido = Vec::new();
    s.read_to_end(&mut recibido).unwrap();
    assert_eq!(recibido.len(), grande.len());
    assert_eq!(servidor.join().unwrap().unwrap(), "fin\n");
    let _ = std::fs::remove_file(&ruta_puerto);
    let _ = std::fs::remove_file(&ruta_grande);
}
