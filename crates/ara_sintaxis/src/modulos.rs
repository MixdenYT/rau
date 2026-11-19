//! Programas de varios archivos: carga los módulos que se `importar`, los junta en un solo programa
//! y reparte las posiciones del código fuente entre los archivos para saber dónde está cada error.
//!
//! Cada archivo ocupa su propio tramo de posiciones («base»), así que un error tiene una posición única
//! aunque venga de un módulo, y `Fuentes::localizar` devuelve el archivo y la posición dentro de él.

use crate::ast::{Modulo, Programa};
use crate::Diagnostico;
use std::collections::HashSet;
use std::ops::Range;

/// Un archivo del programa.
#[derive(Debug, Clone)]
pub struct Fuente {
    /// Ruta respecto al programa principal (`util/mates.ara`): la usa `importar` y el ejecutable incrustado.
    pub clave: String,
    /// Cómo mostrarlo en los errores.
    pub nombre: String,
    pub texto: String,
    /// Dónde empiezan sus posiciones en el programa completo.
    pub base: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Fuentes(pub Vec<Fuente>);

impl Fuentes {
    /// El archivo al que pertenece una posición y la posición dentro de él.
    pub fn localizar(&self, span: &Range<usize>) -> Option<(&Fuente, Range<usize>)> {
        let f = self.0.iter().rev().find(|f| f.base <= span.start)?;
        let fin = span.end.saturating_sub(f.base).min(f.texto.len());
        let ini = (span.start - f.base).min(fin);
        Some((f, ini..fin))
    }
}

/// Lee un módulo por su clave: devuelve cómo mostrarlo y su texto.
pub type Lector<'a> = &'a dyn Fn(&str) -> Option<(String, String)>;

/// Carga el programa principal y, con `leer`, todos los módulos que importe (también los de los módulos).
/// Devuelve los archivos leídos (aunque haya error, para poder mostrarlo) y el programa unido: primero lo
/// importado y al final el código del principal. Un módulo importado varias veces se carga una sola vez.
pub fn cargar(clave: &str, nombre: &str, texto: String, leer: Lector) -> (Fuentes, Result<Programa, Diagnostico>) {
    let mut c = Cargador { fuentes: Fuentes::default(), vistos: HashSet::from([clave.to_string()]), leer };
    let r = c.archivo(clave.to_string(), nombre.to_string(), texto, true);
    (c.fuentes, r)
}

/// Carga varios archivos que son todos módulos (sin código suelto), como los scripts de un proyecto de juego, y
/// los junta en un programa sin código de nivel superior. Lo que importen se busca con `leer`.
pub fn cargar_varios(archivos: &[(String, String)], leer: Lector) -> (Fuentes, Result<Programa, Diagnostico>) {
    let mut c = Cargador { fuentes: Fuentes::default(), vistos: HashSet::new(), leer };
    let mut unido = Programa::vacio();
    for (clave, texto) in archivos {
        if !c.vistos.insert(clave.clone()) {
            continue;
        }
        match c.archivo(clave.clone(), clave.clone(), texto.clone(), false) {
            Ok(m) => unido.juntar(m),
            Err(d) => return (c.fuentes, Err(d)),
        }
    }
    (c.fuentes, Ok(unido))
}

struct Cargador<'a> {
    fuentes: Fuentes,
    vistos: HashSet<String>,
    leer: Lector<'a>,
}

impl Cargador<'_> {
    fn archivo(&mut self, clave: String, nombre: String, texto: String, principal: bool) -> Result<Programa, Diagnostico> {
        let base = self.fuentes.0.last().map_or(0, |f| f.base + f.texto.len() + 1);
        let alias = clave.rsplit('/').next().unwrap_or(&clave).trim_end_matches(".ara").to_string();
        self.fuentes.0.push(Fuente { clave, nombre, texto: texto.clone(), base });
        let mut prog = crate::analizar_desde(&texto, base)?;
        if !principal {
            if let Some(s) = prog.sentencias.first() {
                return Err(Diagnostico::new("un módulo solo puede tener constantes, variables globales, funciones, estructuras, enumeraciones, clases, declaraciones `externa` e importaciones", s.span.clone(), "esto no puede ir aquí")
                    .con_nota("el código que se ejecuta va en el programa principal"));
            }
        }
        let propios: Vec<String> = prog.constantes.iter().map(|k| &k.nombre)
            .chain(prog.globales.iter().map(|g| &g.nombre))
            .chain(prog.estructuras.iter().map(|e| &e.nombre))
            .chain(prog.enumeraciones.iter().map(|e| &e.nombre))
            .chain(prog.funciones.iter().map(|f| &f.nombre))
            .chain(prog.clases.iter().map(|c| &c.nombre))
            .chain(prog.externas.iter().filter(|e| !e.nombre.contains('.')).map(|e| &e.nombre))
            .cloned().collect();
        // Lo importado va primero. Los módulos ya vistos se saltan: así no hay bucles con importaciones circulares.
        let mut unido = Programa::vacio();
        for imp in std::mem::take(&mut prog.importaciones) {
            if !self.vistos.insert(imp.ruta.clone()) {
                continue;
            }
            let Some((nombre, texto)) = (self.leer)(&imp.ruta) else {
                return Err(Diagnostico::new(format!("no se encontró el módulo `{}`", imp.nombre), imp.span, "no existe")
                    .con_nota(format!("se busca el archivo `{}` junto al programa principal", imp.ruta)));
            };
            let m = self.archivo(imp.ruta, nombre, texto, false)?;
            unido.juntar(m);
        }
        let sentencias = std::mem::take(&mut prog.sentencias);
        unido.juntar(prog);
        unido.sentencias = sentencias;
        if !principal {
            unido.modulos.push(Modulo { nombre: alias, miembros: propios });
        }
        Ok(unido)
    }
}
