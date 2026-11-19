//! El reservador de memoria de Ara. Casi todo lo que crea un programa es pequeño y vive poco (un objeto, un texto,
//! una lista corta): esos bloques se cortan de trozos grandes y, al liberarse, quedan en una lista de bloques
//! libres de su tamaño, de donde sale el siguiente. Reservar y liberar son así unas pocas instrucciones, sin
//! cabecera por bloque. Lo grande va al reservador del sistema.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ptr::null_mut;

/// Los bloques van de 16 en 16 bytes, hasta `MAXIMO`.
const PASO: usize = 16;
const MAXIMO: usize = 256;
const CLASES: usize = MAXIMO / PASO;
/// Tamaño de cada trozo que se pide al sistema para cortar bloques.
const TROZO: usize = 64 * 1024;

// Por hilo y sin destructores: se puede usar desde el reservador en cualquier momento de la vida del hilo. Un bloque
// puede liberarse en otro hilo distinto del que lo reservó: pasa a la lista de ese hilo.
// shortcut: los bloques pequeños libres no se devuelven al sistema (se reutilizan); devolver trozos vacíos si un
// programa de larga vida necesita recuperar la memoria de un pico.
thread_local! {
    static LIBRES: [Cell<*mut u8>; CLASES] = const { [const { Cell::new(null_mut()) }; CLASES] };
    /// Lo que queda sin cortar del trozo actual: (siguiente byte, fin).
    static TROZO_ACTUAL: Cell<(*mut u8, *mut u8)> = const { Cell::new((null_mut(), null_mut())) };
}

pub struct Reservador;

/// La clase de bloque de `capa`, si es de las pequeñas.
fn clase(capa: Layout) -> Option<usize> {
    (capa.size() <= MAXIMO && capa.align() <= PASO).then(|| (capa.size() - 1) / PASO)
}

#[cold]
fn cortar(tamano: usize) -> *mut u8 {
    TROZO_ACTUAL.with(|t| {
        let (mut sig, mut fin) = t.get();
        if (fin as usize) - (sig as usize) < tamano {
            // SAFETY: tamaño y alineación válidos y distintos de cero.
            sig = unsafe { System.alloc(Layout::from_size_align_unchecked(TROZO, PASO)) };
            if sig.is_null() {
                return sig;
            }
            fin = sig.wrapping_add(TROZO);
        }
        t.set((sig.wrapping_add(tamano), fin));
        sig
    })
}

// SAFETY: cada bloque pequeño mide `(clase + 1) * PASO` bytes, alineado a `PASO`, y solo está en una lista de libres
// o en manos del programa; lo demás lo hace `System`.
unsafe impl GlobalAlloc for Reservador {
    #[inline]
    unsafe fn alloc(&self, capa: Layout) -> *mut u8 {
        let Some(c) = clase(capa) else { return unsafe { System.alloc(capa) } };
        LIBRES.with(|libres| {
            let p = libres[c].get();
            if p.is_null() {
                return cortar((c + 1) * PASO);
            }
            // Cada bloque libre guarda en sus primeros bytes el puntero al siguiente.
            libres[c].set(unsafe { p.cast::<*mut u8>().read() });
            p
        })
    }

    #[inline]
    unsafe fn dealloc(&self, p: *mut u8, capa: Layout) {
        let Some(c) = clase(capa) else { return unsafe { System.dealloc(p, capa) } };
        LIBRES.with(|libres| {
            unsafe { p.cast::<*mut u8>().write(libres[c].get()) };
            libres[c].set(p);
        })
    }

    unsafe fn alloc_zeroed(&self, capa: Layout) -> *mut u8 {
        if clase(capa).is_none() {
            return unsafe { System.alloc_zeroed(capa) };
        }
        let p = unsafe { self.alloc(capa) };
        if !p.is_null() {
            unsafe { p.write_bytes(0, capa.size()) };
        }
        p
    }

    unsafe fn realloc(&self, p: *mut u8, capa: Layout, tamano: usize) -> *mut u8 {
        // SAFETY: quien llama garantiza que `tamano` es válido para esta alineación.
        let nueva = unsafe { Layout::from_size_align_unchecked(tamano, capa.align()) };
        match (clase(capa), clase(nueva)) {
            (None, None) => unsafe { System.realloc(p, capa, tamano) },
            // Sigue cabiendo en su bloque.
            (Some(a), Some(b)) if a == b => p,
            _ => {
                let q = unsafe { self.alloc(nueva) };
                if !q.is_null() {
                    unsafe {
                        q.copy_from_nonoverlapping(p, capa.size().min(tamano));
                        self.dealloc(p, capa);
                    }
                }
                q
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn los_bloques_se_reutilizan_y_no_se_pisan() {
        // Tamaños a ambos lados de cada clase y del límite con el sistema, con contenido comprobado tras crecer.
        let mut textos: Vec<String> = (0..2000).map(|i| "x".repeat(i % 300 + 1)).collect();
        for (i, t) in textos.iter_mut().enumerate() {
            t.push_str(&"y".repeat(i % 97));
        }
        for (i, t) in textos.iter().enumerate() {
            assert_eq!(t.len(), i % 300 + 1 + i % 97);
            assert!(t.bytes().take(i % 300 + 1).all(|b| b == b'x') && t.bytes().skip(i % 300 + 1).all(|b| b == b'y'));
        }
        let p = Box::into_raw(Box::new([7u64; 4])) as usize;
        drop(unsafe { Box::from_raw(p as *mut [u64; 4]) });
        // El bloque recién liberado es el primero de su lista.
        let q = Box::into_raw(Box::new([9u64; 4])) as usize;
        drop(unsafe { Box::from_raw(q as *mut [u64; 4]) });
        assert_eq!(p, q);
    }
}
