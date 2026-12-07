//! `rau`: la herramienta de línea de comandos del lenguaje Rau.

use rau_interprete::ErrorEjecucion;
use rau_sintaxis::modulos::Fuentes;
use rau_sintaxis::Diagnostico;

use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

const AYUDA: &str = "\
Rau — un lenguaje de programación en español, con sintaxis tipo Python y tipos estáticos.

USO:
    rau <archivo.rau> [argumentos]   Ejecuta un programa (lo de detrás lo recibe con `argumentos_del_programa()`)
    rau ejecutar <archivo.rau> [argumentos]
                                     Ejecuta un programa
    rau comprobar <archivo.rau>      Solo comprueba sintaxis y tipos
    rau compilar <archivo.rau> [-o salida]
                                     Genera un ejecutable independiente
    rau wasm <archivo.rau> [-o carpeta]
                                     Compila a WebAssembly (para el navegador, Node o Falcon Engine)
    rau formato <archivo.rau> [--comprobar | --stdout]
                                     Da formato al código (con --comprobar solo avisa si hace falta)
    rau instalar                     Descarga las dependencias por git de rau.toml
    rau lsp                          Servidor de lenguaje (LSP) por la entrada y salida estándar
    rau version                      Muestra la versión
    rau ayuda                        Muestra esta ayuda

OPCIONES:
    --tiempo                         Muestra cuánto tardó cada fase (comprobar, generar código, ejecutar)";

/// Muestra un error con el código subrayado, en el archivo (programa o módulo) donde está.
fn mostrar(fuentes: &Fuentes, d: &Diagnostico) {
    mostrar_como(fuentes, d, true)
}

/// Como `mostrar`; con `es_error` en falso, lo muestra como un aviso.
fn mostrar_como(fuentes: &Fuentes, d: &Diagnostico, es_error: bool) {
    let Some((f, span)) = fuentes.localizar(&d.span).or_else(|| fuentes.0.first().map(|f| (f, 0..0))) else {
        eprintln!("{}: {}", if es_error { "error" } else { "aviso" }, d.mensaje);
        return;
    };
    // El mismo aspecto que da la orden escrita en Rau (`compilador/orden.rau`): sin colores ni adornos.
    if d.mensaje.starts_with("error en ejecución: ") {
        eprintln!("{}", d.mensaje);
    } else {
        eprintln!("{}: {}", if es_error { "error" } else { "aviso" }, d.mensaje);
    }
    let letras = f.texto.as_bytes();
    let pos = span.start.min(letras.len());
    let fin = span.end.clamp(pos, letras.len());
    let inicio_linea = letras[..pos].iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
    let fin_linea = letras[pos..].iter().position(|&b| b == b'\n' || b == b'\r').map_or(letras.len(), |i| pos + i);
    let numero = 1 + letras[..inicio_linea].iter().filter(|&&b| b == b'\n').count();
    let caracteres = |a: usize, b: usize| letras[a..b].iter().filter(|&&x| !(128..192).contains(&x)).count();
    let columna = caracteres(inicio_linea, pos) + 1;
    eprintln!("  --> {}:{numero}:{columna}", f.nombre);
    let margen = " ".repeat(numero.to_string().len());
    eprintln!("{margen} |");
    eprintln!("{numero} | {}", String::from_utf8_lossy(&letras[inicio_linea..fin_linea]));
    let marcas = caracteres(pos, fin.min(fin_linea)).max(1);
    eprintln!("{margen} | {}{} {}", " ".repeat(columna - 1), "^".repeat(marcas), d.etiqueta);
    if let Some(n) = &d.nota {
        eprintln!("{margen} = ayuda: {n}");
    }
}

/// Marca al final de un ejecutable generado: `[archivos][longitud u64][MARCA]`.
/// Cada archivo va como `[largo de la clave u32][clave][largo del texto u32][texto]`; el primero es el programa principal.
const MARCA: &[u8; 8] = b"ARAPROG2";

fn serializar(fuentes: &Fuentes) -> Vec<u8> {
    let mut bytes = Vec::new();
    for f in &fuentes.0 {
        for parte in [f.clave.as_bytes(), f.texto.as_bytes()] {
            bytes.extend_from_slice(&(parte.len() as u32).to_le_bytes());
            bytes.extend_from_slice(parte);
        }
    }
    bytes
}

/// Lee un `[largo u32][bytes]` del principio de `b` y devuelve el texto y lo que sigue.
fn leer_trozo(b: &[u8]) -> Option<(String, &[u8])> {
    let (n, resto) = b.split_first_chunk::<4>()?;
    let (parte, resto) = resto.split_at_checked(u32::from_le_bytes(*n) as usize)?;
    Some((String::from_utf8(parte.to_vec()).ok()?, resto))
}

fn deserializar(mut b: &[u8]) -> Option<Vec<(String, String)>> {
    let mut archivos = Vec::new();
    while !b.is_empty() {
        let (clave, resto) = leer_trozo(b)?;
        let (texto, resto) = leer_trozo(resto)?;
        archivos.push((clave, texto));
        b = resto;
    }
    Some(archivos)
}

/// Si este ejecutable lleva un programa incrustado (lo crea `rau compilar`), devuelve sus archivos.
fn incrustado() -> Option<Vec<(String, String)>> {
    let mut f = File::open(std::env::current_exe().ok()?).ok()?;
    let fin = f.seek(SeekFrom::End(-16)).ok()?;
    let mut cola = [0u8; 16];
    f.read_exact(&mut cola).ok()?;
    if &cola[8..] != MARCA { return None; }
    let largo = u64::from_le_bytes(cola[..8].try_into().ok()?);
    f.seek(SeekFrom::Start(fin.checked_sub(largo)?)).ok()?;
    let mut bytes = vec![0; largo as usize];
    f.read_exact(&mut bytes).ok()?;
    deserializar(&bytes)
}

/// Carga el programa y sus módulos, y comprueba tipos; los errores se muestran aquí.
/// Con `con_avisos`, también los avisos (un ejecutable ya compilado no los repite cada vez que se lanza).
fn cargar(clave: &str, nombre: &str, texto: String, leer: rau_sintaxis::modulos::Lector, con_avisos: bool) -> (Fuentes, Option<rau_semantica::hir::Programa>) {
    let (fuentes, ast) = rau_sintaxis::modulos::cargar(clave, nombre, texto, leer);
    let ast = match ast {
        Ok(a) => a,
        Err(d) => { mostrar(&fuentes, &d); return (fuentes, None); }
    };
    if con_avisos {
        for d in &rau_semantica::avisos(&ast) { mostrar_como(&fuentes, d, false); }
    }
    match rau_semantica::comprobar(&ast) {
        Ok(h) => (fuentes, Some(h)),
        Err(errores) => {
            for d in &errores { mostrar(&fuentes, d); }
            eprintln!("{}", if errores.len() == 1 { "1 error encontrado".to_string() } else { format!("{} errores encontrados", errores.len()) });
            (fuentes, None)
        }
    }
}

/// Servidor de lenguaje: los editores lo lanzan como `rau lsp` y hablan con él por la entrada y salida estándar.
fn servidor_de_lenguaje() -> ExitCode {
    match rau_lsp::servir_stdio() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => { eprintln!("error en el servidor de lenguaje: {e}"); ExitCode::FAILURE }
    }
}

/// `rau instalar`: descarga las dependencias por git del `rau.toml` del proyecto (en la carpeta actual o una superior).
fn instalar() -> ExitCode {
    let resultado = rau_paquetes::Manifiesto::buscar(Path::new("."))
        .and_then(|m| m.ok_or_else(|| format!("no hay ningún {} en esta carpeta ni en las superiores", rau_paquetes::ARCHIVO)))
        .and_then(|m| m.instalar(&mut io::stdout()));
    match resultado {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => { eprintln!("error: {e}"); ExitCode::FAILURE }
    }
}

/// Carga un programa desde el disco; los módulos se buscan junto a él y en las dependencias de su `rau.toml`.
fn cargar_archivo(ruta: &str) -> Result<(Fuentes, Option<rau_semantica::hir::Programa>), String> {
    let texto = std::fs::read_to_string(ruta).map_err(|e| format!("no se pudo leer `{ruta}`: {e}"))?;
    let carpeta = Path::new(ruta).parent().unwrap_or(Path::new(""));
    let clave = Path::new(ruta).file_name().map_or(ruta.into(), |n| n.to_string_lossy());
    let manifiesto = rau_paquetes::Manifiesto::buscar(carpeta)?;
    if ruta.ends_with(".ara") {
        avisar_extension_antigua(ruta);
    }
    let leer = |k: &str| {
        let leido = match rau_paquetes::leer_de_carpeta(carpeta, k) {
            Some((p, t)) => Some((p.display().to_string(), t)),
            None => manifiesto.as_ref().and_then(|m| m.leer_modulo(k)),
        };
        if let Some((p, _)) = &leido
            && p.ends_with(".ara")
        {
            avisar_extension_antigua(p);
        }
        leido
    };
    Ok(cargar(&clave, ruta, texto, &leer, true))
}

/// Los archivos `.ara` son de cuando el lenguaje se llamaba Ara: se siguen leyendo, con un aviso.
fn avisar_extension_antigua(ruta: &str) {
    eprintln!("aviso: `{ruta}` usa la extensión antigua `.ara`; renómbralo a `.rau` (Ara ahora se llama Rau)");
}

fn correr(fuentes: &Fuentes, hir: &rau_semantica::hir::Programa, tiempo: Option<Instant>) -> ExitCode {
    let t1 = Instant::now();
    let stdout = io::stdout();
    let mut salida = BufWriter::new(stdout.lock());
    let (resultado, codigo) = rau_interprete::ejecutar_midiendo(hir, &mut salida);
    let _ = salida.flush();
    if let Some(t0) = tiempo {
        let total = t1.elapsed();
        eprintln!("[rau] comprobación: {:.2?} · código máquina: {:.2?} · ejecución: {:.2?}", t1 - t0, codigo, total.saturating_sub(codigo));
    }
    match resultado {
        Ok(()) => {
            avisar_de_fugas(rau_interprete::objetos_vivos());
            ExitCode::SUCCESS
        }
        // Con ubicación, el error sale igual que los de compilación: archivo:línea:columna y el código subrayado.
        Err(ErrorEjecucion(mensaje, Some(span))) => {
            mostrar(fuentes, &Diagnostico::new(format!("error en ejecución: {mensaje}"), span, "falló aquí"));
            ExitCode::FAILURE
        }
        Err(e) => { eprintln!("error en ejecución: {e}"); ExitCode::FAILURE }
    }
}

/// Un programa que termina bien no deja nada en memoria (lo que se apunta en círculo lo libera el recolector de
/// ciclos). Si queda algo, es un fallo del runtime: se avisa para poder encontrarlo.
fn avisar_de_fugas(vivos: i64) {
    if vivos > 0 {
        eprintln!("{}", aviso_de_fugas(vivos));
    }
}

fn aviso_de_fugas(vivos: i64) -> String {
    format!("aviso: al terminar quedaron {vivos} objeto(s) sin liberar (es un fallo de Rau, no de tu programa: avísanos)")
}

/// Compila a WebAssembly: deja en la carpeta `salida` (por defecto, una con el nombre del programa) el módulo del
/// programa, el runtime y el cargador de JavaScript. Se ejecuta con `node rau.mjs programa.wasm`.
fn wasm(ruta: &str, salida: Option<&str>) -> ExitCode {
    let hir = match cargar_archivo(ruta) {
        Ok((_, Some(hir))) => hir,
        Ok((_, None)) => return ExitCode::FAILURE,
        Err(e) => { eprintln!("error: {e}"); return ExitCode::FAILURE; }
    };
    let modulo = match rau_wasm::compilar(&hir) {
        Ok(m) => m,
        Err(e) => { eprintln!("error interno al generar WebAssembly: {e}"); return ExitCode::FAILURE; }
    };
    let del_sistema = rau_wasm::integradas_del_sistema(&hir);
    if !del_sistema.is_empty() {
        eprintln!("aviso: en WebAssembly no hay archivos, red ni reloj para esperar; {} fallará al ejecutarse", del_sistema.join(", "));
    }
    let carpeta = salida.map(PathBuf::from).unwrap_or_else(|| Path::new(ruta).with_extension(""));
    let escribir = || -> std::io::Result<()> {
        std::fs::create_dir_all(&carpeta)?;
        std::fs::write(carpeta.join("programa.wasm"), &modulo)?;
        std::fs::write(carpeta.join("rau_runtime.wasm"), rau_wasm::RUNTIME)?;
        std::fs::write(carpeta.join("rau.mjs"), rau_wasm::CARGADOR)
    };
    match escribir() {
        Ok(()) => {
            println!("✔ `{}`: programa.wasm ({} bytes), rau_runtime.wasm y rau.mjs", carpeta.display(), modulo.len());
            println!("  ejecútalo con: node {}", carpeta.join("rau.mjs").display().to_string() + " " + &carpeta.join("programa.wasm").display().to_string());
            ExitCode::SUCCESS
        }
        Err(e) => { eprintln!("error: no se pudo escribir `{}`: {e}", carpeta.display()); ExitCode::FAILURE }
    }
}

/// Copia este mismo ejecutable y le añade el programa (y sus módulos) al final.
fn compilar(ruta: &str, salida: Option<&str>) -> ExitCode {
    let fuentes = match cargar_archivo(ruta) {
        Ok((fuentes, Some(_))) => fuentes,
        Ok((_, None)) => return ExitCode::FAILURE,
        Err(e) => { eprintln!("error: {e}"); return ExitCode::FAILURE; }
    };
    let destino = salida.map(PathBuf::from).unwrap_or_else(|| Path::new(ruta).with_extension(std::env::consts::EXE_EXTENSION));
    if destino == Path::new(ruta) {
        eprintln!("error: la salida `{}` sobrescribiría el programa; usa `-o`", destino.display());
        return ExitCode::FAILURE;
    }
    let escribir = || -> io::Result<()> {
        let mut bytes = std::fs::read(std::env::current_exe()?)?;
        let carga = serializar(&fuentes);
        bytes.extend_from_slice(&carga);
        bytes.extend_from_slice(&(carga.len() as u64).to_le_bytes());
        bytes.extend_from_slice(MARCA);
        std::fs::write(&destino, bytes)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&destino, std::fs::Permissions::from_mode(0o755))?;
        }
        Ok(())
    };
    match escribir() {
        Ok(()) => { println!("✔ ejecutable generado: {}", destino.display()); ExitCode::SUCCESS }
        Err(e) => { eprintln!("error: no se pudo escribir `{}`: {e}", destino.display()); ExitCode::FAILURE }
    }
}

enum ModoFormato {
    Reescribir,
    Comprobar,
    Pantalla,
}

/// `rau formato`: da formato a un archivo (no a sus módulos).
fn formato(ruta: &str, modo: ModoFormato) -> ExitCode {
    let texto = match std::fs::read_to_string(ruta) {
        Ok(t) => t,
        Err(e) => { eprintln!("error: no se pudo leer `{ruta}`: {e}"); return ExitCode::FAILURE; }
    };
    let nuevo = match rau_sintaxis::formato::formatear(&texto) {
        Ok(n) => n,
        Err(d) => {
            mostrar(&Fuentes(vec![rau_sintaxis::modulos::Fuente { clave: ruta.into(), nombre: ruta.into(), texto, base: 0 }]), &d);
            return ExitCode::FAILURE;
        }
    };
    match modo {
        ModoFormato::Pantalla => { print!("{nuevo}"); ExitCode::SUCCESS }
        ModoFormato::Comprobar if nuevo != texto => { eprintln!("`{ruta}` necesita formato (ejecuta `rau formato {ruta}`)"); ExitCode::FAILURE }
        ModoFormato::Comprobar => { println!("✔ `{ruta}` ya tiene formato"); ExitCode::SUCCESS }
        ModoFormato::Reescribir if nuevo == texto => { println!("✔ `{ruta}` ya tenía formato"); ExitCode::SUCCESS }
        ModoFormato::Reescribir => match std::fs::write(ruta, nuevo) {
            Ok(()) => { println!("✔ `{ruta}` formateado"); ExitCode::SUCCESS }
            Err(e) => { eprintln!("error: no se pudo escribir `{ruta}`: {e}"); ExitCode::FAILURE }
        },
    }
}

/// Las órdenes de `rau`: un archivo con uno de estos nombres se ejecuta con `rau ejecutar`.
const ORDENES: &[&str] = &["ejecutar", "comprobar", "compilar", "wasm", "formato", "lsp", "instalar", "ayuda", "version"];

fn principal(args: Vec<String>) -> ExitCode {
    // Un ejecutable generado con `rau compilar` ejecuta su programa y se ignora la línea de órdenes.
    if let Some(archivos) = incrustado() {
        let Some((clave, texto)) = archivos.first().cloned() else { return ExitCode::FAILURE };
        let leer = |k: &str| archivos.iter().find(|(c, _)| c == k).map(|(c, t)| (c.clone(), t.clone()));
        return match cargar(&clave, "<programa>", texto, &leer, false) {
            (fuentes, Some(hir)) => correr(&fuentes, &hir, None),
            (_, None) => ExitCode::FAILURE,
        };
    }

    // `rau programa.rau a b` y `rau ejecutar programa.rau a b`: lo que va detrás del programa es suyo
    // (`argumentos_del_programa()`), aunque empiece por `-`. `--tiempo` solo cuenta delante.
    let delante = args.iter().take_while(|a| *a == "--tiempo").count();
    let ejecuta = match args.get(delante).map(String::as_str) {
        Some("ejecutar") => Some(delante + 1),
        Some(r) if !r.starts_with('-') && !ORDENES.contains(&r) => Some(delante),
        _ => None,
    };
    let mut args = args;
    if let Some(i) = ejecuta.filter(|&i| i < args.len()) {
        rau_runtime::biblioteca::fijar_argumentos(args.split_off(i + 1));
    }
    let tiempo = args.iter().any(|a| a == "--tiempo");
    let resto: Vec<&str> = args.iter().map(String::as_str).filter(|a| *a != "--tiempo").collect();
    let (orden, ruta) = match resto.as_slice() {
        [] | ["ayuda" | "--help" | "-h"] => { println!("{AYUDA}"); return ExitCode::SUCCESS; }
        ["version" | "--version" | "-V"] => { println!("rau {}", env!("CARGO_PKG_VERSION")); return ExitCode::SUCCESS; }
        ["lsp"] => return servidor_de_lenguaje(),
        ["instalar"] => return instalar(),
        ["formato", r] => return formato(r, ModoFormato::Reescribir),
        ["formato", r, "--comprobar"] => return formato(r, ModoFormato::Comprobar),
        ["formato", r, "--stdout"] => return formato(r, ModoFormato::Pantalla),
        ["wasm", r] => return wasm(r, None),
        ["wasm", r, "-o", s] => return wasm(r, Some(s)),
        ["compilar", r] => return compilar(r, None),
        ["compilar", r, "-o", s] => return compilar(r, Some(s)),
        [o @ ("ejecutar" | "comprobar"), r] => (*o, *r),
        [r] if !r.starts_with('-') && !ORDENES.contains(r) => ("ejecutar", *r),
        _ => { eprintln!("argumentos no válidos\n\n{AYUDA}"); return ExitCode::FAILURE; }
    };

    let t0 = Instant::now();
    let (fuentes, hir) = match cargar_archivo(ruta) {
        Ok(r) => r,
        Err(e) => { eprintln!("error: {e}"); return ExitCode::FAILURE; }
    };
    let Some(hir) = hir else { return ExitCode::FAILURE };
    if orden == "comprobar" {
        println!("✔ `{ruta}` no tiene errores ({:.2?})", t0.elapsed());
        return ExitCode::SUCCESS;
    }
    correr(&fuentes, &hir, tiempo.then_some(t0))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // El intérprete es recursivo: le damos una pila amplia para programas con recursión profunda.
    std::thread::Builder::new()
        .stack_size(512 * 1024 * 1024)
        .spawn(move || principal(args))
        .expect("no se pudo crear el hilo principal")
        .join()
        .unwrap_or(ExitCode::FAILURE)
}
