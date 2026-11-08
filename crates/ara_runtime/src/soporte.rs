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
use std::cell::Cell;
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

/// Una lista de ranuras de 64 bits (enteros, bits de un decimal, 0/1 o punteros a `Texto`).
/// El código máquina lee `len` y `datos` directamente, así que el orden de los campos es fijo.
#[repr(C)]
pub struct Lista {
    rc: usize,
    len: usize,
    cap: usize,
    datos: *mut u64,
    elem: i64,
}

// Dónde lee el código generado cada campo. Dependen del tamaño de los punteros: en `wasm32`, `len`, `cap` y
// `datos` ocupan 4 bytes y los desplazamientos son 4, 8 y 12 (los usa `ara_wasm`).
pub const OFF_LEN: i32 = offset_of!(Lista, len) as i32;
pub const OFF_CAP: i32 = offset_of!(Lista, cap) as i32;
pub const OFF_DATOS: i32 = offset_of!(Lista, datos) as i32;

/// La lista vacía compartida que ocupa las variables de lista aún sin valor: nunca se libera.
pub(crate) const RC_INMORTAL: usize = 1 << (usize::BITS - 2);

impl Lista {
    /// La lista vacía compartida (inmortal) se crea con capacidad 0: el JIT agrega en línea solo cuando hay sitio
    /// (`len < cap`), así que nunca escribe en ella y el caso de error queda siempre en `ara_lista_agregar`.
    fn nueva(elem: i64, capacidad: usize, rc: usize) -> Lista {
        let mut v = ManuallyDrop::new(Vec::<u64>::with_capacity(capacidad));
        Lista { rc, len: 0, cap: v.capacity(), datos: v.as_mut_ptr(), elem }
    }

    fn elementos(&self) -> &[u64] {
        // SAFETY: `datos` apunta a `len` ranuras iniciadas (invariante de `push`).
        unsafe { std::slice::from_raw_parts(self.datos, self.len) }
    }

    fn push(&mut self, x: u64) {
        // SAFETY: (datos, len, cap) vienen de un `Vec<u64>`; se reconstruye, se amplía y se vuelve a desarmar.
        let mut v = ManuallyDrop::new(unsafe { Vec::from_raw_parts(self.datos, self.len, self.cap) });
        v.push(x);
        (self.datos, self.len, self.cap) = (v.as_mut_ptr(), v.len(), v.capacity());
    }
}

impl Drop for Lista {
    fn drop(&mut self) {
        if matches!(self.elem, ELEM_TEXTO | ELEM_LISTA | ELEM_ESTRUCTURA) {
            for &x in self.elementos() {
                soltar_ranura(self.elem, x);
            }
        }
        // SAFETY: ver `push`.
        drop(unsafe { Vec::from_raw_parts(self.datos, self.len, self.cap) });
    }
}

/// Suelta la referencia que guarda una ranura de la clase `clase`.
fn soltar_ranura(clase: i64, x: u64) {
    match clase {
        ELEM_TEXTO => ara_soltar(x as *mut Texto),
        ELEM_LISTA => ara_lista_soltar(x as *mut Lista),
        ELEM_ESTRUCTURA => ara_estructura_soltar(x as *mut Objeto),
        ELEM_DICCIONARIO => ara_dic_soltar(x as *mut Dic),
        _ => {}
    }
}

/// Cuenta una referencia más a lo que guarda una ranura de la clase `clase`.
fn retener_ranura(clase: i64, x: u64) {
    match clase {
        ELEM_TEXTO => ara_retener(x as *mut Texto),
        ELEM_LISTA => ara_lista_retener(x as *mut Lista),
        ELEM_ESTRUCTURA => ara_estructura_retener(x as *mut Objeto),
        ELEM_DICCIONARIO => ara_dic_retener(x as *mut Dic),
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
    claves: Vec<u64>,
    valores: Vec<u64>,
    por_entero: HashMap<i64, usize>,
    por_texto: HashMap<String, usize>,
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
            soltar_ranura(self.clase_valor, self.valores[i]);
            self.valores[i] = v;
            soltar_ranura(self.clase_clave(), k); // ya había una igual
        } else {
            let pos = self.claves.len();
            if self.clave_texto {
                self.por_texto.insert(unsafe { leer(k as *mut Texto) }.to_string(), pos);
            } else {
                self.por_entero.insert(k as i64, pos);
            }
            self.claves.push(k);
            self.valores.push(v);
        }
    }

    /// Quita la entrada que está en la posición `i`.
    fn quitar(&mut self, i: usize) {
        let (k, v) = (self.claves.remove(i), self.valores.remove(i));
        if self.clave_texto { self.por_texto.remove(unsafe { leer(k as *mut Texto) }); } else { self.por_entero.remove(&(k as i64)); }
        for p in self.por_texto.values_mut().chain(self.por_entero.values_mut()) {
            if *p > i { *p -= 1; }
        }
        soltar_ranura(self.clase_clave(), k);
        soltar_ranura(self.clase_valor, v);
    }
}

impl Drop for Dic {
    fn drop(&mut self) {
        for (&k, &v) in self.claves.iter().zip(&self.valores) {
            soltar_ranura(self.clase_clave(), k);
            soltar_ranura(self.clase_valor, v);
        }
    }
}

/// `{'a': 1, 'b': 2}`
fn formatear_dic(d: &Dic) -> String {
    let mut s = String::from("{");
    for (i, (&k, &v)) in d.claves.iter().zip(&d.valores).enumerate() {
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
pub extern "C" fn ara_dic_nuevo(clave_texto: i64, clase_valor: i64) -> *mut Dic {
    VIVOS.with(|v| v.set(v.get() + 1));
    Box::into_raw(Box::new(Dic { rc: 1, clave_texto: clave_texto != 0, clase_valor, claves: Vec::new(), valores: Vec::new(), por_entero: HashMap::new(), por_texto: HashMap::new() }))
}

/// `d[k] = v` y los literales: `d` se presta; `k` y `v` pasan a ser del diccionario.
#[unsafe(no_mangle)]
pub extern "C" fn ara_dic_poner(ctx: PCtx, d: *mut Dic, k: u64, v: u64) {
    if let Some(d) = dic_o_fallar(ctx, d) {
        d.poner(k, v);
    }
}

/// `d[k]`: devuelve el valor sin contarlo (el código generado lo retiene). Falla si la clave no existe.
#[unsafe(no_mangle)]
pub extern "C" fn ara_dic_obtener(ctx: PCtx, d: *mut Dic, k: u64) -> u64 {
    let Some(d) = dic_o_fallar(ctx, d) else { return 0 };
    let r = d.buscar(k).map_or_else(
        || {
            let mut s = String::new();
            escribir_valor(&mut s, d.clase_clave(), k);
            unsafe { (*ctx).fallar(format!("la clave {s} no existe en el diccionario")) };
            0
        },
        |i| d.valores[i],
    );
    soltar_ranura(d.clase_clave(), k);
    r
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_dic_largo(d: *mut Dic) -> i64 {
    if d.is_null() { 0 } else { unsafe { (*d).claves.len() as i64 } }
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_dic_retener(d: *mut Dic) {
    if !d.is_null() {
        unsafe { (*d).rc += 1 }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_dic_soltar(d: *mut Dic) {
    if d.is_null() {
        return;
    }
    unsafe {
        (*d).rc -= 1;
        if (*d).rc == 0 {
            drop(Box::from_raw(d));
            VIVOS.with(|v| v.set(v.get() - 1));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_texto_de_dic(d: *mut Dic) -> *mut Texto {
    let s = formatear_posible_dic(d);
    ara_dic_soltar(d);
    nuevo(s)
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_imprimir_dic(ctx: PCtx, d: *mut Dic) {
    unsafe { (*ctx).linea.push_str(&formatear_posible_dic(d)) }
    ara_dic_soltar(d);
}

/// `claves(d)` y `valores(d)`: una lista nueva con referencias propias a lo que contiene.
fn lista_de_ranuras(clase: i64, ranuras: &[u64]) -> *mut Lista {
    let l = ara_lista_nueva(clase, ranuras.len() as i64);
    for &x in ranuras {
        retener_ranura(clase, x);
        unsafe { (*l).push(x) };
    }
    l
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_claves(ctx: PCtx, d: *mut Dic) -> *mut Lista {
    dic_o_fallar(ctx, d).map_or_else(|| ara_lista_nueva(ELEM_ENTERO, 0), |d| lista_de_ranuras(d.clase_clave(), &d.claves))
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_valores(ctx: PCtx, d: *mut Dic) -> *mut Lista {
    dic_o_fallar(ctx, d).map_or_else(|| ara_lista_nueva(ELEM_ENTERO, 0), |d| lista_de_ranuras(d.clase_valor, &d.valores))
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_tiene(ctx: PCtx, d: *mut Dic, k: u64) -> u64 {
    let Some(d) = dic_o_fallar(ctx, d) else { return 0 };
    let hay = d.buscar(k).is_some();
    soltar_ranura(d.clase_clave(), k);
    hay as u64
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_quitar(ctx: PCtx, d: *mut Dic, k: u64) -> u64 {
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
pub extern "C" fn ara_texto_de_enum(d: *const Descriptor, i: i64) -> *mut Texto {
    nuevo(nombre_variante(unsafe { &*d }, i))
}

/// Qué es una estructura (o una enumeración): su nombre y la clase de cada campo, o el nombre de cada variante.
/// Lo crea el JIT, que lo conserva mientras haya código que pueda crear objetos.
pub struct Descriptor {
    pub nombre: String,
    pub campos: Vec<(String, i64)>,
    /// Solo en una enumeración con datos: el nombre de cada variante y los campos que usa (ver `hir::Estructura`).
    pub variantes: Vec<(String, Vec<u32>)>,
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

fn disposicion(n_campos: usize) -> std::alloc::Layout {
    std::alloc::Layout::from_size_align(OFF_CAMPOS as usize + 8 * n_campos, 8).expect("tamaño de objeto razonable")
}

/// SAFETY (para las funciones de abajo): `o` es un objeto creado por `ara_estructura_nueva` y vivo.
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
pub extern "C" fn ara_estructura_nueva(desc: *const Descriptor) -> *mut Objeto {
    let n = unsafe { (*desc).campos.len() };
    let capa = disposicion(n);
    // SAFETY: el tamaño nunca es cero (la cabecera ya ocupa 16 bytes).
    let o = unsafe { std::alloc::alloc_zeroed(capa) } as *mut Objeto;
    if o.is_null() {
        std::alloc::handle_alloc_error(capa);
    }
    unsafe { o.write(Objeto { rc: 1, desc }) };
    VIVOS.with(|v| v.set(v.get() + 1));
    o
}

/// Las variables de estructura sin valor son nulas: retener o soltar un nulo no hace nada.
#[unsafe(no_mangle)]
pub extern "C" fn ara_estructura_retener(o: *mut Objeto) {
    if !o.is_null() {
        unsafe { (*o).rc += 1 }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_estructura_soltar(o: *mut Objeto) {
    if o.is_null() {
        return;
    }
    unsafe {
        (*o).rc -= 1;
        if (*o).rc == 0 {
            let desc = &*(*o).desc;
            for ((_, clase), &x) in desc.campos.iter().zip(campos_de(o)) {
                soltar_ranura(*clase, x);
            }
            std::alloc::dealloc(o as *mut u8, disposicion(desc.campos.len()));
            VIVOS.with(|v| v.set(v.get() - 1));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_error_sin_valor(ctx: PCtx) {
    unsafe { (*ctx).fallar("esta variable todavía no tiene valor: asígnale un objeto antes de usarla".into()) }
}

/// Convierte el objeto a texto y lo consume.
#[unsafe(no_mangle)]
pub extern "C" fn ara_texto_de_estructura(o: *mut Objeto) -> *mut Texto {
    let s = formatear_posible_objeto(o);
    ara_estructura_soltar(o);
    nuevo(s)
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_imprimir_estructura(ctx: PCtx, o: *mut Objeto) {
    unsafe { (*ctx).linea.push_str(&formatear_posible_objeto(o)) }
    ara_estructura_soltar(o);
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lista_nueva(elem: i64, capacidad: i64) -> *mut Lista {
    VIVOS.with(|v| v.set(v.get() + 1));
    Box::into_raw(Box::new(Lista::nueva(elem, capacidad as usize, 1)))
}

/// Añade a una lista recién creada por un literal `[a, b]`.
#[unsafe(no_mangle)]
pub extern "C" fn ara_lista_push(l: *mut Lista, x: u64) {
    unsafe { (*l).push(x) }
}

/// `agregar(l, x)`: `l` se presta (no se consume); `x` pasa a ser de la lista.
#[unsafe(no_mangle)]
pub extern "C" fn ara_lista_agregar(ctx: PCtx, l: *mut Lista, x: u64) {
    unsafe {
        if (*l).rc >= RC_INMORTAL {
            (*ctx).fallar("la lista no se ha creado todavía: asígnale un valor antes de usarla".into());
        } else {
            (*l).push(x);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lista_retener(l: *mut Lista) {
    unsafe { (*l).rc += 1 }
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lista_soltar(l: *mut Lista) {
    unsafe {
        (*l).rc -= 1;
        if (*l).rc == 0 {
            drop(Box::from_raw(l));
            VIVOS.with(|v| v.set(v.get() - 1));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_error_indice(ctx: PCtx, i: i64, largo: i64) {
    unsafe { (*ctx).fallar(format!("índice {i} fuera de rango: la lista tiene {largo} elemento(s)")) }
}

/// Convierte la lista a texto y la consume.
#[unsafe(no_mangle)]
pub extern "C" fn ara_texto_de_lista(l: *mut Lista) -> *mut Texto {
    let s = formatear_lista(unsafe { &*l });
    ara_lista_soltar(l);
    nuevo(s)
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_imprimir_lista(ctx: PCtx, l: *mut Lista) {
    unsafe { (*ctx).linea.push_str(&formatear_lista(&*l)) }
    ara_lista_soltar(l);
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_retener(p: *mut Texto) {
    if !p.is_null() {
        unsafe { (*p).rc += 1 }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_soltar(p: *mut Texto) {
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
pub extern "C" fn ara_concatenar(a: *mut Texto, b: *mut Texto) -> *mut Texto {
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
            ara_soltar(b);
            return a;
        }
        let mut s = String::with_capacity(leer(a).len() + leer(b).len());
        s.push_str(leer(a));
        s.push_str(leer(b));
        ara_soltar(a);
        ara_soltar(b);
        nuevo(s)
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_texto_de_entero(n: i64) -> *mut Texto {
    let mut s = String::new();
    escribir_entero(&mut s, n);
    nuevo(s)
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_texto_de_decimal(x: f64) -> *mut Texto {
    nuevo(formatear_decimal(x))
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_texto_de_booleano(b: i64) -> *mut Texto {
    nuevo((if b != 0 { "verdadero" } else { "falso" }).into())
}

/// Compara y consume dos textos. `op`: 0 ==, 1 !=, 2 <, 3 <=, 4 >, 5 >=.
#[unsafe(no_mangle)]
pub extern "C" fn ara_comparar_textos(a: *mut Texto, b: *mut Texto, op: i64) -> i64 {
    let r = unsafe {
        let (x, y) = (leer(a), leer(b));
        match op { 0 => x == y, 1 => x != y, 2 => x < y, 3 => x <= y, 4 => x > y, _ => x >= y }
    };
    ara_soltar(a);
    ara_soltar(b);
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
                a.len == b.len && iguales_todos(&mut std::iter::repeat(a.elem), a.elementos(), b.elementos())?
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
pub extern "C" fn ara_valores_iguales(ctx: PCtx, a: u64, b: u64, clase: i64, op: i64) -> i64 {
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
pub extern "C" fn ara_listas_concatenar(a: *mut Lista, b: *mut Lista, clase: i64) -> *mut Lista {
    // SAFETY: como en `ara_listas_iguales`, el código generado solo pasa listas vivas.
    let (a, b) = unsafe { (&*a, &*b) };
    let l = ara_lista_nueva(clase, (a.len + b.len) as i64);
    for &x in a.elementos().iter().chain(b.elementos()) {
        retener_ranura(clase, x);
        unsafe { (*l).push(x) };
    }
    l
}

/// `a += b` entre listas: añade a `a` los elementos de `b`, con referencias propias. No consume ninguna de las dos.
/// `a` y `b` pueden ser la misma lista (`a += a` la duplica). Como `agregar`, falla con la lista vacía compartida.
#[unsafe(no_mangle)]
pub extern "C" fn ara_lista_extender(ctx: PCtx, a: *mut Lista, b: *mut Lista, clase: i64) {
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

#[unsafe(no_mangle)]
pub extern "C" fn ara_texto_a_entero(ctx: PCtx, p: *mut Texto) -> i64 {
    let s = unsafe { leer(p) };
    let r = match s.trim().parse() {
        Ok(n) => n,
        Err(_) => {
            unsafe { (*ctx).fallar(format!("no se puede convertir el texto \"{s}\" a entero")) };
            0
        }
    };
    ara_soltar(p);
    r
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_texto_a_decimal(ctx: PCtx, p: *mut Texto) -> f64 {
    let s = unsafe { leer(p) };
    #[cfg(all(target_arch = "wasm32", feature = "ligero"))]
    let leido = crate::wasm::ligero::texto_a_decimal(s.trim());
    #[cfg(not(all(target_arch = "wasm32", feature = "ligero")))]
    let leido = s.trim().parse::<f64>();
    let r = match leido {
        Ok(x) => x,
        Err(_) => {
            unsafe { (*ctx).fallar(format!("no se puede convertir el texto \"{s}\" a decimal")) };
            0.0
        }
    };
    ara_soltar(p);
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
pub extern "C" fn ara_abs_entero(ctx: PCtx, n: i64) -> i64 { o_fallar(ctx, biblioteca::abs_entero(n)) }
#[unsafe(no_mangle)]
pub extern "C" fn ara_raiz(ctx: PCtx, x: f64) -> f64 { o_fallar(ctx, biblioteca::raiz(x)) }
#[unsafe(no_mangle)]
pub extern "C" fn ara_pot_entero(ctx: PCtx, a: i64, b: i64) -> i64 { o_fallar(ctx, biblioteca::potencia_entero(a, b)) }
#[unsafe(no_mangle)]
pub extern "C" fn ara_pot_decimal(ctx: PCtx, a: f64, b: f64) -> f64 { o_fallar(ctx, biblioteca::potencia_decimal(a, b)) }
#[unsafe(no_mangle)]
pub extern "C" fn ara_piso(ctx: PCtx, x: f64) -> i64 { o_fallar(ctx, biblioteca::piso(x)) }
#[unsafe(no_mangle)]
pub extern "C" fn ara_techo(ctx: PCtx, x: f64) -> i64 { o_fallar(ctx, biblioteca::techo(x)) }
#[unsafe(no_mangle)]
pub extern "C" fn ara_redondear(ctx: PCtx, x: f64) -> i64 { o_fallar(ctx, biblioteca::redondear(x)) }

// ---------- Archivos, textos y listas de la biblioteca ----------
// Los textos que reciben se consumen; las listas se prestan. Todas llevan el contexto primero.

/// Texto de Rust a texto de Ara.
fn texto_de(s: String) -> *mut Texto {
    nuevo(s)
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_leer_archivo(ctx: PCtx, ruta: *mut Texto) -> *mut Texto {
    let r = biblioteca::leer_archivo(unsafe { leer(ruta) });
    ara_soltar(ruta);
    texto_de(o_fallar(ctx, r))
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_escribir_archivo(ctx: PCtx, ruta: *mut Texto, contenido: *mut Texto) -> u64 {
    let r = biblioteca::escribir_archivo(unsafe { leer(ruta) }, unsafe { leer(contenido) });
    ara_soltar(ruta);
    ara_soltar(contenido);
    o_fallar(ctx, r.map(|()| 0))
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_agregar_archivo(ctx: PCtx, ruta: *mut Texto, contenido: *mut Texto) -> u64 {
    let r = biblioteca::agregar_archivo(unsafe { leer(ruta) }, unsafe { leer(contenido) });
    ara_soltar(ruta);
    ara_soltar(contenido);
    o_fallar(ctx, r.map(|()| 0))
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_tcp_escuchar(ctx: PCtx, puerto: i64) -> i64 {
    o_fallar(ctx, biblioteca::tcp_escuchar(puerto))
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_tcp_puerto(ctx: PCtx, h: i64) -> i64 {
    o_fallar(ctx, biblioteca::tcp_puerto(h))
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_tcp_aceptar(ctx: PCtx, h: i64) -> i64 {
    let r = biblioteca::tcp_aceptar(h, unsafe { &mut *(*ctx).salida });
    o_fallar(ctx, r)
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_tcp_esperar(ctx: PCtx, h: i64, milisegundos: i64) -> i64 {
    let r = biblioteca::tcp_esperar(h, milisegundos, unsafe { &mut *(*ctx).salida });
    o_fallar(ctx, r)
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_tcp_leer(ctx: PCtx, h: i64) -> *mut Texto {
    texto_de(o_fallar(ctx, biblioteca::tcp_leer(h)))
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_tcp_enviar(ctx: PCtx, h: i64, texto: *mut Texto) -> u64 {
    let r = biblioteca::tcp_enviar(h, unsafe { leer(texto) });
    ara_soltar(texto);
    o_fallar(ctx, r.map(|()| 0))
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_tcp_enviar_archivo(ctx: PCtx, h: i64, ruta: *mut Texto) -> u64 {
    let r = biblioteca::tcp_enviar_archivo(h, unsafe { leer(ruta) });
    ara_soltar(ruta);
    o_fallar(ctx, r.map(|()| 0))
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_modificado_archivo(ctx: PCtx, ruta: *mut Texto) -> i64 {
    let r = biblioteca::modificado_archivo(unsafe { leer(ruta) });
    ara_soltar(ruta);
    o_fallar(ctx, r)
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_http_pedir(_ctx: PCtx, metodo: *mut Texto, url: *mut Texto, cuerpo: *mut Texto, cabeceras: *mut Texto) -> *mut Texto {
    let r = biblioteca::http_pedir(unsafe { leer(metodo) }, unsafe { leer(url) }, unsafe { leer(cuerpo) }, unsafe { leer(cabeceras) });
    for t in [metodo, url, cuerpo, cabeceras] {
        ara_soltar(t);
    }
    texto_de(r)
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_http_obtener(_ctx: PCtx, url: *mut Texto) -> *mut Texto {
    let r = biblioteca::http_obtener(unsafe { leer(url) });
    ara_soltar(url);
    texto_de(r)
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_crear_fecha(ctx: PCtx, a: i64, m: i64, d: i64, h: i64, mi: i64, s: i64) -> i64 {
    o_fallar(ctx, biblioteca::crear_fecha(a, m, d, h, mi, s))
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_formatear_fecha(ctx: PCtx, segundos: i64, formato: *mut Texto) -> *mut Texto {
    let r = biblioteca::formatear_fecha(segundos, unsafe { leer(formato) });
    ara_soltar(formato);
    texto_de(o_fallar(ctx, r))
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_formatear_fecha_en(ctx: PCtx, segundos: i64, formato: *mut Texto, desfase: i64) -> *mut Texto {
    let r = biblioteca::formatear_fecha_en(segundos, unsafe { leer(formato) }, desfase);
    ara_soltar(formato);
    texto_de(o_fallar(ctx, r))
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_tcp_enviar_archivo_gzip(ctx: PCtx, h: i64, ruta: *mut Texto) -> u64 {
    let r = biblioteca::tcp_enviar_archivo_gzip(h, unsafe { leer(ruta) });
    ara_soltar(ruta);
    o_fallar(ctx, r.map(|()| 0))
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_tamano_archivo(ctx: PCtx, ruta: *mut Texto) -> i64 {
    let r = biblioteca::tamano_archivo(unsafe { leer(ruta) });
    ara_soltar(ruta);
    o_fallar(ctx, r)
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_tcp_cerrar(ctx: PCtx, h: i64) -> u64 {
    o_fallar(ctx, biblioteca::tcp_cerrar(h).map(|()| 0))
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_entorno(_ctx: PCtx, nombre: *mut Texto) -> *mut Texto {
    let r = biblioteca::entorno(unsafe { leer(nombre) });
    ara_soltar(nombre);
    texto_de(r)
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_aleatorio(_ctx: PCtx) -> u64 {
    biblioteca::aleatorio().to_bits()
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_aleatorio_entre(ctx: PCtx, a: i64, b: i64) -> i64 {
    o_fallar(ctx, biblioteca::aleatorio_entre(a, b))
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_semilla(_ctx: PCtx, n: i64) -> u64 {
    biblioteca::semilla(n);
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_ahora(_ctx: PCtx) -> u64 {
    biblioteca::ahora().to_bits()
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_esperar(ctx: PCtx, segundos: u64) -> u64 {
    o_fallar(ctx, biblioteca::esperar(f64::from_bits(segundos)).map(|()| 0))
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_existe_archivo(_ctx: PCtx, ruta: *mut Texto) -> u64 {
    let r = biblioteca::existe_archivo(unsafe { leer(ruta) });
    ara_soltar(ruta);
    r as u64
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_largo_texto(_ctx: PCtx, t: *mut Texto) -> i64 {
    let r = biblioteca::largo_texto(unsafe { leer(t) });
    ara_soltar(t);
    r
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_mayusculas(_ctx: PCtx, t: *mut Texto) -> *mut Texto {
    let r = biblioteca::mayusculas(unsafe { leer(t) });
    ara_soltar(t);
    texto_de(r)
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_minusculas(_ctx: PCtx, t: *mut Texto) -> *mut Texto {
    let r = biblioteca::minusculas(unsafe { leer(t) });
    ara_soltar(t);
    texto_de(r)
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_recortar(_ctx: PCtx, t: *mut Texto) -> *mut Texto {
    let r = biblioteca::recortar(unsafe { leer(t) }).to_string();
    ara_soltar(t);
    texto_de(r)
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_contiene_texto(_ctx: PCtx, t: *mut Texto, sub: *mut Texto) -> u64 {
    let r = unsafe { leer(t) }.contains(unsafe { leer(sub) });
    ara_soltar(t);
    ara_soltar(sub);
    r as u64
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_reemplazar(_ctx: PCtx, t: *mut Texto, viejo: *mut Texto, nuevo: *mut Texto) -> *mut Texto {
    let r = biblioteca::reemplazar(unsafe { leer(t) }, unsafe { leer(viejo) }, unsafe { leer(nuevo) });
    ara_soltar(t);
    ara_soltar(viejo);
    ara_soltar(nuevo);
    texto_de(r)
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_dividir(ctx: PCtx, t: *mut Texto, sep: *mut Texto) -> *mut Lista {
    let partes = biblioteca::dividir(unsafe { leer(t) }, unsafe { leer(sep) });
    let lista = ara_lista_nueva(ELEM_TEXTO, partes.as_ref().map_or(0, Vec::len) as i64);
    match partes {
        Ok(ps) => ps.into_iter().for_each(|p| ara_lista_push(lista, nuevo(p.to_string()) as u64)),
        Err(m) => unsafe { (*ctx).fallar(m) },
    }
    ara_soltar(t);
    ara_soltar(sep);
    lista
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_unir(_ctx: PCtx, l: *mut Lista, sep: *mut Texto) -> *mut Texto {
    let partes: Vec<&str> = unsafe { &*l }.elementos().iter().map(|&p| unsafe { leer(p as *mut Texto) }).collect();
    let r = partes.join(unsafe { leer(sep) });
    ara_soltar(sep);
    texto_de(r)
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_ordenar(_ctx: PCtx, l: *mut Lista) -> u64 {
    let l = unsafe { &mut *l };
    if l.rc >= RC_INMORTAL {
        return 0; // la lista vacía compartida no tiene nada que ordenar
    }
    // SAFETY: `datos` apunta a `len` ranuras iniciadas, y esta lista es la única que las usa ahora.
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
pub extern "C" fn ara_lib_invertir(_ctx: PCtx, l: *mut Lista) -> u64 {
    let l = unsafe { &mut *l };
    if l.rc < RC_INMORTAL {
        // SAFETY: como en `ordenar`.
        unsafe { std::slice::from_raw_parts_mut(l.datos, l.len) }.reverse();
    }
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_contiene_lista(_ctx: PCtx, l: *mut Lista, x: u64) -> u64 {
    let l = unsafe { &*l };
    let hay = match l.elem {
        ELEM_TEXTO => {
            let buscado = unsafe { leer(x as *mut Texto) };
            let r = l.elementos().iter().any(|&p| unsafe { leer(p as *mut Texto) } == buscado);
            ara_soltar(x as *mut Texto);
            r
        }
        ELEM_DECIMAL => l.elementos().iter().any(|&p| f64::from_bits(p) == f64::from_bits(x)),
        _ => l.elementos().contains(&x),
    };
    hay as u64
}

/// `sacar(l)`: quita el último elemento y lo entrega (la referencia pasa de la lista al resultado).
#[unsafe(no_mangle)]
pub extern "C" fn ara_lib_sacar(ctx: PCtx, l: *mut Lista) -> u64 {
    let l = unsafe { &mut *l };
    if l.len == 0 {
        unsafe { (*ctx).fallar("no se puede sacar un elemento de una lista vacía".into()) };
        return 0;
    }
    l.len -= 1;
    // SAFETY: había al menos un elemento iniciado en esa posición.
    unsafe { *l.datos.add(l.len) }
}

/// `leer(mensaje)`: consume el mensaje y devuelve la línea leída.
#[unsafe(no_mangle)]
pub extern "C" fn ara_leer(ctx: PCtx, mensaje: *mut Texto) -> *mut Texto {
    let c = unsafe { &mut *ctx };
    let r = biblioteca::leer_linea(unsafe { leer(mensaje) }, &mut *c.salida, &mut *c.entrada);
    ara_soltar(mensaje);
    nuevo(o_fallar(ctx, r))
}

// `imprimir` construye la línea en un búfer y la escribe al final.
#[unsafe(no_mangle)]
pub extern "C" fn ara_imprimir_entero(ctx: PCtx, n: i64) {
    escribir_entero(unsafe { &mut (*ctx).linea }, n);
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_imprimir_decimal(ctx: PCtx, x: f64) {
    unsafe { (*ctx).linea.push_str(&formatear_decimal(x)) }
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_imprimir_booleano(ctx: PCtx, b: i64) {
    unsafe { (*ctx).linea.push_str(if b != 0 { "verdadero" } else { "falso" }) }
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_imprimir_texto(ctx: PCtx, p: *mut Texto) {
    unsafe { (*ctx).linea.push_str(leer(p)) }
    ara_soltar(p);
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_imprimir_espacio(ctx: PCtx) {
    unsafe { (*ctx).linea.push(' ') }
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_imprimir_fin(ctx: PCtx) {
    let c = unsafe { &mut *ctx };
    c.linea.push('\n');
    if let Err(e) = c.salida.write_all(c.linea.as_bytes()) {
        c.fallar(format!("no se pudo escribir la salida: {e}"));
    }
    c.linea.clear();
}
