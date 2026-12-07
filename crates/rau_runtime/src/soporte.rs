//! Funciones de Rust a las que llama el código máquina generado por el JIT:
//! textos y listas con conteo de referencias, e `imprimir`.
//!
//! Un texto es un puntero a `Texto`; el puntero nulo es el texto vacío. Las
//! funciones que reciben textos los *consumen* (sueltan su referencia), así el
//! código generado no necesita liberar los temporales a mano.

// Estas funciones solo las llama el código máquina que genera el JIT, con punteros creados aquí mismo
// (ver la nota de SAFETY de abajo); por eso no se marcan `unsafe`.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use crate::formatear_decimal;
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use crate::biblioteca;
use std::io::{BufRead, Write};
use std::mem::{offset_of, ManuallyDrop};

/// La cuenta de referencias va la primera en textos, listas, diccionarios y objetos (`repr(C)`), para que el código
/// generado la suba y la baje sin llamar al runtime (solo lo llama cuando llega a cero, para liberar).
#[repr(C)]
pub struct Texto {
    rc: usize,
    s: String,
}

/// Añade `n` en decimal a `s`, sin pasar por `fmt` (texto(n), la interpolación y `imprimir` lo hacen muy a menudo:
/// en un juego, el marcador cambia cada fotograma).
pub fn escribir_entero(s: &mut String, n: i64) {
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    // Con el valor absoluto en u64 cabe también i64::MIN.
    let mut v = n.unsigned_abs();
    loop {
        i -= 1;
        buf[i] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    if n < 0 {
        s.push('-');
    }
    // SAFETY: solo hay dígitos ASCII.
    s.push_str(unsafe { std::str::from_utf8_unchecked(&buf[i..]) });
}

/// Dónde está la cuenta de referencias en los cuatro tipos contados (ver `Texto`).
pub const OFF_RC: i32 = 0;
const _: () = assert!(offset_of!(Texto, rc) == 0 && offset_of!(Lista, rc) == 0 && offset_of!(Dic, rc) == 0 && offset_of!(Objeto, rc) == 0);

thread_local! {
    static VIVOS: Cell<i64> = const { Cell::new(0) };
}

/// Textos y listas que siguen en memoria (para comprobar en las pruebas que no hay fugas).
pub fn objetos_vivos() -> i64 {
    VIVOS.with(|v| v.get())
}

/// Los bytes de un texto (vacío si es el puntero nulo). Para el anfitrión de WebAssembly.
pub fn bytes_de_texto<'a>(p: *mut Texto) -> &'a [u8] {
    // SAFETY: `p` es nulo o un texto vivo (ver `leer`).
    unsafe { leer(p) }.as_bytes()
}

/// Un texto que nunca se libera (los literales de un programa compilado a WebAssembly). No cuenta como vivo.
pub fn texto_inmortal(s: String) -> *mut Texto {
    if s.is_empty() {
        return std::ptr::null_mut();
    }
    Box::into_raw(Box::new(Texto { rc: RC_INMORTAL, s }))
}

pub fn nuevo(s: String) -> *mut Texto {
    if s.is_empty() {
        return std::ptr::null_mut();
    }
    VIVOS.with(|v| v.set(v.get() + 1));
    Box::into_raw(Box::new(Texto { rc: 1, s }))
}

/// SAFETY (para todas las funciones `unsafe` de este módulo): `p` es nulo o un
/// puntero creado por `nuevo` que todavía tiene al menos una referencia.
unsafe fn leer<'a>(p: *mut Texto) -> &'a str {
    if p.is_null() { "" } else { unsafe { &(*p).s } }
}

// ---------- Listas ----------

/// Clase de valor guardado en una ranura de lista o de objeto (para imprimir y liberar).
pub const ELEM_ENTERO: i64 = 0;
pub const ELEM_DECIMAL: i64 = 1;
pub const ELEM_TEXTO: i64 = 2;
pub const ELEM_BOOLEANO: i64 = 3;
pub const ELEM_LISTA: i64 = 4;
pub const ELEM_ESTRUCTURA: i64 = 5;
pub const ELEM_DICCIONARIO: i64 = 6;

/// Una lista de ranuras de 64 bits (enteros, bits de un decimal o punteros a `Texto`), salvo las de booleanos, que
/// son compactas: un byte por elemento (0/1), y entonces `datos` apunta a bytes (ver `Lista::compacta`).
/// El código máquina lee `len` y `datos` directamente, así que el orden de los campos es fijo.
#[repr(C)]
pub struct Lista {
    rc: usize,
    len: usize,
    cap: usize,
    datos: *mut u64,
    elem: i64,
    /// Su sitio en el registro del recolector de ciclos, o `SIN_RASTREO`.
    gc: u32,
}

// Dónde lee el código generado cada campo. Dependen del tamaño de los punteros: en `wasm32`, `len`, `cap` y
// `datos` ocupan 4 bytes y los desplazamientos son 4, 8 y 12 (los usa `rau_wasm`).
pub const OFF_LEN: i32 = offset_of!(Lista, len) as i32;
pub const OFF_CAP: i32 = offset_of!(Lista, cap) as i32;
pub const OFF_DATOS: i32 = offset_of!(Lista, datos) as i32;

/// La lista vacía compartida que ocupa las variables de lista aún sin valor: nunca se libera.
pub(crate) const RC_INMORTAL: usize = 1 << (usize::BITS - 2);

impl Lista {
    /// La lista vacía compartida (inmortal) se crea con capacidad 0: el JIT agrega en línea solo cuando hay sitio
    /// (`len < cap`), así que nunca escribe en ella y el caso de error queda siempre en `rau_lista_agregar`.
    fn nueva(elem: i64, capacidad: usize, rc: usize) -> Lista {
        if elem == ELEM_BOOLEANO {
            let mut v = ManuallyDrop::new(Vec::<u8>::with_capacity(capacidad));
            return Lista { rc, len: 0, cap: v.capacity(), datos: v.as_mut_ptr() as *mut u64, elem, gc: SIN_RASTREO };
        }
        let mut v = ManuallyDrop::new(Vec::<u64>::with_capacity(capacidad));
        Lista { rc, len: 0, cap: v.capacity(), datos: v.as_mut_ptr(), elem, gc: SIN_RASTREO }
    }

    /// Las listas de booleanos guardan un byte por elemento (`Vec<u8>`); las demás, 8 (`Vec<u64>`).
    fn compacta(&self) -> bool {
        self.elem == ELEM_BOOLEANO
    }

    /// Los elementos, como ranuras de 64 bits (los de una lista compacta, copiados).
    fn elementos(&self) -> Cow<'_, [u64]> {
        // SAFETY: `datos` apunta a `len` elementos iniciados (invariante de `push`).
        if self.compacta() {
            Cow::Owned(unsafe { std::slice::from_raw_parts(self.datos as *const u8, self.len) }.iter().map(|&b| b as u64).collect())
        } else {
            Cow::Borrowed(unsafe { std::slice::from_raw_parts(self.datos, self.len) })
        }
    }

    fn push(&mut self, x: u64) {
        // SAFETY: (datos, len, cap) vienen de un `Vec<u8>` o un `Vec<u64>` (según `compacta`); se reconstruye, se
        // amplía y se vuelve a desarmar.
        if self.compacta() {
            let mut v = ManuallyDrop::new(unsafe { Vec::from_raw_parts(self.datos as *mut u8, self.len, self.cap) });
            v.push(x as u8);
            (self.datos, self.len, self.cap) = (v.as_mut_ptr() as *mut u64, v.len(), v.capacity());
            return;
        }
        let mut v = ManuallyDrop::new(unsafe { Vec::from_raw_parts(self.datos, self.len, self.cap) });
        v.push(x);
        (self.datos, self.len, self.cap) = (v.as_mut_ptr(), v.len(), v.capacity());
    }
}

impl Drop for Lista {
    fn drop(&mut self) {
        if matches!(self.elem, ELEM_TEXTO | ELEM_LISTA | ELEM_ESTRUCTURA) {
            for &x in self.elementos().iter() {
                soltar_ranura(self.elem, x);
            }
        }
        // SAFETY: ver `push`.
        if self.compacta() {
            drop(unsafe { Vec::from_raw_parts(self.datos as *mut u8, self.len, self.cap) });
        } else {
            drop(unsafe { Vec::from_raw_parts(self.datos, self.len, self.cap) });
        }
    }
}

/// Suelta la referencia que guarda una ranura de la clase `clase`.
fn soltar_ranura(clase: i64, x: u64) {
    match clase {
        ELEM_TEXTO => rau_soltar(x as *mut Texto),
        ELEM_LISTA => rau_lista_soltar(x as *mut Lista),
        ELEM_ESTRUCTURA => rau_estructura_soltar(x as *mut Objeto),
        ELEM_DICCIONARIO => rau_dic_soltar(x as *mut Dic),
        _ => {}
    }
}

/// Cuenta una referencia más a lo que guarda una ranura de la clase `clase`.
fn retener_ranura(clase: i64, x: u64) {
    match clase {
        ELEM_TEXTO => rau_retener(x as *mut Texto),
        ELEM_LISTA => rau_lista_retener(x as *mut Lista),
        ELEM_ESTRUCTURA => rau_estructura_retener(x as *mut Objeto),
        ELEM_DICCIONARIO => rau_dic_retener(x as *mut Dic),
        _ => {}
    }
}

/// Escribe un valor como `repr` de Python: `3`, `'hola'`, `[1, 2]`, `Punto(x=1, y=2)`.
fn escribir_valor(s: &mut String, clase: i64, x: u64) {
    match clase {
        ELEM_ENTERO => escribir_entero(s, x as i64),
        ELEM_DECIMAL => s.push_str(&formatear_decimal(f64::from_bits(x))),
        ELEM_TEXTO => {
            s.push('\'');
            for c in unsafe { leer(x as *mut Texto) }.chars() {
                match c {
                    '\\' => s.push_str("\\\\"),
                    '\'' => s.push_str("\\'"),
                    '\n' => s.push_str("\\n"),
                    '\t' => s.push_str("\\t"),
                    c => s.push(c),
                }
            }
            s.push('\'');
        }
        ELEM_LISTA => s.push_str(&formatear_lista(unsafe { &*(x as *const Lista) })),
        ELEM_ESTRUCTURA => s.push_str(&formatear_posible_objeto(x as *mut Objeto)),
        ELEM_DICCIONARIO => s.push_str(&formatear_posible_dic(x as *mut Dic)),
        ELEM_BOOLEANO => s.push_str(if x != 0 { "verdadero" } else { "falso" }),
        // Cualquier otra clase es la dirección del descriptor de una enumeración.
        d => s.push_str(&nombre_variante(unsafe { &*(d as *const Descriptor) }, x as i64)),
    }
}

/// Como `repr` de Python: `[1, 2, 3]`, `['a', 'b']`.
fn formatear_lista(l: &Lista) -> String {
    let mut s = String::from("[");
    for (i, &x) in l.elementos().iter().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        escribir_valor(&mut s, l.elem, x);
    }
    s.push(']');
    s
}

// ---------- Diccionarios ----------

/// Un diccionario que recuerda el orden de inserción. La clave es un entero o un texto; el valor, de la clase `clase_valor`.
/// Las funciones que reciben una clave de texto la *consumen*, igual que el resto de funciones con textos.
#[repr(C)]
pub struct Dic {
    rc: usize,
    clave_texto: bool,
    clase_valor: i64,
    /// Las entradas (clave, valor) en orden de inserción. Quitar una deja un hueco (`None`), para no mover las
    /// demás ni corregir sus posiciones en el índice; cuando hay más huecos que entradas se compacta todo de una vez.
    entradas: Vec<Option<(u64, u64)>>,
    huecos: usize,
    por_entero: HashMap<i64, usize>,
    /// El índice no copia las claves: apunta a los bytes del `Texto` de la entrada. Siguen ahí mientras la entrada
    /// exista, porque el diccionario guarda una referencia y un texto solo se amplía en el sitio si nadie más lo tiene.
    por_texto: HashMap<&'static str, usize>,
    /// Su sitio en el registro del recolector de ciclos, o `SIN_RASTREO`.
    gc: u32,
}

impl Dic {
    fn clase_clave(&self) -> i64 {
        if self.clave_texto { ELEM_TEXTO } else { ELEM_ENTERO }
    }

    fn buscar(&self, k: u64) -> Option<usize> {
        if self.clave_texto { self.por_texto.get(unsafe { leer(k as *mut Texto) }).copied() } else { self.por_entero.get(&(k as i64)).copied() }
    }

    /// Guarda `v` bajo la clave `k`; ambos pasan a ser del diccionario.
    fn poner(&mut self, k: u64, v: u64) {
        if let Some(i) = self.buscar(k) {
            let (clave, viejo) = self.entrada(i);
            self.entradas[i] = Some((clave, v));
            soltar_ranura(self.clase_valor, viejo);
            soltar_ranura(self.clase_clave(), k); // ya había una igual
        } else {
            self.indexar(k, self.entradas.len());
            self.entradas.push(Some((k, v)));
        }
    }

    fn entrada(&self, i: usize) -> (u64, u64) {
        self.entradas[i].expect("el índice solo apunta a entradas vivas")
    }

    fn indexar(&mut self, k: u64, pos: usize) {
        if self.clave_texto {
            self.por_texto.insert(unsafe { leer(k as *mut Texto) }, pos);
        } else {
            self.por_entero.insert(k as i64, pos);
        }
    }

    /// Las entradas vivas, en orden de inserción.
    fn vivas(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        self.entradas.iter().flatten().copied()
    }

    fn largo(&self) -> usize {
        self.entradas.len() - self.huecos
    }

    /// Quita la entrada que está en la posición `i`.
    fn quitar(&mut self, i: usize) {
        let (k, v) = self.entradas[i].take().expect("el índice solo apunta a entradas vivas");
        // Antes de soltar la clave: el índice apunta a sus bytes.
        if self.clave_texto { self.por_texto.remove(unsafe { leer(k as *mut Texto) }); } else { self.por_entero.remove(&(k as i64)); }
        self.huecos += 1;
        if self.huecos * 2 > self.entradas.len() {
            self.entradas.retain(Option::is_some);
            self.huecos = 0;
            for pos in 0..self.entradas.len() {
                let k = self.entrada(pos).0;
                self.indexar(k, pos);
            }
        }
        soltar_ranura(self.clase_clave(), k);
        soltar_ranura(self.clase_valor, v);
    }
}

impl Dic {
    /// Lo deja vacío y suelta lo que guardaba.
    fn vaciar(&mut self) {
        // El índice primero: apunta a los bytes de las claves.
        self.por_texto.clear();
        self.por_entero.clear();
        self.huecos = 0;
        for (k, v) in std::mem::take(&mut self.entradas).into_iter().flatten() {
            soltar_ranura(self.clase_clave(), k);
            soltar_ranura(self.clase_valor, v);
        }
    }
}

impl Drop for Dic {
    fn drop(&mut self) {
        self.vaciar();
    }
}

/// `{'a': 1, 'b': 2}`
fn formatear_dic(d: &Dic) -> String {
    let mut s = String::from("{");
    for (i, (k, v)) in d.vivas().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        escribir_valor(&mut s, d.clase_clave(), k);
        s.push_str(": ");
        escribir_valor(&mut s, d.clase_valor, v);
    }
    s.push('}');
    s
}

fn formatear_posible_dic(d: *mut Dic) -> String {
    if d.is_null() { "<sin valor>".into() } else { formatear_dic(unsafe { &*d }) }
}

/// El diccionario, o un error de ejecución si es nulo (una variable a la que nunca se asignó uno).
fn dic_o_fallar<'a>(ctx: PCtx, d: *mut Dic) -> Option<&'a mut Dic> {
    if d.is_null() {
        unsafe { (*ctx).fallar("este diccionario todavía no tiene valor: asígnale uno antes de usarlo".into()) };
        None
    } else {
        Some(unsafe { &mut *d })
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_dic_nuevo(clave_texto: i64, clase_valor: i64) -> *mut Dic {
    VIVOS.with(|v| v.set(v.get() + 1));
    let d = Box::into_raw(Box::new(Dic { rc: 1, clave_texto: clave_texto != 0, clase_valor, entradas: Vec::new(), huecos: 0, por_entero: HashMap::new(), por_texto: HashMap::new(), gc: SIN_RASTREO }));
    if guarda_referencias(clase_valor) {
        unsafe { (*d).gc = rastrear(Rastreado::Dic(d)) };
    }
    d
}

/// `d[k] = v` y los literales: `d` se presta; `k` y `v` pasan a ser del diccionario.
#[unsafe(no_mangle)]
pub extern "C" fn rau_dic_poner(ctx: PCtx, d: *mut Dic, k: u64, v: u64) {
    if let Some(d) = dic_o_fallar(ctx, d) {
        d.poner(k, v);
    }
}

/// `d[k]`: devuelve el valor sin contarlo (el código generado lo retiene). Falla si la clave no existe.
#[unsafe(no_mangle)]
pub extern "C" fn rau_dic_obtener(ctx: PCtx, d: *mut Dic, k: u64) -> u64 {
    let Some(d) = dic_o_fallar(ctx, d) else { return 0 };
    let r = d.buscar(k).map_or_else(
        || {
            let mut s = String::new();
            escribir_valor(&mut s, d.clase_clave(), k);
            unsafe { (*ctx).fallar(format!("la clave {s} no existe en el diccionario")) };
            0
        },
        |i| d.entrada(i).1,
    );
    soltar_ranura(d.clase_clave(), k);
    r
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_dic_largo(d: *mut Dic) -> i64 {
    if d.is_null() { 0 } else { unsafe { (*d).largo() as i64 } }
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_dic_retener(d: *mut Dic) {
    if !d.is_null() {
        unsafe { (*d).rc += 1 }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_dic_soltar(d: *mut Dic) {
    if d.is_null() {
        return;
    }
    unsafe {
        (*d).rc -= 1;
        if (*d).rc == 0 {
            olvidar((*d).gc);
            drop(Box::from_raw(d));
            VIVOS.with(|v| v.set(v.get() - 1));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_texto_de_dic(d: *mut Dic) -> *mut Texto {
    let s = formatear_posible_dic(d);
    rau_dic_soltar(d);
    nuevo(s)
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_imprimir_dic(ctx: PCtx, d: *mut Dic) {
    unsafe { (*ctx).linea.push_str(&formatear_posible_dic(d)) }
    rau_dic_soltar(d);
}

/// `claves(d)` y `valores(d)`: una lista nueva con referencias propias a lo que contiene.
fn lista_de_ranuras(clase: i64, largo: usize, ranuras: impl Iterator<Item = u64>) -> *mut Lista {
    let l = rau_lista_nueva(clase, largo as i64);
    for x in ranuras {
        retener_ranura(clase, x);
        unsafe { (*l).push(x) };
    }
    l
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_claves(ctx: PCtx, d: *mut Dic) -> *mut Lista {
    dic_o_fallar(ctx, d).map_or_else(|| rau_lista_nueva(ELEM_ENTERO, 0), |d| lista_de_ranuras(d.clase_clave(), d.largo(), d.vivas().map(|(k, _)| k)))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_valores(ctx: PCtx, d: *mut Dic) -> *mut Lista {
    dic_o_fallar(ctx, d).map_or_else(|| rau_lista_nueva(ELEM_ENTERO, 0), |d| lista_de_ranuras(d.clase_valor, d.largo(), d.vivas().map(|(_, v)| v)))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_tiene(ctx: PCtx, d: *mut Dic, k: u64) -> u64 {
    let Some(d) = dic_o_fallar(ctx, d) else { return 0 };
    let hay = d.buscar(k).is_some();
    soltar_ranura(d.clase_clave(), k);
    hay as u64
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_quitar(ctx: PCtx, d: *mut Dic, k: u64) -> u64 {
    let Some(d) = dic_o_fallar(ctx, d) else { return 0 };
    match d.buscar(k) {
        Some(i) => d.quitar(i),
        None => {
            let mut s = String::new();
            escribir_valor(&mut s, d.clase_clave(), k);
            unsafe { (*ctx).fallar(format!("la clave {s} no existe en el diccionario")) };
        }
    }
    soltar_ranura(d.clase_clave(), k);
    0
}

// ---------- Estructuras ----------

/// `Color.rojo`: el nombre de la variante `i` de una enumeración (sus variantes van en `campos`).
fn nombre_variante(d: &Descriptor, i: i64) -> String {
    let variante = usize::try_from(i).ok().and_then(|i| d.campos.get(i));
    format!("{}.{}", d.nombre, variante.map_or("?", |v| v.0.as_str()))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_texto_de_enum(d: *const Descriptor, i: i64) -> *mut Texto {
    nuevo(nombre_variante(unsafe { &*d }, i))
}

/// Qué es una estructura (o una enumeración): su nombre y la clase de cada campo, o el nombre de cada variante.
/// Lo crea el JIT, que lo conserva mientras haya código que pueda crear objetos.
pub struct Descriptor {
    pub nombre: String,
    pub campos: Vec<(String, i64)>,
    /// Solo en una enumeración con datos: el nombre de cada variante y los campos que usa (ver `hir::Estructura`).
    pub variantes: Vec<(String, Vec<u32>)>,
    /// Si sus objetos pueden estar en un ciclo (algún campo guarda una lista, un objeto o un diccionario): 0 si aún
    /// no se ha mirado, 1 si no y 2 si sí. Se decide al crear el primer objeto, con todos los campos ya puestos.
    pub ciclico: std::sync::atomic::AtomicU8,
}

impl Descriptor {
    pub fn nuevo(nombre: String, campos: Vec<(String, i64)>, variantes: Vec<(String, Vec<u32>)>) -> Descriptor {
        Descriptor { nombre, campos, variantes, ciclico: std::sync::atomic::AtomicU8::new(0) }
    }

    /// Si sus objetos van en el registro del recolector de ciclos (y llevan delante 8 bytes con su sitio en él).
    #[inline]
    fn rastreado(&self) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        match self.ciclico.load(Relaxed) {
            0 => {
                let si = self.campos.iter().any(|(_, clase)| guarda_referencias(*clase));
                self.ciclico.store(1 + si as u8, Relaxed);
                si
            }
            c => c == 2,
        }
    }
}

/// Un objeto: cabecera (cuenta de referencias y descriptor) seguida de una ranura de 64 bits por campo.
/// El código máquina lee y escribe los campos directamente, así que la disposición es fija.
#[repr(C)]
pub struct Objeto {
    rc: usize,
    desc: *const Descriptor,
}

/// Los campos van justo después de la cabecera: 16 bytes en 64 bits y 8 en `wasm32`.
pub const OFF_CAMPOS: i32 = std::mem::size_of::<Objeto>() as i32;

/// Lo que ocupa un objeto: si va en el registro del recolector de ciclos, con 8 bytes delante para su sitio en él.
fn disposicion(n_campos: usize, rastreado: bool) -> std::alloc::Layout {
    std::alloc::Layout::from_size_align(OFF_CAMPOS as usize + 8 * n_campos + PREFIJO * rastreado as usize, 8).expect("tamaño de objeto razonable")
}

/// Los bytes que lleva delante un objeto rastreado.
const PREFIJO: usize = 8;

/// Libera el bloque de un objeto que ya soltó sus campos.
unsafe fn liberar_objeto(o: *mut Objeto) {
    unsafe {
        let desc = &*(*o).desc;
        if desc.rastreado() {
            let base = (o as *mut u8).sub(PREFIJO);
            olvidar(*(base as *const u32));
            std::alloc::dealloc(base, disposicion(desc.campos.len(), true));
        } else {
            std::alloc::dealloc(o as *mut u8, disposicion(desc.campos.len(), false));
        }
        VIVOS.with(|v| v.set(v.get() - 1));
    }
}

/// SAFETY (para las funciones de abajo): `o` es un objeto creado por `rau_estructura_nueva` y vivo.
unsafe fn campos_de<'a>(o: *const Objeto) -> &'a [u64] {
    unsafe { std::slice::from_raw_parts((o as *const u8).add(OFF_CAMPOS as usize) as *const u64, (*(*o).desc).campos.len()) }
}

fn formatear_objeto(o: &Objeto) -> String {
    let desc = unsafe { &*o.desc };
    if !desc.variantes.is_empty() {
        return formatear_variante(desc, unsafe { campos_de(o) });
    }
    let mut s = format!("{}(", desc.nombre);
    for (i, ((nombre, clase), &x)) in desc.campos.iter().zip(unsafe { campos_de(o) }).enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        s.push_str(nombre);
        s.push('=');
        escribir_valor(&mut s, *clase, x);
    }
    s.push(')');
    s
}

/// Una variante con datos: `Forma.circulo(radio=2.0)`, o `Forma.punto` si no lleva.
fn formatear_variante(desc: &Descriptor, campos: &[u64]) -> String {
    let (variante, usados) = &desc.variantes[campos[0] as usize];
    let mut s = format!("{}.{variante}", desc.nombre);
    if !usados.is_empty() {
        s.push('(');
        for (i, &c) in usados.iter().enumerate() {
            if i > 0 {
                s.push_str(", ");
            }
            let (nombre, clase) = &desc.campos[c as usize];
            // El campo se llama `variante.dato`: se imprime solo el dato.
            s.push_str(nombre.rsplit('.').next().unwrap_or(nombre));
            s.push('=');
            escribir_valor(&mut s, *clase, campos[c as usize]);
        }
        s.push(')');
    }
    s
}

fn formatear_posible_objeto(o: *mut Objeto) -> String {
    if o.is_null() { "<sin valor>".into() } else { formatear_objeto(unsafe { &*o }) }
}

/// Crea un objeto con todos los campos a cero; el código generado los rellena enseguida.
#[unsafe(no_mangle)]
pub extern "C" fn rau_estructura_nueva(desc: *const Descriptor) -> *mut Objeto {
    let n = unsafe { (*desc).campos.len() };
    let rastreado = unsafe { (*desc).rastreado() };
    if rastreado {
        // Aquí, antes de crear el objeto: el código generado no tiene nada a medias.
        recoger_si_toca();
    }
    let capa = disposicion(n, rastreado);
    // SAFETY: el tamaño nunca es cero (la cabecera ya ocupa 16 bytes).
    let base = unsafe { std::alloc::alloc_zeroed(capa) };
    if base.is_null() {
        std::alloc::handle_alloc_error(capa);
    }
    let o = unsafe { base.add(PREFIJO * rastreado as usize) } as *mut Objeto;
    unsafe { o.write(Objeto { rc: 1, desc }) };
    if rastreado {
        unsafe { *(base as *mut u32) = rastrear(Rastreado::Objeto(o)) };
    }
    VIVOS.with(|v| v.set(v.get() + 1));
    o
}

/// Las variables de estructura sin valor son nulas: retener o soltar un nulo no hace nada.
#[unsafe(no_mangle)]
pub extern "C" fn rau_estructura_retener(o: *mut Objeto) {
    if !o.is_null() {
        unsafe { (*o).rc += 1 }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_estructura_soltar(o: *mut Objeto) {
    if o.is_null() {
        return;
    }
    unsafe {
        (*o).rc -= 1;
        if (*o).rc == 0 {
            let desc = &*(*o).desc;
            for ((_, clase), &x) in desc.campos.iter().zip(campos_de(o)) {
                // Los números y booleanos (lo habitual en un vector o un color) no tienen nada que soltar.
                if matches!(*clase, ELEM_TEXTO | ELEM_LISTA | ELEM_ESTRUCTURA | ELEM_DICCIONARIO) {
                    soltar_ranura(*clase, x);
                }
            }
            liberar_objeto(o);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_error_sin_valor(ctx: PCtx) {
    unsafe { (*ctx).fallar("esta variable todavía no tiene valor: asígnale un objeto antes de usarla".into()) }
}

/// Convierte el objeto a texto y lo consume.
#[unsafe(no_mangle)]
pub extern "C" fn rau_texto_de_estructura(o: *mut Objeto) -> *mut Texto {
    let s = formatear_posible_objeto(o);
    rau_estructura_soltar(o);
    nuevo(s)
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_imprimir_estructura(ctx: PCtx, o: *mut Objeto) {
    unsafe { (*ctx).linea.push_str(&formatear_posible_objeto(o)) }
    rau_estructura_soltar(o);
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lista_nueva(elem: i64, capacidad: i64) -> *mut Lista {
    VIVOS.with(|v| v.set(v.get() + 1));
    let l = Box::into_raw(Box::new(Lista::nueva(elem, capacidad as usize, 1)));
    if guarda_referencias(elem) {
        unsafe { (*l).gc = rastrear(Rastreado::Lista(l)) };
    }
    l
}

/// Añade a una lista recién creada por un literal `[a, b]`.
#[unsafe(no_mangle)]
pub extern "C" fn rau_lista_push(l: *mut Lista, x: u64) {
    unsafe { (*l).push(x) }
}

/// `agregar(l, x)`: `l` se presta (no se consume); `x` pasa a ser de la lista.
#[unsafe(no_mangle)]
pub extern "C" fn rau_lista_agregar(ctx: PCtx, l: *mut Lista, x: u64) {
    unsafe {
        if (*l).rc >= RC_INMORTAL {
            (*ctx).fallar("la lista no se ha creado todavía: asígnale un valor antes de usarla".into());
        } else {
            (*l).push(x);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lista_retener(l: *mut Lista) {
    unsafe { (*l).rc += 1 }
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lista_soltar(l: *mut Lista) {
    unsafe {
        (*l).rc -= 1;
        if (*l).rc == 0 {
            olvidar((*l).gc);
            drop(Box::from_raw(l));
            VIVOS.with(|v| v.set(v.get() - 1));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_error_indice(ctx: PCtx, i: i64, largo: i64) {
    unsafe { (*ctx).fallar(format!("índice {i} fuera de rango: {}", elementos_de_la_lista(largo))) }
}

/// Convierte la lista a texto y la consume.
#[unsafe(no_mangle)]
pub extern "C" fn rau_texto_de_lista(l: *mut Lista) -> *mut Texto {
    let s = formatear_lista(unsafe { &*l });
    rau_lista_soltar(l);
    nuevo(s)
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_imprimir_lista(ctx: PCtx, l: *mut Lista) {
    unsafe { (*ctx).linea.push_str(&formatear_lista(&*l)) }
    rau_lista_soltar(l);
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_retener(p: *mut Texto) {
    if !p.is_null() {
        unsafe { (*p).rc += 1 }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_soltar(p: *mut Texto) {
    if p.is_null() {
        return;
    }
    unsafe {
        (*p).rc -= 1;
        if (*p).rc == 0 {
            drop(Box::from_raw(p));
            VIVOS.with(|v| v.set(v.get() - 1));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_concatenar(a: *mut Texto, b: *mut Texto) -> *mut Texto {
    unsafe {
        if b.is_null() {
            return a;
        }
        if a.is_null() {
            return b;
        }
        // Si `a` no lo comparte nadie, se amplía en el sitio: `s = s + "x"` no copia.
        if (*a).rc == 1 && a != b {
            (*a).s.push_str(leer(b));
            rau_soltar(b);
            return a;
        }
        let mut s = String::with_capacity(leer(a).len() + leer(b).len());
        s.push_str(leer(a));
        s.push_str(leer(b));
        rau_soltar(a);
        rau_soltar(b);
        nuevo(s)
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_texto_de_entero(n: i64) -> *mut Texto {
    let mut s = String::new();
    escribir_entero(&mut s, n);
    nuevo(s)
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_texto_de_decimal(x: f64) -> *mut Texto {
    nuevo(formatear_decimal(x))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_texto_de_booleano(b: i64) -> *mut Texto {
    nuevo((if b != 0 { "verdadero" } else { "falso" }).into())
}

/// Compara y consume dos textos. `op`: 0 ==, 1 !=, 2 <, 3 <=, 4 >, 5 >=.
#[unsafe(no_mangle)]
pub extern "C" fn rau_comparar_textos(a: *mut Texto, b: *mut Texto, op: i64) -> i64 {
    let r = unsafe {
        let (x, y) = (leer(a), leer(b));
        match op { 0 => x == y, 1 => x != y, 2 => x < y, 3 => x <= y, 4 => x > y, _ => x >= y }
    };
    rau_soltar(a);
    rau_soltar(b);
    r as i64
}

/// Cuántos niveles de listas y estructuras anidadas se miran como mucho al comparar. Con datos circulares (un objeto
/// que se contiene a sí mismo a través de una lista) la comparación no acabaría nunca: así es un error y no desborda la pila.
const PROFUNDIDAD_COMPARAR: u32 = 10_000;

/// ¿Son iguales dos ranuras de la clase `clase`? Las listas y las estructuras se comparan a fondo, por contenido
/// (los decimales con la igualdad de IEEE-754). `None` si se pasa de `PROFUNDIDAD_COMPARAR`.
fn valores_iguales(clase: i64, x: u64, y: u64, profundidad: u32) -> Option<bool> {
    if profundidad > PROFUNDIDAD_COMPARAR {
        return None;
    }
    let iguales_todos = |clases: &mut dyn Iterator<Item = i64>, xs: &[u64], ys: &[u64]| -> Option<bool> {
        for ((c, &a), &b) in clases.zip(xs).zip(ys) {
            if !valores_iguales(c, a, b, profundidad + 1)? {
                return Some(false);
            }
        }
        Some(true)
    };
    // SAFETY: el código generado solo pasa valores vivos de la clase indicada.
    unsafe {
        Some(match clase {
            ELEM_DECIMAL => f64::from_bits(x) == f64::from_bits(y),
            ELEM_TEXTO => leer(x as *mut Texto) == leer(y as *mut Texto),
            // Una lista o un objeto es igual a sí mismo sin mirar dentro (también evita recorrer dos veces lo compartido).
            ELEM_LISTA | ELEM_ESTRUCTURA if x == y => true,
            ELEM_LISTA => {
                let (a, b) = (&*(x as *const Lista), &*(y as *const Lista));
                // Con el mismo largo distinto de cero, ninguna es la lista vacía compartida, así que `a.elem` es la clase buena.
                a.len == b.len && iguales_todos(&mut std::iter::repeat(a.elem), &a.elementos(), &b.elementos())?
            }
            ELEM_ESTRUCTURA => {
                let (a, b) = (x as *const Objeto, y as *const Objeto);
                if a.is_null() || b.is_null() {
                    return Some(false);
                }
                let desc = &*(*a).desc;
                iguales_todos(&mut desc.campos.iter().map(|(_, c)| *c), campos_de(a), campos_de(b))?
            }
            _ => x == y,
        })
    }
}

/// `a == b` (`op` 0) o `a != b` (`op` 1) entre dos listas o dos estructuras del mismo tipo (`clase`). No las consume.
/// Las listas nunca son nulas (una variable sin valor apunta a la lista vacía compartida); las estructuras ya se comprobaron.
#[unsafe(no_mangle)]
pub extern "C" fn rau_valores_iguales(ctx: PCtx, a: u64, b: u64, clase: i64, op: i64) -> i64 {
    match valores_iguales(clase, a, b, 0) {
        Some(igual) => (igual == (op == 0)) as i64,
        None => {
            unsafe { (*ctx).fallar("la comparación es demasiado profunda: ¿hay datos que se contienen a sí mismos?".into()) };
            0
        }
    }
}

/// `a + b` entre listas: una lista nueva con los elementos de las dos, con referencias propias a lo que contienen.
/// No consume las listas. La clase llega del código generado porque la lista vacía compartida no conoce la suya.
#[unsafe(no_mangle)]
pub extern "C" fn rau_listas_concatenar(a: *mut Lista, b: *mut Lista, clase: i64) -> *mut Lista {
    // SAFETY: como en `rau_listas_iguales`, el código generado solo pasa listas vivas.
    let (a, b) = unsafe { (&*a, &*b) };
    let l = rau_lista_nueva(clase, (a.len + b.len) as i64);
    for &x in a.elementos().iter().chain(b.elementos().iter()) {
        retener_ranura(clase, x);
        unsafe { (*l).push(x) };
    }
    l
}

/// `a += b` entre listas: añade a `a` los elementos de `b`, con referencias propias. No consume ninguna de las dos.
/// `a` y `b` pueden ser la misma lista (`a += a` la duplica). Como `agregar`, falla con la lista vacía compartida.
#[unsafe(no_mangle)]
pub extern "C" fn rau_lista_extender(ctx: PCtx, a: *mut Lista, b: *mut Lista, clase: i64) {
    unsafe {
        if (*a).rc >= RC_INMORTAL {
            (*ctx).fallar("la lista no se ha creado todavía: asígnale un valor antes de usarla".into());
            return;
        }
        // Se copia lo de `b` antes de ampliar `a`: si son la misma lista, ampliarla movería sus datos.
        let nuevos = (*b).elementos().to_vec();
        for x in nuevos {
            retener_ranura(clase, x);
            (*a).push(x);
        }
    }
}

/// Contexto compartido con el código generado. Los dos primeros campos se leen
/// y escriben directamente desde el código máquina (desplazamientos 0, 8, 16 y 24).
#[repr(C)]
pub struct Ctx<'a> {
    pub error: u64,
    pub profundidad: u64,
    /// Dónde ocurrió el error, empaquetado con `Pos::empaquetar` (0 = no se sabe).
    pub pos: u64,
    /// Lista vacía compartida (un `*mut Lista`) para las variables de lista sin valor.
    pub vacia: u64,
    pub mensaje: String,
    linea: String,
    salida: &'a mut dyn Write,
    entrada: &'a mut dyn BufRead,
}

pub const ERROR_CON_MENSAJE: u64 = 5;
/// `salir(código)` deja en `Ctx::error` 256 + código (0 a 255): no es un error, es el programa pidiendo terminar.
pub const SALIR: u64 = 256;

/// Errores que el código generado detecta él mismo y deja en `Ctx::error` (los demás llegan con su mensaje).
#[derive(Clone, Copy)]
#[repr(u64)]
pub enum Fallo {
    Desbordamiento = 1,
    DivisionCero = 2,
    Recursion = 3,
    Conversion = 4,
}

/// El mensaje del error que quedó en `ctx` (el código de `Fallo` o `ERROR_CON_MENSAJE`).
pub fn mensaje(ctx: &Ctx) -> String {
    match ctx.error {
        1 => "desbordamiento: el resultado no cabe en un entero de 64 bits".into(),
        2 => "división entre cero".into(),
        3 => format!("demasiada recursión: más de {} llamadas anidadas", crate::LIMITE_RECURSION),
        4 => "no se puede convertir el decimal a entero".into(),
        ERROR_CON_MENSAJE => ctx.mensaje.clone(),
        c if c >= SALIR => format!("el programa terminó con salir({})", c - SALIR),
        c => format!("error interno ({c})"),
    }
}

impl<'a> Ctx<'a> {
    pub fn nuevo(salida: &'a mut dyn Write, entrada: &'a mut dyn BufRead) -> Self {
        let vacia = Box::into_raw(Box::new(Lista::nueva(ELEM_ENTERO, 0, RC_INMORTAL))) as u64;
        Ctx { error: 0, profundidad: 0, pos: 0, vacia, mensaje: String::new(), linea: String::new(), salida, entrada }
    }

    pub(crate) fn fallar(&mut self, mensaje: String) {
        self.error = ERROR_CON_MENSAJE;
        self.mensaje = mensaje;
    }
}

impl Drop for Ctx<'_> {
    fn drop(&mut self) {
        // SAFETY: `vacia` se creó en `nuevo` y solo se libera aquí.
        drop(unsafe { Box::from_raw(self.vacia as *mut Lista) });
    }
}

pub type PCtx = *mut Ctx<'static>;

// ---------- Recolector de ciclos ----------
//
// El conteo de referencias no libera los datos que se apuntan en círculo. Solo pueden estar en un círculo las listas
// y los diccionarios que guardan listas, objetos o diccionarios, y los objetos con algún campo así: esos (los
// «rastreados») se apuntan en un registro al nacer y se borran de él al morir. Recoger es lo que hace CPython: a la
// cuenta de cada rastreado se le restan las referencias que le llegan desde otros rastreados; los que se quedan con
// algo tienen quien los use desde fuera (una variable, una global, un dato sin rastrear) y, con todo lo que se
// alcanza desde ellos, siguen vivos. El resto solo se sostiene a sí mismo: se vacía y se libera.
//
// No hace falta mirar la pila ni las variables: una referencia que no sale de un rastreado es, por definición, de
// fuera. Las variables prestadas (sin contar) tampoco estorban: el compilador solo presta lo que otra referencia
// contada mantiene vivo.

/// El `gc` de una lista o un diccionario que no está en el registro.
const SIN_RASTREO: u32 = u32::MAX;
/// Con menos rastreados nuevos que estos desde la última vez no se recoge solo.
const UMBRAL_MINIMO: usize = 10_000;
const ESPERA_MAXIMA: usize = 8;

/// Para las pruebas: la variable de entorno `RAU_UMBRAL_CICLOS` cambia el mínimo (con 1 se recoge a cada objeto).
fn umbral_minimo() -> usize {
    #[cfg(not(target_arch = "wasm32"))]
    {
        static MINIMO: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        *MINIMO.get_or_init(|| std::env::var("RAU_UMBRAL_CICLOS").ok().and_then(|v| v.parse().ok()).unwrap_or(UMBRAL_MINIMO))
    }
    #[cfg(target_arch = "wasm32")]
    UMBRAL_MINIMO
}

#[derive(Clone, Copy)]
enum Rastreado {
    Lista(*mut Lista),
    Dic(*mut Dic),
    Objeto(*mut Objeto),
}

struct Registro {
    /// Cada rastreado vivo y, mientras se recoge, la cuenta que le queda.
    objetos: Vec<(Rastreado, usize)>,
    /// Rastreados creados desde la última recogida, y cuántos quedaron vivos en ella.
    nuevos: usize,
    umbral: usize,
    /// Por cuánto se multiplica la espera: se dobla (hasta `ESPERA_MAXIMA`) cada vez que una recogida no encuentra
    /// nada, y vuelve a 1 cuando encuentra algo. Un programa que no hace ciclos casi no gasta tiempo en buscarlos.
    espera: usize,
}

thread_local! {
    static REGISTRO: RefCell<Registro> = const { RefCell::new(Registro { objetos: Vec::new(), nuevos: 0, umbral: 0, espera: 1 }) };
    /// Dentro de un `paralelo para` (o recogiendo ya) no se recoge solo.
    static SIN_RECOGER: Cell<bool> = const { Cell::new(false) };
}

/// Si una ranura de la clase `clase` puede llevar a un ciclo.
#[inline]
fn guarda_referencias(clase: i64) -> bool {
    matches!(clase, ELEM_LISTA | ELEM_ESTRUCTURA | ELEM_DICCIONARIO)
}

/// Apunta un rastreado recién creado y devuelve su sitio.
fn rastrear(r: Rastreado) -> u32 {
    REGISTRO.with(|reg| {
        let mut reg = reg.borrow_mut();
        reg.objetos.push((r, 0));
        reg.nuevos += 1;
        (reg.objetos.len() - 1) as u32
    })
}

/// Dónde guarda un rastreado su sitio en el registro.
unsafe fn sitio_de(r: Rastreado) -> *mut u32 {
    unsafe {
        match r {
            Rastreado::Lista(l) => &raw mut (*l).gc,
            Rastreado::Dic(d) => &raw mut (*d).gc,
            Rastreado::Objeto(o) => (o as *mut u8).sub(PREFIJO) as *mut u32,
        }
    }
}

/// Borra del registro al que está en `sitio` (si es uno): el último pasa a ocupar su lugar.
#[inline]
fn olvidar(sitio: u32) {
    if sitio == SIN_RASTREO {
        return;
    }
    REGISTRO.with(|reg| {
        let mut reg = reg.borrow_mut();
        reg.objetos.swap_remove(sitio as usize);
        if let Some(&(movido, _)) = reg.objetos.get(sitio as usize) {
            // SAFETY: lo que hay en el registro está vivo.
            unsafe { *sitio_de(movido) = sitio };
        }
    })
}

/// El sitio en el registro de lo que guarda una ranura de la clase `clase`, si está rastreado.
unsafe fn sitio_de_ranura(clase: i64, x: u64) -> Option<usize> {
    unsafe {
        let sitio = match clase {
            ELEM_LISTA if x != 0 => (*(x as *mut Lista)).gc,
            ELEM_DICCIONARIO if x != 0 => (*(x as *mut Dic)).gc,
            ELEM_ESTRUCTURA if x != 0 && (*(*(x as *mut Objeto)).desc).rastreado() => *sitio_de(Rastreado::Objeto(x as *mut Objeto)),
            _ => SIN_RASTREO,
        };
        (sitio != SIN_RASTREO).then_some(sitio as usize)
    }
}

/// Llama a `f` con el sitio de cada rastreado al que `r` guarda una referencia.
unsafe fn cada_hijo(r: Rastreado, mut f: impl FnMut(usize)) {
    unsafe {
        match r {
            Rastreado::Lista(l) => {
                for &x in (*l).elementos().iter() {
                    sitio_de_ranura((*l).elem, x).map(&mut f);
                }
            }
            Rastreado::Dic(d) => {
                for (_, v) in (*d).vivas() {
                    sitio_de_ranura((*d).clase_valor, v).map(&mut f);
                }
            }
            Rastreado::Objeto(o) => {
                for ((_, clase), &x) in (*(*o).desc).campos.iter().zip(campos_de(o)) {
                    sitio_de_ranura(*clase, x).map(&mut f);
                }
            }
        }
    }
}

unsafe fn cuenta_de(r: Rastreado) -> *mut usize {
    match r {
        Rastreado::Lista(l) => l as *mut usize,
        Rastreado::Dic(d) => d as *mut usize,
        Rastreado::Objeto(o) => o as *mut usize,
    }
}

/// Libera los datos que solo se sostienen entre sí. Devuelve cuántos objetos (de cualquier clase) se liberaron.
pub fn recoger_ciclos() -> i64 {
    let basura: Vec<Rastreado> = REGISTRO.with(|reg| {
        let mut reg = reg.borrow_mut();
        reg.nuevos = 0;
        let n = reg.objetos.len();
        for i in 0..n {
            // SAFETY: lo que hay en el registro está vivo, y la cuenta es lo primero de los tres.
            reg.objetos[i].1 = unsafe { *cuenta_de(reg.objetos[i].0) };
        }
        // Fuera las referencias que vienen de otros rastreados.
        let mut coherente = true;
        for i in 0..n {
            let r = reg.objetos[i].0;
            unsafe {
                cada_hijo(r, |h| {
                    if reg.objetos[h].1 == 0 {
                        coherente = false;
                    } else {
                        reg.objetos[h].1 -= 1;
                    }
                })
            };
        }
        if !coherente {
            // Más referencias guardadas que contadas: algo está a medias. No se toca nada.
            return Vec::new();
        }
        // Los que aún tienen cuenta, y todo lo que se alcanza desde ellos, se quedan.
        const VIVO: usize = usize::MAX;
        let mut pendientes: Vec<usize> = (0..n).filter(|&i| reg.objetos[i].1 > 0).collect();
        for &i in &pendientes {
            reg.objetos[i].1 = VIVO;
        }
        while let Some(i) = pendientes.pop() {
            let r = reg.objetos[i].0;
            unsafe {
                cada_hijo(r, |h| {
                    if reg.objetos[h].1 != VIVO {
                        reg.objetos[h].1 = VIVO;
                        pendientes.push(h);
                    }
                })
            };
        }
        let basura: Vec<Rastreado> = reg.objetos.iter().filter(|(_, c)| *c != VIVO).map(|(r, _)| *r).collect();
        reg.umbral = n - basura.len();
        reg.espera = if basura.is_empty() { (reg.espera * 2).min(ESPERA_MAXIMA) } else { 1 };
        basura
    });
    if basura.is_empty() {
        return 0;
    }
    let antes = VIVOS.with(|v| v.get());
    let recogiendo = SIN_RECOGER.replace(true);
    // SAFETY: todos están vivos; se sujetan con una referencia más para que ninguno se libere mientras se vacían.
    unsafe {
        for &r in &basura {
            *cuenta_de(r) += 1;
        }
        for &r in &basura {
            match r {
                Rastreado::Lista(l) => {
                    let elementos = (*l).elementos().into_owned();
                    (*l).len = 0;
                    for x in elementos {
                        soltar_ranura((*l).elem, x);
                    }
                }
                Rastreado::Dic(d) => (*d).vaciar(),
                Rastreado::Objeto(o) => {
                    let desc = &*(*o).desc;
                    let campos = (o as *mut u8).add(OFF_CAMPOS as usize) as *mut u64;
                    for (i, (_, clase)) in desc.campos.iter().enumerate() {
                        if matches!(*clase, ELEM_TEXTO | ELEM_LISTA | ELEM_ESTRUCTURA | ELEM_DICCIONARIO) {
                            let x = campos.add(i).replace(0);
                            if x != 0 {
                                soltar_ranura(*clase, x);
                            }
                        }
                    }
                }
            }
        }
        for &r in &basura {
            match r {
                Rastreado::Lista(l) => rau_lista_soltar(l),
                Rastreado::Dic(d) => rau_dic_soltar(d),
                Rastreado::Objeto(o) => {
                    // Sus campos ya están sueltos (y a cero): solo queda el bloque.
                    (*o).rc -= 1;
                    if (*o).rc == 0 {
                        liberar_objeto(o);
                    }
                }
            }
        }
    }
    SIN_RECOGER.set(recogiendo);
    antes - VIVOS.with(|v| v.get())
}

/// Al acabar un programa: si terminó bien, libera lo que solo se sostiene en círculo. Después el registro queda
/// vacío, porque lo que siga vivo (las fugas de un programa que falló) ya no se puede recorrer: sus descriptores
/// desaparecen con el programa.
pub fn terminar_ciclos(bien: bool) {
    if bien && !SIN_RECOGER.get() {
        recoger_ciclos();
    }
    REGISTRO.with(|reg| {
        let mut reg = reg.borrow_mut();
        for &(r, _) in &reg.objetos {
            // SAFETY: lo que hay en el registro está vivo.
            unsafe { *sitio_de(r) = SIN_RASTREO };
        }
        reg.objetos.clear();
        (reg.nuevos, reg.umbral, reg.espera) = (0, 0, 1);
    })
}

/// Recoge si desde la última vez se han creado bastantes rastreados (tantos como quedaron vivos entonces, y al
/// menos `UMBRAL_MINIMO`): así el trabajo de recoger crece como mucho al ritmo del de crear.
#[inline]
fn recoger_si_toca() {
    let toca = REGISTRO.with(|reg| {
        let reg = reg.borrow();
        reg.nuevos >= reg.umbral.max(umbral_minimo()) * reg.espera
    });
    if toca && !SIN_RECOGER.get() {
        recoger_ciclos();
    }
}

/// `liberar_ciclos()`
#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_liberar_ciclos(_ctx: PCtx) -> i64 {
    if SIN_RECOGER.get() { 0 } else { recoger_ciclos() }
}

// ---------- Bucles paralelos ----------

/// El cuerpo compilado de un `paralelo para`: `(ctx, profundidad, desde, hasta, variables)` ejecuta en orden las
/// vueltas `[desde, hasta)` y deja en `ctx` el error de la primera que falle.
#[cfg(not(target_arch = "wasm32"))]
pub type CuerpoParalelo = unsafe extern "C" fn(PCtx, u64, i64, i64, *const u64) -> u64;

/// Hilos para los bucles paralelos: los núcleos disponibles, o lo que diga la variable de entorno `RAU_HILOS`.
#[cfg(not(target_arch = "wasm32"))]
fn hilos_disponibles() -> usize {
    static HILOS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *HILOS.get_or_init(|| {
        let pedidos = std::env::var("RAU_HILOS").ok().and_then(|v| v.parse().ok()).filter(|n| *n > 0);
        pedidos.unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()))
    })
}

/// Reparte las vueltas `[desde, hasta)` de un `paralelo para` entre los hilos, por tramos que se van cogiendo según
/// quedan libres (así no importa que unas vueltas cuesten más que otras). El comprobador garantiza que las vueltas
/// no dependen unas de otras, así que el resultado es el mismo que en orden. `en_orden` distinto de cero obliga a
/// hacerlas en un solo hilo. Si alguna falla, queda en `ctx` el error de la primera, igual que en orden.
// shortcut: se crean hilos nuevos en cada bucle (decenas de microsegundos); un grupo fijo de hilos si aparecen
// bucles paralelos cortos que se repiten muchas veces por segundo.
#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub extern "C" fn rau_paralelo(ctx: PCtx, cuerpo: CuerpoParalelo, prof: u64, variables: *const u64, desde: i64, hasta: i64, en_orden: u64) {
    use std::sync::atomic::{AtomicI64, Ordering};
    let vueltas = hasta.saturating_sub(desde).max(0);
    let hilos = hilos_disponibles().min(vueltas as usize);
    if en_orden != 0 || hilos < 2 {
        // SAFETY: el código generado da un cuerpo con esta firma y unas variables que viven durante la llamada.
        unsafe { cuerpo(ctx, prof, desde, hasta, variables) };
        return;
    }
    let tramo = (vueltas / (hilos as i64 * 8)).max(1);
    let tramos = vueltas / tramo + (vueltas % tramo != 0) as i64;
    let siguiente = AtomicI64::new(0);
    // El fallo del tramo más bajo que haya fallado: (tramo, error, posición, mensaje).
    let fallo: std::sync::Mutex<Option<(i64, u64, u64, String)>> = std::sync::Mutex::new(None);
    struct Prestadas(*const u64);
    // SAFETY: los hilos solo leen las variables, y terminan antes de que esta función vuelva.
    unsafe impl Sync for Prestadas {}
    let prestadas = Prestadas(variables);
    let trabajar = || {
        let prestadas = &prestadas;
        // Mientras dura el bucle no se recogen ciclos: los datos de fuera se comparten entre hilos.
        let antes = SIN_RECOGER.replace(true);
        // Cada hilo tiene su contexto: ahí deja su error. El cuerpo no imprime ni lee la entrada.
        let (mut nada, mut vacia) = (std::io::sink(), std::io::empty());
        let mut propio = Ctx::nuevo(&mut nada, &mut vacia);
        loop {
            let k = siguiente.fetch_add(1, Ordering::Relaxed);
            // Los tramos posteriores a uno que falló ya no hacen falta; los anteriores sí, por si fallan antes.
            if k >= tramos || fallo.lock().unwrap().as_ref().is_some_and(|f| f.0 < k) {
                break;
            }
            let a = desde + k * tramo;
            // SAFETY: como arriba; `propio` vive durante la llamada.
            unsafe { cuerpo(&mut propio as *mut Ctx<'_> as PCtx, prof, a, a.saturating_add(tramo).min(hasta), prestadas.0) };
            if propio.error != 0 {
                let mut f = fallo.lock().unwrap();
                if f.as_ref().is_none_or(|x| k < x.0) {
                    *f = Some((k, propio.error, propio.pos, std::mem::take(&mut propio.mensaje)));
                }
                break;
            }
        }
        SIN_RECOGER.set(antes);
    };
    std::thread::scope(|s| {
        for _ in 1..hilos {
            // Con pila de sobra para el límite de recursión de Rau. Si el sistema no da más hilos, se sigue con los que haya.
            if std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, trabajar).is_err() {
                break;
            }
        }
        trabajar();
    });
    if let Some((_, error, pos, mensaje)) = fallo.into_inner().unwrap() {
        // SAFETY: `ctx` es el contexto vivo del programa.
        unsafe { ((*ctx).error, (*ctx).pos, (*ctx).mensaje) = (error, pos, mensaje) };
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_texto_a_entero(ctx: PCtx, p: *mut Texto) -> i64 {
    let s = unsafe { leer(p) };
    let r = match s.trim().parse() {
        Ok(n) => n,
        Err(_) => {
            unsafe { (*ctx).fallar(format!("no se puede convertir el texto \"{s}\" a entero")) };
            0
        }
    };
    rau_soltar(p);
    r
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_texto_a_decimal(ctx: PCtx, p: *mut Texto) -> f64 {
    let s = unsafe { leer(p) };
    #[cfg(all(target_arch = "wasm32", feature = "ligero"))]
    let leido = crate::wasm::ligero::texto_a_decimal(s.trim());
    #[cfg(not(all(target_arch = "wasm32", feature = "ligero")))]
    let leido = s.trim().parse::<f64>();
    let r = match leido {
        Ok(x) => x,
        Err(_) => {
            let coma = if s.contains(',') { "; los decimales se escriben con punto, no con coma" } else { "" };
            unsafe { (*ctx).fallar(format!("no se puede convertir el texto \"{s}\" a decimal{coma}")) };
            0.0
        }
    };
    rau_soltar(p);
    r
}

/// Pasa el resultado de una función de la biblioteca al código generado: si falla, deja el error en el contexto.
fn o_fallar<T: Default>(ctx: PCtx, r: Result<T, String>) -> T {
    r.unwrap_or_else(|mensaje| {
        unsafe { (*ctx).fallar(mensaje) };
        T::default()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_abs_entero(ctx: PCtx, n: i64) -> i64 { o_fallar(ctx, biblioteca::abs_entero(n)) }
#[unsafe(no_mangle)]
pub extern "C" fn rau_raiz(ctx: PCtx, x: f64) -> f64 { o_fallar(ctx, biblioteca::raiz(x)) }
#[unsafe(no_mangle)]
pub extern "C" fn rau_pot_entero(ctx: PCtx, a: i64, b: i64) -> i64 { o_fallar(ctx, biblioteca::potencia_entero(a, b)) }
#[unsafe(no_mangle)]
pub extern "C" fn rau_pot_decimal(ctx: PCtx, a: f64, b: f64) -> f64 { o_fallar(ctx, biblioteca::potencia_decimal(a, b)) }
#[unsafe(no_mangle)]
pub extern "C" fn rau_piso(ctx: PCtx, x: f64) -> i64 { o_fallar(ctx, biblioteca::piso(x)) }
#[unsafe(no_mangle)]
pub extern "C" fn rau_techo(ctx: PCtx, x: f64) -> i64 { o_fallar(ctx, biblioteca::techo(x)) }
#[unsafe(no_mangle)]
pub extern "C" fn rau_redondear(ctx: PCtx, x: f64) -> i64 { o_fallar(ctx, biblioteca::redondear(x)) }
// La trigonometría no falla: sin contexto.
#[unsafe(no_mangle)]
pub extern "C" fn rau_sen(x: f64) -> f64 { biblioteca::sen(x) }
#[unsafe(no_mangle)]
pub extern "C" fn rau_cos(x: f64) -> f64 { biblioteca::cos(x) }
#[unsafe(no_mangle)]
pub extern "C" fn rau_tan(x: f64) -> f64 { biblioteca::tan(x) }
#[unsafe(no_mangle)]
pub extern "C" fn rau_asen(x: f64) -> f64 { biblioteca::asen(x) }
#[unsafe(no_mangle)]
pub extern "C" fn rau_acos(x: f64) -> f64 { biblioteca::acos(x) }
#[unsafe(no_mangle)]
pub extern "C" fn rau_atan(x: f64) -> f64 { biblioteca::atan(x) }
#[unsafe(no_mangle)]
pub extern "C" fn rau_atan2(y: f64, x: f64) -> f64 { biblioteca::atan2(y, x) }

// ---------- Archivos, textos y listas de la biblioteca ----------
// Los textos que reciben se consumen; las listas se prestan. Todas llevan el contexto primero.

/// Texto de Rust a texto de Rau.
fn texto_de(s: String) -> *mut Texto {
    nuevo(s)
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_leer_archivo(ctx: PCtx, ruta: *mut Texto) -> *mut Texto {
    let r = biblioteca::leer_archivo(unsafe { leer(ruta) });
    rau_soltar(ruta);
    texto_de(o_fallar(ctx, r))
}

// ---------- Bytes ----------

/// Una lista de enteros con los bytes dados.
fn lista_de_bytes(bytes: &[u8]) -> *mut Lista {
    let l = rau_lista_nueva(ELEM_ENTERO, bytes.len() as i64);
    // SAFETY: la lista es nueva, con sitio para todos; solo se rellena.
    unsafe {
        for (i, b) in bytes.iter().enumerate() {
            (*l).datos.add(i).write(*b as u64);
        }
        (*l).len = bytes.len();
    }
    l
}

/// Los bytes que guarda una lista de enteros, o el primer valor que no cabe en un byte.
fn bytes_de_lista(elementos: &[u64]) -> Result<Vec<u8>, String> {
    elementos.iter().map(|&x| u8::try_from(x as i64).map_err(|_| format!("{} no es un byte: debe estar entre 0 y 255", x as i64))).collect()
}

/// `bytes(t)`: los bytes de un texto (UTF-8), uno por elemento.
#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_bytes(_ctx: PCtx, t: *mut Texto) -> *mut Lista {
    let l = lista_de_bytes(unsafe { leer(t) }.as_bytes());
    rau_soltar(t);
    l
}

/// `texto_de_bytes(lista, desde, hasta)`: el texto que forman los bytes `[desde, hasta)` de la lista.
#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_texto_de_bytes(ctx: PCtx, l: *mut Lista, desde: i64, hasta: i64) -> *mut Texto {
    let elementos = unsafe { &*l }.elementos();
    let r = if desde < 0 || desde > hasta || hasta > elementos.len() as i64 {
        Err(format!("el tramo de {desde} a {hasta} no está dentro de la lista, que tiene {}", cuantos_elementos(elementos.len() as i64)))
    } else {
        bytes_de_lista(&elementos[desde as usize..hasta as usize])
            .and_then(|b| String::from_utf8(b).map_err(|_| "esos bytes no forman un texto (no son UTF-8 válido)".to_string()))
    };
    texto_de(o_fallar(ctx, r))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_leer_bytes(ctx: PCtx, ruta: *mut Texto) -> *mut Lista {
    let r = biblioteca::leer_bytes(unsafe { leer(ruta) });
    rau_soltar(ruta);
    lista_de_bytes(&o_fallar(ctx, r))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_leer_entrada(ctx: PCtx, n: i64) -> *mut Lista {
    let r = biblioteca::leer_entrada(n, unsafe { &mut *(*ctx).entrada });
    lista_de_bytes(&o_fallar(ctx, r))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_escribir_bytes(ctx: PCtx, ruta: *mut Texto, l: *mut Lista) -> u64 {
    let r = bytes_de_lista(&unsafe { &*l }.elementos()).and_then(|b| biblioteca::escribir_bytes(unsafe { leer(ruta) }, &b));
    rau_soltar(ruta);
    o_fallar(ctx, r.map(|()| 0))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_es_letra(_ctx: PCtx, codigo: i64) -> u64 {
    biblioteca::es_letra(codigo) as u64
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_es_alfanumerico(_ctx: PCtx, codigo: i64) -> u64 {
    biblioteca::es_alfanumerico(codigo) as u64
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_escribir_archivo(ctx: PCtx, ruta: *mut Texto, contenido: *mut Texto) -> u64 {
    let r = biblioteca::escribir_archivo(unsafe { leer(ruta) }, unsafe { leer(contenido) });
    rau_soltar(ruta);
    rau_soltar(contenido);
    o_fallar(ctx, r.map(|()| 0))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_agregar_archivo(ctx: PCtx, ruta: *mut Texto, contenido: *mut Texto) -> u64 {
    let r = biblioteca::agregar_archivo(unsafe { leer(ruta) }, unsafe { leer(contenido) });
    rau_soltar(ruta);
    rau_soltar(contenido);
    o_fallar(ctx, r.map(|()| 0))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_tcp_escuchar(ctx: PCtx, puerto: i64) -> i64 {
    o_fallar(ctx, biblioteca::tcp_escuchar(puerto))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_tcp_puerto(ctx: PCtx, h: i64) -> i64 {
    o_fallar(ctx, biblioteca::tcp_puerto(h))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_tcp_aceptar(ctx: PCtx, h: i64) -> i64 {
    let r = biblioteca::tcp_aceptar(h, unsafe { &mut *(*ctx).salida });
    o_fallar(ctx, r)
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_tcp_esperar(ctx: PCtx, h: i64, milisegundos: i64) -> i64 {
    let r = biblioteca::tcp_esperar(h, milisegundos, unsafe { &mut *(*ctx).salida });
    o_fallar(ctx, r)
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_tcp_leer(ctx: PCtx, h: i64) -> *mut Texto {
    texto_de(o_fallar(ctx, biblioteca::tcp_leer(h)))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_tcp_enviar(ctx: PCtx, h: i64, texto: *mut Texto) -> u64 {
    let r = biblioteca::tcp_enviar(h, unsafe { leer(texto) });
    rau_soltar(texto);
    o_fallar(ctx, r.map(|()| 0))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_tcp_enviar_archivo(ctx: PCtx, h: i64, ruta: *mut Texto) -> u64 {
    let r = biblioteca::tcp_enviar_archivo(h, unsafe { leer(ruta) });
    rau_soltar(ruta);
    o_fallar(ctx, r.map(|()| 0))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_modificado_archivo(ctx: PCtx, ruta: *mut Texto) -> i64 {
    let r = biblioteca::modificado_archivo(unsafe { leer(ruta) });
    rau_soltar(ruta);
    o_fallar(ctx, r)
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_http_pedir(_ctx: PCtx, metodo: *mut Texto, url: *mut Texto, cuerpo: *mut Texto, cabeceras: *mut Texto) -> *mut Texto {
    let r = biblioteca::http_pedir(unsafe { leer(metodo) }, unsafe { leer(url) }, unsafe { leer(cuerpo) }, unsafe { leer(cabeceras) });
    for t in [metodo, url, cuerpo, cabeceras] {
        rau_soltar(t);
    }
    texto_de(r)
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_http_obtener(_ctx: PCtx, url: *mut Texto) -> *mut Texto {
    let r = biblioteca::http_obtener(unsafe { leer(url) });
    rau_soltar(url);
    texto_de(r)
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_crear_fecha(ctx: PCtx, a: i64, m: i64, d: i64, h: i64, mi: i64, s: i64) -> i64 {
    o_fallar(ctx, biblioteca::crear_fecha(a, m, d, h, mi, s))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_formatear_fecha(ctx: PCtx, segundos: i64, formato: *mut Texto) -> *mut Texto {
    let r = biblioteca::formatear_fecha(segundos, unsafe { leer(formato) });
    rau_soltar(formato);
    texto_de(o_fallar(ctx, r))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_formatear_fecha_en(ctx: PCtx, segundos: i64, formato: *mut Texto, desfase: i64) -> *mut Texto {
    let r = biblioteca::formatear_fecha_en(segundos, unsafe { leer(formato) }, desfase);
    rau_soltar(formato);
    texto_de(o_fallar(ctx, r))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_tcp_enviar_archivo_gzip(ctx: PCtx, h: i64, ruta: *mut Texto) -> u64 {
    let r = biblioteca::tcp_enviar_archivo_gzip(h, unsafe { leer(ruta) });
    rau_soltar(ruta);
    o_fallar(ctx, r.map(|()| 0))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_tamano_archivo(ctx: PCtx, ruta: *mut Texto) -> i64 {
    let r = biblioteca::tamano_archivo(unsafe { leer(ruta) });
    rau_soltar(ruta);
    o_fallar(ctx, r)
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_tcp_cerrar(ctx: PCtx, h: i64) -> u64 {
    o_fallar(ctx, biblioteca::tcp_cerrar(h).map(|()| 0))
}

/// `salir(código)`: en un ejecutable, termina el proceso; en WebAssembly deja en `ctx` el "error" 256 + código,
/// que para el programa como cualquier error, y el anfitrión sale con ese código sin escribir nada.
#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_salir(ctx: PCtx, codigo: i64) -> u64 {
    let c = unsafe { &mut *ctx };
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = c.salida.flush();
        biblioteca::salir(codigo)
    }
    #[cfg(target_arch = "wasm32")]
    {
        c.error = SALIR + (codigo & 255) as u64;
        0
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_imprimir_error(ctx: PCtx, mensaje: *mut Texto) -> u64 {
    biblioteca::imprimir_error(unsafe { leer(mensaje) }, unsafe { &mut *(*ctx).salida });
    rau_soltar(mensaje);
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_crear_carpeta(ctx: PCtx, ruta: *mut Texto) -> u64 {
    let r = biblioteca::crear_carpeta(unsafe { leer(ruta) });
    rau_soltar(ruta);
    o_fallar(ctx, r.map(|()| 0))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_borrar_archivo(ctx: PCtx, ruta: *mut Texto) -> u64 {
    let r = biblioteca::borrar_archivo(unsafe { leer(ruta) });
    rau_soltar(ruta);
    o_fallar(ctx, r.map(|()| 0))
}

/// `ejecutar_programa(programa, argumentos)`: lo ejecuta, espera a que termine y devuelve su código de salida.
#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_ejecutar_programa(ctx: PCtx, programa: *mut Texto, l: *mut Lista) -> i64 {
    let argumentos: Vec<&str> = unsafe { &*l }.elementos().iter().map(|&p| unsafe { leer(p as *mut Texto) }).collect();
    // Lo que el programa lleva escrito sale antes que lo del otro.
    #[cfg(not(target_arch = "wasm32"))]
    let _ = unsafe { &mut *ctx }.salida.flush();
    let r = biblioteca::ejecutar_programa(unsafe { leer(programa) }, &argumentos);
    rau_soltar(programa);
    o_fallar(ctx, r)
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_argumentos(_ctx: PCtx) -> *mut Lista {
    let argumentos = biblioteca::argumentos();
    let lista = rau_lista_nueva(ELEM_TEXTO, argumentos.len() as i64);
    argumentos.into_iter().for_each(|a| rau_lista_push(lista, nuevo(a) as u64));
    lista
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_entorno(_ctx: PCtx, nombre: *mut Texto) -> *mut Texto {
    let r = biblioteca::entorno(unsafe { leer(nombre) });
    rau_soltar(nombre);
    texto_de(r)
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_aleatorio(_ctx: PCtx) -> u64 {
    biblioteca::aleatorio().to_bits()
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_aleatorio_entre(ctx: PCtx, a: i64, b: i64) -> i64 {
    o_fallar(ctx, biblioteca::aleatorio_entre(a, b))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_semilla(_ctx: PCtx, n: i64) -> u64 {
    biblioteca::semilla(n);
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_ahora(_ctx: PCtx) -> u64 {
    biblioteca::ahora().to_bits()
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_esperar(ctx: PCtx, segundos: u64) -> u64 {
    o_fallar(ctx, biblioteca::esperar(f64::from_bits(segundos)).map(|()| 0))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_existe_archivo(_ctx: PCtx, ruta: *mut Texto) -> u64 {
    let r = biblioteca::existe_archivo(unsafe { leer(ruta) });
    rau_soltar(ruta);
    r as u64
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_largo_texto(_ctx: PCtx, t: *mut Texto) -> i64 {
    let r = biblioteca::largo_texto(unsafe { leer(t) });
    rau_soltar(t);
    r
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_mayusculas(_ctx: PCtx, t: *mut Texto) -> *mut Texto {
    let r = biblioteca::mayusculas(unsafe { leer(t) });
    rau_soltar(t);
    texto_de(r)
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_minusculas(_ctx: PCtx, t: *mut Texto) -> *mut Texto {
    let r = biblioteca::minusculas(unsafe { leer(t) });
    rau_soltar(t);
    texto_de(r)
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_recortar(_ctx: PCtx, t: *mut Texto) -> *mut Texto {
    let r = biblioteca::recortar(unsafe { leer(t) }).to_string();
    rau_soltar(t);
    texto_de(r)
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_contiene_texto(_ctx: PCtx, t: *mut Texto, sub: *mut Texto) -> u64 {
    let r = unsafe { leer(t) }.contains(unsafe { leer(sub) });
    rau_soltar(t);
    rau_soltar(sub);
    r as u64
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_empieza_con(_ctx: PCtx, t: *mut Texto, sub: *mut Texto) -> u64 {
    let r = unsafe { leer(t) }.starts_with(unsafe { leer(sub) });
    rau_soltar(t);
    rau_soltar(sub);
    r as u64
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_termina_con(_ctx: PCtx, t: *mut Texto, sub: *mut Texto) -> u64 {
    let r = unsafe { leer(t) }.ends_with(unsafe { leer(sub) });
    rau_soltar(t);
    rau_soltar(sub);
    r as u64
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_posicion(_ctx: PCtx, t: *mut Texto, sub: *mut Texto) -> i64 {
    let r = biblioteca::posicion(unsafe { leer(t) }, unsafe { leer(sub) });
    rau_soltar(t);
    rau_soltar(sub);
    r
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_repetir(_ctx: PCtx, t: *mut Texto, veces: i64) -> *mut Texto {
    let r = nuevo(unsafe { leer(t) }.repeat(veces.max(0) as usize));
    rau_soltar(t);
    r
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_subtexto(_ctx: PCtx, t: *mut Texto, desde: i64, hasta: i64) -> *mut Texto {
    let r = nuevo(biblioteca::subtexto(unsafe { leer(t) }, desde, hasta));
    rau_soltar(t);
    r
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_reemplazar(_ctx: PCtx, t: *mut Texto, viejo: *mut Texto, nuevo: *mut Texto) -> *mut Texto {
    let r = biblioteca::reemplazar(unsafe { leer(t) }, unsafe { leer(viejo) }, unsafe { leer(nuevo) });
    rau_soltar(t);
    rau_soltar(viejo);
    rau_soltar(nuevo);
    texto_de(r)
}

/// `letras(texto)`: una lista con cada letra (cada carácter Unicode) del texto.
#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_letras(_ctx: PCtx, t: *mut Texto) -> *mut Lista {
    let s = unsafe { leer(t) };
    let lista = rau_lista_nueva(ELEM_TEXTO, s.chars().count() as i64);
    s.chars().for_each(|c| rau_lista_push(lista, nuevo(c.to_string()) as u64));
    rau_soltar(t);
    lista
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_dividir(ctx: PCtx, t: *mut Texto, sep: *mut Texto) -> *mut Lista {
    let partes = biblioteca::dividir(unsafe { leer(t) }, unsafe { leer(sep) });
    let lista = rau_lista_nueva(ELEM_TEXTO, partes.as_ref().map_or(0, Vec::len) as i64);
    match partes {
        Ok(ps) => ps.into_iter().for_each(|p| rau_lista_push(lista, nuevo(p.to_string()) as u64)),
        Err(m) => unsafe { (*ctx).fallar(m) },
    }
    rau_soltar(t);
    rau_soltar(sep);
    lista
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_unir(_ctx: PCtx, l: *mut Lista, sep: *mut Texto) -> *mut Texto {
    let partes: Vec<&str> = unsafe { &*l }.elementos().iter().map(|&p| unsafe { leer(p as *mut Texto) }).collect();
    let r = partes.join(unsafe { leer(sep) });
    rau_soltar(sep);
    texto_de(r)
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_ordenar(_ctx: PCtx, l: *mut Lista) -> u64 {
    let l = unsafe { &mut *l };
    if l.rc >= RC_INMORTAL {
        return 0; // la lista vacía compartida no tiene nada que ordenar
    }
    // SAFETY: `datos` apunta a `len` ranuras iniciadas, y esta lista es la única que las usa ahora.
    if l.compacta() {
        unsafe { std::slice::from_raw_parts_mut(l.datos as *mut u8, l.len) }.sort_unstable();
        return 0;
    }
    let v = unsafe { std::slice::from_raw_parts_mut(l.datos, l.len) };
    match l.elem {
        ELEM_DECIMAL => v.sort_by(|a, b| f64::from_bits(*a).total_cmp(&f64::from_bits(*b))),
        ELEM_TEXTO => v.sort_by(|a, b| unsafe { leer(*a as *mut Texto).cmp(leer(*b as *mut Texto)) }),
        ELEM_BOOLEANO => v.sort_unstable(),
        _ => v.sort_by_key(|&x| x as i64),
    }
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_invertir(_ctx: PCtx, l: *mut Lista) -> u64 {
    let l = unsafe { &mut *l };
    if l.rc < RC_INMORTAL {
        // SAFETY: como en `ordenar`.
        if l.compacta() {
            unsafe { std::slice::from_raw_parts_mut(l.datos as *mut u8, l.len) }.reverse();
        } else {
            unsafe { std::slice::from_raw_parts_mut(l.datos, l.len) }.reverse();
        }
    }
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_contiene_lista(_ctx: PCtx, l: *mut Lista, x: u64) -> u64 {
    let l = unsafe { &*l };
    let hay = match l.elem {
        ELEM_TEXTO => {
            let buscado = unsafe { leer(x as *mut Texto) };
            let r = l.elementos().iter().any(|&p| unsafe { leer(p as *mut Texto) } == buscado);
            rau_soltar(x as *mut Texto);
            r
        }
        ELEM_DECIMAL => l.elementos().iter().any(|&p| f64::from_bits(p) == f64::from_bits(x)),
        _ => l.elementos().contains(&x),
    };
    hay as u64
}

/// `sacar(l)`: quita el último elemento y lo entrega (la referencia pasa de la lista al resultado).
#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_sacar(ctx: PCtx, l: *mut Lista) -> u64 {
    let l = unsafe { &mut *l };
    if l.len == 0 {
        unsafe { (*ctx).fallar("no se puede sacar un elemento de una lista vacía".into()) };
        return 0;
    }
    l.len -= 1;
    // SAFETY: había al menos un elemento iniciado en esa posición.
    if l.compacta() {
        return unsafe { *(l.datos as *const u8).add(l.len) } as u64;
    }
    unsafe { *l.datos.add(l.len) }
}

/// `sacar(lista, indice)`: quita el elemento de esa posición (desde el final si es negativa) y lo devuelve.
#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_sacar_en(ctx: PCtx, l: *mut Lista, i: i64) -> u64 {
    let l = unsafe { &mut *l };
    let n = l.len as i64;
    let p = if i < 0 { i + n } else { i };
    if p < 0 || p >= n {
        rau_error_indice(ctx, i, n);
        return 0;
    }
    let p = p as usize;
    l.len -= 1;
    // SAFETY: `p` está dentro de los elementos iniciados, y los que le siguen se corren un sitio.
    unsafe {
        if l.compacta() {
            let d = l.datos as *mut u8;
            let x = *d.add(p);
            std::ptr::copy(d.add(p + 1), d.add(p), l.len - p);
            return x as u64;
        }
        let d = l.datos;
        let x = *d.add(p);
        std::ptr::copy(d.add(p + 1), d.add(p), l.len - p);
        x
    }
}

/// `insertar(lista, indice, valor)`: mete el valor en esa posición (desde el final si es negativa) y corre los
/// siguientes. Una lista o un diccionario llegan prestados (se cuentan aquí); lo demás pasa a ser de la lista.
#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_insertar(ctx: PCtx, l: *mut Lista, i: i64, x: u64) -> u64 {
    let l = unsafe { &mut *l };
    let prestado = matches!(l.elem, ELEM_LISTA | ELEM_DICCIONARIO);
    let n = l.len as i64;
    let p = if i < 0 { i + n } else { i };
    if l.rc >= RC_INMORTAL || p < 0 || p > n {
        if l.rc >= RC_INMORTAL {
            unsafe { (*ctx).fallar("la lista no se ha creado todavía: asígnale un valor antes de usarla".into()) };
        } else {
            rau_error_indice(ctx, i, n);
        }
        if !prestado { soltar_ranura(l.elem, x); }
        return 0;
    }
    if prestado { retener_ranura(l.elem, x); }
    l.push(x);
    let p = p as usize;
    // SAFETY: tras `push` hay `len` elementos iniciados; los que van desde `p` se corren un sitio y `x` ocupa `p`.
    unsafe {
        if l.compacta() {
            let d = l.datos as *mut u8;
            std::ptr::copy(d.add(p), d.add(p + 1), l.len - 1 - p);
            *d.add(p) = x as u8;
        } else {
            let d = l.datos;
            std::ptr::copy(d.add(p), d.add(p + 1), l.len - 1 - p);
            *d.add(p) = x;
        }
    }
    0
}

/// `sublista(lista, desde, hasta)`: una lista nueva con los elementos desde `desde` hasta justo antes de `hasta`
/// (lo que se salga de la lista se recorta). La lista llega prestada.
#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_sublista(_ctx: PCtx, l: *mut Lista, desde: i64, hasta: i64) -> *mut Lista {
    let l = unsafe { &*l };
    let n = l.len as i64;
    let (desde, hasta) = (desde.clamp(0, n), hasta.clamp(0, n));
    let nueva = rau_lista_nueva(l.elem, (hasta - desde).max(0));
    for &x in l.elementos().iter().take(hasta as usize).skip(desde as usize) {
        retener_ranura(l.elem, x);
        rau_lista_push(nueva, x);
    }
    nueva
}

/// `suma(lista)`: la suma de una lista de enteros (error si no cabe) o de decimales, como ranura.
#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_suma(ctx: PCtx, l: *mut Lista) -> u64 {
    let l = unsafe { &*l };
    if l.elem == ELEM_DECIMAL {
        return l.elementos().iter().fold(0.0, |s, &x| s + f64::from_bits(x)).to_bits();
    }
    match l.elementos().iter().try_fold(0i64, |s, &x| s.checked_add(x as i64)) {
        Some(s) => s as u64,
        None => {
            unsafe { (*ctx).fallar("desbordamiento: el resultado no cabe en un entero de 64 bits".into()) };
            0
        }
    }
}

/// El menor (`mayor` falso) o el mayor elemento de una lista de enteros o de decimales, como ranura.
fn extremo_de_lista(ctx: PCtx, l: *mut Lista, mayor: bool) -> u64 {
    let l = unsafe { &*l };
    let xs = l.elementos();
    let Some(&primero) = xs.first() else {
        let cual = if mayor { "máximo" } else { "mínimo" };
        unsafe { (*ctx).fallar(format!("no se puede calcular el {cual} de una lista vacía")) };
        return 0;
    };
    xs.iter().fold(primero, |r, &x| {
        let gana = if l.elem == ELEM_DECIMAL {
            let (a, b) = (f64::from_bits(x), f64::from_bits(r));
            if mayor { a > b } else { a < b }
        } else if mayor {
            (x as i64) > (r as i64)
        } else {
            (x as i64) < (r as i64)
        };
        if gana { x } else { r }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_minimo_lista(ctx: PCtx, l: *mut Lista) -> u64 {
    extremo_de_lista(ctx, l, false)
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_lib_maximo_lista(ctx: PCtx, l: *mut Lista) -> u64 {
    extremo_de_lista(ctx, l, true)
}

/// `leer(mensaje)`: consume el mensaje y devuelve la línea leída.
#[unsafe(no_mangle)]
pub extern "C" fn rau_leer(ctx: PCtx, mensaje: *mut Texto) -> *mut Texto {
    let c = unsafe { &mut *ctx };
    let r = biblioteca::leer_linea(unsafe { leer(mensaje) }, &mut *c.salida, &mut *c.entrada);
    rau_soltar(mensaje);
    nuevo(o_fallar(ctx, r))
}

// `imprimir` construye la línea en un búfer y la escribe al final.
#[unsafe(no_mangle)]
pub extern "C" fn rau_imprimir_entero(ctx: PCtx, n: i64) {
    escribir_entero(unsafe { &mut (*ctx).linea }, n);
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_imprimir_decimal(ctx: PCtx, x: f64) {
    unsafe { (*ctx).linea.push_str(&formatear_decimal(x)) }
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_imprimir_booleano(ctx: PCtx, b: i64) {
    unsafe { (*ctx).linea.push_str(if b != 0 { "verdadero" } else { "falso" }) }
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_imprimir_texto(ctx: PCtx, p: *mut Texto) {
    unsafe { (*ctx).linea.push_str(leer(p)) }
    rau_soltar(p);
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_imprimir_espacio(ctx: PCtx) {
    unsafe { (*ctx).linea.push(' ') }
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_imprimir_fin(ctx: PCtx) {
    let c = unsafe { &mut *ctx };
    c.linea.push('\n');
    if let Err(e) = c.salida.write_all(c.linea.as_bytes()) {
        c.fallar(format!("no se pudo escribir la salida: {e}"));
    }
    c.linea.clear();
}

/// «1 elemento», «3 elementos».
fn cuantos_elementos(n: i64) -> String {
    if n == 1 { "1 elemento".into() } else { format!("{n} elementos") }
}

/// «la lista tiene 3 elementos», o «la lista está vacía».
fn elementos_de_la_lista(n: i64) -> String {
    if n == 0 { "la lista está vacía".into() } else { format!("la lista tiene {}", cuantos_elementos(n)) }
}
