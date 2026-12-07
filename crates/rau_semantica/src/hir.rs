//! HIR: representación intermedia tipada. Los nombres ya son índices (ranuras)
//! y cada operación ya está especializada por tipo. Es la entrada común para el
//! intérprete de hoy y para los backends nativos (Cranelift/LLVM) del roadmap.

use crate::tipos::Tipo;
use std::rc::Rc;

/// Una `estructura`: sus campos en orden, con su tipo.
///
/// Una enumeración con datos también es una estructura: su primer campo (entero) es el índice de la variante y
/// después van los datos de todas las variantes (`circulo.radio`, ...); los de las otras variantes quedan a su
/// valor inicial. `variantes` dice qué campos usa cada variante (vacío en una estructura normal).
#[derive(Debug)]
pub struct Estructura {
    pub nombre: String,
    pub campos: Vec<(String, Tipo)>,
    pub variantes: Vec<(String, Vec<u32>)>,
}

/// Una `enumeracion`: sus variantes en orden (el valor en ejecución es el índice).
#[derive(Debug)]
pub struct Enumeracion {
    pub nombre: String,
    pub variantes: Vec<String>,
}

/// Una función, método o propiedad del anfitrión (`externa`): se importa con este nombre (ver `docs/JUEGOS.md`).
#[derive(Debug, Clone)]
pub struct Externa {
    pub nombre: String,
    pub params: Vec<Tipo>,
    pub retorno: Tipo,
    /// La biblioteca de la que se importa (`externa "user32.dll" func ...`); si no, del anfitrión.
    pub biblioteca: Option<String>,
    /// De cada parámetro y, al final, del resultado: el tipo de la frontera con el que cruza si no es el de su tipo
    /// (`f32`, `i32` o `u32`, ver `docs/NATIVO.md`), o "".
    pub frontera: Vec<&'static str>,
    /// La función del programa que la implementa (`externa func f(...):` con cuerpo, ver `docs/NATIVO.md`): entonces
    /// no se importa y las llamadas van a esa función.
    pub implementada: Option<u32>,
}

/// Una clase de script (`clase Jugador extiende Personaje2D:`). Sus objetos son la estructura `estructura`, cuyo
/// campo 0 es `yo`. Todas las funciones que el anfitrión llama son índices de `Programa::funciones`.
#[derive(Debug, Clone)]
pub struct Clase {
    pub nombre: String,
    pub base: String,
    pub estructura: u32,
    /// `crear(yo) -> objeto`: los campos con su valor inicial.
    pub crear: u32,
    pub campos: Vec<CampoClase>,
    pub eventos: Vec<Evento>,
    /// Las funciones de la clase que el anfitrión puede llamar por su nombre (`nodo.llamar("curar", 5)` o las
    /// conexiones de señales): las que solo reciben números, booleanos, textos y objetos externos y no devuelven
    /// textos, listas ni objetos de Rau.
    pub funciones: Vec<FuncionClase>,
}

#[derive(Debug, Clone)]
pub struct FuncionClase {
    /// El nombre sin la clase (`curar`).
    pub nombre: String,
    pub funcion: u32,
}

#[derive(Debug, Clone)]
pub struct CampoClase {
    pub nombre: String,
    pub tipo: Tipo,
    pub exportar: bool,
    /// `leer(objeto) -> valor`
    pub leer: u32,
    /// `poner(objeto, valor)`, si es un número, un texto o un booleano (exportado o no).
    pub poner: Option<u32>,
}

/// Un `cuando`: la función `(objeto, datos del evento…)` y, si tiene, el texto o número que filtra el primer dato.
#[derive(Debug, Clone)]
pub struct Evento {
    pub evento: String,
    pub filtro: Option<String>,
    pub funcion: u32,
}

#[derive(Debug)]
pub struct Programa {
    pub estructuras: Vec<Estructura>,
    pub enumeraciones: Vec<Enumeracion>,
    pub funciones: Vec<Funcion>,
    pub externas: Vec<Externa>,
    pub clases: Vec<Clase>,
    /// Tipo de cada variable global (`global`), por índice.
    pub globales: Vec<Tipo>,
    /// Índice de la función implícita con el código de nivel superior.
    pub principal: usize,
}

/// Rango del código fuente (en bytes) de una operación que puede fallar al ejecutarse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pos { pub ini: u32, pub fin: u32 }

impl Pos {
    /// Sin ubicación (operaciones que no pueden fallar).
    pub const NINGUNA: Pos = Pos { ini: 0, fin: 0 };

    pub fn de(r: &std::ops::Range<usize>) -> Pos {
        Pos { ini: r.start as u32, fin: r.end as u32 }
    }

    /// Cabe en un solo registro: `ini` arriba, `fin` abajo. `0` significa «sin ubicación».
    pub fn empaquetar(self) -> u64 {
        (self.ini as u64) << 32 | self.fin as u64
    }

    pub fn desempaquetar(v: u64) -> Option<std::ops::Range<usize>> {
        (v != 0).then_some((v >> 32) as usize..(v & 0xFFFF_FFFF) as usize)
    }
}

#[derive(Debug)]
pub struct Funcion {
    pub nombre: String,
    /// Dónde se define (para informar de la recursión excesiva).
    pub pos: Pos,
    pub n_params: usize,
    /// Tipo de cada ranura local; las primeras `n_params` son los parámetros.
    pub tipos_locales: Vec<Tipo>,
    pub retorno: Tipo,
    pub cuerpo: Vec<Sent>,
}

#[derive(Debug)]
pub enum Sent {
    Asignar(u32, Expr),
    /// Asigna una variable global: índice, tipo, valor y si es su valor inicial (no hay nada que soltar).
    AsignarGlobal(u32, Tipo, Expr, bool),
    /// Suelta el valor de una global al terminar el programa (solo tipos contados).
    SoltarGlobal(u32, Tipo),
    Expr(Expr),
    Si(Expr, Vec<Sent>, Vec<Sent>),
    Mientras(Expr, Vec<Sent>),
    /// `para var en rango(desde, hasta)`, sin crear ninguna lista.
    ParaRango { var: u32, desde: Expr, hasta: Expr, cuerpo: Vec<Sent> },
    /// `paralelo para var en rango(desde, hasta)`: hace lo mismo que `ParaRango`, y el comprobador garantiza que
    /// las vueltas no dependen unas de otras, así que un backend puede repartirlas entre hilos. Del exterior solo
    /// lee números, booleanos y elementos de listas de números; solo escribe en sus propias variables y en
    /// `lista[var]` de las listas de `escritas`. `leidas` son las demás listas que usa. Si en ejecución una de
    /// `escritas` es la misma lista que otra de las dos, las vueltas van en orden, en un solo hilo.
    Paralelo { var: u32, desde: Expr, hasta: Expr, cuerpo: Vec<Sent>, escritas: Vec<u32>, leidas: Vec<u32> },
    /// `para var en lista`: `oculta` es la ranura donde se guarda la lista durante el bucle.
    ParaLista { var: u32, oculta: u32, cuerpo: Vec<Sent> },
    /// `objeto.campo = valor`; guarda el tipo del campo.
    AsignarCampo { objeto: Expr, indice: u32, tipo: Tipo, valor: Expr, pos: Pos },
    /// `lista[i] = valor`
    AsignarIndice { lista: Expr, indice: Expr, valor: Expr, pos: Pos },
    /// Varias sentencias que salen de una sola del código fuente.
    Bloque(Vec<Sent>),
    Devolver(Option<Expr>),
    Romper,
    Continuar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arit { Suma, Resta, Mult, Div, DivEntera, Modulo }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmp { Igual, Distinto, Menor, MenorIg, Mayor, MayorIg }

/// Operador binario ya especializado: el sufijo indica el tipo de los operandos.
/// Funciones matemáticas integradas (`abs`, `raiz`, ...), ya especializadas por tipo de argumentos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mat {
    AbsEntero, AbsDecimal, Raiz, PotEntero, PotDecimal,
    MinEntero, MaxEntero, MinDecimal, MaxDecimal,
    Piso, Techo, Redondear,
    Sen, Cos, Tan, Asen, Acos, Atan, Atan2,
}

impl Mat {
    /// ¿Sus argumentos son enteros? Si no, son decimales.
    pub fn args_enteros(self) -> bool {
        matches!(self, Mat::AbsEntero | Mat::PotEntero | Mat::MinEntero | Mat::MaxEntero)
    }

    /// Las trigonométricas no fallan: el runtime las da sin contexto. Su función en el runtime.
    pub fn trigonometrica(self) -> Option<&'static str> {
        Some(match self {
            Mat::Sen => "rau_sen",
            Mat::Cos => "rau_cos",
            Mat::Tan => "rau_tan",
            Mat::Asen => "rau_asen",
            Mat::Acos => "rau_acos",
            Mat::Atan => "rau_atan",
            Mat::Atan2 => "rau_atan2",
            _ => return None,
        })
    }

    pub fn resultado(self) -> Tipo {
        match self {
            Mat::AbsEntero | Mat::PotEntero | Mat::MinEntero | Mat::MaxEntero | Mat::Piso | Mat::Techo | Mat::Redondear => Tipo::Entero,
            _ => Tipo::Decimal,
        }
    }
}

/// Funciones de la biblioteca estándar que trabajan con textos, archivos y listas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lib {
    LeerArchivo, EscribirArchivo, AgregarArchivo, ExisteArchivo,
    LargoTexto, Mayusculas, Minusculas, Recortar, ContieneTexto, Reemplazar, Dividir, Unir,
    /// Sobre listas: `ordenar` y `invertir` las modifican; `sacar` quita y devuelve el último elemento.
    Ordenar, Invertir, ContieneLista, Sacar,
    /// Sobre diccionarios: `claves` y `valores` crean una lista; `tiene` y `quitar` reciben una clave.
    Claves, Valores, Tiene, Quitar,
    /// Aleatorios y tiempo: `aleatorio()`, `aleatorio_entre(a, b)`, `semilla(n)`, `ahora()` y `esperar(segundos)`.
    Aleatorio, AleatorioEntre, Semilla, Ahora, Esperar,
    /// Red y entorno: servidores TCP mínimos (se manejan con enteros) y variables de entorno.
    TcpEscuchar, TcpPuerto, TcpAceptar, TcpLeer, TcpEnviar, TcpEnviarArchivo, TcpCerrar, Entorno, TamanoArchivo, ModificadoArchivo, HttpObtener,
    /// Fechas: `crear_fecha(a, m, d, h, mi, s)` y `formatear_fecha(segundos, formato)`.
    CrearFecha, FormatearFecha, TcpEnviarArchivoGzip, HttpPedir, FormatearFechaEn, TcpEsperar,
    /// Bytes: `bytes(texto)`, `texto_de_bytes(lista, desde, hasta)`, `leer_bytes(ruta)`, `escribir_bytes(ruta, lista)`,
    /// y caracteres por su código Unicode: `es_letra(código)` y `es_alfanumerico(código)`.
    Bytes, TextoDeBytes, LeerBytes, EscribirBytes, EsLetra, EsAlfanumerico,
    /// `argumentos_del_programa()`: lo que se le pasó al programa al ejecutarlo (`rau programa.rau a b`, `./programa a b`), sin
    /// el nombre del programa.
    Argumentos,
    /// `salir(código)`: termina el programa ya, con ese código de salida (0 a 255).
    Salir,
    /// `ejecutar_programa(programa, argumentos)`: ejecuta otro programa, espera a que termine y devuelve su código de salida.
    EjecutarPrograma,
    /// `crear_carpeta(ruta)`: crea la carpeta y las que falten por encima.
    CrearCarpeta,
    /// `borrar_archivo(ruta)`: borra el archivo.
    BorrarArchivo,
    /// `leer_entrada(n)`: hasta `n` bytes de la entrada estándar (los que haya; ninguno si se acabó).
    LeerEntrada,
    /// `imprimir_error(mensaje)`: escribe el texto y un salto de línea en la salida de errores.
    ImprimirError,
    /// `liberar_ciclos()`: libera los datos que solo se sostienen entre sí y dice cuántos objetos eran.
    LiberarCiclos,
    /// `letras(texto)`: una lista con cada letra (cada carácter Unicode) del texto.
    Letras,
    /// `empieza_con(texto, principio)`, `termina_con(texto, final)` y `posicion(texto, trozo)` (en letras; -1 si no está).
    EmpiezaCon, TerminaCon, Posicion,
    /// `subtexto(texto, desde, hasta)`: las letras desde `desde` hasta justo antes de `hasta`.
    Subtexto,
    /// `sacar(lista, indice)`: quita el elemento de esa posición y lo devuelve.
    SacarEn,
    /// `insertar(lista, indice, valor)`: mete el valor en esa posición y corre los siguientes.
    Insertar,
    /// `sublista(lista, desde, hasta)`: una lista nueva con los elementos desde `desde` hasta justo antes de `hasta`.
    Sublista,
    /// `repetir(texto, veces)`: el texto repetido esas veces, seguido.
    Repetir,
    /// `suma(lista)`: la suma de una lista de enteros o de decimales (0 si está vacía).
    Suma,
    /// `minimo(lista)` y `maximo(lista)`: el menor y el mayor de una lista de números (error si está vacía).
    MinimoLista, MaximoLista,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    AritEntero(Arit),
    AritDecimal(Arit),
    CmpEntero(Cmp),
    CmpDecimal(Cmp),
    CmpTexto(Cmp),
    CmpBooleano(Cmp),
    /// `==` y `!=` por contenido entre listas o estructuras del mismo tipo (a fondo); guarda el tipo de los operandos.
    CmpProfundo(Cmp, Tipo),
    Concatenar,
    /// `a + b` entre listas del mismo tipo: una lista nueva; guarda el tipo de la lista.
    ConcatLista(Tipo),
}

#[derive(Debug, Clone)]
pub enum Expr {
    Entero(i64),
    Decimal(f64),
    Texto(Rc<str>),
    Bool(bool),
    Local(u32),
    /// Variable global: índice y tipo.
    Global(u32, Tipo),
    Llamar(u32, Vec<Expr>),
    Imprimir(Vec<Expr>),
    /// `[a, b, c]`; guarda el tipo de la lista.
    Lista(Vec<Expr>, Tipo),
    /// `{clave: valor, ...}`; guarda el tipo del diccionario.
    Dic(Vec<(Expr, Expr)>, Tipo),
    /// `lista[i]` o `diccionario[clave]`; guarda el tipo del elemento.
    Indice(Box<Expr>, Box<Expr>, Tipo, Pos),
    Largo(Box<Expr>),
    /// `Punto(1, 2)`: índice de la estructura, valores de los campos (en orden) y el tipo resultante.
    Nueva(u32, Vec<Expr>, Tipo),
    /// `objeto.campo`: índice del campo y su tipo.
    Campo(Box<Expr>, u32, Tipo, Pos),
    Agregar(Box<Expr>, Box<Expr>),
    /// `a += b` entre listas: añade los elementos de `b` al final de `a`, en el sitio (como `extend` en Python).
    Extender(Box<Expr>, Box<Expr>),
    ATexto(Box<Expr>),
    /// Función matemática con sus argumentos.
    Mat(Mat, Vec<Expr>, Pos),
    /// Función de la biblioteca con sus argumentos y el tipo del resultado.
    Lib(Lib, Vec<Expr>, Tipo, Pos),
    /// Llamada a una externa (índice en `Programa::externas`) con sus argumentos y el tipo del resultado.
    Externa(u32, Vec<Expr>, Tipo, Pos),
    /// `leer(mensaje)`: escribe el mensaje, lee una línea de la entrada y la devuelve sin el salto de línea.
    Leer(Box<Expr>, Pos),
    /// El nombre de una variante (`Color.rojo`) a partir de su índice; guarda la enumeración.
    EnumATexto(Box<Expr>, u32),
    /// Conversión explícita `entero(x)`; guarda el tipo de origen.
    AEntero(Box<Expr>, Tipo, Pos),
    /// Conversión explícita `decimal(x)`; guarda el tipo de origen.
    ADecimal(Box<Expr>, Tipo, Pos),
    Binaria(Op, Box<Expr>, Box<Expr>, Pos),
    NegEntero(Box<Expr>, Pos),
    NegDecimal(Box<Expr>),
    No(Box<Expr>),
    Y(Box<Expr>, Box<Expr>),
    O(Box<Expr>, Box<Expr>),
}

impl Expr {
    /// ¿Se evalúa sin ejecutar código del programa ni del anfitrión (llamadas, externas, la biblioteca, `imprimir`)?
    /// Entonces no puede cambiar ninguna variable ni ningún campo, así que lo que se leyó antes de evaluarla sigue
    /// vivo después: los backends lo usan para leer `objeto.campo` sin contar una referencia (ver `expr_prestada_si`).
    /// Puede fallar (un índice fuera de rango, una división entre cero): eso no cambia nada de lo que ya se leyó.
    pub fn sin_efectos(&self) -> bool {
        match self {
            Expr::Entero(_) | Expr::Decimal(_) | Expr::Texto(_) | Expr::Bool(_) | Expr::Local(_) | Expr::Global(..) => true,
            Expr::Campo(x, ..)
            | Expr::Largo(x)
            | Expr::NegEntero(x, _)
            | Expr::NegDecimal(x)
            | Expr::No(x)
            | Expr::ATexto(x)
            | Expr::EnumATexto(x, _)
            | Expr::AEntero(x, ..)
            | Expr::ADecimal(x, ..) => x.sin_efectos(),
            Expr::Indice(a, b, ..) | Expr::Binaria(_, a, b, _) | Expr::Y(a, b) | Expr::O(a, b) => a.sin_efectos() && b.sin_efectos(),
            Expr::Mat(_, xs, _) | Expr::Lista(xs, _) | Expr::Nueva(_, xs, _) => xs.iter().all(Expr::sin_efectos),
            Expr::Dic(pares, _) => pares.iter().all(|(k, v)| k.sin_efectos() && v.sin_efectos()),
            Expr::Llamar(..) | Expr::Imprimir(_) | Expr::Agregar(..) | Expr::Extender(..) | Expr::Lib(..) | Expr::Externa(..) | Expr::Leer(..) => false,
        }
    }

    /// ¿Es una cadena `variable.campo.campo…` (que se puede prestar sin contar referencias)?
    pub fn es_cadena_de_campos(&self) -> bool {
        match self {
            Expr::Local(_) => true,
            Expr::Campo(x, ..) => x.es_cadena_de_campos(),
            _ => false,
        }
    }
}
