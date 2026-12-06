use std::ops::Range;

/// Un error con posición en el código fuente (en bytes), listo para mostrarse bonito.
#[derive(Debug, Clone)]
pub struct Diagnostico {
    pub mensaje: String,
    pub span: Range<usize>,
    pub etiqueta: String,
    pub nota: Option<String>,
}

impl Diagnostico {
    pub fn new(mensaje: impl Into<String>, span: Range<usize>, etiqueta: impl Into<String>) -> Self {
        Self { mensaje: mensaje.into(), span, etiqueta: etiqueta.into(), nota: None }
    }

    pub fn con_nota(mut self, nota: impl Into<String>) -> Self {
        self.nota = Some(nota.into());
        self
    }
}
