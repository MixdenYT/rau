use std::fmt;

/// Tipos de Ara. Todos se conocen en tiempo de compilación: en ejecución no hay
/// que preguntar "¿qué tipo es esto?" en cada operación, como hace CPython.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Entero,
    Decimal,
    Texto,
    Booleano,
    /// Listas de un tipo simple. Son valores con referencia (compartidos), como en Python.
    ListaEntero,
    ListaDecimal,
    ListaTexto,
    ListaBooleano,
    /// Un objeto de una `estructura` (valor con referencia, como las listas); lleva su nombre.
    Estructura(&'static str),
    ListaEstructura(&'static str),
    /// Una lista de variantes de una `enumeracion` (en ejecución, enteros); lleva su nombre.
    ListaEnumeracion(&'static str),
    /// Un diccionario `diccionario[clave, valor]`: la clave es entero o texto. Guarda ambos tipos.
    Diccionario(&'static (Tipo, Tipo)),
    /// Una lista cuyos elementos son listas (`lista[lista[entero]]`); guarda el tipo de los elementos.
    ListaDeListas(&'static Tipo),
    /// Una variante de una `enumeracion`; en ejecución es un entero (el índice de la variante).
    Enumeracion(&'static str),
    /// Un objeto del anfitrión (`externa tipo Nodo`): un manejador que da el anfitrión, sin conteo de referencias.
    Externo(&'static str),
    ListaExterno(&'static str),
    Nada,
    /// Interno: ya se reportó un error; evita errores en cascada.
    Error,
}

impl Tipo {
    pub fn desde_nombre(n: &str) -> Option<Tipo> {
        Some(match n {
            "entero" => Tipo::Entero,
            "decimal" => Tipo::Decimal,
            "texto" => Tipo::Texto,
            "booleano" => Tipo::Booleano,
            "nada" => Tipo::Nada,
            _ => return Tipo::lista_de(Tipo::desde_nombre(n.strip_prefix("lista[")?.strip_suffix(']')?)?),
        })
    }

    /// El tipo `lista[elemento]`, si existe (los elementos pueden ser simples, estructuras u otras listas).
    pub fn lista_de(elemento: Tipo) -> Option<Tipo> {
        Some(match elemento {
            Tipo::Entero => Tipo::ListaEntero,
            Tipo::Decimal => Tipo::ListaDecimal,
            Tipo::Texto => Tipo::ListaTexto,
            Tipo::Booleano => Tipo::ListaBooleano,
            Tipo::Estructura(n) => Tipo::ListaEstructura(n),
            Tipo::Enumeracion(n) => Tipo::ListaEnumeracion(n),
            Tipo::Externo(n) => Tipo::ListaExterno(n),
            // El tipo se filtra a propósito, igual que los nombres de estructura: así `Tipo` sigue siendo `Copy`.
            l if l.es_lista() => Tipo::ListaDeListas(Box::leak(Box::new(l))),
            _ => return None,
        })
    }

    /// El tipo `diccionario[clave, valor]`, si existe: la clave es entero o texto y el valor no puede ser `nada`.
    pub fn diccionario_de(clave: Tipo, valor: Tipo) -> Option<Tipo> {
        if !matches!(clave, Tipo::Entero | Tipo::Texto) || matches!(valor, Tipo::Nada | Tipo::Error) {
            return None;
        }
        // Filtrado a propósito, igual que los nombres de estructura: así `Tipo` sigue siendo `Copy`.
        Some(Tipo::Diccionario(Box::leak(Box::new((clave, valor)))))
    }

    /// Tipos de la clave y del valor, si esto es un diccionario.
    pub fn dic_tipos(self) -> Option<(Tipo, Tipo)> {
        match self {
            Tipo::Diccionario(t) => Some(*t),
            _ => None,
        }
    }

    pub fn es_diccionario(self) -> bool {
        matches!(self, Tipo::Diccionario(_))
    }

    /// Tipo de los elementos, si esto es una lista.
    pub fn elemento(self) -> Option<Tipo> {
        Some(match self {
            Tipo::ListaEntero => Tipo::Entero,
            Tipo::ListaDecimal => Tipo::Decimal,
            Tipo::ListaTexto => Tipo::Texto,
            Tipo::ListaBooleano => Tipo::Booleano,
            Tipo::ListaEstructura(n) => Tipo::Estructura(n),
            Tipo::ListaEnumeracion(n) => Tipo::Enumeracion(n),
            Tipo::ListaExterno(n) => Tipo::Externo(n),
            Tipo::ListaDeListas(t) => *t,
            _ => return None,
        })
    }

    pub fn es_lista(self) -> bool {
        self.elemento().is_some()
    }

    /// Los textos, las listas y las estructuras viven en el montón con conteo de referencias.
    pub fn es_contado(self) -> bool {
        self == Tipo::Texto || self.es_lista() || matches!(self, Tipo::Estructura(_) | Tipo::Diccionario(_))
    }

    pub fn es_numero(self) -> bool {
        matches!(self, Tipo::Entero | Tipo::Decimal)
    }
}

impl fmt::Display for Tipo {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Tipo::Estructura(n) | Tipo::Enumeracion(n) | Tipo::Externo(n) => return f.write_str(n),
            Tipo::ListaEstructura(n) | Tipo::ListaEnumeracion(n) | Tipo::ListaExterno(n) => return write!(f, "lista[{n}]"),
            Tipo::ListaDeListas(t) => return write!(f, "lista[{t}]"),
            Tipo::Diccionario((k, v)) => return write!(f, "diccionario[{k}, {v}]"),
            _ => {}
        }
        f.write_str(match self {
            Tipo::Entero => "entero",
            Tipo::Decimal => "decimal",
            Tipo::Texto => "texto",
            Tipo::Booleano => "booleano",
            Tipo::ListaEntero => "lista[entero]",
            Tipo::ListaDecimal => "lista[decimal]",
            Tipo::ListaTexto => "lista[texto]",
            Tipo::ListaBooleano => "lista[booleano]",
            Tipo::Estructura(_) | Tipo::ListaEstructura(_) | Tipo::ListaEnumeracion(_) | Tipo::ListaExterno(_) | Tipo::Externo(_) | Tipo::ListaDeListas(_) | Tipo::Diccionario(_) | Tipo::Enumeracion(_) => unreachable!("tratado arriba"),
            Tipo::Nada => "nada",
            Tipo::Error => "?",
        })
    }
}
