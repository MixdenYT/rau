//! Biblioteca estándar: matemáticas y entrada de consola. Las usan el JIT y el motor de referencia, así que
//! dan exactamente los mismos resultados (y los mismos errores).

use crate::formatear_decimal;
use std::cell::{Cell, RefCell};
use std::io::{BufRead, ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
#[cfg(not(target_arch = "wasm32"))]
use std::time::SystemTime;
use std::time::{Duration, Instant, UNIX_EPOCH};

thread_local! {
    /// Estado del generador de números aleatorios (SplitMix64). Sin `semilla`, arranca con la hora.
    static ESTADO: Cell<u64> = Cell::new((ahora() * 1e9) as u64 | 1);
}

// En WebAssembly no hay reloj ni red propios: los da el anfitrión (el navegador o Node, ver `wasm.rs`).
#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "anfitrion")]
unsafe extern "C" {
    #[link_name = "ahora"]
    fn anfitrion_ahora() -> f64;
}

fn siguiente_u64() -> u64 {
    ESTADO.with(|e| {
        let s = e.get().wrapping_add(0x9E37_79B9_7F4A_7C15);
        e.set(s);
        let z = (s ^ (s >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    })
}

/// `salir(código)`: termina el proceso con ese código (de 0 a 255, como en Linux).
#[cfg(not(target_arch = "wasm32"))]
pub fn salir(codigo: i64) -> ! {
    let _ = std::io::Write::flush(&mut std::io::stdout());
    std::process::exit((codigo & 255) as i32)
}

/// `ejecutar_programa(programa, argumentos)`: ejecuta otro programa (se busca en `PATH` si no lleva carpeta) con esos
/// argumentos, espera a que termine y devuelve su código de salida (128 + la señal si lo paró una). Escribe y lee
/// donde este programa.
#[cfg(not(target_arch = "wasm32"))]
pub fn ejecutar_programa(programa: &str, argumentos: &[&str]) -> Result<i64, String> {
    let _ = std::io::Write::flush(&mut std::io::stdout());
    let estado = std::process::Command::new(programa).args(argumentos).status().map_err(|_| format!("no se pudo ejecutar \"{programa}\""))?;
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(s) = estado.signal() {
            return Ok(128 + s as i64);
        }
    }
    Ok(estado.code().unwrap_or(1) as u32 as i64)
}

/// En WebAssembly no se puede ejecutar otro programa.
#[cfg(target_arch = "wasm32")]
pub fn ejecutar_programa(programa: &str, _argumentos: &[&str]) -> Result<i64, String> {
    Err(format!("no se pudo ejecutar \"{programa}\""))
}

/// `imprimir_error(mensaje)`: el texto y un salto de línea, por la salida de errores. Antes se vacía `salida`, para
/// que lo ya impreso quede delante. En WebAssembly lo escribe el anfitrión; si no sabe, va a la salida normal.
pub fn imprimir_error(mensaje: &str, salida: &mut dyn std::io::Write) {
    let _ = salida.flush();
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("{mensaje}");
    #[cfg(all(target_arch = "wasm32", feature = "sistema"))]
    if crate::wasm::sistema::escribir_error(format!("{mensaje}\n").as_bytes()) {
        return;
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = writeln!(salida, "{mensaje}");
        let _ = salida.flush();
    }
}

/// `crear_carpeta(ruta)`: crea la carpeta y las que falten por encima; no pasa nada si ya existe.
pub fn crear_carpeta(ruta: &str) -> Result<(), String> {
    #[cfg(not(target_arch = "wasm32"))]
    let r = std::fs::create_dir_all(ruta).ok();
    #[cfg(target_arch = "wasm32")]
    let r: Option<()> = None;
    r.ok_or_else(|| format!("no se pudo crear la carpeta \"{ruta}\""))
}

/// `borrar_archivo(ruta)`: borra el archivo.
pub fn borrar_archivo(ruta: &str) -> Result<(), String> {
    #[cfg(not(target_arch = "wasm32"))]
    let r = std::fs::remove_file(ruta).ok();
    #[cfg(target_arch = "wasm32")]
    let r: Option<()> = None;
    r.ok_or_else(|| format!("no se pudo borrar el archivo \"{ruta}\""))
}

/// Fija la semilla: a partir de ahí la secuencia de números aleatorios es siempre la misma.
pub fn semilla(n: i64) {
    ESTADO.with(|e| e.set(n as u64));
}

/// Un decimal en [0, 1).
pub fn aleatorio() -> f64 {
    (siguiente_u64() >> 11) as f64 / (1u64 << 53) as f64
}

/// Un entero entre `a` y `b`, los dos incluidos, todos con la misma probabilidad.
pub fn aleatorio_entre(a: i64, b: i64) -> Result<i64, String> {
    if a > b {
        return Err(format!("`aleatorio_entre` necesita que el primer número ({a}) no sea mayor que el segundo ({b})"));
    }
    let rango = (b as i128 - a as i128 + 1) as u128;
    if rango > u64::MAX as u128 {
        return Ok(siguiente_u64() as i64);
    }
    let rango = rango as u64;
    // Se descarta la cola que haría más probables los primeros valores.
    let limite = (u64::MAX / rango) * rango;
    loop {
        let x = siguiente_u64();
        if x < limite {
            return Ok((a as i128 + (x % rango) as i128) as i64);
        }
    }
}

/// Segundos desde el 1 de enero de 1970 (UTC), con decimales.
pub fn ahora() -> f64 {
    #[cfg(target_arch = "wasm32")]
    return unsafe { anfitrion_ahora() };
    #[cfg(not(target_arch = "wasm32"))]
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

pub fn esperar(segundos: f64) -> Result<(), String> {
    if segundos.is_nan() || segundos < 0.0 {
        return Err(format!("`esperar` necesita un número de segundos que no sea negativo, pero recibe {}", formatear_decimal(segundos)));
    }
    let d = Duration::try_from_secs_f64(segundos).map_err(|_| "`esperar`: el tiempo es demasiado largo".to_string())?;
    #[cfg(target_arch = "wasm32")]
    {
        let _ = d;
        // Con `formatear_decimal`, como escribe Rau los decimales (y sin el formato de decimales de Rust en el .wasm).
        return Err(format!("`esperar({})` no está disponible en WebAssembly: el programa no puede pararse", formatear_decimal(segundos)));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::thread::sleep(d);
        Ok(())
    }
}

pub fn abs_entero(n: i64) -> Result<i64, String> {
    n.checked_abs().ok_or_else(|| "desbordamiento: el resultado no cabe en un entero de 64 bits".into())
}

pub use libm::{acos, asin as asen, atan, atan2, cos, sin as sen, tan};

pub fn raiz(x: f64) -> Result<f64, String> {
    if x < 0.0 {
        return Err(format!("no existe la raíz cuadrada real de {}", formatear_decimal(x)));
    }
    Ok(x.sqrt())
}

/// `potencia(a, b)` con enteros: el resultado es entero, así que el exponente no puede ser negativo.
pub fn potencia_entero(a: i64, b: i64) -> Result<i64, String> {
    let Ok(b) = u32::try_from(b) else {
        return Err(if b < 0 {
            "la potencia de enteros necesita un exponente que no sea negativo; usa decimales, por ejemplo `potencia(2.0, -1)`".into()
        } else {
            "desbordamiento: el resultado no cabe en un entero de 64 bits".into()
        });
    };
    a.checked_pow(b).ok_or_else(|| "desbordamiento: el resultado no cabe en un entero de 64 bits".into())
}

pub fn potencia_decimal(a: f64, b: f64) -> Result<f64, String> {
    // La de fdlibm, como la trigonometría: `f64::powf` usa la del sistema, que no da lo mismo en todos (el último
    // dígito puede cambiar de Linux a Windows, y respecto a WebAssembly y al runtime escrito en Rau).
    let r = libm::pow(a, b);
    if r.is_nan() && !a.is_nan() && !b.is_nan() {
        return Err(format!("{} elevado a {} no es un número real", formatear_decimal(a), formatear_decimal(b)));
    }
    if r.is_infinite() && a == 0.0 {
        return Err("división entre cero".into());
    }
    Ok(r)
}

/// Pasa un decimal ya redondeado a entero, comprobando que cabe.
fn a_entero(original: f64, redondeado: f64) -> Result<i64, String> {
    if (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&redondeado) {
        Ok(redondeado as i64)
    } else {
        Err(format!("no se puede convertir {} a entero", formatear_decimal(original)))
    }
}

pub fn piso(x: f64) -> Result<i64, String> {
    a_entero(x, x.floor())
}

pub fn techo(x: f64) -> Result<i64, String> {
    a_entero(x, x.ceil())
}

/// Como `round` de Python: los empates van al par (`redondear(2.5)` es 2).
pub fn redondear(x: f64) -> Result<i64, String> {
    a_entero(x, x.round_ties_even())
}

/// Como `min` y `max` de Python: devuelven el primero salvo que el segundo sea estrictamente menor/mayor.
pub fn minimo_decimal(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}

pub fn maximo_decimal(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

/// `leer(mensaje)`: escribe el mensaje, vacía la salida (para que se vea antes de esperar) y lee una línea
/// sin su salto de línea. Al llegar al final de la entrada devuelve un texto vacío.
pub fn leer_linea(mensaje: &str, salida: &mut dyn Write, entrada: &mut dyn BufRead) -> Result<String, String> {
    let escribir = |e: std::io::Error| format!("no se pudo escribir la salida: {e}");
    salida.write_all(mensaje.as_bytes()).map_err(escribir)?;
    salida.flush().map_err(escribir)?;
    let mut linea = String::new();
    entrada.read_line(&mut linea).map_err(|e| format!("no se pudo leer la entrada: {e}"))?;
    if linea.ends_with('\n') {
        linea.pop();
        if linea.ends_with('\r') {
            linea.pop();
        }
    }
    Ok(linea)
}

/// `leer_entrada(n)`: hasta `n` bytes de la entrada (los que haya ya, o los primeros que lleguen); ninguno si se acabó.
pub fn leer_entrada(n: i64, entrada: &mut dyn BufRead) -> Result<Vec<u8>, String> {
    if n <= 0 {
        return Ok(Vec::new());
    }
    let hay = entrada.fill_buf().map_err(|e| format!("no se pudo leer la entrada: {e}"))?;
    let cuantos = hay.len().min(n as usize);
    let bytes = hay[..cuantos].to_vec();
    entrada.consume(cuantos);
    Ok(bytes)
}

// ---------- Archivos ----------

fn motivo(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "no existe".into(),
        std::io::ErrorKind::PermissionDenied => "no hay permiso".into(),
        std::io::ErrorKind::Unsupported => "en WebAssembly no hay archivos ni red".into(),
        _ => e.to_string(),
    }
}

// Los archivos. En WebAssembly con la característica `sistema` los da el anfitrión (ver `wasm.rs`); sin ella, la
// biblioteca estándar de Rust contesta que no hay archivos.
#[cfg(all(target_arch = "wasm32", feature = "sistema"))]
mod archivos {
    use crate::wasm::sistema;

    pub fn leer(ruta: &str) -> std::io::Result<Vec<u8>> {
        sistema::leer(ruta).ok_or_else(|| std::io::ErrorKind::NotFound.into())
    }

    pub fn escribir(ruta: &str, datos: &[u8], al_final: bool) -> std::io::Result<()> {
        if sistema::escribir(ruta, datos, al_final) { Ok(()) } else { Err(std::io::ErrorKind::PermissionDenied.into()) }
    }

    pub fn existe(ruta: &str) -> bool {
        sistema::existe(ruta)
    }
}

#[cfg(not(all(target_arch = "wasm32", feature = "sistema")))]
mod archivos {
    use std::io::Write;

    pub fn leer(ruta: &str) -> std::io::Result<Vec<u8>> {
        std::fs::read(ruta)
    }

    pub fn escribir(ruta: &str, datos: &[u8], al_final: bool) -> std::io::Result<()> {
        if al_final {
            std::fs::OpenOptions::new().append(true).create(true).open(ruta).and_then(|mut f| f.write_all(datos))
        } else {
            std::fs::write(ruta, datos)?;
            // Un ejecutable (empieza por 0x7F "ELF") se deja con permiso de ejecución, como hace el runtime de
            // los ejecutables de código máquina propio (`herramientas/sistema_linux_x64.s`).
            #[cfg(unix)]
            if datos.starts_with(b"\x7fELF") {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(ruta, std::fs::Permissions::from_mode(0o755))?;
            }
            Ok(())
        }
    }

    pub fn existe(ruta: &str) -> bool {
        std::path::Path::new(ruta).is_file()
    }
}

/// Los argumentos del programa cuando no son los del proceso: `rau programa.rau a b` fija `["a", "b"]`.
static ARGUMENTOS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();

/// Fija lo que devolverá `argumentos_del_programa()` (solo la primera vez cuenta).
pub fn fijar_argumentos(argumentos: Vec<String>) {
    let _ = ARGUMENTOS.set(argumentos);
}

/// `argumentos_del_programa()`: lo que se le pasó al programa al ejecutarlo, sin el nombre del programa.
pub fn argumentos() -> Vec<String> {
    if let Some(a) = ARGUMENTOS.get() {
        return a.clone();
    }
    argumentos_del_proceso()
}

#[cfg(not(target_arch = "wasm32"))]
fn argumentos_del_proceso() -> Vec<String> {
    std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect()
}

/// En WebAssembly se los pide al anfitrión (`op` 5); si no los da, se leen de `/proc/self/cmdline` (así los
/// encuentra un ejecutable de Linux hecho con `compilador/nativo.rau`), y si tampoco, no hay.
#[cfg(target_arch = "wasm32")]
fn argumentos_del_proceso() -> Vec<String> {
    #[cfg(feature = "sistema")]
    {
        if let Some(b) = crate::wasm::sistema::argumentos().or_else(|| archivos::leer("/proc/self/cmdline").ok()) {
            return separar_argumentos(&b);
        }
    }
    Vec::new()
}

/// Separa los argumentos que entrega el anfitrión y quita el primero (el programa). Llegan de dos formas:
///
/// - cada uno terminado en un byte 0, como en `/proc/self/cmdline` de Linux (el primero, el programa);
/// - un byte 1 y detrás la línea de órdenes entera, como la da Windows: se separa como `CommandLineToArgvW`.
pub fn separar_argumentos(b: &[u8]) -> Vec<String> {
    let mut r = Vec::new();
    if let Some((&1, linea)) = b.split_first() {
        let es_blanco = |c: u8| c == b' ' || c == b'\t';
        let mut i = 0;
        // El programa: hasta las siguientes comillas si empieza con ellas; si no, hasta el primer blanco.
        if linea.first() == Some(&b'"') {
            i = linea[1..].iter().position(|&c| c == b'"').map_or(linea.len(), |p| p + 2);
        } else {
            while i < linea.len() && !es_blanco(linea[i]) {
                i += 1;
            }
        }
        loop {
            while i < linea.len() && es_blanco(linea[i]) {
                i += 1;
            }
            if i >= linea.len() {
                break;
            }
            let mut a = Vec::new();
            let mut comillas = false;
            while i < linea.len() {
                let c = linea[i];
                if es_blanco(c) && !comillas {
                    break;
                }
                if c == b'\\' {
                    let mut n = 0;
                    while i < linea.len() && linea[i] == b'\\' {
                        n += 1;
                        i += 1;
                    }
                    if linea.get(i) == Some(&b'"') {
                        a.extend(std::iter::repeat_n(b'\\', n / 2));
                        if n % 2 == 1 {
                            a.push(b'"');
                            i += 1;
                        }
                    } else {
                        a.extend(std::iter::repeat_n(b'\\', n));
                    }
                } else if c == b'"' {
                    if comillas && linea.get(i + 1) == Some(&b'"') {
                        a.push(b'"');
                        i += 2;
                    } else {
                        comillas = !comillas;
                        i += 1;
                    }
                } else {
                    a.push(c);
                    i += 1;
                }
            }
            r.push(String::from_utf8_lossy(&a).into_owned());
        }
    } else {
        let mut i = 0;
        let mut primero = true;
        while i < b.len() {
            let fin = b[i..].iter().position(|&c| c == 0).map_or(b.len(), |p| i + p);
            if !primero {
                r.push(String::from_utf8_lossy(&b[i..fin]).into_owned());
            }
            primero = false;
            i = fin + 1;
        }
    }
    r
}

/// Por qué no se pudo leer `ruta`. Se mira después de fallar, con las mismas preguntas que hace el runtime escrito
/// en Rau (`runtime/archivos.rau`), para que el mensaje sea el mismo en todos los motores y en español.
fn motivo_de_lectura(ruta: &str, e: &std::io::Error) -> String {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let camino = std::path::Path::new(ruta);
        if camino.is_dir() {
            return "es una carpeta".into();
        }
        if !camino.exists() {
            return "no existe".into();
        }
    }
    motivo(e)
}

/// Por qué no se pudo escribir `ruta` (como `motivo_de_lectura`).
fn motivo_de_escritura(ruta: &str, e: &std::io::Error) -> String {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if std::path::Path::new(ruta).is_dir() {
            return "es una carpeta".into();
        }
        // La carpeta en la que iría: lo de antes de la última barra (sin barra, la carpeta en la que se está).
        if let Some(barra) = ruta.rfind('/') {
            let carpeta = if barra == 0 { "/" } else { &ruta[..barra] };
            if !std::path::Path::new(carpeta).is_dir() {
                return "no existe la carpeta".into();
            }
        }
    }
    motivo(e)
}

pub fn leer_archivo(ruta: &str) -> Result<String, String> {
    let bytes = archivos::leer(ruta).map_err(|e| format!("no se pudo leer el archivo \"{ruta}\": {}", motivo_de_lectura(ruta, &e)))?;
    String::from_utf8(bytes).map_err(|_| format!("no se pudo leer el archivo \"{ruta}\": no es texto UTF-8 válido"))
}

pub fn escribir_archivo(ruta: &str, contenido: &str) -> Result<(), String> {
    escribir_bytes(ruta, contenido.as_bytes())
}

pub fn agregar_archivo(ruta: &str, contenido: &str) -> Result<(), String> {
    archivos::escribir(ruta, contenido.as_bytes(), true).map_err(|e| format!("no se pudo escribir el archivo \"{ruta}\": {}", motivo_de_escritura(ruta, &e)))
}

pub fn leer_bytes(ruta: &str) -> Result<Vec<u8>, String> {
    archivos::leer(ruta).map_err(|e| format!("no se pudo leer el archivo \"{ruta}\": {}", motivo_de_lectura(ruta, &e)))
}

pub fn escribir_bytes(ruta: &str, bytes: &[u8]) -> Result<(), String> {
    archivos::escribir(ruta, bytes, false).map_err(|e| format!("no se pudo escribir el archivo \"{ruta}\": {}", motivo_de_escritura(ruta, &e)))
}

/// El carácter de un código Unicode, si lo es.
fn caracter(codigo: i64) -> Option<char> {
    u32::try_from(codigo).ok().and_then(char::from_u32)
}

/// ¿Es una letra el carácter con ese código Unicode? (De cualquier alfabeto: `ñ`, `é`, `ж`...)
pub fn es_letra(codigo: i64) -> bool {
    caracter(codigo).is_some_and(char::is_alphabetic)
}

/// ¿Es una letra o una cifra?
pub fn es_alfanumerico(codigo: i64) -> bool {
    caracter(codigo).is_some_and(char::is_alphanumeric)
}

pub fn existe_archivo(ruta: &str) -> bool {
    archivos::existe(ruta)
}

// ---------- Textos ----------

/// Número de caracteres (no de bytes), como `len` de Python.
/// En qué letra de `s` empieza `trozo` por primera vez (la primera es la 0); -1 si no está.
pub fn posicion(s: &str, trozo: &str) -> i64 {
    s.find(trozo).map_or(-1, |b| s[..b].chars().count() as i64)
}

/// Las letras de `s` desde `desde` hasta justo antes de `hasta` (lo que se salga del texto se recorta).
pub fn subtexto(s: &str, desde: i64, hasta: i64) -> String {
    let desde = desde.max(0) as usize;
    s.chars().skip(desde).take((hasta.max(0) as usize).saturating_sub(desde)).collect()
}

pub fn largo_texto(s: &str) -> i64 {
    s.chars().count() as i64
}

pub fn mayusculas(s: &str) -> String {
    #[cfg(all(target_arch = "wasm32", feature = "ligero"))]
    return crate::wasm::ligero::mayusculas(s);
    #[cfg(not(all(target_arch = "wasm32", feature = "ligero")))]
    s.to_uppercase()
}

pub fn minusculas(s: &str) -> String {
    #[cfg(all(target_arch = "wasm32", feature = "ligero"))]
    return crate::wasm::ligero::minusculas(s);
    #[cfg(not(all(target_arch = "wasm32", feature = "ligero")))]
    s.to_lowercase()
}

pub fn recortar(s: &str) -> &str {
    s.trim()
}

pub fn reemplazar(s: &str, viejo: &str, nuevo: &str) -> String {
    s.replace(viejo, nuevo)
}

pub fn dividir<'a>(s: &'a str, separador: &str) -> Result<Vec<&'a str>, String> {
    if separador.is_empty() {
        return Err("el separador de `dividir` no puede estar vacío".into());
    }
    Ok(s.split(separador).collect())
}

// ---------- Red: TCP mínimo para escribir servidores ----------
// Un servidor o una conexión se maneja con un número entero. Todo corre en un solo hilo (los contadores de
// referencias no son atómicos). Con `tcp_aceptar` + `tcp_leer` se atiende de uno en uno y una conexión lenta se
// corta a los 2 segundos. Con `tcp_esperar` el servidor no se bloquea con ningún cliente: recibe las peticiones de
// varias conexiones a la vez (entrega primero la que termina antes de llegar) y, en esas conexiones, lo que se
// envía y el cliente aún no ha leído espera en una cola que `tcp_esperar` va vaciando, también tras `tcp_cerrar`.

enum Red {
    /// Un servidor, las conexiones que ya aceptó `tcp_esperar` pero cuya petición aún no ha llegado entera y las
    /// conexiones ya cerradas por el programa a las que aún les queda respuesta por enviar.
    Escucha(TcpListener, Vec<Pendiente>, Vec<Saliente>),
    Conexion(Conexion),
}

struct Conexion {
    s: TcpStream,
    /// Si `tcp_esperar` ya leyó la petición, la que devolverá el próximo `tcp_leer`.
    leido: Option<Vec<u8>>,
    /// Solo en las conexiones de `tcp_esperar`: el servidor que vaciará su cola de envío.
    servidor: Option<usize>,
    /// Lo enviado que el cliente aún no ha aceptado (solo con `servidor`).
    cola: Vec<u8>,
    /// El cliente dejó de leer más de 2 s o se fue: lo que se envíe a partir de ahí se descarta.
    rota: bool,
}

struct Pendiente {
    s: TcpStream,
    datos: Vec<u8>,
    desde: Instant,
}

struct Saliente {
    s: TcpStream,
    cola: Vec<u8>,
    /// La última vez que el cliente aceptó datos: sin avances en 2 s se abandona.
    avance: Instant,
}

thread_local! {
    static RED: RefCell<Vec<Option<Red>>> = const { RefCell::new(Vec::new()) };
}

const TIEMPO_MAXIMO: Duration = Duration::from_secs(2);
/// Lo máximo que se lee de una petición (la línea y las cabeceras).
const MAXIMO_PETICION: usize = 16 * 1024;
/// Lo máximo que puede esperar en la cola de envío de una conexión. Si se llena, se espera al cliente (hasta 2 s
/// sin avanzar) como haría un envío normal: así un archivo grande no llena la memoria.
const MAXIMO_COLA: usize = 4 << 20;

/// Lo máximo que se lee del cuerpo de una petición (`POST`, `PUT`...), según su `Content-Length`.
const MAXIMO_CUERPO: usize = 1 << 20;

/// Dónde acaban las cabeceras (justo después de la línea en blanco) y cuántos bytes de cuerpo anuncian.
fn fin_de_cabeceras(datos: &[u8]) -> Option<(usize, usize)> {
    let fin = datos.windows(4).position(|w| w == b"\r\n\r\n")? + 4;
    let cabeceras = String::from_utf8_lossy(&datos[..fin]);
    let cuerpo = cabeceras
        .lines()
        .filter_map(|l| l.split_once(':'))
        .find(|(n, _)| n.trim().eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.trim().parse::<usize>().ok())
        .unwrap_or(0)
        .min(MAXIMO_CUERPO);
    Some((fin, cuerpo))
}

/// ¿Ya se puede entregar esta petición? Cuando han llegado las cabeceras y todo el cuerpo que anuncia su
/// `Content-Length`, cuando llega al límite o cuando el cliente se pasa del tiempo máximo (entonces se entrega lo
/// que haya, como hace `tcp_leer`).
fn peticion_lista(datos: &[u8]) -> bool {
    match fin_de_cabeceras(datos) {
        Some((fin, cuerpo)) => datos.len() >= fin + cuerpo,
        None => datos.len() >= MAXIMO_PETICION,
    }
}

fn registrar(r: Red) -> i64 {
    RED.with(|red| {
        let mut red = red.borrow_mut();
        let i = red.iter().position(Option::is_none).unwrap_or_else(|| {
            red.push(None);
            red.len() - 1
        });
        red[i] = Some(r);
        i as i64
    })
}

fn invalido(h: i64) -> String {
    format!("la conexión {h} no existe o ya se cerró")
}

/// Un servidor que acepta conexiones en todas las interfaces. El puerto 0 deja que el sistema elija uno.
pub fn tcp_escuchar(puerto: i64) -> Result<i64, String> {
    let p = u16::try_from(puerto).map_err(|_| format!("el puerto {puerto} no es válido (de 0 a 65535)"))?;
    let l = TcpListener::bind(("0.0.0.0", p)).map_err(|e| format!("no se pudo escuchar en el puerto {puerto}: {}", motivo(&e)))?;
    Ok(registrar(Red::Escucha(l, Vec::new(), Vec::new())))
}

/// Hace algo con el servidor o la conexión `h` sin sacarlo de la tabla.
fn con_red<T>(h: i64, f: impl FnOnce(&mut Red) -> T) -> Option<T> {
    RED.with(|red| usize::try_from(h).ok().and_then(|i| red.borrow_mut().get_mut(i).and_then(|r| r.as_mut().map(f))))
}

/// El puerto en el que escucha un servidor (útil con el puerto 0).
pub fn tcp_puerto(h: i64) -> Result<i64, String> {
    match con_red(h, |r| match r {
        Red::Escucha(l, ..) => l.local_addr().ok().map(|a| i64::from(a.port())),
        Red::Conexion(_) => None,
    }) {
        Some(Some(p)) => Ok(p),
        _ => Err(format!("{h} no es un servidor")),
    }
}

/// Espera a que llegue alguien y devuelve su conexión.
pub fn tcp_aceptar(h: i64, salida: &mut dyn Write) -> Result<i64, String> {
    let servidor = match con_red(h, |r| match r {
        Red::Escucha(l, ..) => l.try_clone().map_err(|e| motivo(&e)),
        Red::Conexion(_) => Err(format!("{h} no es un servidor")),
    }) {
        Some(r) => r?,
        None => return Err(format!("{h} no es un servidor")),
    };
    // Lo que el programa ya imprimió tiene que verse (por ejemplo en los registros) antes de quedarse esperando.
    let _ = salida.flush();
    loop {
        match servidor.accept() {
            Ok((s, _)) => {
                // Si no se pueden poner los plazos, mejor descartar la conexión que arriesgar un bloqueo.
                if con_plazos(&s) {
                    return Ok(registrar(Red::Conexion(Conexion { s, leido: None, servidor: None, cola: Vec::new(), rota: false })));
                }
            }
            Err(e) if matches!(e.kind(), ErrorKind::Interrupted | ErrorKind::ConnectionAborted | ErrorKind::TimedOut) => {}
            Err(e) => return Err(format!("no se pudo aceptar una conexión: {}", motivo(&e))),
        }
    }
}

/// Deja la conexión en modo bloqueante con los plazos de lectura y escritura; `false` si no se pudo.
fn con_plazos(s: &TcpStream) -> bool {
    s.set_nonblocking(false).is_ok() && s.set_read_timeout(Some(TIEMPO_MAXIMO)).is_ok() && s.set_write_timeout(Some(TIEMPO_MAXIMO)).is_ok()
}

/// Espera como mucho `milisegundos` a que alguna conexión del servidor tenga su petición lista y devuelve esa
/// conexión (su `tcp_leer` responde al momento), o -1 si no llegó ninguna a tiempo. Mientras, acepta conexiones
/// nuevas, lee de todas las que van llegando y sigue enviando lo que esperaba en las colas, sin bloquearse con
/// ninguna: un cliente lento no frena a los demás.
pub fn tcp_esperar(h: i64, milisegundos: i64, salida: &mut dyn Write) -> Result<i64, String> {
    if !(0..=3_600_000).contains(&milisegundos) {
        return Err(format!("{milisegundos} milisegundos no es un tiempo de espera válido (de 0 a 3600000)"));
    }
    if con_red(h, |r| matches!(r, Red::Escucha(..))) != Some(true) {
        return Err(format!("{h} no es un servidor"));
    }
    let _ = salida.flush();
    let limite = Instant::now() + Duration::from_millis(milisegundos as u64);
    loop {
        if let Some((s, datos)) = con_red(h, revisar).expect("comprobado arriba que el servidor existe")? {
            let servidor = Some(h as usize);
            return Ok(registrar(Red::Conexion(Conexion { s, leido: Some(datos), servidor, cola: Vec::new(), rota: false })));
        }
        let ahora = Instant::now();
        if ahora >= limite {
            return Ok(-1);
        }
        std::thread::sleep((limite - ahora).min(Duration::from_millis(1)));
    }
}

/// Envía sin bloquearse lo que se pueda de `cola`. `Ok(true)` si avanzó algo; `Err` si el cliente se fue.
fn vaciar(s: &mut TcpStream, cola: &mut Vec<u8>) -> std::io::Result<bool> {
    let mut enviados = 0;
    while enviados < cola.len() {
        match s.write(&cola[enviados..]) {
            Ok(0) => return Err(ErrorKind::WriteZero.into()),
            Ok(n) => enviados += n,
            Err(e) if e.kind() == ErrorKind::WouldBlock => break,
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    cola.drain(..enviados);
    Ok(enviados > 0)
}

/// Una vuelta de `tcp_esperar`: sigue enviando las respuestas que esperaban, acepta a quien esté esperando y lee
/// lo que haya llegado. Devuelve la primera conexión cuya petición está lista, ya en modo bloqueante y con plazos.
fn revisar(r: &mut Red) -> Result<Option<(TcpStream, Vec<u8>)>, String> {
    let Red::Escucha(l, pendientes, salientes) = r else { return Err("el servidor ya no existe".into()) };
    salientes.retain_mut(|x| match vaciar(&mut x.s, &mut x.cola) {
        Ok(avanzo) => {
            if avanzo {
                x.avance = Instant::now();
            }
            if x.cola.is_empty() {
                let _ = x.s.shutdown(Shutdown::Both);
                return false;
            }
            x.avance.elapsed() < TIEMPO_MAXIMO
        }
        Err(_) => false,
    });
    l.set_nonblocking(true).map_err(|e| motivo(&e))?;
    loop {
        match l.accept() {
            Ok((s, _)) => {
                if s.set_nonblocking(true).is_ok() {
                    pendientes.push(Pendiente { s, datos: Vec::new(), desde: Instant::now() });
                }
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => break,
            Err(e) if matches!(e.kind(), ErrorKind::Interrupted | ErrorKind::ConnectionAborted) => {}
            Err(e) => {
                let _ = l.set_nonblocking(false);
                return Err(format!("no se pudo aceptar una conexión: {}", motivo(&e)));
            }
        }
    }
    // `tcp_aceptar` espera bloqueándose en el mismo servidor: se deja como estaba.
    let _ = l.set_nonblocking(false);
    let mut trozo = [0u8; 2048];
    let mut i = 0;
    while i < pendientes.len() {
        let p = &mut pendientes[i];
        let lista = loop {
            if peticion_lista(&p.datos) {
                break true;
            }
            match p.s.read(&mut trozo) {
                Ok(0) => break true,
                Ok(n) => p.datos.extend_from_slice(&trozo[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break p.desde.elapsed() >= TIEMPO_MAXIMO,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => break true,
            }
        };
        if lista {
            let p = pendientes.swap_remove(i);
            if con_plazos(&p.s) {
                return Ok(Some((p.s, p.datos)));
            }
            continue;
        }
        i += 1;
    }
    Ok(None)
}

/// Lee la petición hasta la línea en blanco y, si trae `Content-Length`, también su cuerpo (hasta 1 MiB). Si el
/// otro lado se va o tarda, devuelve lo que llegó.
pub fn tcp_leer(h: i64) -> Result<String, String> {
    let (leido, s) = match con_red(h, |r| match r {
        Red::Conexion(c) => Some((c.leido.take(), c.s.try_clone())),
        Red::Escucha(..) => None,
    }) {
        Some(Some(x)) => x,
        _ => return Err(invalido(h)),
    };
    // Si `tcp_esperar` ya la leyó, se entrega tal cual.
    if let Some(datos) = leido {
        return Ok(String::from_utf8_lossy(&datos).into_owned());
    }
    let mut s = s.map_err(|_| invalido(h))?;
    let mut datos = Vec::new();
    let mut trozo = [0u8; 2048];
    while !peticion_lista(&datos) {
        match s.read(&mut trozo) {
            Ok(0) | Err(_) => break,
            Ok(n) => datos.extend_from_slice(&trozo[..n]),
        }
    }
    Ok(String::from_utf8_lossy(&datos).into_owned())
}

/// El destino de un envío. En las conexiones de `tcp_aceptar` escribe bloqueándose (2 s como mucho por escritura).
/// En las de `tcp_esperar` escribe sin bloquearse y deja en la cola lo que el cliente aún no acepta; solo si la
/// cola pasa de `MAXIMO_COLA` espera al cliente. Los fallos no son errores del programa: si el cliente se va o deja
/// de leer, la conexión queda rota y lo demás se descarta.
struct Envio {
    s: TcpStream,
    diferido: bool,
    cola: Vec<u8>,
    rota: bool,
}

impl Envio {
    fn romper(&mut self) -> std::io::Error {
        self.rota = true;
        self.cola = Vec::new();
        ErrorKind::BrokenPipe.into()
    }
}

impl Write for Envio {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.rota {
            return Err(ErrorKind::BrokenPipe.into());
        }
        if !self.diferido {
            return self.s.write(buf).map_err(|_| self.romper());
        }
        // Lo anterior va primero: solo se escribe directamente si la cola ya está vacía.
        if self.s.set_nonblocking(true).is_err() || vaciar(&mut self.s, &mut self.cola).is_err() {
            return Err(self.romper());
        }
        let directo = if self.cola.is_empty() {
            match self.s.write(buf) {
                Ok(n) => n,
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => 0,
                Err(_) => return Err(self.romper()),
            }
        } else {
            0
        };
        self.cola.extend_from_slice(&buf[directo..]);
        let bloquear = self.cola.len() > MAXIMO_COLA;
        if !con_plazos(&self.s) || (bloquear && self.s.write_all(&std::mem::take(&mut self.cola)).is_err()) {
            return Err(self.romper());
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if self.rota {
            return Err(ErrorKind::BrokenPipe.into());
        }
        if self.diferido { Ok(()) } else { self.s.flush().map_err(|_| self.romper()) }
    }
}

/// Envía por la conexión `h` con `f`: saca su estado de envío de la tabla, escribe y lo devuelve.
fn enviar_con(h: i64, f: impl FnOnce(&mut Envio) -> Result<(), String>) -> Result<(), String> {
    let envio = con_red(h, |r| match r {
        Red::Conexion(c) => c.s.try_clone().ok().map(|s| Envio { s, diferido: c.servidor.is_some(), cola: std::mem::take(&mut c.cola), rota: c.rota }),
        Red::Escucha(..) => None,
    });
    let Some(Some(mut e)) = envio else { return Err(invalido(h)) };
    let r = f(&mut e);
    con_red(h, |r| {
        if let Red::Conexion(c) = r {
            (c.cola, c.rota) = (e.cola, e.rota);
        }
    });
    r
}

/// Envía el texto. Si el otro lado ya se fue no es un error del programa: simplemente no llega.
pub fn tcp_enviar(h: i64, texto: &str) -> Result<(), String> {
    enviar_con(h, |e| {
        let _ = e.write_all(texto.as_bytes()).and_then(|()| e.flush());
        Ok(())
    })
}

fn abrir(ruta: &str) -> Result<std::fs::File, String> {
    std::fs::File::open(ruta).map_err(|e| format!("no se pudo leer el archivo \"{ruta}\": {}", motivo(&e)))
}

/// Envía un archivo tal cual (binario o de texto) por la conexión. Como en `tcp_enviar`, si el otro lado se va
/// no es un error; pero un archivo que no se puede abrir sí lo es.
pub fn tcp_enviar_archivo(h: i64, ruta: &str) -> Result<(), String> {
    // Primero se comprueba la conexión y después el archivo, como en el resto de envíos.
    enviar_con(h, |e| {
        let mut f = abrir(ruta)?;
        let _ = std::io::copy(&mut f, e).and_then(|_| e.flush());
        Ok(())
    })
}

/// Como `tcp_enviar_archivo`, pero comprime el contenido en gzip mientras lo envía (la respuesta no puede llevar
/// `Content-Length`: el tamaño comprimido no se conoce antes).
pub fn tcp_enviar_archivo_gzip(h: i64, ruta: &str) -> Result<(), String> {
    enviar_con(h, |e| {
        let mut f = abrir(ruta)?;
        #[cfg(target_arch = "wasm32")]
        let _ = (&mut f, e);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut gz = flate2::write::GzEncoder::new(e, flate2::Compression::default());
            let _ = std::io::copy(&mut f, &mut gz).and_then(|_| gz.finish()).and_then(|e| e.flush());
        }
        Ok(())
    })
}

/// Cierra un servidor o una conexión. Si a una conexión de `tcp_esperar` aún le queda respuesta por enviar, se
/// cierra en diferido: su servidor la sigue enviando en los próximos `tcp_esperar` (o al cerrarse él).
pub fn tcp_cerrar(h: i64) -> Result<(), String> {
    let r = RED.with(|red| usize::try_from(h).ok().and_then(|i| red.borrow_mut().get_mut(i).and_then(Option::take)));
    match r {
        Some(Red::Conexion(c)) => {
            if c.cola.is_empty() || c.rota {
                let _ = c.s.shutdown(Shutdown::Both);
                return Ok(());
            }
            let saliente = Saliente { s: c.s, cola: c.cola, avance: Instant::now() };
            let servidor = c.servidor.map(|i| i as i64);
            let sobra = servidor.and_then(|sv| {
                con_red(sv, |r| match r {
                    Red::Escucha(.., salientes) => {
                        let _ = saliente.s.set_nonblocking(true);
                        salientes.push(saliente);
                        None
                    }
                    Red::Conexion(_) => Some(saliente),
                })
                .flatten()
            });
            // El servidor ya no existe (o su número es ahora otra conexión): se envía lo que falte esperando.
            if let Some(Saliente { mut s, cola, .. }) = sobra {
                despachar(&mut s, &cola);
            }
            Ok(())
        }
        Some(Red::Escucha(_, _, salientes)) => {
            for Saliente { mut s, cola, .. } in salientes {
                despachar(&mut s, &cola);
            }
            Ok(())
        }
        None => Err(invalido(h)),
    }
}

/// Envía lo que queda bloqueándose (2 s como mucho sin avanzar) y cierra.
fn despachar(s: &mut TcpStream, cola: &[u8]) {
    if con_plazos(s) {
        let _ = s.write_all(cola);
    }
    let _ = s.shutdown(Shutdown::Both);
}

// ---------- Fechas (calendario gregoriano, siempre en UTC) ----------

/// Días desde el 1 de enero de 1970 para una fecha del calendario gregoriano (algoritmo de Howard Hinnant).
fn dias_desde_civil(a: i64, m: i64, d: i64) -> i64 {
    let a = if m <= 2 { a - 1 } else { a };
    let era = a.div_euclid(400);
    let anio_era = a.rem_euclid(400);
    let dia_anio = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let dia_era = anio_era * 365 + anio_era / 4 - anio_era / 100 + dia_anio;
    era * 146_097 + dia_era - 719_468
}

/// Lo contrario: (año, mes, día) de un número de días desde 1970.
fn civil_desde_dias(dias: i64) -> (i64, i64, i64) {
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let dia_era = z.rem_euclid(146_097);
    let anio_era = (dia_era - dia_era / 1460 + dia_era / 36_524 - dia_era / 146_096) / 365;
    let dia_anio = dia_era - (365 * anio_era + anio_era / 4 - anio_era / 100);
    let mp = (5 * dia_anio + 2) / 153;
    let d = dia_anio - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (anio_era + era * 400 + i64::from(m <= 2), m, d)
}

fn bisiesto(a: i64) -> bool {
    a % 4 == 0 && (a % 100 != 0 || a % 400 == 0)
}

fn dias_del_mes(a: i64, m: i64) -> i64 {
    match m {
        2 if bisiesto(a) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Segundos desde 1970 (UTC) de una fecha y hora del calendario. Años del 1 al 9999.
pub fn crear_fecha(a: i64, m: i64, d: i64, h: i64, mi: i64, s: i64) -> Result<i64, String> {
    let valida = (1..=9999).contains(&a) && (1..=12).contains(&m) && (1..=dias_del_mes(a, m)).contains(&d) && (0..24).contains(&h) && (0..60).contains(&mi) && (0..60).contains(&s);
    if !valida {
        return Err(format!("la fecha {a}-{m}-{d} {h}:{mi}:{s} no existe (año de 1 a 9999, mes de 1 a 12, día del mes, hora de 0 a 23, minuto y segundo de 0 a 59)"));
    }
    Ok(dias_desde_civil(a, m, d) * 86_400 + h * 3600 + mi * 60 + s)
}

const DIAS: [&str; 7] = ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"];
const MESES: [&str; 12] = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];

/// Da formato a unos segundos desde 1970 (UTC). Códigos: `%Y` año, `%m` mes, `%d` día, `%H` hora, `%M` minuto,
/// `%S` segundo (todos con dos cifras salvo el año, con cuatro), `%j` día del año, `%u` día de la semana (1 = lunes,
/// 7 = domingo), `%A` nombre del día, `%B` nombre del mes, `%z` el desfase (`+0000`) y `%%`.
pub fn formatear_fecha(segundos: i64, formato: &str) -> Result<String, String> {
    formatear_fecha_en(segundos, formato, 0)
}

/// Como `formatear_fecha`, pero con la hora de una zona de desfase fijo: `desfase` son los minutos que esa zona
/// adelanta (o atrasa, si es negativo) respecto a UTC, de -1439 a 1439 (`60` es UTC+01:00, `-330` es UTC-05:30).
/// No conoce horarios de verano ni zonas por nombre: quien llama elige el desfase que corresponde a cada fecha.
pub fn formatear_fecha_en(segundos: i64, formato: &str, desfase: i64) -> Result<String, String> {
    const MIN: i64 = -62_135_596_800;
    const MAX: i64 = 253_402_300_799;
    if !(-1439..=1439).contains(&desfase) {
        return Err(format!("el desfase de {desfase} minutos no es válido (de -1439 a 1439, es decir, menos de un día)"));
    }
    if !(MIN..=MAX).contains(&segundos) {
        return Err(format!("{segundos} segundos queda fuera de los años 1 a 9999"));
    }
    // Se mira la hora local, que también debe caer dentro de los años 1 a 9999.
    let segundos = segundos + desfase * 60;
    if !(MIN..=MAX).contains(&segundos) {
        return Err(format!("con el desfase de {desfase} minutos la fecha queda fuera de los años 1 a 9999"));
    }
    let dias = segundos.div_euclid(86_400);
    let resto = segundos.rem_euclid(86_400);
    let (a, m, d) = civil_desde_dias(dias);
    let mut salida = String::new();
    let mut codigos = formato.chars();
    while let Some(c) = codigos.next() {
        if c != '%' {
            salida.push(c);
            continue;
        }
        let Some(codigo) = codigos.next() else { return Err("el formato de fecha termina en un `%` solo".into()) };
        match codigo {
            'Y' => salida += &format!("{a:04}"),
            'm' => salida += &format!("{m:02}"),
            'd' => salida += &format!("{d:02}"),
            'H' => salida += &format!("{:02}", resto / 3600),
            'M' => salida += &format!("{:02}", resto % 3600 / 60),
            'S' => salida += &format!("{:02}", resto % 60),
            'j' => salida += &format!("{:03}", dias - dias_desde_civil(a, 1, 1) + 1),
            // El 1 de enero de 1970 fue jueves (4).
            'u' => salida += &((dias + 3).rem_euclid(7) + 1).to_string(),
            'A' => salida += DIAS[(dias + 3).rem_euclid(7) as usize],
            'B' => salida += MESES[(m - 1) as usize],
            'z' => salida += &format!("{}{:02}{:02}", if desfase < 0 { '-' } else { '+' }, desfase.abs() / 60, desfase.abs() % 60),
            '%' => salida.push('%'),
            otro => return Err(format!("el código `%{otro}` no existe en los formatos de fecha (los hay: %Y %m %d %H %M %S %j %u %A %B %z %%)")),
        }
    }
    Ok(salida)
}

/// Última modificación de un archivo, en segundos desde 1970.
pub fn modificado_archivo(ruta: &str) -> Result<i64, String> {
    let m = std::fs::metadata(ruta).and_then(|m| m.modified()).map_err(|e| format!("no se pudo leer el archivo \"{ruta}\": {}", motivo(&e)))?;
    Ok(m.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64))
}

/// Hace una petición `http://` o `https://` y devuelve el cuerpo de la respuesta. El método es `GET`, `POST`, `PUT`,
/// `PATCH` o `DELETE`; el cuerpo solo se envía con `POST`, `PUT` y `PATCH`. Las cabeceras van una por línea
/// (`Nombre: valor`). Las respuestas de error (4xx y 5xx) también devuelven su cuerpo, porque las APIs explican ahí
/// qué ha fallado. Si algo no es válido o no se puede (sin red, más de 10 s para conectar o 10 minutos en total,
/// cuerpo de más de 1 MiB) devuelve un texto vacío en vez de fallar, para que un servidor siga funcionando cuando
/// otro servicio se cae.
#[cfg(target_arch = "wasm32")]
pub fn http_pedir(_metodo: &str, _url: &str, _cuerpo: &str, _cabeceras: &str) -> String {
    String::new()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn http_pedir(metodo: &str, url: &str, cuerpo: &str, cabeceras: &str) -> String {
    http_hacer(metodo, url, cuerpo, cabeceras, Duration::from_secs(600), true)
}

#[cfg(not(target_arch = "wasm32"))]
fn http_hacer(metodo: &str, url: &str, cuerpo: &str, cabeceras: &str, total: Duration, errores_con_cuerpo: bool) -> String {
    if !matches!(metodo, "GET" | "POST" | "PUT" | "PATCH" | "DELETE") {
        return String::new();
    }
    let mut pedido = ureq::http::Request::builder().method(metodo).uri(url);
    for linea in cabeceras.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let Some((nombre, valor)) = linea.split_once(':') else { return String::new() };
        pedido = pedido.header(nombre.trim(), valor.trim());
    }
    let cuerpo = if matches!(metodo, "POST" | "PUT" | "PATCH") { cuerpo } else { "" };
    let Ok(pedido) = pedido.body(cuerpo) else { return String::new() };
    let agente: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(total))
        .timeout_connect(Some(Duration::from_secs(10).min(total)))
        .http_status_as_error(!errores_con_cuerpo)
        .max_redirects(3)
        .user_agent("Mozilla/5.0 (compatible; Rau)")
        .build()
        .into();
    let Ok(mut respuesta) = agente.run(pedido) else { return String::new() };
    respuesta.body_mut().with_config().limit(1 << 20).read_to_string().unwrap_or_default()
}

/// Pide una dirección con `GET` (5 segundos como mucho y `""` si no responde 2xx); ver `http_pedir`.
#[cfg(not(target_arch = "wasm32"))]
pub fn http_obtener(url: &str) -> String {
    http_hacer("GET", url, "", "", Duration::from_secs(5), false)
}

#[cfg(target_arch = "wasm32")]
pub fn http_obtener(_url: &str) -> String {
    String::new()
}

/// Bytes de un archivo (sirve para cualquier tipo de archivo, también imágenes).
pub fn tamano_archivo(ruta: &str) -> Result<i64, String> {
    let m = std::fs::metadata(ruta).map_err(|e| format!("no se pudo leer el archivo \"{ruta}\": {}", motivo(&e)))?;
    if !m.is_file() {
        return Err(format!("\"{ruta}\" no es un archivo"));
    }
    i64::try_from(m.len()).map_err(|_| "el archivo es demasiado grande".to_string())
}

/// El valor de una variable de entorno; vacío si no existe.
pub fn entorno(nombre: &str) -> String {
    std::env::var(nombre).unwrap_or_default()
}
