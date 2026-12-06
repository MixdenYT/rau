//! Árbol de sintaxis tal como lo escribió el programador (sin tipos resueltos).

use std::ops::Range;

pub type Span = Range<usize>;

#[derive(Debug, Clone)]
pub struct Programa {
    pub importaciones: Vec<Importacion>,
    pub constantes: Vec<Constante>,
    /// `global nombre = valor`: variables que cambian y que ven todas las funciones (misma forma que una constante).
    pub globales: Vec<Constante>,
    /// Los módulos importados y los nombres que define cada uno (para escribir `modulo.nombre`).
    pub modulos: Vec<Modulo>,
    pub estructuras: Vec<Estructura>,
    pub enumeraciones: Vec<Enumeracion>,
    pub funciones: Vec<Funcion>,
    /// Lo que da el anfitrión de un programa compilado a WebAssembly (`externa ...`, ver `docs/JUEGOS.md`).
    pub externas: Vec<Externa>,
    /// Clases de script (`clase Jugador extiende Personaje2D:`).
    pub clases: Vec<Clase>,
    /// Código de nivel superior: se ejecuta como un script, igual que en Python.
    pub sentencias: Vec<Sentencia>,
}

impl Programa {
    pub fn vacio() -> Programa {
        Programa {
            importaciones: Vec::new(), constantes: Vec::new(), globales: Vec::new(), modulos: Vec::new(), estructuras: Vec::new(),
            enumeraciones: Vec::new(), funciones: Vec::new(), externas: Vec::new(), clases: Vec::new(), sentencias: Vec::new(),
        }
    }

    /// Añade al final todo lo que define `otro` (no sus importaciones ni su código suelto).
    pub fn juntar(&mut self, otro: Programa) {
        self.constantes.extend(otro.constantes);
        self.globales.extend(otro.globales);
        self.modulos.extend(otro.modulos);
        self.estructuras.extend(otro.estructuras);
        self.enumeraciones.extend(otro.enumeraciones);
        self.funciones.extend(otro.funciones);
        self.externas.extend(otro.externas);
        self.clases.extend(otro.clases);
    }
}

/// `estructura Punto:` con sus campos y métodos. Los métodos son funciones llamadas `Punto.nombre`.
#[derive(Debug, Clone)]
pub struct Estructura {
    pub nombre: String,
    pub nombre_span: Span,
    pub campos: Vec<Param>,
    pub metodos: Vec<Funcion>,
}

/// `externa tipo Nodo`, `externa func se_pulsa(accion: texto) -> booleano`, `externa func Nodo.mover(este, vx: decimal)`,
/// `externa propiedad Nodo.x: decimal` o `externa evento toca(otro: Nodo)`.
#[derive(Debug, Clone)]
pub struct Externa {
    /// Con el tipo delante si es un método o una propiedad (`Nodo.mover`).
    pub nombre: String,
    pub nombre_span: Span,
    pub kind: ExternaK,
}

#[derive(Debug, Clone)]
pub enum ExternaK {
    /// `externa tipo Personaje2D extiende Nodo2D`
    Tipo { base: Option<(String, Span)> },
    /// Función o método (el primer parámetro de un método es `este`, sin tipo). `biblioteca`: la DLL de la que sale
    /// en un ejecutable (`externa "user32.dll" func ...`, ver `docs/NATIVO.md`).
    /// `cuerpo`: si lo lleva (`externa func f():` y un bloque), la implementa el programa (un anfitrión escrito en Ara,
    /// ver `docs/NATIVO.md`).
    Func { params: Vec<Param>, retorno: Option<TipoAnot>, biblioteca: Option<String>, cuerpo: Option<Vec<Sentencia>> },
    Propiedad(TipoAnot),
    Evento(Vec<Param>),
}

/// `clase Jugador extiende Personaje2D:` con campos, eventos `cuando` y funciones.
#[derive(Debug, Clone)]
pub struct Clase {
    pub nombre: String,
    pub nombre_span: Span,
    pub base: Option<(String, Span)>,
    pub campos: Vec<CampoClase>,
    pub eventos: Vec<Cuando>,
    /// Las funciones, llamadas `Clase.nombre` y con `este` (sin tipo) añadido como primer parámetro.
    pub metodos: Vec<Funcion>,
}

/// `exportar velocidad: decimal = 220` dentro de una clase.
#[derive(Debug, Clone)]
pub struct CampoClase {
    pub nombre: String,
    pub span: Span,
    pub exportar: bool,
    pub tipo: Option<TipoAnot>,
    pub valor: Expr,
}

/// `cuando toca(otro):` o, con un literal como primer argumento, `cuando se_pulsa("saltar"):`.
#[derive(Debug, Clone)]
pub struct Cuando {
    pub evento: String,
    pub evento_span: Span,
    /// Nombres (`Var`) o, el primero, un literal que filtra.
    pub params: Vec<Expr>,
    pub cuerpo: Vec<Sentencia>,
}

/// `importar util.mates`: carga `util/mates.ara`.
#[derive(Debug, Clone)]
pub struct Importacion {
    /// Cómo lo escribió el programador (`util.mates`).
    pub nombre: String,
    /// Ruta del archivo respecto al programa principal (`util/mates.ara`).
    pub ruta: String,
    pub span: Span,
}

/// Un módulo importado: su nombre (el del archivo) y lo que define.
#[derive(Debug, Clone)]
pub struct Modulo {
    pub nombre: String,
    pub miembros: Vec<String>,
}

/// `const MAXIMO = 100` (o `const MAXIMO: decimal = 100`): un valor fijo visible en todo el programa.
#[derive(Debug, Clone)]
pub struct Constante {
    pub nombre: String,
    pub nombre_span: Span,
    pub tipo: Option<TipoAnot>,
    pub valor: Expr,
}

/// `enumeracion Color:` con una variante por línea. Una variante puede llevar datos: `circulo(radio: decimal)`.
#[derive(Debug, Clone)]
pub struct Enumeracion {
    pub nombre: String,
    pub nombre_span: Span,
    pub variantes: Vec<(String, Span)>,
    /// Los datos de cada variante, en el mismo orden que `variantes` (vacío si no lleva).
    pub datos: Vec<Vec<Param>>,
}

impl Enumeracion {
    /// ¿Lleva datos alguna variante? Entonces sus valores son objetos, no enteros.
    pub fn con_datos(&self) -> bool {
        self.datos.iter().any(|d| !d.is_empty())
    }
}

#[derive(Debug, Clone)]
pub struct Funcion {
    pub nombre: String,
    pub nombre_span: Span,
    pub params: Vec<Param>,
    pub retorno: Option<TipoAnot>,
    pub cuerpo: Vec<Sentencia>,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub nombre: String,
    pub tipo: TipoAnot,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct TipoAnot {
    pub nombre: String,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Sentencia {
    pub kind: SentenciaK,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum SentenciaK {
    /// `p.campo = v`, `p.campo += v`
    AsignarCampo { destino: Expr, op: Option<OpBin>, valor: Expr },
    /// `a[i] = v`, `a[i] += v`
    AsignarIndice { destino: Expr, op: Option<OpBin>, valor: Expr },
    /// `x = 1`, `x: decimal = 1`, `x += 1`
    Asignar { nombre: String, nombre_span: Span, tipo: Option<TipoAnot>, op: Option<OpBin>, valor: Expr },
    Expr(Expr),
    /// `si` / `sino si` / `sino`
    Si { ramas: Vec<(Expr, Vec<Sentencia>)>, sino: Option<Vec<Sentencia>> },
    /// `segun x:` con varios `caso a, b:` y un `sino:` opcional
    Segun { sujeto: Expr, casos: Vec<Caso>, sino: Option<Vec<Sentencia>> },
    Mientras { cond: Expr, cuerpo: Vec<Sentencia> },
    /// `para x en …:`; con `paralelo` delante, las vueltas se reparten entre los núcleos.
    Para { var: String, var_span: Span, iter: Expr, cuerpo: Vec<Sentencia>, paralelo: bool },
    Devolver(Option<Expr>),
    Romper,
    Continuar,
    Pasar,
}

/// Una rama `caso a, b:` de un `segun`.
#[derive(Debug, Clone)]
pub struct Caso {
    pub patrones: Vec<Expr>,
    pub cuerpo: Vec<Sentencia>,
}

#[derive(Debug, Clone)]
pub struct Expr {
    pub kind: ExprK,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum ExprK {
    Entero(i64),
    Decimal(f64),
    Texto(String),
    Bool(bool),
    Var(String),
    Llamada { nombre: String, nombre_span: Span, args: Vec<Expr> },
    /// `objeto.campo`
    Campo(Box<Expr>, String, Span),
    /// `objeto.metodo(args)`
    Metodo { objeto: Box<Expr>, nombre: String, nombre_span: Span, args: Vec<Expr> },
    /// `[1, 2, 3]`
    Lista(Vec<Expr>),
    /// `{"a": 1, "b": 2}`: pares clave-valor.
    Dic(Vec<(Expr, Expr)>),
    /// `lista[i]`
    Indice(Box<Expr>, Box<Expr>),
    Binaria(OpBin, Box<Expr>, Box<Expr>),
    Unaria(OpUn, Box<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpBin {
    Suma, Resta, Mult, Div, DivEntera, Modulo,
    Igual, Distinto, Menor, MenorIg, Mayor, MayorIg,
    Y, O,
}

impl OpBin {
    pub fn simbolo(self) -> &'static str {
        use OpBin::*;
        match self {
            Suma => "+", Resta => "-", Mult => "*", Div => "/", DivEntera => "//", Modulo => "%",
            Igual => "==", Distinto => "!=", Menor => "<", MenorIg => "<=", Mayor => ">", MayorIg => ">=",
            Y => "y", O => "o",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpUn {
    Neg,
    No,
}
