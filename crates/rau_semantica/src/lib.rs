//! Comprobación de tipos y bajada AST → HIR.
//!
//! Aquí está la idea central de Rau: la sintaxis se parece a Python, pero los
//! tipos se resuelven *antes* de ejecutar. Los tipos de las variables locales se
//! infieren de su primer valor; los parámetros llevan anotación.

pub mod hir;
mod juegos;
pub mod optimizar;
mod paralelo;
pub mod tipos;

use rau_sintaxis::ast::{self, ExprK, OpBin, OpUn, SentenciaK, Span};
use rau_sintaxis::{pistas, Diagnostico};
use hir::{Arit, Cmp, Expr, Lib, Mat, Op, Pos, Sent};
use std::collections::{HashMap, HashSet};
use tipos::Tipo;

/// Funciones integradas (sus nombres están reservados).
pub const INTEGRADAS: &[&str] = &[
    "imprimir", "texto", "entero", "decimal", "rango", "largo", "agregar", "leer",
    "abs", "raiz", "potencia", "minimo", "maximo", "piso", "techo", "redondear",
    "sen", "cos", "tan", "asen", "acos", "atan", "atan2",
    "leer_archivo", "escribir_archivo", "agregar_archivo", "existe_archivo",
    "mayusculas", "minusculas", "recortar", "contiene", "reemplazar", "dividir", "unir",
    "ordenar", "invertir", "sacar", "claves", "valores", "tiene", "quitar", "insertar", "sublista", "suma",
    "aleatorio", "aleatorio_entre", "semilla", "ahora", "esperar",
    "tcp_escuchar", "tcp_puerto", "tcp_aceptar", "tcp_leer", "tcp_enviar", "tcp_enviar_archivo", "tcp_cerrar", "entorno", "tamano_archivo", "modificado_archivo", "http_obtener",
    "crear_fecha", "formatear_fecha", "tcp_enviar_archivo_gzip", "http_pedir", "formatear_fecha_en", "tcp_esperar",
    "bytes", "texto_de_bytes", "leer_bytes", "escribir_bytes", "es_letra", "es_alfanumerico", "retrollamada", "avisar",
    "argumentos_del_programa", "salir", "ejecutar_programa", "crear_carpeta", "borrar_archivo", "leer_entrada", "imprimir_error", "liberar_ciclos",
    "letras", "empieza_con", "termina_con", "posicion", "subtexto", "repetir",
];

/// Las integradas que son parte del lenguaje (conversiones, `para … en rango`, `imprimir`, lo de los juegos): un programa
/// no puede definir una función con su nombre. Con el de cualquier otra sí: se usa la del programa, con un aviso
/// (así añadir una integrada no rompe los programas que ya tenían una función con ese nombre).
pub const INTEGRADAS_FIJAS: &[&str] = &["imprimir", "texto", "entero", "decimal", "rango", "retrollamada", "avisar", "esperar"];

/// Los avisos de un programa: cosas que no son errores pero conviene saber. Hoy, las funciones que se llaman como una
/// integrada.
pub fn avisos(prog: &ast::Programa) -> Vec<Diagnostico> {
    prog.funciones.iter()
        .filter(|f| INTEGRADAS.contains(&f.nombre.as_str()) && !INTEGRADAS_FIJAS.contains(&f.nombre.as_str()))
        .map(|f| Diagnostico::new(format!("`{}` también es una función integrada", f.nombre), f.nombre_span.clone(), "aquí se usa la del programa")
            .con_nota(format!("las llamadas a `{}` de este programa usan esta función, no la integrada", f.nombre)))
        .collect()
}

/// Constantes de la biblioteca estándar. Un programa puede definir las suyas con el mismo nombre.
const CONSTANTES_ESTANDAR: &[(&str, f64)] = &[("PI", std::f64::consts::PI), ("E", std::f64::consts::E)];
pub(crate) const TIPOS_INTEGRADOS: &[&str] = &["booleano", "lista", "diccionario", "nada"];

#[derive(Clone)]
struct Firma {
    indice: u32,
    params: Vec<Tipo>,
    retorno: Tipo,
}

struct Ambito {
    locales: HashMap<String, (u32, Tipo)>,
    tipos: Vec<Tipo>,
    retorno: Tipo,
    bucles: u32,
    es_principal: bool,
    /// Dentro del cuerpo de un `paralelo para`.
    en_paralelo: bool,
}

impl Ambito {
    fn nuevo(retorno: Tipo, es_principal: bool) -> Self {
        Self { locales: HashMap::new(), tipos: Vec::new(), retorno, bucles: 0, es_principal, en_paralelo: false }
    }

    fn declarar(&mut self, nombre: &str, t: Tipo) -> u32 {
        let ranura = self.tipos.len() as u32;
        self.tipos.push(t);
        self.locales.insert(nombre.to_string(), (ranura, t));
        ranura
    }
}

#[derive(Clone)]
struct Estr {
    indice: u32,
    nombre: &'static str,
    campos: Vec<(String, Tipo)>,
    /// Solo en una enumeración con datos (que se guarda como estructura, ver `hir::Estructura`): cada variante y
    /// los campos que usa. Vacío en una estructura normal.
    variantes: Vec<(String, Vec<u32>)>,
}

impl Estr {
    fn con_datos(&self) -> bool {
        !self.variantes.is_empty()
    }
}

#[derive(Clone)]
struct Enu {
    indice: u32,
    nombre: &'static str,
    variantes: Vec<String>,
}

/// El resultado de mirar si una expresión es `modulo.nombre`.
enum Calificada {
    No,
    Si(ast::Expr),
    Error,
}

struct Comprobador {
    firmas: HashMap<String, Firma>,
    estructuras: HashMap<String, Estr>,
    enums: HashMap<String, Enu>,
    /// Constantes ya comprobadas: su valor (que se pega en cada uso) y su tipo.
    consts: HashMap<String, (Expr, Tipo)>,
    /// Variables globales: su índice y su tipo.
    globales: HashMap<String, (u32, Tipo)>,
    tipos_globales: Vec<Tipo>,
    /// Los módulos importados y lo que define cada uno.
    modulos: HashMap<String, Vec<String>>,
    /// Los `segun` (por posición) que cubren todas las variantes sin `sino`: devuelven en todos sus caminos si cada caso devuelve.
    exhaustivos: HashSet<usize>,
    /// Estructuras con constructor propio (método `crear`): el índice de la función que crea el objeto y llama a `crear`.
    constructores: HashMap<String, u32>,
    /// Declaraciones `externa`.
    ext: juegos::Externas,
    /// Clases de script aceptadas, la que se está comprobando y lo que sale de ellas para la HIR.
    clases_de_script: Vec<String>,
    clase: Option<String>,
    clases_hir: Vec<hir::Clase>,
    /// Cada `paralelo para` (su cabecera) con las funciones a las que llama: se comprueban al final, con todas ya bajadas.
    paralelos: Vec<(std::ops::Range<usize>, Vec<u32>)>,
    errores: Vec<Diagnostico>,
    /// Las funciones del programa que se llaman como una integrada: se usan ellas.
    propias: HashSet<String>,
}

/// Lo que hay detrás de `objeto.nombre`: un campo de una estructura o una propiedad de un tipo externo.
enum Acceso {
    /// Objeto, su tipo, índice del campo y tipo del campo.
    Campo(Expr, Tipo, u32, Tipo),
    /// Objeto, su tipo, externas de lectura y de escritura y tipo de la propiedad.
    Propiedad(Expr, Tipo, u32, u32, Tipo),
}

/// Comprueba el programa completo y devuelve la HIR optimizada, o todos los errores encontrados.
pub fn comprobar(prog: &ast::Programa) -> Result<hir::Programa, Vec<Diagnostico>> {
    let mut hir = comprobar_sin_optimizar(prog)?;
    optimizar::optimizar(&mut hir);
    Ok(hir)
}

/// Como `comprobar`, pero sin optimizar la HIR (para comparar en las pruebas).
pub fn comprobar_sin_optimizar(prog: &ast::Programa) -> Result<hir::Programa, Vec<Diagnostico>> {
    let mut c = Comprobador { firmas: HashMap::new(), estructuras: HashMap::new(), enums: HashMap::new(), consts: HashMap::new(), globales: HashMap::new(), tipos_globales: Vec::new(), modulos: HashMap::new(), exhaustivos: HashSet::new(), constructores: HashMap::new(), ext: Default::default(), clases_de_script: Vec::new(), clase: None, clases_hir: Vec::new(), paralelos: Vec::new(), errores: Vec::new(), propias: HashSet::new() };

    for m in &prog.modulos {
        c.modulos.entry(m.nombre.clone()).or_default().extend(m.miembros.iter().cloned());
    }

    // Enumeraciones: se registran antes que todo lo demás (las estructuras pueden usarlas como tipo de campo).
    let mut enum_aceptadas = Vec::new();
    // Las enumeraciones con datos se registran como estructuras, junto a ellas.
    let mut con_datos = Vec::new();
    for e in &prog.enumeraciones {
        if INTEGRADAS.contains(&e.nombre.as_str()) || TIPOS_INTEGRADOS.contains(&e.nombre.as_str()) {
            c.error(Diagnostico::new(format!("`{}` es un nombre integrado", e.nombre), e.nombre_span.clone(), "elige otro nombre"));
            continue;
        }
        if c.enums.contains_key(&e.nombre) {
            c.error(Diagnostico::new(format!("la enumeración `{}` ya está definida", e.nombre), e.nombre_span.clone(), "nombre repetido"));
            continue;
        }
        if e.con_datos() {
            con_datos.push(e);
            continue;
        }
        let mut variantes: Vec<String> = Vec::new();
        for (v, span) in &e.variantes {
            if variantes.contains(v) {
                c.error(Diagnostico::new(format!("la variante `{v}` está repetida"), span.clone(), "nombre repetido"));
            } else {
                variantes.push(v.clone());
            }
        }
        // Igual que con las estructuras, el nombre se filtra para que `Tipo` siga siendo `Copy`.
        let nombre: &'static str = Box::leak(e.nombre.clone().into_boxed_str());
        c.enums.insert(e.nombre.clone(), Enu { indice: enum_aceptadas.len() as u32, nombre, variantes });
        enum_aceptadas.push(e.nombre.clone());
    }

    c.registrar_tipos_externos(prog);

    // 0) Estructuras: primero los nombres (se pueden usar antes de definirse) y luego los tipos de los campos.
    let mut aceptadas = Vec::new();
    for e in &prog.estructuras {
        if INTEGRADAS.contains(&e.nombre.as_str()) || TIPOS_INTEGRADOS.contains(&e.nombre.as_str()) {
            c.error(Diagnostico::new(format!("`{}` es un nombre integrado", e.nombre), e.nombre_span.clone(), "elige otro nombre"));
        } else if c.estructuras.contains_key(&e.nombre) {
            c.error(Diagnostico::new(format!("la estructura `{}` ya está definida", e.nombre), e.nombre_span.clone(), "nombre repetido"));
        } else if c.enums.contains_key(&e.nombre) {
            c.error(Diagnostico::new(format!("`{}` ya es el nombre de una enumeración", e.nombre), e.nombre_span.clone(), "nombre repetido"));
        } else {
            // El nombre se filtra a propósito: así `Tipo` sigue siendo `Copy` y se imprime sin consultar nada.
            let nombre: &'static str = Box::leak(e.nombre.clone().into_boxed_str());
            c.estructuras.insert(e.nombre.clone(), Estr { indice: aceptadas.len() as u32, nombre, campos: Vec::new(), variantes: Vec::new() });
            aceptadas.push(e);
        }
    }
    let mut ricas = Vec::new();
    for e in con_datos {
        if INTEGRADAS.contains(&e.nombre.as_str()) || TIPOS_INTEGRADOS.contains(&e.nombre.as_str()) {
            c.error(Diagnostico::new(format!("`{}` es un nombre integrado", e.nombre), e.nombre_span.clone(), "elige otro nombre"));
        } else if c.enums.contains_key(&e.nombre) || ricas.iter().any(|r: &&ast::Enumeracion| r.nombre == e.nombre) {
            c.error(Diagnostico::new(format!("la enumeración `{}` ya está definida", e.nombre), e.nombre_span.clone(), "nombre repetido"));
        } else if c.estructuras.contains_key(&e.nombre) {
            c.error(Diagnostico::new(format!("`{}` ya es el nombre de una estructura", e.nombre), e.nombre_span.clone(), "nombre repetido"));
        } else {
            let nombre: &'static str = Box::leak(e.nombre.clone().into_boxed_str());
            let indice = (aceptadas.len() + ricas.len()) as u32;
            c.estructuras.insert(e.nombre.clone(), Estr { indice, nombre, campos: Vec::new(), variantes: Vec::new() });
            ricas.push(e);
        }
    }
    let mut siguiente = (aceptadas.len() + ricas.len()) as u32;
    c.registrar_clases(prog, &mut siguiente);
    for e in &aceptadas {
        let mut campos: Vec<(String, Tipo)> = Vec::new();
        for p in &e.campos {
            if campos.iter().any(|(n, _)| *n == p.nombre) {
                c.error(Diagnostico::new(format!("el campo `{}` está repetido", p.nombre), p.span.clone(), "nombre repetido"));
                continue;
            }
            let t = c.tipo_anot(&p.tipo);
            campos.push((p.nombre.clone(), t));
        }
        c.estructuras.get_mut(&e.nombre).expect("recién insertada").campos = campos;
    }
    for e in &ricas {
        // Primero el índice de la variante; después, los datos de todas las variantes, llamados `variante.dato`.
        let mut campos: Vec<(String, Tipo)> = vec![("variante".into(), Tipo::Entero)];
        let mut variantes: Vec<(String, Vec<u32>)> = Vec::new();
        for ((v, span), datos) in e.variantes.iter().zip(&e.datos) {
            if variantes.iter().any(|(x, _)| x == v) {
                c.error(Diagnostico::new(format!("la variante `{v}` está repetida"), span.clone(), "nombre repetido"));
                continue;
            }
            let (mut usados, mut vistos) = (Vec::new(), Vec::new());
            for d in datos {
                if vistos.contains(&d.nombre.as_str()) {
                    c.error(Diagnostico::new(format!("el dato `{}` está repetido", d.nombre), d.span.clone(), "nombre repetido"));
                    continue;
                }
                vistos.push(d.nombre.as_str());
                let t = c.tipo_anot(&d.tipo);
                usados.push(campos.len() as u32);
                campos.push((format!("{v}.{}", d.nombre), t));
            }
            variantes.push((v.clone(), usados));
        }
        let estr = c.estructuras.get_mut(&e.nombre).expect("recién insertada");
        estr.campos = campos;
        estr.variantes = variantes;
    }
    for e in &ricas {
        if c.se_contiene(&e.nombre, &e.nombre, &mut Vec::new()) {
            c.error(Diagnostico::new(format!("la enumeración `{}` se contiene a sí misma", e.nombre), e.nombre_span.clone(), "no se podría crear nunca")
                .con_nota(format!("una variante no puede llevar dentro otro valor de `{0}`; usa una lista, por ejemplo `hijos: lista[{0}]`", e.nombre)));
        }
    }
    for e in &aceptadas {
        if c.se_contiene(e.nombre.as_str(), e.nombre.as_str(), &mut Vec::new()) {
            c.error(Diagnostico::new(format!("la estructura `{0}` se contiene a sí misma", e.nombre), e.nombre_span.clone(), "no se podría crear nunca")
                .con_nota(format!("un objeto no puede tener dentro otro de su mismo tipo; usa una lista, por ejemplo `hijos: lista[{0}]`", e.nombre)));
        }
    }

    c.registrar_externas(prog);

    // Constantes, en orden: cada una puede usar las anteriores.
    for k in &prog.constantes {
        c.constante(k);
    }

    // 1) Firmas primero: las funciones y los métodos se pueden llamar antes de definirse. Al final, los cuerpos de las
    // externas que implementa el programa (ver `registrar_cuerpos`).
    let cuerpos = std::mem::take(&mut c.ext.cuerpos);
    let todas: Vec<&ast::Funcion> = prog.funciones.iter()
        .chain(prog.estructuras.iter().flat_map(|e| e.metodos.iter()))
        .chain(prog.clases.iter().flat_map(|c| c.metodos.iter()))
        .chain(cuerpos.iter().map(|(_, f)| f))
        .collect();
    let primer_cuerpo = todas.len() - cuerpos.len();
    // Cuáles de `todas` son métodos de estructuras.
    let metodos = prog.funciones.len()..prog.funciones.len() + prog.estructuras.iter().map(|e| e.metodos.len()).sum::<usize>();
    for (i, f) in todas.iter().copied().enumerate() {
        if i >= primer_cuerpo {
            // Se llama como la externa que implementa (`Nodo.mover#2`, `Nodo.x=`), con sus tipos.
            let (params, retorno) = match cuerpos[i - primer_cuerpo].0 {
                Some(k) => {
                    let x = &mut c.ext.lista[k as usize];
                    x.implementada = Some(i as u32);
                    (x.params.clone(), x.retorno)
                }
                None => {
                    c.ext.esperar = Some(i as u32);
                    (vec![Tipo::Decimal], Tipo::Nada)
                }
            };
            c.firmas.insert(f.nombre.clone(), Firma { indice: i as u32, params, retorno });
            continue;
        }
        if INTEGRADAS.contains(&f.nombre.as_str()) {
            if INTEGRADAS_FIJAS.contains(&f.nombre.as_str()) || i >= prog.funciones.len() {
                c.error(Diagnostico::new(format!("`{}` es una función integrada", f.nombre), f.nombre_span.clone(), "elige otro nombre"));
                continue;
            }
            c.propias.insert(f.nombre.clone());
        }
        if c.estructuras.contains_key(&f.nombre) || c.enums.contains_key(&f.nombre) || c.consts.contains_key(&f.nombre) {
            c.error(Diagnostico::new(format!("`{}` ya es el nombre de una estructura, enumeración o constante", f.nombre), f.nombre_span.clone(), "elige otro nombre"));
            continue;
        }
        if c.firmas.contains_key(&f.nombre) {
            c.error(Diagnostico::new(format!("la función `{}` ya está definida", f.nombre), f.nombre_span.clone(), "nombre repetido"));
            continue;
        }
        let params: Vec<Tipo> = f.params.iter().map(|p| c.tipo_anot(&p.tipo)).collect();
        let retorno = f.retorno.as_ref().map_or(Tipo::Nada, |t| c.tipo_anot(t));
        // Un método se llama con `objeto.metodo(...)`: lo primero que recibe es el objeto. (Sin esto, llamarlo
        // pasaba el objeto como si fuera otra cosa, y un `crear()` sin parámetros tiraba el compilador.)
        if metodos.contains(&i) {
            let dueno = f.nombre.split_once('.').and_then(|(d, _)| c.estructuras.get(d));
            if dueno.is_some_and(|e| params.first() != Some(&Tipo::Estructura(e.nombre))) {
                c.error(Diagnostico::new(format!("el método `{}` debe recibir el objeto como primer parámetro", f.nombre), f.nombre_span.clone(), "falta `este`")
                    .con_nota("escríbelo así: `func nombre(este, ...)`"));
                continue;
            }
        }
        c.firmas.insert(f.nombre.clone(), Firma { indice: i as u32, params, retorno });
    }

    // Constructores propios: si una estructura tiene un método `crear`, `Nombre(...)` llama a una función generada
    // que crea el objeto con los campos a su valor inicial y le aplica `crear` (como `__init__` en Python).
    let mut con_constructor = Vec::new();
    for e in &aceptadas {
        let nombre_crear = format!("{}.crear", e.nombre);
        let Some(firma) = c.firmas.get(&nombre_crear).cloned() else { continue };
        let Some(m) = e.metodos.iter().find(|m| m.nombre == nombre_crear) else { continue };
        if !matches!(firma.retorno, Tipo::Nada | Tipo::Error) {
            let span = m.retorno.as_ref().map_or(m.nombre_span.clone(), |t| t.span.clone());
            c.error(Diagnostico::new("el constructor `crear` no devuelve nada", span, "quita el tipo de retorno")
                .con_nota(format!("`crear` prepara el objeto en `este`; `{}(...)` lo devuelve solo", e.nombre)));
        }
        c.constructores.insert(e.nombre.clone(), (todas.len() + con_constructor.len()) as u32);
        con_constructor.push((e.nombre.clone(), Pos::de(&m.nombre_span)));
    }

    // Globales: se inicializan al principio del programa, antes de que lo vea ninguna función.
    let mut amb = Ambito::nuevo(Tipo::Nada, true);
    let mut cuerpo: Vec<Sent> = prog.globales.iter().filter_map(|g| c.global(g, &mut amb)).collect();

    // 2) Cuerpos.
    // Las clases van antes que los cuerpos: sus campos toman el tipo de su valor inicial, y las funciones de la clase
    // los necesitan.
    let de_clases = c.clases(prog, todas.len() + con_constructor.len());
    c.ext.avisos_base = Some((todas.len() + con_constructor.len() + de_clases.len()) as u32);
    let mut funciones: Vec<hir::Funcion> = todas.iter().copied().enumerate().map(|(i, f)| c.funcion(i, f)).collect();
    funciones.extend(con_constructor.iter().map(|(nombre, pos)| c.constructor(nombre, *pos)));
    funciones.extend(de_clases);
    cuerpo.extend(c.bloque(&prog.sentencias, &mut amb));
    // Al acabar el programa se sueltan las globales. En un juego (un programa con clases) no: el código principal
    // solo las inicia, y los objetos que el anfitrión crea después las siguen usando.
    if prog.clases.is_empty() {
        cuerpo.extend(c.tipos_globales.iter().enumerate().filter(|(_, t)| t.es_contado()).map(|(i, t)| Sent::SoltarGlobal(i as u32, *t)));
    }
    funciones.extend(c.funciones_de_avisos());
    funciones.push(hir::Funcion { nombre: "<principal>".into(), pos: Pos::NINGUNA, n_params: 0, tipos_locales: amb.tipos, retorno: Tipo::Nada, cuerpo });

    // Las funciones a las que llama un bucle paralelo tampoco pueden hacer más que cuentas con números.
    if !c.paralelos.is_empty() {
        let puras = paralelo::funciones_puras(&funciones);
        for (span, llamadas) in std::mem::take(&mut c.paralelos) {
            if let Some(f) = llamadas.iter().find(|f| !puras[**f as usize]) {
                let nombre = &funciones[*f as usize].nombre;
                c.error(Diagnostico::new(format!("este bucle paralelo llama a `{nombre}`, que hace algo más que cuentas con números"), span, "no se puede repartir entre hilos")
                    .con_nota(format!("`{nombre}` (o una función a la que llama) usa textos, listas, objetos o variables globales, o imprime; desde un bucle paralelo solo se llama a funciones que reciben números, calculan y devuelven un número")));
            }
        }
    }

    if c.errores.is_empty() {
        let principal = funciones.len() - 1;
        let mut estructuras: Vec<_> = c.estructuras.values().collect();
        estructuras.sort_by_key(|e| e.indice);
        let estructuras = estructuras.into_iter()
            .map(|e| hir::Estructura { nombre: e.nombre.to_string(), campos: e.campos.clone(), variantes: e.variantes.clone() })
            .collect();
        let mut enumeraciones: Vec<_> = c.enums.values().collect();
        enumeraciones.sort_by_key(|e| e.indice);
        let enumeraciones = enumeraciones.into_iter().map(|e| hir::Enumeracion { nombre: e.nombre.to_string(), variantes: e.variantes.clone() }).collect();
        Ok(hir::Programa { estructuras, enumeraciones, funciones, externas: c.ext.lista, clases: c.clases_hir, globales: c.tipos_globales, principal })
    } else {
        Err(c.errores)
    }
}

/// Separa `clave, valor` en la coma que no está dentro de corchetes (`texto, lista[entero]`).
fn dividir_tipos(s: &str) -> Option<(&str, &str)> {
    let mut prof = 0;
    for (i, c) in s.char_indices() {
        match c {
            '[' => prof += 1,
            ']' => prof -= 1,
            ',' if prof == 0 => return Some((&s[..i], s[i + 1..].trim_start())),
            _ => {}
        }
    }
    None
}

/// El valor con el que empieza un campo que nadie ha rellenado: `0`, `0.0`, `""`, `falso`, la primera variante, o
/// una lista o un diccionario vacíos nuevos. Una estructura queda sin valor: se lee una ranura oculta que nadie
/// asigna (como una variable nunca asignada); `nueva_ranura` la declara con su tipo y devuelve su índice.
fn valor_inicial(t: Tipo, nueva_ranura: &mut dyn FnMut(Tipo) -> u32) -> Expr {
    match t {
        Tipo::Entero | Tipo::Enumeracion(_) | Tipo::Error => Expr::Entero(0),
        Tipo::Decimal => Expr::Decimal(0.0),
        Tipo::Texto => Expr::Texto("".into()),
        Tipo::Booleano => Expr::Bool(false),
        Tipo::Diccionario(_) => Expr::Dic(Vec::new(), t),
        t if t.es_lista() => Expr::Lista(Vec::new(), t),
        _ => Expr::Local(nueva_ranura(t)),
    }
}

/// `a += b` entre listas modifica `a` en el sitio, como en Python (quien comparta la lista ve el cambio):
/// si `nuevo` es `a + b` entre listas, lo convierte en `Extender(a, b)`.
fn extender_si_lista(nuevo: Expr) -> Result<Expr, Expr> {
    match nuevo {
        Expr::Binaria(Op::ConcatLista(_), a, b, _) => Ok(Expr::Extender(a, b)),
        otro => Err(otro),
    }
}

fn entero_a_decimal(e: Expr) -> Expr {
    Expr::ADecimal(Box::new(e), Tipo::Entero, Pos::NINGUNA)
}

impl Comprobador {
    fn error(&mut self, d: Diagnostico) {
        self.errores.push(d);
    }

    /// ¿Todas las rutas de este bloque terminan en `devolver`? (Se llama después de comprobar el bloque.)
    fn siempre_devuelve(&self, b: &[ast::Sentencia]) -> bool {
        b.iter().any(|s| match &s.kind {
            SentenciaK::Devolver(_) => true,
            SentenciaK::Si { ramas, sino: Some(sino) } => ramas.iter().all(|(_, r)| self.siempre_devuelve(r)) && self.siempre_devuelve(sino),
            SentenciaK::Segun { casos, sino, .. } => {
                casos.iter().all(|c| self.siempre_devuelve(&c.cuerpo))
                    && sino.as_ref().map_or_else(|| self.exhaustivos.contains(&s.span.start), |b| self.siempre_devuelve(b))
            }
            _ => false,
        })
    }

    /// ¿Se pueden comparar con `==` dos valores de tipo `t`? Los números, textos, booleanos y enumeraciones, y las
    /// listas y estructuras hechas de ellos; los diccionarios no. Una estructura que ya se está mirando (porque se
    /// contiene a sí misma a través de una lista) no cambia la respuesta.
    fn comparable(&self, t: Tipo, vistas: &mut Vec<&'static str>) -> bool {
        match t {
            Tipo::Entero | Tipo::Decimal | Tipo::Texto | Tipo::Booleano | Tipo::Enumeracion(_) | Tipo::Externo(_) => true,
            Tipo::Estructura(n) if vistas.contains(&n) => true,
            Tipo::Estructura(n) => {
                vistas.push(n);
                self.estructuras.get(n).is_some_and(|e| e.campos.iter().all(|(_, t)| self.comparable(*t, vistas)))
            }
            t => t.elemento().is_some_and(|e| self.comparable(e, vistas)),
        }
    }

    /// ¿Se llega a `buscada` desde `actual` siguiendo campos que son estructuras (no listas)?
    fn se_contiene(&self, actual: &str, buscada: &str, visitadas: &mut Vec<String>) -> bool {
        let Some(e) = self.estructuras.get(actual) else { return false };
        e.campos.iter().any(|(_, t)| match t {
            Tipo::Estructura(n) if *n == buscada => true,
            Tipo::Estructura(n) if !visitadas.iter().any(|v| v == n) => {
                visitadas.push(n.to_string());
                self.se_contiene(n, buscada, visitadas)
            }
            _ => false,
        })
    }

    /// La primera parte de `e` que no es un valor fijo (literales, otras constantes, variantes y operaciones entre ellos).
    fn no_constante(&self, e: &ast::Expr) -> Option<Span> {
        match &e.kind {
            ExprK::Entero(_) | ExprK::Decimal(_) | ExprK::Texto(_) | ExprK::Bool(_) => None,
            ExprK::Var(n) if self.consts.contains_key(n) => None,
            ExprK::Unaria(_, x) => self.no_constante(x),
            ExprK::Binaria(_, a, b) => self.no_constante(a).or_else(|| self.no_constante(b)),
            ExprK::Campo(o, _, _) if matches!(&o.kind, ExprK::Var(n) if self.enums.contains_key(n)) => None,
            // Los textos con `{...}` se convierten en llamadas a `texto(...)`.
            ExprK::Llamada { nombre, args, .. } if nombre == "texto" => args.iter().find_map(|a| self.no_constante(a)),
            _ => Some(e.span.clone()),
        }
    }

    /// Comprueba una constante y la guarda; su valor se copia en cada sitio donde se use.
    fn constante(&mut self, k: &ast::Constante) {
        let nombre = k.nombre.as_str();
        if INTEGRADAS.contains(&nombre) || TIPOS_INTEGRADOS.contains(&nombre) {
            self.error(Diagnostico::new(format!("`{nombre}` es un nombre integrado"), k.nombre_span.clone(), "elige otro nombre"));
            return;
        }
        if self.consts.contains_key(nombre) || self.estructuras.contains_key(nombre) || self.enums.contains_key(nombre) {
            self.error(Diagnostico::new(format!("`{nombre}` ya está definido"), k.nombre_span.clone(), "nombre repetido"));
            return;
        }
        if let Some(span) = self.no_constante(&k.valor) {
            self.error(Diagnostico::new("el valor de una constante no puede depender de esto", span, "no es un valor fijo")
                .con_nota("usa literales, operaciones entre ellos u otras constantes definidas antes; por ejemplo `const AREA = ANCHO * ALTO`"));
            return;
        }
        let esperado = k.tipo.as_ref().and_then(|a| self.buscar_tipo(&a.nombre));
        let (h, t) = self.expr_con_esperado(&k.valor, &mut Ambito::nuevo(Tipo::Nada, true), esperado);
        let (h, t) = match &k.tipo {
            Some(a) => {
                let ta = self.tipo_anot(a);
                (self.coaccionar(h, t, ta, &k.valor.span, || format!("`{nombre}` se declaró como {ta}")), ta)
            }
            None => (h, t),
        };
        if t != Tipo::Error {
            self.consts.insert(k.nombre.clone(), (h, t));
        }
    }

    /// Comprueba una variable global y devuelve la sentencia que le da su valor inicial.
    fn global(&mut self, k: &ast::Constante, amb: &mut Ambito) -> Option<Sent> {
        let nombre = k.nombre.as_str();
        if INTEGRADAS.contains(&nombre) || TIPOS_INTEGRADOS.contains(&nombre) {
            // Se declara igualmente: así sus usos no dan, además, «la variable no está definida».
            self.error(Diagnostico::new(format!("`{nombre}` es un nombre integrado"), k.nombre_span.clone(), "elige otro nombre"));
        }
        if self.globales.contains_key(nombre) || self.consts.contains_key(nombre) || self.estructuras.contains_key(nombre) || self.enums.contains_key(nombre) || self.firmas.contains_key(nombre) {
            self.error(Diagnostico::new(format!("`{nombre}` ya está definido"), k.nombre_span.clone(), "nombre repetido"));
            return None;
        }
        let esperado = k.tipo.as_ref().and_then(|a| self.buscar_tipo(&a.nombre));
        let (h, t) = self.expr_con_esperado(&k.valor, amb, esperado);
        let (h, t) = match &k.tipo {
            Some(a) => {
                let ta = self.tipo_anot(a);
                (self.coaccionar(h, t, ta, &k.valor.span, || format!("`{nombre}` se declaró como {ta}")), ta)
            }
            None => (h, t),
        };
        if t == Tipo::Nada {
            self.error(Diagnostico::new("no se puede guardar `nada` en una variable", k.valor.span.clone(), "esta expresión no produce ningún valor"));
        }
        if matches!(t, Tipo::Nada | Tipo::Error) {
            return None;
        }
        let i = self.tipos_globales.len() as u32;
        self.tipos_globales.push(t);
        self.globales.insert(k.nombre.clone(), (i, t));
        Some(Sent::AsignarGlobal(i, t, h, true))
    }

    /// Si `e` es el nombre de una enumeración (y no una variable que lo tape), la devuelve.
    fn es_enumeracion(&self, e: &ast::Expr, amb: &Ambito) -> Option<Enu> {
        let nombre = match &e.kind {
            ExprK::Var(n) if !amb.locales.contains_key(n) => n,
            // `modulo.Enumeracion`
            ExprK::Campo(o, n, _) if self.nombre_de_modulo(o, amb).is_some_and(|m| self.modulos[&m].contains(n)) => n,
            _ => return None,
        };
        self.enums.get(nombre).cloned()
    }

    /// Como `es_enumeracion`, para una enumeración con datos (que se guarda como estructura).
    fn es_enum_datos(&self, e: &ast::Expr, amb: &Ambito) -> Option<Estr> {
        let nombre = match &e.kind {
            ExprK::Var(n) if !amb.locales.contains_key(n) => n,
            ExprK::Campo(o, n, _) if self.nombre_de_modulo(o, amb).is_some_and(|m| self.modulos[&m].contains(n)) => n,
            _ => return None,
        };
        self.estructuras.get(nombre).filter(|e| e.con_datos()).cloned()
    }

    /// `Forma.punto` (`args` = `None`) o `Forma.circulo(2.0)`: un objeto con el índice de la variante, sus datos y
    /// los de las demás variantes a su valor inicial.
    fn variante_con_datos(&mut self, en: &Estr, v: &str, vspan: &Span, args: Option<&[ast::Expr]>, span: &Span, amb: &mut Ambito) -> (Expr, Tipo) {
        let error = (Expr::Entero(0), Tipo::Error);
        let t = Tipo::Estructura(en.nombre);
        let Some(i) = en.variantes.iter().position(|(x, _)| x == v) else {
            for a in args.unwrap_or_default() { self.expr(a, amb); }
            let nombres: Vec<&str> = en.variantes.iter().map(|(x, _)| x.as_str()).collect();
            self.error(Diagnostico::new(format!("la enumeración `{}` no tiene la variante `{v}`", en.nombre), vspan.clone(), "variante desconocida")
                .con_nota(format!("sus variantes son: {}", nombres.join(", "))));
            return error;
        };
        let usados = &en.variantes[i].1;
        let n_args = args.map_or(0, <[_]>::len);
        if n_args != usados.len() || (args.is_some() && usados.is_empty()) {
            for a in args.unwrap_or_default() { self.expr(a, amb); }
            let datos: Vec<&str> = usados.iter().map(|&c| en.campos[c as usize].0.rsplit('.').next().unwrap_or_default()).collect();
            let d = if usados.is_empty() {
                Diagnostico::new(format!("la variante `{}.{v}` no lleva datos", en.nombre), span.clone(), "quita los paréntesis")
            } else {
                Diagnostico::new(format!("la variante `{}.{v}` lleva {} ({}), pero recibe {n_args}", en.nombre, pistas::cuantos(usados.len(), "dato"), datos.join(", ")), span.clone(), "número de datos incorrecto")
                    .con_nota(format!("se crea así: `{}.{v}({})`", en.nombre, datos.join(", ")))
            };
            self.error(d);
            return error;
        }
        let mut valores: Vec<Option<Expr>> = vec![None; en.campos.len()];
        valores[0] = Some(Expr::Entero(i as i64));
        for (a, &c) in args.unwrap_or_default().iter().zip(usados) {
            let (dato, tc) = (&en.campos[c as usize].0, en.campos[c as usize].1);
            let (h, ta) = self.expr_con_esperado(a, amb, Some(tc));
            let dato = dato.rsplit('.').next().unwrap_or_default();
            valores[c as usize] = Some(self.coaccionar(h, ta, tc, &a.span, || format!("el dato `{dato}` de `{}.{v}` es de tipo {tc}", en.nombre)));
        }
        let valores = valores.into_iter().zip(&en.campos).map(|(h, &(_, tc))| h.unwrap_or_else(|| {
            valor_inicial(tc, &mut |t| amb.declarar(&format!("%sin_valor{}", amb.tipos.len()), t))
        })).collect();
        (Expr::Nueva(en.indice, valores, t), t)
    }

    /// Si `e` es el nombre de un módulo importado (y no una variable que lo tape), lo devuelve.
    fn nombre_de_modulo(&self, e: &ast::Expr, amb: &Ambito) -> Option<String> {
        match &e.kind {
            ExprK::Var(m) if self.modulos.contains_key(m) && !amb.locales.contains_key(m) && !self.consts.contains_key(m) && !self.globales.contains_key(m) => Some(m.clone()),
            _ => None,
        }
    }

    /// `modulo.nombre` y `modulo.funcion(args)` se resuelven como si se hubiera escrito el nombre solo.
    fn calificada(&mut self, e: &ast::Expr, amb: &Ambito) -> Calificada {
        let (objeto, nombre, nombre_span) = match &e.kind {
            ExprK::Campo(o, n, ns) => (o, n, ns),
            ExprK::Metodo { objeto, nombre, nombre_span, .. } => (objeto, nombre, nombre_span),
            _ => return Calificada::No,
        };
        let Some(modulo) = self.nombre_de_modulo(objeto, amb) else { return Calificada::No };
        if !self.modulos[&modulo].contains(nombre) {
            self.error(Diagnostico::new(format!("el módulo `{modulo}` no tiene `{nombre}`"), nombre_span.clone(), "no existe en ese módulo"));
            return Calificada::Error;
        }
        Calificada::Si(match &e.kind {
            ExprK::Metodo { args, .. } => ast::Expr { kind: ExprK::Llamada { nombre: nombre.clone(), nombre_span: nombre_span.clone(), args: args.clone() }, span: e.span.clone() },
            _ => ast::Expr { kind: ExprK::Var(nombre.clone()), span: e.span.clone() },
        })
    }

    /// Los objetos del anfitrión no se pueden imprimir ni pasar a texto (Rau no sabe cómo se llaman).
    fn comprobar_imprimible(&mut self, t: Tipo, span: &Span) {
        let mut x = t;
        loop {
            match x {
                Tipo::Externo(n) => {
                    self.error(Diagnostico::new(format!("no se puede convertir a texto un `{n}`, que es un objeto del anfitrión"), span.clone(), "no se puede imprimir")
                        .con_nota("imprime alguna de sus propiedades, por ejemplo su nombre"));
                    return;
                }
                t => match t.elemento().or(t.dic_tipos().map(|d| d.1)) {
                    Some(e) => x = e,
                    None => return,
                },
            }
        }
    }

    /// Las variantes se imprimen y convierten a texto con su nombre; el resto de valores queda igual.
    fn a_texto_si_enum(&self, h: Expr, t: Tipo) -> Expr {
        match t {
            Tipo::Enumeracion(n) => Expr::EnumATexto(Box::new(h), self.enums[n].indice),
            _ => h,
        }
    }

    /// El tipo que nombra una anotación, sin informar de errores (`None` si no existe o es `nada`).
    fn buscar_tipo(&self, nombre: &str) -> Option<Tipo> {
        if let Some(e) = self.estructuras.get(nombre) {
            return Some(Tipo::Estructura(e.nombre));
        }
        if let Some(&(n, _)) = self.ext.tipos.get(nombre) {
            return Some(Tipo::Externo(n));
        }
        if let Some(e) = self.enums.get(nombre) {
            return Some(Tipo::Enumeracion(e.nombre));
        }
        if let Some(interno) = nombre.strip_prefix("lista[").and_then(|r| r.strip_suffix(']')) {
            return Tipo::lista_de(self.buscar_tipo(interno)?);
        }
        // `modulo.Tipo`
        if let Some((m, resto)) = nombre.split_once('.').filter(|(m, _)| !m.contains('[')) {
            return if self.modulos.get(m).is_some_and(|ms| ms.iter().any(|x| x == resto)) { self.buscar_tipo(resto) } else { None };
        }
        if let Some((k, v)) = nombre.strip_prefix("diccionario[").and_then(|r| r.strip_suffix(']')).and_then(dividir_tipos) {
            return Tipo::diccionario_de(self.buscar_tipo(k)?, self.buscar_tipo(v)?);
        }
        Tipo::desde_nombre(nombre).filter(|&t| t != Tipo::Nada)
    }

    fn tipo_anot(&mut self, t: &ast::TipoAnot) -> Tipo {
        self.buscar_tipo(&t.nombre).unwrap_or_else(|| {
            let nota = pistas::nota_de_traduccion(&t.nombre).unwrap_or_else(|| {
                "los tipos disponibles son: entero, decimal, texto, booleano, las estructuras y enumeraciones que definas y lista[tipo] (por ejemplo `lista[entero]`)".into()
            });
            self.error(Diagnostico::new(format!("tipo desconocido `{}`", t.nombre), t.span.clone(), "este tipo no existe").con_nota(nota));
            Tipo::Error
        })
    }

    /// Ajusta `e` (de tipo `de`) al tipo `a`. Única conversión implícita: entero → decimal.
    fn coaccionar(&mut self, e: Expr, de: Tipo, a: Tipo, span: &Span, contexto: impl FnOnce() -> String) -> Expr {
        let subtipo = match (de, a) {
            (Tipo::Externo(x), Tipo::Externo(y)) => self.es_subtipo(x, y),
            (Tipo::ListaExterno(x), Tipo::ListaExterno(y)) => x == y,
            _ => false,
        };
        if de == a || de == Tipo::Error || a == Tipo::Error || subtipo {
            e
        } else if de == Tipo::Entero && a == Tipo::Decimal {
            entero_a_decimal(e)
        } else {
            let numero = |t: Tipo| match t {
                Tipo::Entero => 2,
                Tipo::Decimal => 3,
                Tipo::Texto => 4,
                Tipo::Booleano => 5,
                _ => 0,
            };
            let (contexto, pista) = (contexto(), pistas::pista_de_conversion(numero(a), numero(de)));
            let nota = if pista.is_empty() { contexto } else if contexto.is_empty() { pista.to_string() } else { format!("{contexto}; {pista}") };
            self.error(Diagnostico::new("tipos incompatibles", span.clone(), format!("se esperaba {a}, pero esto es {de}")).con_nota(nota));
            e
        }
    }

    fn funcion(&mut self, i: usize, f: &ast::Funcion) -> hir::Funcion {
        // Las funciones de una clase de script ven sus campos y lo del tipo base sin prefijo.
        self.clase = f.nombre.split_once('.').map(|(c, _)| c.to_string()).filter(|c| self.clases_de_script.contains(c));
        let h = self.funcion_sin_contexto(i, f);
        self.clase = None;
        h
    }

    fn funcion_sin_contexto(&mut self, i: usize, f: &ast::Funcion) -> hir::Funcion {
        let firma = self.firmas.get(&f.nombre).cloned();
        let (params, retorno) = match &firma {
            // Una duplicada (ya reportada) no comparte la firma de la original.
            Some(fi) if fi.indice as usize == i => (fi.params.clone(), fi.retorno),
            _ => (vec![Tipo::Error; f.params.len()], Tipo::Error),
        };
        let mut amb = Ambito::nuevo(retorno, false);
        for (p, t) in f.params.iter().zip(&params) {
            if amb.locales.contains_key(&p.nombre) {
                self.error(Diagnostico::new(format!("el parámetro `{}` está repetido", p.nombre), p.span.clone(), "nombre repetido"));
            }
            amb.declarar(&p.nombre, *t);
        }
        let cuerpo = self.bloque(&f.cuerpo, &mut amb);
        if !matches!(retorno, Tipo::Nada | Tipo::Error) && !self.siempre_devuelve(&f.cuerpo) {
            self.error(Diagnostico::new(format!("la función `{}` puede terminar sin devolver un valor", f.nombre), f.nombre_span.clone(), format!("debe devolver {retorno} en todos los caminos"))
                .con_nota("añade un `devolver ...` al final de la función"));
        }
        hir::Funcion { nombre: f.nombre.clone(), pos: Pos::de(&f.nombre_span), n_params: f.params.len(), tipos_locales: amb.tipos, retorno, cuerpo }
    }

    /// La función generada para `Nombre(...)` cuando la estructura tiene `crear`: recibe los argumentos de `crear`,
    /// crea el objeto con cada campo a su valor inicial (0, 0.0, "", falso, la primera variante, una lista o un
    /// diccionario vacíos nuevos; una estructura queda sin valor), llama a `crear(objeto, ...)` y devuelve el objeto.
    fn constructor(&self, nombre: &str, pos: Pos) -> hir::Funcion {
        let est = &self.estructuras[nombre];
        let crear = &self.firmas[&format!("{nombre}.crear")];
        let t = Tipo::Estructura(est.nombre);
        let n_params = crear.params.len().saturating_sub(1);
        let mut tipos: Vec<Tipo> = crear.params.iter().skip(1).copied().collect();
        let objeto = tipos.len() as u32;
        tipos.push(t);
        let iniciales = est.campos.iter().map(|&(_, tc)| valor_inicial(tc, &mut |t| {
            tipos.push(t);
            tipos.len() as u32 - 1
        })).collect();
        let args = std::iter::once(Expr::Local(objeto)).chain((0..n_params as u32).map(Expr::Local)).collect();
        let cuerpo = vec![
            Sent::Asignar(objeto, Expr::Nueva(est.indice, iniciales, t)),
            Sent::Expr(Expr::Llamar(crear.indice, args)),
            Sent::Devolver(Some(Expr::Local(objeto))),
        ];
        hir::Funcion { nombre: format!("{nombre}.crear"), pos, n_params, tipos_locales: tipos, retorno: t, cuerpo }
    }

    fn bloque(&mut self, b: &[ast::Sentencia], amb: &mut Ambito) -> Vec<Sent> {
        b.iter().filter_map(|s| self.sentencia(s, amb)).collect()
    }

    /// `paralelo para i en rango(a, b):`. El cuerpo se baja como el de un `para` y se le exige lo que explica
    /// `paralelo.rs`. Sus variables (también `i`) son solo suyas: no se ven después del bucle.
    fn para_paralelo(&mut self, s: &ast::Sentencia, var: &str, iter: &ast::Expr, cuerpo: &[ast::Sentencia], amb: &mut Ambito) -> Option<Sent> {
        const NOTA: &str = "en un `paralelo para` las vueltas se reparten entre los núcleos, así que ninguna puede depender de otra; si esto te hace falta, usa un `para` normal";
        let limites = match &iter.kind {
            ExprK::Llamada { nombre, args, .. } if nombre == "rango" && (1..=2).contains(&args.len()) => args,
            _ => {
                self.error(Diagnostico::new("`paralelo para` solo recorre `rango(...)`", iter.span.clone(), "aquí va `rango(n)` o `rango(a, b)`")
                    .con_nota("para recorrer una lista: `paralelo para i en rango(largo(lista)):` y dentro `lista[i]`"));
                return None;
            }
        };
        let mut hs: Vec<Expr> = limites.iter().map(|a| {
            let (h, t) = self.expr(a, amb);
            if !matches!(t, Tipo::Entero | Tipo::Error) {
                self.error(Diagnostico::new("los límites de `rango` deben ser enteros", a.span.clone(), format!("esto es {t}")));
            }
            h
        }).collect();
        if hs.len() == 1 { hs.insert(0, Expr::Entero(0)); }
        let hasta = hs.pop()?;
        let desde = hs.pop()?;
        if amb.en_paralelo {
            self.error(Diagnostico::new("un bucle paralelo no puede ir dentro de otro", s.span.start..iter.span.end, "ya está dentro de un `paralelo para`").con_nota("deja `paralelo` solo en el bucle de fuera"));
            return None;
        }
        let fuera = amb.tipos.len() as u32;
        let tapada = amb.locales.get(var).copied();
        let r_var = amb.declarar(var, Tipo::Entero);
        amb.bucles += 1;
        amb.en_paralelo = true;
        // El nombre de una ranura para los mensajes (las ocultas, que empiezan por `%`, son partes de una sentencia).
        let nombres = |amb: &Ambito| -> HashMap<u32, String> { amb.locales.iter().map(|(n, (r, _))| (*r, n.clone())).collect() };
        let (mut escritas, mut lecturas, mut llamadas, mut con_valor) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut h_cuerpo = Vec::new();
        for sent in cuerpo {
            let Some(h) = self.sentencia(sent, amb) else { continue };
            let tabla = nombres(amb);
            let nombre = |r: u32| tabla.get(&r).filter(|n| !n.starts_with('%') && !n.contains('#')).cloned().unwrap_or_else(|| "una parte de esta línea".into());
            let mut control = paralelo::Control::nuevo(fuera, r_var, false, &nombre);
            control.escritas = std::mem::take(&mut escritas);
            control.con_valor = std::mem::take(&mut con_valor);
            let n_lecturas = control.lecturas.len();
            if let Err(mensaje) = control.sentencia(&h, &amb.tipos, 0) {
                self.error(Diagnostico::new(format!("en un bucle paralelo, {mensaje}"), sent.span.clone(), "no vale en un `paralelo para`").con_nota(NOTA));
            }
            (escritas, con_valor) = (control.escritas, control.con_valor);
            lecturas.extend(control.lecturas.drain(n_lecturas..).map(|(l, exacta)| (l, exacta, sent.span.clone())));
            llamadas.extend(control.llamadas);
            h_cuerpo.push(h);
        }
        amb.bucles -= 1;
        amb.en_paralelo = false;
        // Leer otra posición de una lista en la que otra vuelta puede estar escribiendo daría resultados distintos cada vez.
        let tabla = nombres(amb);
        for (l, exacta, span) in &lecturas {
            if !exacta && escritas.contains(l) {
                let (lista, i) = (&tabla[l], var);
                self.error(Diagnostico::new(format!("en un bucle paralelo, de `{lista}` solo se puede leer `{lista}[{i}]`, porque el bucle escribe en ella"), span.clone(), "lee otra posición")
                    .con_nota(format!("otra vuelta puede estar cambiando esa posición a la vez; lee de una lista y escribe en otra distinta (por ejemplo, `nueva[{i}] = …`)")));
            }
        }
        let mut leidas: Vec<u32> = lecturas.iter().map(|(l, ..)| *l).filter(|l| !escritas.contains(l)).collect();
        leidas.sort_unstable();
        leidas.dedup();
        self.paralelos.push((s.span.start..iter.span.end, llamadas));
        amb.locales.retain(|_, (r, _)| *r < fuera);
        if let Some(t) = tapada {
            amb.locales.insert(var.to_string(), t);
        }
        Some(Sent::Paralelo { var: r_var, desde, hasta, cuerpo: h_cuerpo, escritas, leidas })
    }

    /// `segun x:` se baja a: guardar `x` en una variable oculta y encadenar `si hidden == patron`.
    /// Con una enumeración, exige cubrir todas las variantes (o un `sino`) y avisa de casos repetidos.
    fn segun(&mut self, s: &ast::Sentencia, sujeto: &ast::Expr, casos: &[ast::Caso], sino: Option<&[ast::Sentencia]>, amb: &mut Ambito) -> Option<Sent> {
        let (hs, ts) = self.expr(sujeto, amb);
        let nombre = format!("segun#{}", amb.tipos.len());
        let ranura = amb.declarar(&nombre, if ts == Tipo::Error { Tipo::Entero } else { ts });
        if let Some(en) = match ts { Tipo::Estructura(n) => self.estructuras.get(n).filter(|e| e.con_datos()).cloned(), _ => None } {
            let cuerpo = self.segun_datos(s, &en, ranura, sujeto, casos, sino, amb);
            return Some(Sent::Bloque(std::iter::once(Sent::Asignar(ranura, hs)).chain(cuerpo).collect()));
        }
        let oculta = ast::Expr { kind: ExprK::Var(nombre), span: sujeto.span.clone() };
        let enum_sujeto = match ts { Tipo::Enumeracion(n) => self.enums.get(n).cloned(), _ => None };
        let mut cubiertas = vec![false; enum_sujeto.as_ref().map_or(0, |e| e.variantes.len())];
        let mut ramas = Vec::new();
        for caso in casos {
            let mut cond: Option<ast::Expr> = None;
            for p in &caso.patrones {
                if let (Some(en), ExprK::Campo(o, v, _)) = (&enum_sujeto, &p.kind) {
                    // También vale `modulo.Enumeracion.variante` (antes no contaba, y el `segun` parecía incompleto).
                    let es_de_la_enum = self.es_enumeracion(o, amb).is_some_and(|x| x.nombre == en.nombre);
                    if let Some(i) = en.variantes.iter().position(|x| x == v).filter(|_| es_de_la_enum) {
                        if cubiertas[i] {
                            self.error(Diagnostico::new(format!("la variante `{}.{v}` ya tiene un caso", en.nombre), p.span.clone(), "caso repetido"));
                        }
                        cubiertas[i] = true;
                    }
                }
                let igual = ast::Expr { kind: ExprK::Binaria(OpBin::Igual, Box::new(oculta.clone()), Box::new(p.clone())), span: p.span.clone() };
                cond = Some(match cond {
                    None => igual,
                    Some(c) => ast::Expr { span: c.span.start..p.span.end, kind: ExprK::Binaria(OpBin::O, Box::new(c), Box::new(igual)) },
                });
            }
            let cond = cond.expect("el parser exige al menos un patrón");
            let hc = if ts == Tipo::Error { Expr::Bool(false) } else { self.condicion(&cond, amb) };
            ramas.push((hc, self.bloque(&caso.cuerpo, amb)));
        }
        let mut resto = sino.map(|b| self.bloque(b, amb)).unwrap_or_default();
        if let Some(en) = &enum_sujeto {
            let faltan: Vec<String> = en.variantes.iter().zip(&cubiertas).filter(|(_, c)| !**c).map(|(v, _)| format!("{}.{v}", en.nombre)).collect();
            if sino.is_none() && faltan.is_empty() {
                // Todas cubiertas: la última rama no necesita condición, y así el `segun` cuenta como completo.
                self.exhaustivos.insert(s.span.start);
                resto = ramas.pop().map(|(_, cuerpo)| cuerpo).unwrap_or_default();
            } else if sino.is_none() {
                let d = Diagnostico::new("el `segun` no cubre todas las variantes", sujeto.span.clone(), format!("faltan: {}", faltan.join(", ")))
                    .con_nota("añade un `caso` para cada una, o un `sino:` final");
                self.error(d);
            }
        }
        if ts == Tipo::Error { return None; }
        for (cond, cuerpo) in ramas.into_iter().rev() {
            resto = vec![Sent::Si(cond, cuerpo, resto)];
        }
        let mut bloque = vec![Sent::Asignar(ranura, hs)];
        bloque.extend(resto);
        Some(Sent::Bloque(bloque))
    }

    /// `segun` sobre una enumeración con datos (ya guardada en la `ranura` oculta). Cada patrón es `Forma.punto` o
    /// `Forma.circulo(r)`: el segundo comprueba la variante y guarda sus datos en variables nuevas (`_` ignora uno);
    /// `Forma.circulo` sin paréntesis también vale y no toma los datos. Hay que cubrir todas las variantes o tener `sino`.
    #[allow(clippy::too_many_arguments)]
    fn segun_datos(&mut self, s: &ast::Sentencia, en: &Estr, ranura: u32, sujeto: &ast::Expr, casos: &[ast::Caso], sino: Option<&[ast::Sentencia]>, amb: &mut Ambito) -> Vec<Sent> {
        let pos_sujeto = Pos::de(&sujeto.span);
        let variante = Expr::Campo(Box::new(Expr::Local(ranura)), 0, Tipo::Entero, pos_sujeto);
        let mut cubiertas = vec![false; en.variantes.len()];
        let mut ramas = Vec::new();
        for caso in casos {
            let mut cond: Option<Expr> = None;
            let mut enlaces: Vec<(&str, &Span, u32)> = Vec::new();
            for p in &caso.patrones {
                let (o, v, vspan, nombres) = match &p.kind {
                    ExprK::Campo(o, v, sp) => (o.as_ref(), v.as_str(), sp, None),
                    ExprK::Metodo { objeto, nombre, nombre_span, args } => (objeto.as_ref(), nombre.as_str(), nombre_span, Some(args)),
                    _ => (p, "", &p.span, None),
                };
                if self.es_enum_datos(o, amb).is_none_or(|x| x.nombre != en.nombre) {
                    self.error(Diagnostico::new(format!("en un `segun` sobre `{}` cada caso es una de sus variantes", en.nombre), p.span.clone(), "patrón no válido")
                        .con_nota(format!("por ejemplo: `caso {}.{}:`", en.nombre, en.variantes[0].0)));
                    continue;
                }
                let Some(i) = en.variantes.iter().position(|(x, _)| x == v) else {
                    let nombres: Vec<&str> = en.variantes.iter().map(|(x, _)| x.as_str()).collect();
                    self.error(Diagnostico::new(format!("la enumeración `{}` no tiene la variante `{v}`", en.nombre), vspan.clone(), "variante desconocida")
                        .con_nota(format!("sus variantes son: {}", nombres.join(", "))));
                    continue;
                };
                if cubiertas[i] {
                    self.error(Diagnostico::new(format!("la variante `{}.{v}` ya tiene un caso", en.nombre), p.span.clone(), "caso repetido"));
                }
                cubiertas[i] = true;
                let es_i = Expr::Binaria(Op::CmpEntero(Cmp::Igual), Box::new(variante.clone()), Box::new(Expr::Entero(i as i64)), Pos::NINGUNA);
                cond = Some(match cond {
                    None => es_i,
                    Some(c) => Expr::O(Box::new(c), Box::new(es_i)),
                });
                let Some(args) = nombres else { continue };
                let usados = &en.variantes[i].1;
                if caso.patrones.len() > 1 {
                    self.error(Diagnostico::new("un caso con varias variantes no puede tomar sus datos", p.span.clone(), "quita los paréntesis")
                        .con_nota("escribe un `caso` aparte para cada variante cuyos datos necesites"));
                } else if args.len() != usados.len() {
                    let datos: Vec<&str> = usados.iter().map(|&c| en.campos[c as usize].0.rsplit('.').next().unwrap_or_default()).collect();
                    let d = if usados.is_empty() {
                        Diagnostico::new(format!("la variante `{}.{v}` no lleva datos", en.nombre), p.span.clone(), "quita los paréntesis")
                    } else {
                        Diagnostico::new(format!("la variante `{}.{v}` lleva {} ({}), pero el patrón nombra {}", en.nombre, pistas::cuantos(usados.len(), "dato"), datos.join(", "), args.len()), p.span.clone(), "número de datos incorrecto")
                            .con_nota("usa `_` para los datos que no necesites")
                    };
                    self.error(d);
                } else {
                    for (a, &c) in args.iter().zip(usados) {
                        match &a.kind {
                            ExprK::Var(n) if n == "_" => {}
                            ExprK::Var(n) => enlaces.push((n.as_str(), &a.span, c)),
                            _ => self.error(Diagnostico::new("en un patrón solo van nombres de variables (o `_`)", a.span.clone(), "aquí se esperaba un nombre")
                                .con_nota(format!("por ejemplo: `caso {}.{v}(x):` y después compara `x` dentro del caso", en.nombre))),
                        }
                    }
                }
            }
            // Los datos se copian a sus variables al entrar en el caso.
            let mut cuerpo = Vec::new();
            for (n, span, c) in enlaces {
                let tc = en.campos[c as usize].1;
                let valor = Expr::Campo(Box::new(Expr::Local(ranura)), c, tc, Pos::NINGUNA);
                match amb.locales.get(n).copied() {
                    Some((r, t)) if t == tc => cuerpo.push(Sent::Asignar(r, valor)),
                    Some((_, t)) => self.error(Diagnostico::new(format!("la variable `{n}` ya existe y es de tipo {t}"), span.clone(), format!("aquí sería {tc}"))
                        .con_nota("elige otro nombre para el dato")),
                    None => {
                        let r = amb.declarar(n, tc);
                        cuerpo.push(Sent::Asignar(r, valor));
                    }
                }
            }
            cuerpo.extend(self.bloque(&caso.cuerpo, amb));
            ramas.push((cond.unwrap_or(Expr::Bool(false)), cuerpo));
        }
        let mut resto = sino.map(|b| self.bloque(b, amb)).unwrap_or_default();
        let faltan: Vec<String> = en.variantes.iter().zip(&cubiertas).filter(|(_, c)| !**c).map(|((v, _), _)| format!("{}.{v}", en.nombre)).collect();
        if sino.is_none() && faltan.is_empty() {
            // Todas cubiertas: la última rama no necesita condición, y así el `segun` cuenta como completo.
            self.exhaustivos.insert(s.span.start);
            resto = ramas.pop().map(|(_, cuerpo)| cuerpo).unwrap_or_default();
        } else if sino.is_none() {
            self.error(Diagnostico::new("el `segun` no cubre todas las variantes", sujeto.span.clone(), format!("faltan: {}", faltan.join(", ")))
                .con_nota("añade un `caso` para cada una, o un `sino:` final"));
        }
        for (cond, cuerpo) in ramas.into_iter().rev() {
            resto = vec![Sent::Si(cond, cuerpo, resto)];
        }
        resto
    }

    fn condicion(&mut self, e: &ast::Expr, amb: &mut Ambito) -> Expr {
        let (h, t) = self.expr(e, amb);
        if !matches!(t, Tipo::Booleano | Tipo::Error) {
            self.error(Diagnostico::new("la condición debe ser booleano", e.span.clone(), format!("esto es {t}"))
                .con_nota("Rau no convierte valores a verdadero/falso de forma implícita; compara explícitamente, por ejemplo `x != 0`"));
        }
        h
    }

    fn sentencia(&mut self, s: &ast::Sentencia, amb: &mut Ambito) -> Option<Sent> {
        Some(match &s.kind {
            SentenciaK::Pasar => return None,
            SentenciaK::Expr(e) => Sent::Expr(self.expr(e, amb).0),
            SentenciaK::Asignar { nombre, nombre_span, tipo, op, valor } => {
                // `x += v` es azúcar de `x = x + v`.
                let valor = match op {
                    Some(op) => ast::Expr {
                        span: nombre_span.start..valor.span.end,
                        kind: ExprK::Binaria(*op, Box::new(ast::Expr { kind: ExprK::Var(nombre.clone()), span: nombre_span.clone() }), Box::new(valor.clone())),
                    },
                    None => valor.clone(),
                };
                // Dentro de una clase, un campo o una propiedad del tipo base (si no hay una variable local con ese nombre).
                if tipo.is_none() {
                    if let Some(s) = self.asignar_de_clase(nombre, &valor, nombre_span, amb) {
                        return s;
                    }
                }
                if !amb.locales.contains_key(nombre) && self.consts.contains_key(nombre) {
                    self.error(Diagnostico::new(format!("`{nombre}` es una constante y no se puede cambiar"), nombre_span.clone(), "no se puede asignar")
                        .con_nota("si necesitas un valor que cambie, usa una variable con otro nombre"));
                    return None;
                }
                // Una local tapa a la global; si no hay local, `x = ...` cambia la global.
                let global = if amb.locales.contains_key(nombre) { None } else { self.globales.get(nombre).copied() };
                let esperado = amb.locales.get(nombre).map(|&(_, t)| t).or(global.map(|g| g.1)).or_else(|| tipo.as_ref().and_then(|a| self.buscar_tipo(&a.nombre)));
                let (h, t_valor) = self.expr_con_esperado(&valor, amb, esperado);
                let h = if op.is_some() {
                    match extender_si_lista(h) {
                        Ok(extender) => return Some(Sent::Expr(extender)),
                        Err(h) => h,
                    }
                } else {
                    h
                };
                match amb.locales.get(nombre).copied() {
                    Some((ranura, t_var)) => {
                        if let Some(a) = tipo {
                            self.error(Diagnostico::new(format!("la variable `{nombre}` ya existe"), a.span.clone(), "no se puede volver a declarar con otro tipo")
                                .con_nota(format!("para cambiar su valor escribe `{nombre} = ...`")));
                        }
                        let h = self.coaccionar(h, t_valor, t_var, &valor.span, || format!("la variable `{nombre}` es de tipo {t_var} y no puede cambiar de tipo"));
                        Sent::Asignar(ranura, h)
                    }
                    None if global.is_some() => {
                        let (indice, t_var) = global.expect("comprobado en la guarda");
                        if let Some(a) = tipo {
                            self.error(Diagnostico::new(format!("la variable global `{nombre}` ya existe"), a.span.clone(), "no se puede volver a declarar con otro tipo")
                                .con_nota(format!("para cambiar su valor escribe `{nombre} = ...`")));
                        }
                        let h = self.coaccionar(h, t_valor, t_var, &valor.span, || format!("la variable `{nombre}` es de tipo {t_var} y no puede cambiar de tipo"));
                        Sent::AsignarGlobal(indice, t_var, h, false)
                    }
                    None => {
                        let (h, t) = match tipo {
                            Some(a) => {
                                let t = self.tipo_anot(a);
                                (self.coaccionar(h, t_valor, t, &valor.span, || format!("`{nombre}` se declaró como {t}")), t)
                            }
                            None => (h, t_valor),
                        };
                        if t == Tipo::Nada {
                            self.error(Diagnostico::new("no se puede guardar `nada` en una variable", valor.span.clone(), "esta expresión no produce ningún valor"));
                        }
                        Sent::Asignar(amb.declarar(nombre, t), h)
                    }
                }
            }
            SentenciaK::Si { ramas, sino } => {
                let mut resto = sino.as_ref().map(|b| self.bloque(b, amb)).unwrap_or_default();
                let ramas: Vec<_> = ramas.iter().map(|(c, b)| (self.condicion(c, amb), self.bloque(b, amb))).collect();
                // `si / sino si / sino` se convierte en `si`s anidados.
                for (cond, cuerpo) in ramas.into_iter().rev() {
                    resto = vec![Sent::Si(cond, cuerpo, resto)];
                }
                resto.pop().expect("al menos una rama")
            }
            SentenciaK::Segun { sujeto, casos, sino } => return self.segun(s, sujeto, casos, sino.as_deref(), amb),
            SentenciaK::Mientras { cond, cuerpo } => {
                let c = self.condicion(cond, amb);
                amb.bucles += 1;
                let b = self.bloque(cuerpo, amb);
                amb.bucles -= 1;
                Sent::Mientras(c, b)
            }
            SentenciaK::AsignarCampo { destino, op, valor } => {
                let ExprK::Campo(obj, nombre, nspan) = &destino.kind else { unreachable!("el parser solo crea AsignarCampo con un campo") };
                // `modulo.global = valor`
                if let Some(modulo) = self.nombre_de_modulo(obj, amb) {
                    if !self.modulos[&modulo].contains(nombre) || !(self.globales.contains_key(nombre) || self.consts.contains_key(nombre)) {
                        self.error(Diagnostico::new(format!("`{modulo}.{nombre}` no es una variable global"), destino.span.clone(), "solo se pueden asignar las variables `global` de un módulo"));
                        return None;
                    }
                    let kind = SentenciaK::Asignar { nombre: nombre.clone(), nombre_span: nspan.clone(), tipo: None, op: *op, valor: valor.clone() };
                    return self.sentencia(&ast::Sentencia { kind, span: s.span.clone() }, amb);
                }
                let objetivo = self.campo(obj, nombre, nspan, amb);
                let esperado = objetivo.as_ref().map(|o| match o { Acceso::Campo(_, _, _, t) | Acceso::Propiedad(_, _, _, _, t) => *t });
                let (hv, tv) = self.expr_con_esperado(valor, amb, esperado);
                let pos = Pos::de(&destino.span);
                let (ho, to, indice, tc) = match objetivo? {
                    Acceso::Campo(ho, to, indice, tc) => (ho, to, indice, tc),
                    Acceso::Propiedad(ho, to, leer, poner, tp) => {
                        if tv == Tipo::Error { return None; }
                        // `n.x = v` o `n.x += v` sobre un objeto externo: el objeto se calcula una sola vez.
                        let tmp = amb.declarar(&format!("%objeto{}", amb.tipos.len()), to);
                        let (nuevo, tn) = match op {
                            None => (hv, tv),
                            Some(op) => {
                                let actual = self.externa(leer, vec![Expr::Local(tmp)], tp, pos);
                                self.binaria(*op, actual, tp, hv, tv, &(destino.span.start..valor.span.end))
                            }
                        };
                        if tn == Tipo::Error { return None; }
                        let nuevo = self.coaccionar(nuevo, tn, tp, &valor.span, || format!("la propiedad `{nombre}` es de tipo {tp}"));
                        return Some(Sent::Bloque(vec![Sent::Asignar(tmp, ho), Sent::Expr(self.externa(poner, vec![Expr::Local(tmp), nuevo], Tipo::Nada, pos))]));
                    }
                };
                if tv == Tipo::Error { return None; }
                let Some(op) = op else {
                    let hv = self.coaccionar(hv, tv, tc, &valor.span, || format!("el campo `{nombre}` es de tipo {tc}"));
                    return Some(Sent::AsignarCampo { objeto: ho, indice, tipo: tc, valor: hv, pos });
                };
                // `p.x += v`: el objeto se calcula una sola vez, en una variable oculta. Si ya es una variable local no
                // hace falta (nada de lo que se calcula entremedias puede cambiarla), y así no se cuenta otra referencia.
                let (tmp, previa) = match ho {
                    Expr::Local(r) => (r, None),
                    ho => {
                        let tmp = amb.declarar(&format!("%objeto{}", amb.tipos.len()), to);
                        (tmp, Some(Sent::Asignar(tmp, ho)))
                    }
                };
                let actual = Expr::Campo(Box::new(Expr::Local(tmp)), indice, tc, pos);
                let (nuevo, tn) = self.binaria(*op, actual, tc, hv, tv, &(destino.span.start..valor.span.end));
                if tn == Tipo::Error { return None; }
                let cambio = match extender_si_lista(nuevo) {
                    Ok(extender) => Sent::Expr(extender),
                    Err(nuevo) => {
                        let nuevo = self.coaccionar(nuevo, tn, tc, &valor.span, || format!("el campo `{nombre}` es de tipo {tc}"));
                        Sent::AsignarCampo { objeto: Expr::Local(tmp), indice, tipo: tc, valor: nuevo, pos }
                    }
                };
                match previa {
                    Some(previa) => Sent::Bloque(vec![previa, cambio]),
                    None => cambio,
                }
            }
            SentenciaK::AsignarIndice { destino, op, valor } => {
                let ExprK::Indice(l, i) = &destino.kind else { unreachable!("el parser solo crea AsignarIndice con un índice") };
                let objetivo = self.indice(l, i, amb);
                // Una lista o un diccionario vacíos toman el tipo de lo que guarda el contenedor (`d[k] = []`).
                let (hv, tv) = self.expr_con_esperado(valor, amb, objetivo.as_ref().map(|o| o.2));
                let (hl, hi, elem, tc, tk) = objetivo?;
                if tv == Tipo::Error { return None; }
                let pos = Pos::de(&destino.span);
                let que = if tc.es_diccionario() { "el diccionario" } else { "la lista" };
                let Some(op) = op else {
                    let hv = self.coaccionar(hv, tv, elem, &valor.span, || format!("{que} guarda valores de tipo {elem}"));
                    return Some(Sent::AsignarIndice { lista: hl, indice: hi, valor: hv, pos });
                };
                // `a[i] += v`: el contenedor y el índice se calculan una sola vez, en variables ocultas. Si ya son una
                // variable local y otra (o un número) no hacen falta: nada de lo que se calcula entremedias puede
                // cambiarlas, y así no se cuenta otra referencia a la lista.
                let directo = matches!(hl, Expr::Local(_)) && matches!(hi, Expr::Local(_) | Expr::Entero(_)) && tk == Tipo::Entero;
                let (el, ei, previas) = if directo {
                    (hl, hi, Vec::new())
                } else {
                    let (tl, ti) = (amb.declarar(&format!("%lista{}", amb.tipos.len()), tc), amb.declarar(&format!("%indice{}", amb.tipos.len()), tk));
                    (Expr::Local(tl), Expr::Local(ti), vec![Sent::Asignar(tl, hl), Sent::Asignar(ti, hi)])
                };
                let actual = Expr::Indice(Box::new(el.clone()), Box::new(ei.clone()), elem, pos);
                let (nuevo, tn) = self.binaria(*op, actual, elem, hv, tv, &(destino.span.start..valor.span.end));
                if tn == Tipo::Error { return None; }
                let cambio = match extender_si_lista(nuevo) {
                    Ok(extender) => Sent::Expr(extender),
                    Err(nuevo) => {
                        let nuevo = self.coaccionar(nuevo, tn, elem, &valor.span, || format!("{que} guarda valores de tipo {elem}"));
                        Sent::AsignarIndice { lista: el, indice: ei, valor: nuevo, pos }
                    }
                };
                if directo { cambio } else { Sent::Bloque(previas.into_iter().chain([cambio]).collect()) }
            }
            SentenciaK::Para { var, iter, cuerpo, paralelo: true, .. } => return self.para_paralelo(s, var, iter, cuerpo, amb),
            SentenciaK::Para { var, var_span, iter, cuerpo, paralelo: false } => {
                enum Iteracion { Rango(Expr, Expr), Lista(Expr, Tipo) }
                // `para clave, valor en d:`: el diccionario (en una variable oculta), la segunda variable y su tipo.
                let mut pares: Option<(u32, Expr, &String, &Span, Tipo)> = None;
                let iteracion = match &iter.kind {
                    ExprK::Llamada { nombre, nombre_span, args } if nombre == "para" => {
                        let ExprK::Var(segunda) = &args[0].kind else { unreachable!("el parser pone ahí la segunda variable") };
                        let (h, t) = self.expr(&args[1], amb);
                        match t.dic_tipos() {
                            Some(_) if segunda == var => {
                                self.error(Diagnostico::new("las dos variables de `para` deben tener nombres distintos", nombre_span.clone(), format!("`{var}` otra vez")));
                                None
                            }
                            Some((tk, tv)) => {
                                let oculto = amb.declarar(&format!("%dic{}", amb.tipos.len()), t);
                                pares = Some((oculto, h, segunda, nombre_span, tv));
                                let claves = Tipo::lista_de(tk).expect("las claves son entero o texto");
                                Some(Iteracion::Lista(Expr::Lib(Lib::Claves, vec![Expr::Local(oculto)], claves, Pos::de(&iter.span)), claves))
                            }
                            None => {
                                if t != Tipo::Error {
                                    let nota = if t.es_lista() { "con una lista: `para i en rango(largo(lista)):` y dentro `lista[i]`" } else { "ejemplo: `para nombre, edad en edades:`" };
                                    self.error(Diagnostico::new("`para` con dos variables recorre las claves y los valores de un diccionario", args[1].span.clone(), format!("esto es {t}")).con_nota(nota));
                                }
                                None
                            }
                        }
                    }
                    ExprK::Llamada { nombre, args, .. } if nombre == "rango" && (1..=2).contains(&args.len()) => {
                        let mut hs: Vec<Expr> = args.iter().map(|a| {
                            let (h, t) = self.expr(a, amb);
                            if !matches!(t, Tipo::Entero | Tipo::Error) {
                                self.error(Diagnostico::new("los límites de `rango` deben ser enteros", a.span.clone(), format!("esto es {t}")));
                            }
                            h
                        }).collect();
                        if hs.len() == 1 { hs.insert(0, Expr::Entero(0)); }
                        let hasta = hs.pop().unwrap();
                        Some(Iteracion::Rango(hs.pop().unwrap(), hasta))
                    }
                    ExprK::Llamada { nombre, args, .. } if nombre == "rango" => {
                        self.error(Diagnostico::new(format!("`rango` espera 1 o 2 argumentos, pero recibe {}", args.len()), iter.span.clone(), "número de argumentos incorrecto")
                            .con_nota("ejemplos: `rango(10)` o `rango(2, 10)`"));
                        None
                    }
                    _ => {
                        let (h, t) = self.expr(iter, amb);
                        match t {
                            Tipo::Error => None,
                            t if t.es_lista() => Some(Iteracion::Lista(h, t)),
                            // Sobre un diccionario se recorren sus claves (una copia, así se puede modificar dentro del bucle).
                            t if t.es_diccionario() => {
                                let claves = Tipo::lista_de(t.dic_tipos().expect("es un diccionario").0).expect("las claves son entero o texto");
                                Some(Iteracion::Lista(Expr::Lib(Lib::Claves, vec![h], claves, Pos::de(&iter.span)), claves))
                            }
                            _ => {
                                let nota = if t == Tipo::Texto { "para recorrer las letras de un texto: `para letra en letras(texto):`" } else { "ejemplos: `para i en rango(10):` o `para x en numeros:`" };
                                self.error(Diagnostico::new("`para` solo funciona con `rango(...)`, una lista o un diccionario", iter.span.clone(), format!("esto es {t}"))
                                    .con_nota(nota));
                                None
                            }
                        }
                    }
                };
                let tipo_var = match &iteracion {
                    Some(Iteracion::Lista(_, t)) => t.elemento().unwrap_or(Tipo::Error),
                    _ => Tipo::Entero,
                };
                let ranura = match amb.locales.get(var).copied() {
                    Some((r, t)) if t == tipo_var || t == Tipo::Error => r,
                    Some((r, t)) => {
                        self.error(Diagnostico::new(format!("la variable `{var}` es de tipo {t}"), var_span.clone(), format!("la variable de `para` debe ser {tipo_var}")));
                        r
                    }
                    None => amb.declarar(var, tipo_var),
                };
                let ranura_valor = pares.as_ref().map(|(_, _, segunda, segunda_span, tv)| match amb.locales.get(*segunda).copied() {
                    Some((r, t)) if t == *tv || t == Tipo::Error => r,
                    Some((r, t)) => {
                        self.error(Diagnostico::new(format!("la variable `{segunda}` es de tipo {t}"), (*segunda_span).clone(), format!("aquí debe ser {tv}, como los valores del diccionario")));
                        r
                    }
                    None => amb.declarar(segunda, *tv),
                });
                amb.bucles += 1;
                let mut cuerpo = self.bloque(cuerpo, amb);
                amb.bucles -= 1;
                match iteracion? {
                    Iteracion::Rango(desde, hasta) => Sent::ParaRango { var: ranura, desde, hasta, cuerpo },
                    Iteracion::Lista(lista, t) => {
                        let oculta = amb.declarar(&format!("%para{}", amb.tipos.len()), t);
                        let mut previas = Vec::new();
                        if let (Some((oculto, dic, _, _, tv)), Some(valor)) = (pares, ranura_valor) {
                            // Cada vuelta empieza con `valor = d[clave]`.
                            let leer = Expr::Indice(Box::new(Expr::Local(oculto)), Box::new(Expr::Local(ranura)), tv, Pos::de(&iter.span));
                            cuerpo.insert(0, Sent::Asignar(valor, leer));
                            previas.push(Sent::Asignar(oculto, dic));
                        }
                        previas.extend([Sent::Asignar(oculta, lista), Sent::ParaLista { var: ranura, oculta, cuerpo }]);
                        Sent::Bloque(previas)
                    }
                }
            }
            SentenciaK::Devolver(valor) => {
                if amb.es_principal {
                    self.error(Diagnostico::new("`devolver` solo se puede usar dentro de una función", s.span.clone(), "fuera de cualquier función"));
                    return None;
                }
                let r = amb.retorno;
                match valor {
                    None if matches!(r, Tipo::Nada | Tipo::Error) => Sent::Devolver(None),
                    None => {
                        self.error(Diagnostico::new(format!("se esperaba devolver un valor de tipo {r}"), s.span.clone(), "falta el valor"));
                        Sent::Devolver(None)
                    }
                    Some(e) => {
                        let (h, t) = self.expr_con_esperado(e, amb, Some(r));
                        if r == Tipo::Nada {
                            self.error(Diagnostico::new("esta función no declara un valor de retorno", e.span.clone(), "valor inesperado")
                                .con_nota("declara el tipo de retorno, por ejemplo: `func nombre(...) -> entero:`"));
                        }
                        let h = self.coaccionar(h, t, r, &e.span, || format!("la función devuelve {r}"));
                        Sent::Devolver(Some(h))
                    }
                }
            }
            SentenciaK::Romper | SentenciaK::Continuar => {
                let es_romper = matches!(s.kind, SentenciaK::Romper);
                if amb.bucles == 0 {
                    let p = if es_romper { "romper" } else { "continuar" };
                    self.error(Diagnostico::new(format!("`{p}` fuera de un bucle"), s.span.clone(), "solo vale dentro de `mientras` o `para`"));
                }
                if es_romper { Sent::Romper } else { Sent::Continuar }
            }
        })
    }

    /// Como `expr`, pero una lista vacía `[]` toma el tipo que se espera en ese sitio.
    fn expr_con_esperado(&mut self, e: &ast::Expr, amb: &mut Ambito, esperado: Option<Tipo>) -> (Expr, Tipo) {
        match &e.kind {
            ExprK::Lista(elementos) => self.lista_literal(elementos, &e.span, amb, esperado),
            ExprK::Dic(pares) => self.dic_literal(pares, &e.span, amb, esperado),
            _ => self.expr(e, amb),
        }
    }

    /// Comprueba `objeto.campo`: devuelve el objeto, su tipo, el índice del campo y el tipo del campo.
    fn campo(&mut self, obj: &ast::Expr, nombre: &str, nspan: &Span, amb: &mut Ambito) -> Option<Acceso> {
        let (ho, to) = self.expr(obj, amb);
        if to == Tipo::Error {
            return None;
        }
        if let Some(t) = juegos::es_externo(to) {
            let (leer, poner, tp) = self.propiedad_externa(t, nombre, nspan)?;
            return Some(Acceso::Propiedad(ho, to, leer, poner, tp));
        }
        let Tipo::Estructura(estr) = to else {
            self.error(Diagnostico::new(format!("solo las estructuras tienen campos, y esto es {to}"), obj.span.clone(), "no tiene campos").con_nota(pistas::nota_de_miembro(nombre)));
            return None;
        };
        if self.estructuras[estr].con_datos() {
            self.error(Diagnostico::new(format!("`{estr}` es una enumeración: sus datos no se leen con `.`"), nspan.clone(), "no tiene campos")
                .con_nota(format!("usa `segun`, por ejemplo `caso {estr}.{}(...):`", self.estructuras[estr].variantes[0].0)));
            return None;
        }
        let campos = &self.estructuras[estr].campos;
        let Some(i) = campos.iter().position(|(n, _)| n == nombre) else {
            let lista: Vec<&str> = campos.iter().map(|(n, _)| n.as_str()).collect();
            let d = Diagnostico::new(format!("la estructura `{estr}` no tiene el campo `{nombre}`"), nspan.clone(), "campo desconocido")
                .con_nota(format!("sus campos son: {}", lista.join(", ")));
            self.error(d);
            return None;
        };
        Some(Acceso::Campo(ho, to, i as u32, campos[i].1))
    }

    fn lista_literal(&mut self, elementos: &[ast::Expr], span: &Span, amb: &mut Ambito, esperado: Option<Tipo>) -> (Expr, Tipo) {
        let error = (Expr::Entero(0), Tipo::Error);
        let esperado = esperado.filter(|t| t.es_lista());
        if elementos.is_empty() {
            return match esperado {
                Some(t) => (Expr::Lista(Vec::new(), t), t),
                None => {
                    self.error(Diagnostico::new("no se puede saber el tipo de una lista vacía", span.clone(), "falta el tipo de sus elementos")
                        .con_nota("indícalo al guardarla, por ejemplo: `numeros: lista[entero] = []`"));
                    error
                }
            };
        }
        let esperado_elem = esperado.and_then(|t| t.elemento());
        // Sin tipo esperado, un `[]` o `{}` dentro de la lista toma el de los demás elementos (`[[1], []]`). Se miran
        // al final porque no tienen efectos: el orden de evaluación de lo demás no cambia.
        let vacio = |e: &ast::Expr| matches!(&e.kind, ExprK::Lista(v) if v.is_empty()) || matches!(&e.kind, ExprK::Dic(v) if v.is_empty());
        let primeros: Vec<_> = elementos.iter()
            .map(|e| (esperado_elem.is_some() || !vacio(e)).then(|| self.expr_con_esperado(e, amb, esperado_elem)))
            .collect();
        let guia = esperado_elem.or_else(|| primeros.iter().flatten().map(|(_, t)| *t).find(|t| *t != Tipo::Error));
        let hs: Vec<_> = primeros.into_iter().zip(elementos)
            .map(|(h, e)| (h.unwrap_or_else(|| self.expr_con_esperado(e, amb, guia)), &e.span))
            .collect();
        if hs.iter().any(|((_, t), _)| *t == Tipo::Error) {
            return error;
        }
        // Tipo de los elementos: el esperado, o el del primero (con enteros y decimales mezclados gana decimal).
        let mut elem = esperado.and_then(|t| t.elemento()).unwrap_or(hs[0].0.1);
        if esperado.is_none() && elem == Tipo::Entero && hs.iter().any(|((_, t), _)| *t == Tipo::Decimal) {
            elem = Tipo::Decimal;
        }
        let Some(tipo_lista) = Tipo::lista_de(elem) else {
            self.error(Diagnostico::new(format!("una lista no puede contener valores de tipo {elem}"), hs[0].1.clone(), "tipo no permitido en listas")
                .con_nota("los elementos pueden ser entero, decimal, texto, booleano, una estructura u otra lista"));
            return error;
        };
        let items = hs.into_iter().map(|((h, t), sp)| self.coaccionar(h, t, elem, sp, || format!("los elementos de esta lista son de tipo {elem}"))).collect();
        (Expr::Lista(items, tipo_lista), tipo_lista)
    }

    /// Un diccionario literal `{clave: valor, ...}`; el vacío `{}` toma el tipo que se espera en ese sitio.
    fn dic_literal(&mut self, pares: &[(ast::Expr, ast::Expr)], span: &Span, amb: &mut Ambito, esperado: Option<Tipo>) -> (Expr, Tipo) {
        let error = (Expr::Entero(0), Tipo::Error);
        let esperado = esperado.and_then(|t| t.dic_tipos());
        if pares.is_empty() {
            return match esperado.and_then(|(k, v)| Tipo::diccionario_de(k, v)) {
                Some(t) => (Expr::Dic(Vec::new(), t), t),
                None => {
                    self.error(Diagnostico::new("no se puede saber el tipo de un diccionario vacío", span.clone(), "falta el tipo de sus claves y valores")
                        .con_nota("indícalo al guardarlo, por ejemplo: `edades: diccionario[texto, entero] = {}`"));
                    error
                }
            };
        }
        let hs: Vec<_> = pares.iter()
            .map(|(k, v)| ((self.expr_con_esperado(k, amb, esperado.map(|e| e.0)), &k.span), (self.expr_con_esperado(v, amb, esperado.map(|e| e.1)), &v.span)))
            .collect();
        if hs.iter().any(|((k, _), (v, _))| k.1 == Tipo::Error || v.1 == Tipo::Error) {
            return error;
        }
        // Tipos: los esperados, o los del primer par (con enteros y decimales mezclados en los valores gana decimal).
        let (tk, mut tv) = esperado.unwrap_or((hs[0].0.0.1, hs[0].1.0.1));
        if esperado.is_none() && tv == Tipo::Entero && hs.iter().any(|(_, (v, _))| v.1 == Tipo::Decimal) {
            tv = Tipo::Decimal;
        }
        let Some(tipo) = Tipo::diccionario_de(tk, tv) else {
            self.error(Diagnostico::new(format!("un diccionario no puede tener claves {tk} con valores {tv}"), span.clone(), "tipos no permitidos")
                .con_nota("las claves son entero o texto; los valores pueden ser entero, decimal, texto, booleano, listas, estructuras u otros diccionarios"));
            return error;
        };
        let mut items = Vec::new();
        for (((hk, tk0), sk), ((hv, tv0), sv)) in hs {
            let hk = self.coaccionar(hk, tk0, tk, sk, || format!("las claves de este diccionario son de tipo {tk}"));
            let hv = self.coaccionar(hv, tv0, tv, sv, || format!("los valores de este diccionario son de tipo {tv}"));
            items.push((hk, hv));
        }
        (Expr::Dic(items, tipo), tipo)
    }

    /// Comprueba `lista[indice]` o `diccionario[clave]`: devuelve el contenedor, el índice, el tipo del elemento,
    /// el tipo del contenedor y el del índice.
    fn indice(&mut self, l: &ast::Expr, i: &ast::Expr, amb: &mut Ambito) -> Option<(Expr, Expr, Tipo, Tipo, Tipo)> {
        let (hl, tl) = self.expr(l, amb);
        let (hi, ti) = self.expr(i, amb);
        if tl == Tipo::Error || ti == Tipo::Error {
            return None;
        }
        if let Some((tk, tv)) = tl.dic_tipos() {
            let hi = self.coaccionar(hi, ti, tk, &i.span, || format!("las claves de este diccionario son de tipo {tk}"));
            return Some((hl, hi, tv, tl, tk));
        }
        let Some(elem) = tl.elemento() else {
            let error = Diagnostico::new(format!("no se puede indexar un valor de tipo {tl}"), l.span.clone(), "esto no es una lista");
            self.error(if tl == Tipo::Texto { error.con_nota("para leer una letra de un texto: `letras(texto)[i]`") } else { error });
            return None;
        };
        if ti != Tipo::Entero {
            self.error(Diagnostico::new("el índice de una lista debe ser entero", i.span.clone(), format!("esto es {ti}")));
            return None;
        }
        Some((hl, hi, elem, tl, Tipo::Entero))
    }

    /// Comprueba que una función matemática recibe `n` argumentos numéricos.
    fn args_numericos(&mut self, nombre: &str, args: &[ast::Expr], n: usize, span: &Span, amb: &mut Ambito) -> Option<Vec<(Expr, Tipo)>> {
        if args.len() != n {
            self.error(Diagnostico::new(format!("`{nombre}` espera {}, pero recibe {}", pistas::cuantos(n, "argumento"), args.len()), span.clone(), "número de argumentos incorrecto"));
            return None;
        }
        let a: Vec<_> = args.iter().map(|x| (self.expr(x, amb), &x.span)).collect();
        let mut ok = true;
        for ((_, t), sp) in &a {
            if !t.es_numero() && *t != Tipo::Error {
                self.error(Diagnostico::new(format!("`{nombre}` solo funciona con números"), (*sp).clone(), format!("esto es {t}")));
                ok = false;
            }
            ok &= *t != Tipo::Error;
        }
        ok.then(|| a.into_iter().map(|(h, _)| h).collect())
    }

    fn un_argumento(&mut self, nombre: &str, args: &[ast::Expr], span: &Span, amb: &mut Ambito) -> (Expr, Tipo) {
        if args.len() != 1 {
            self.error(Diagnostico::new(format!("`{nombre}` espera 1 argumento, pero recibe {}", args.len()), span.clone(), "número de argumentos incorrecto"));
            return (Expr::Entero(0), Tipo::Error);
        }
        let (h, t) = self.expr(&args[0], amb);
        if t == Tipo::Nada {
            self.error(Diagnostico::new(format!("`{nombre}` no acepta `nada`"), args[0].span.clone(), "esta expresión no produce ningún valor"));
        }
        (h, t)
    }

    fn expr(&mut self, e: &ast::Expr, amb: &mut Ambito) -> (Expr, Tipo) {
        let error = (Expr::Entero(0), Tipo::Error);
        match self.calificada(e, amb) {
            Calificada::No => {}
            Calificada::Error => return error,
            Calificada::Si(e2) => {
                // Una variable local con el mismo nombre no debe tapar a la constante o global del módulo.
                if let ExprK::Var(n) = &e2.kind {
                    if let Some((h, t)) = self.consts.get(n) {
                        return (h.clone(), *t);
                    }
                    if let Some(&(i, t)) = self.globales.get(n) {
                        return (Expr::Global(i, t), t);
                    }
                }
                return self.expr(&e2, amb);
            }
        }
        match &e.kind {
            ExprK::Entero(n) => (Expr::Entero(*n), Tipo::Entero),
            ExprK::Decimal(x) => (Expr::Decimal(*x), Tipo::Decimal),
            ExprK::Texto(s) => (Expr::Texto(s.as_str().into()), Tipo::Texto),
            ExprK::Bool(b) => (Expr::Bool(*b), Tipo::Booleano),
            ExprK::Var(n) if !amb.locales.contains_key(n) && self.clase.is_some() && self.nombre_de_clase(n, &e.span, amb).is_some() => {
                self.nombre_de_clase(n, &e.span, amb).expect("comprobado en la guarda")
            }
            ExprK::Var(n) => match amb.locales.get(n) {
                Some(&(r, t)) => (Expr::Local(r), t),
                None if self.consts.contains_key(n) => {
                    let (h, t) = &self.consts[n];
                    (h.clone(), *t)
                }
                None if self.globales.contains_key(n) => {
                    let (i, t) = self.globales[n];
                    (Expr::Global(i, t), t)
                }
                None if CONSTANTES_ESTANDAR.iter().any(|(c, _)| c == n) => {
                    let valor = CONSTANTES_ESTANDAR.iter().find(|(c, _)| c == n).expect("comprobado en la guarda").1;
                    (Expr::Decimal(valor), Tipo::Decimal)
                }
                None => {
                    let mut d = Diagnostico::new(format!("la variable `{n}` no está definida"), e.span.clone(), "nombre desconocido");
                    if self.enums.contains_key(n) {
                        d = d.con_nota(format!("`{n}` es una enumeración; para usar una variante escribe `{n}.variante`"));
                    } else if self.firmas.contains_key(n) {
                        d = d.con_nota(format!("`{n}` es una función; para llamarla escribe `{n}(...)`"));
                    } else if self.modulos.contains_key(n) {
                        d = d.con_nota(format!("`{n}` es un módulo; para usar algo de él escribe `{n}.nombre`"));
                    } else if let Some(nota) = pistas::nota_de_traduccion(n) {
                        d = d.con_nota(nota);
                    } else if let Some(nota) = pistas::nota_de_parecido(
                        n,
                        amb.locales.keys().chain(self.consts.keys()).chain(self.globales.keys()).map(String::as_str).chain(CONSTANTES_ESTANDAR.iter().map(|(c, _)| *c)),
                    ) {
                        d = d.con_nota(nota);
                    } else if !amb.es_principal {
                        d = d.con_nota("las funciones no ven las variables del nivel superior; pásala como parámetro o declárala con `global`");
                    }
                    self.error(d);
                    error
                }
            },
            ExprK::Llamada { nombre, nombre_span, args } => match if self.propias.contains(nombre) { "" } else { nombre.as_str() } {
                "retrollamada" => self.retrollamada(args, &e.span),
                "avisar" => self.avisar(args, &e.span, amb),
                "esperar" if self.ext.esperar.is_some() => {
                    // La implementa el programa: es una función más.
                    if args.len() != 1 {
                        self.error(Diagnostico::new(format!("`esperar` espera 1 argumento, pero recibe {}", args.len()), e.span.clone(), "número de argumentos incorrecto"));
                        return error;
                    }
                    let (h, t) = self.expr_con_esperado(&args[0], amb, Some(Tipo::Decimal));
                    let h = self.coaccionar(h, t, Tipo::Decimal, &args[0].span, || "el argumento 1 de `esperar` es de tipo decimal".to_string());
                    (Expr::Llamar(self.ext.esperar.expect("comprobado"), vec![h]), Tipo::Nada)
                }
                "imprimir" => {
                    let hs = args.iter().map(|a| {
                        let (h, t) = self.expr(a, amb);
                        if t == Tipo::Nada {
                            self.error(Diagnostico::new("no se puede imprimir `nada`", a.span.clone(), "esta expresión no produce ningún valor"));
                        }
                        self.comprobar_imprimible(t, &a.span);
                        self.a_texto_si_enum(h, t)
                    }).collect();
                    (Expr::Imprimir(hs), Tipo::Nada)
                }
                "texto" => {
                    let (h, t) = self.un_argumento("texto", args, &e.span, amb);
                    self.comprobar_imprimible(t, &e.span);
                    match self.a_texto_si_enum(h, t) {
                        h @ Expr::EnumATexto(..) => (h, Tipo::Texto),
                        h => (Expr::ATexto(Box::new(h)), Tipo::Texto),
                    }
                }
                "entero" | "decimal" => {
                    let (h, t) = self.un_argumento(nombre, args, &e.span, amb);
                    if matches!(t, Tipo::Error | Tipo::Nada) { return error; }
                    // `entero(objeto_del_anfitrion)` da su manejador, que es el mismo valor (ver `docs/NATIVO.md`).
                    if nombre == "entero" && matches!(t, Tipo::Externo(_)) { return (h, Tipo::Entero); }
                    // Solo se convierten números, textos y booleanos; `entero(variante)` da el índice de la variante.
                    if !(t.es_numero() || matches!(t, Tipo::Texto | Tipo::Booleano) || (nombre == "entero" && matches!(t, Tipo::Enumeracion(_)))) {
                        self.error(Diagnostico::new(format!("`{nombre}` no puede convertir un valor de tipo {t}"), args[0].span.clone(), "solo se convierten números, textos y booleanos"));
                        return error;
                    }
                    let pos = Pos::de(&e.span);
                    if nombre == "entero" { (Expr::AEntero(Box::new(h), t, pos), Tipo::Entero) } else { (Expr::ADecimal(Box::new(h), t, pos), Tipo::Decimal) }
                }
                "largo" => {
                    let (h, t) = self.un_argumento("largo", args, &e.span, amb);
                    if t == Tipo::Error { return error; }
                    if t == Tipo::Texto {
                        return (Expr::Lib(Lib::LargoTexto, vec![h], Tipo::Entero, Pos::de(&e.span)), Tipo::Entero);
                    }
                    if !t.es_lista() && !t.es_diccionario() {
                        self.error(Diagnostico::new("`largo` solo funciona con textos, listas y diccionarios", args[0].span.clone(), format!("esto es {t}")));
                        return error;
                    }
                    (Expr::Largo(Box::new(h)), Tipo::Entero)
                }
                "agregar" => {
                    if args.len() != 2 {
                        self.error(Diagnostico::new(format!("`agregar` espera 2 argumentos (la lista y el valor), pero recibe {}", args.len()), e.span.clone(), "número de argumentos incorrecto"));
                        return error;
                    }
                    let (hl, tl) = self.expr(&args[0], amb);
                    let (hv, tv) = self.expr_con_esperado(&args[1], amb, tl.elemento());
                    let Some(elem) = tl.elemento() else {
                        if tl != Tipo::Error {
                            self.error(Diagnostico::new("`agregar` necesita una lista como primer argumento", args[0].span.clone(), format!("esto es {tl}")));
                        }
                        return error;
                    };
                    let hv = self.coaccionar(hv, tv, elem, &args[1].span, || format!("la lista guarda valores de tipo {elem}"));
                    (Expr::Agregar(Box::new(hl), Box::new(hv)), Tipo::Nada)
                }
                "suma" => {
                    let (h, t) = self.un_argumento("suma", args, &e.span, amb);
                    if t == Tipo::Error { return error; }
                    let Some(elem @ (Tipo::Entero | Tipo::Decimal)) = t.elemento() else {
                        self.error(Diagnostico::new("`suma` necesita una lista de números", args[0].span.clone(), format!("esto es {t}")));
                        return error;
                    };
                    (Expr::Lib(Lib::Suma, vec![h], elem, Pos::de(&e.span)), elem)
                }
                "sublista" => {
                    if args.len() != 3 {
                        self.error(Diagnostico::new(format!("`sublista` espera 3 argumentos (la lista, desde dónde y hasta dónde), pero recibe {}", args.len()), e.span.clone(), "número de argumentos incorrecto"));
                        return error;
                    }
                    let (hl, tl) = self.expr(&args[0], amb);
                    let (hd, td) = self.expr(&args[1], amb);
                    let (hh, th) = self.expr(&args[2], amb);
                    if tl == Tipo::Error || td == Tipo::Error || th == Tipo::Error { return error; }
                    if !tl.es_lista() {
                        self.error(Diagnostico::new("`sublista` necesita una lista como primer argumento", args[0].span.clone(), format!("esto es {tl}")));
                        return error;
                    }
                    for (k, t) in [(1, td), (2, th)] {
                        if t != Tipo::Entero {
                            self.error(Diagnostico::new("el índice de una lista debe ser entero", args[k].span.clone(), format!("esto es {t}")));
                            return error;
                        }
                    }
                    (Expr::Lib(Lib::Sublista, vec![hl, hd, hh], tl, Pos::de(&e.span)), tl)
                }
                "insertar" => {
                    if args.len() != 3 {
                        self.error(Diagnostico::new(format!("`insertar` espera 3 argumentos (la lista, la posición y el valor), pero recibe {}", args.len()), e.span.clone(), "número de argumentos incorrecto"));
                        return error;
                    }
                    let (hl, tl) = self.expr(&args[0], amb);
                    let (hi, ti) = self.expr(&args[1], amb);
                    let (hv, tv) = self.expr_con_esperado(&args[2], amb, tl.elemento());
                    let Some(elem) = tl.elemento() else {
                        if tl != Tipo::Error {
                            self.error(Diagnostico::new("`insertar` necesita una lista como primer argumento", args[0].span.clone(), format!("esto es {tl}")));
                        }
                        return error;
                    };
                    if ti == Tipo::Error { return error; }
                    if ti != Tipo::Entero {
                        self.error(Diagnostico::new("el índice de una lista debe ser entero", args[1].span.clone(), format!("esto es {ti}")));
                        return error;
                    }
                    let hv = self.coaccionar(hv, tv, elem, &args[2].span, || format!("la lista guarda valores de tipo {elem}"));
                    (Expr::Lib(Lib::Insertar, vec![hl, hi, hv], Tipo::Nada, Pos::de(&e.span)), Tipo::Nada)
                }
                "leer" => {
                    if args.len() > 1 {
                        self.error(Diagnostico::new(format!("`leer` espera como máximo 1 argumento (el mensaje), pero recibe {}", args.len()), e.span.clone(), "número de argumentos incorrecto"));
                        return error;
                    }
                    let mensaje = match args.first() {
                        None => Expr::Texto("".into()),
                        Some(a) => {
                            let (h, t) = self.expr(a, amb);
                            if !matches!(t, Tipo::Texto | Tipo::Error) {
                                self.error(Diagnostico::new("el mensaje de `leer` debe ser un texto", a.span.clone(), format!("esto es {t}")));
                            }
                            h
                        }
                    };
                    (Expr::Leer(Box::new(mensaje), Pos::de(&e.span)), Tipo::Texto)
                }
                "minimo" | "maximo" if args.len() == 1 => {
                    let (h, t) = self.un_argumento(nombre, args, &e.span, amb);
                    if t == Tipo::Error { return error; }
                    let Some(elem @ (Tipo::Entero | Tipo::Decimal)) = t.elemento() else {
                        self.error(Diagnostico::new(format!("`{nombre}` espera 2 números o una lista de números"), args[0].span.clone(), format!("esto es {t}")));
                        return error;
                    };
                    let lib = if nombre == "minimo" { Lib::MinimoLista } else { Lib::MaximoLista };
                    (Expr::Lib(lib, vec![h], elem, Pos::de(&e.span)), elem)
                }
                "abs" | "raiz" | "piso" | "techo" | "redondear" | "potencia" | "minimo" | "maximo"
                | "sen" | "cos" | "tan" | "asen" | "acos" | "atan" | "atan2" => {
                    let n = if matches!(nombre.as_str(), "potencia" | "minimo" | "maximo" | "atan2") { 2 } else { 1 };
                    let Some(mut a) = self.args_numericos(nombre, args, n, &e.span, amb) else { return error };
                    let enteros = a.iter().all(|(_, t)| *t == Tipo::Entero);
                    let m = match (nombre.as_str(), enteros) {
                        ("abs", true) => Mat::AbsEntero,
                        ("abs", false) => Mat::AbsDecimal,
                        ("raiz", _) => Mat::Raiz,
                        ("potencia", true) => Mat::PotEntero,
                        ("potencia", false) => Mat::PotDecimal,
                        ("minimo", true) => Mat::MinEntero,
                        ("minimo", false) => Mat::MinDecimal,
                        ("maximo", true) => Mat::MaxEntero,
                        ("maximo", false) => Mat::MaxDecimal,
                        ("piso", _) => Mat::Piso,
                        ("techo", _) => Mat::Techo,
                        ("sen", _) => Mat::Sen,
                        ("cos", _) => Mat::Cos,
                        ("tan", _) => Mat::Tan,
                        ("asen", _) => Mat::Asen,
                        ("acos", _) => Mat::Acos,
                        ("atan", _) => Mat::Atan,
                        ("atan2", _) => Mat::Atan2,
                        _ => Mat::Redondear,
                    };
                    // Redondear un entero no cambia nada.
                    if enteros && matches!(m, Mat::Piso | Mat::Techo | Mat::Redondear) {
                        return (a.remove(0).0, Tipo::Entero);
                    }
                    let hs = a.into_iter().map(|(h, t)| if !m.args_enteros() && t == Tipo::Entero { entero_a_decimal(h) } else { h }).collect();
                    (Expr::Mat(m, hs, Pos::de(&e.span)), m.resultado())
                }
                "leer_archivo" | "escribir_archivo" | "agregar_archivo" | "existe_archivo" | "mayusculas" | "minusculas" | "recortar"
                | "reemplazar" | "dividir" | "letras" | "empieza_con" | "termina_con" | "posicion" | "subtexto" | "repetir" | "unir" | "aleatorio" | "aleatorio_entre" | "semilla" | "ahora" | "esperar"
                | "tcp_escuchar" | "tcp_puerto" | "tcp_aceptar" | "tcp_leer" | "tcp_enviar" | "tcp_enviar_archivo" | "tcp_cerrar" | "entorno" | "tamano_archivo" | "modificado_archivo" | "http_obtener" | "crear_fecha" | "formatear_fecha" | "tcp_enviar_archivo_gzip" | "http_pedir" | "formatear_fecha_en" | "tcp_esperar"
                | "bytes" | "texto_de_bytes" | "leer_bytes" | "escribir_bytes" | "es_letra" | "es_alfanumerico" | "argumentos_del_programa" | "salir" | "ejecutar_programa" | "crear_carpeta" | "borrar_archivo" | "leer_entrada" | "imprimir_error" | "liberar_ciclos" => {
                    let (l, params, resultado): (Lib, &[Tipo], Tipo) = match nombre.as_str() {
                        "leer_archivo" => (Lib::LeerArchivo, &[Tipo::Texto], Tipo::Texto),
                        "escribir_archivo" => (Lib::EscribirArchivo, &[Tipo::Texto, Tipo::Texto], Tipo::Nada),
                        "agregar_archivo" => (Lib::AgregarArchivo, &[Tipo::Texto, Tipo::Texto], Tipo::Nada),
                        "existe_archivo" => (Lib::ExisteArchivo, &[Tipo::Texto], Tipo::Booleano),
                        "mayusculas" => (Lib::Mayusculas, &[Tipo::Texto], Tipo::Texto),
                        "minusculas" => (Lib::Minusculas, &[Tipo::Texto], Tipo::Texto),
                        "recortar" => (Lib::Recortar, &[Tipo::Texto], Tipo::Texto),
                        "reemplazar" => (Lib::Reemplazar, &[Tipo::Texto, Tipo::Texto, Tipo::Texto], Tipo::Texto),
                        "dividir" => (Lib::Dividir, &[Tipo::Texto, Tipo::Texto], Tipo::ListaTexto),
                        "aleatorio" => (Lib::Aleatorio, &[], Tipo::Decimal),
                        "aleatorio_entre" => (Lib::AleatorioEntre, &[Tipo::Entero, Tipo::Entero], Tipo::Entero),
                        "semilla" => (Lib::Semilla, &[Tipo::Entero], Tipo::Nada),
                        "ahora" => (Lib::Ahora, &[], Tipo::Decimal),
                        "esperar" => (Lib::Esperar, &[Tipo::Decimal], Tipo::Nada),
                        "tcp_escuchar" => (Lib::TcpEscuchar, &[Tipo::Entero], Tipo::Entero),
                        "tcp_puerto" => (Lib::TcpPuerto, &[Tipo::Entero], Tipo::Entero),
                        "tcp_aceptar" => (Lib::TcpAceptar, &[Tipo::Entero], Tipo::Entero),
                        "tcp_esperar" => (Lib::TcpEsperar, &[Tipo::Entero, Tipo::Entero], Tipo::Entero),
                        "tcp_leer" => (Lib::TcpLeer, &[Tipo::Entero], Tipo::Texto),
                        "tcp_enviar" => (Lib::TcpEnviar, &[Tipo::Entero, Tipo::Texto], Tipo::Nada),
                        "tcp_enviar_archivo" => (Lib::TcpEnviarArchivo, &[Tipo::Entero, Tipo::Texto], Tipo::Nada),
                        "tcp_enviar_archivo_gzip" => (Lib::TcpEnviarArchivoGzip, &[Tipo::Entero, Tipo::Texto], Tipo::Nada),
                        "tamano_archivo" => (Lib::TamanoArchivo, &[Tipo::Texto], Tipo::Entero),
                        "modificado_archivo" => (Lib::ModificadoArchivo, &[Tipo::Texto], Tipo::Entero),
                        "http_obtener" => (Lib::HttpObtener, &[Tipo::Texto], Tipo::Texto),
                        "http_pedir" => (Lib::HttpPedir, &[Tipo::Texto; 4], Tipo::Texto),
                        "crear_fecha" => (Lib::CrearFecha, &[Tipo::Entero; 6], Tipo::Entero),
                        "formatear_fecha" => (Lib::FormatearFecha, &[Tipo::Entero, Tipo::Texto], Tipo::Texto),
                        "formatear_fecha_en" => (Lib::FormatearFechaEn, &[Tipo::Entero, Tipo::Texto, Tipo::Entero], Tipo::Texto),
                        "tcp_cerrar" => (Lib::TcpCerrar, &[Tipo::Entero], Tipo::Nada),
                        "entorno" => (Lib::Entorno, &[Tipo::Texto], Tipo::Texto),
                        "bytes" => (Lib::Bytes, &[Tipo::Texto], Tipo::ListaEntero),
                        "texto_de_bytes" => (Lib::TextoDeBytes, &[Tipo::ListaEntero, Tipo::Entero, Tipo::Entero], Tipo::Texto),
                        "leer_bytes" => (Lib::LeerBytes, &[Tipo::Texto], Tipo::ListaEntero),
                        "escribir_bytes" => (Lib::EscribirBytes, &[Tipo::Texto, Tipo::ListaEntero], Tipo::Nada),
                        "es_letra" => (Lib::EsLetra, &[Tipo::Entero], Tipo::Booleano),
                        "es_alfanumerico" => (Lib::EsAlfanumerico, &[Tipo::Entero], Tipo::Booleano),
                        "argumentos_del_programa" => (Lib::Argumentos, &[], Tipo::ListaTexto),
                        "salir" => (Lib::Salir, &[Tipo::Entero], Tipo::Nada),
                        "crear_carpeta" => (Lib::CrearCarpeta, &[Tipo::Texto], Tipo::Nada),
                        "borrar_archivo" => (Lib::BorrarArchivo, &[Tipo::Texto], Tipo::Nada),
                        "leer_entrada" => (Lib::LeerEntrada, &[Tipo::Entero], Tipo::ListaEntero),
                        "imprimir_error" => (Lib::ImprimirError, &[Tipo::Texto], Tipo::Nada),
                        "liberar_ciclos" => (Lib::LiberarCiclos, &[], Tipo::Entero),
                        "letras" => (Lib::Letras, &[Tipo::Texto], Tipo::ListaTexto),
                        "empieza_con" => (Lib::EmpiezaCon, &[Tipo::Texto, Tipo::Texto], Tipo::Booleano),
                        "termina_con" => (Lib::TerminaCon, &[Tipo::Texto, Tipo::Texto], Tipo::Booleano),
                        "posicion" => (Lib::Posicion, &[Tipo::Texto, Tipo::Texto], Tipo::Entero),
                        "subtexto" => (Lib::Subtexto, &[Tipo::Texto, Tipo::Entero, Tipo::Entero], Tipo::Texto),
                        "repetir" => (Lib::Repetir, &[Tipo::Texto, Tipo::Entero], Tipo::Texto),
                        "ejecutar_programa" => (Lib::EjecutarPrograma, &[Tipo::Texto, Tipo::ListaTexto], Tipo::Entero),
                        _ => (Lib::Unir, &[Tipo::ListaTexto, Tipo::Texto], Tipo::Texto),
                    };
                    if args.len() != params.len() {
                        self.error(Diagnostico::new(format!("`{nombre}` espera {}, pero recibe {}", pistas::cuantos(params.len(), "argumento"), args.len()), e.span.clone(), "número de argumentos incorrecto"));
                        return error;
                    }
                    let hs = args.iter().zip(params).enumerate().map(|(i, (a, &tp))| {
                        let (h, t) = self.expr_con_esperado(a, amb, Some(tp));
                        self.coaccionar(h, t, tp, &a.span, || format!("el argumento {} de `{nombre}` debe ser {tp}", i + 1))
                    }).collect();
                    (Expr::Lib(l, hs, resultado, Pos::de(&e.span)), resultado)
                }
                "claves" | "valores" => {
                    let (h, t) = self.un_argumento(nombre, args, &e.span, amb);
                    if t == Tipo::Error { return error; }
                    let Some((tk, tv)) = t.dic_tipos() else {
                        self.error(Diagnostico::new(format!("`{nombre}` necesita un diccionario"), args[0].span.clone(), format!("esto es {t}")));
                        return error;
                    };
                    let (lib, elem) = if nombre == "claves" { (Lib::Claves, tk) } else { (Lib::Valores, tv) };
                    let Some(resultado) = Tipo::lista_de(elem) else {
                        self.error(Diagnostico::new(format!("no se puede hacer una lista de valores {elem}"), args[0].span.clone(), "tipo no permitido en listas"));
                        return error;
                    };
                    (Expr::Lib(lib, vec![h], resultado, Pos::de(&e.span)), resultado)
                }
                "tiene" | "quitar" => {
                    if args.len() != 2 {
                        self.error(Diagnostico::new(format!("`{nombre}` espera 2 argumentos (el diccionario y la clave), pero recibe {}", args.len()), e.span.clone(), "número de argumentos incorrecto"));
                        return error;
                    }
                    let (hd, td) = self.expr(&args[0], amb);
                    let Some((tk, _)) = td.dic_tipos() else {
                        if td != Tipo::Error {
                            let error = Diagnostico::new(format!("`{nombre}` necesita un diccionario como primer argumento"), args[0].span.clone(), format!("esto es {td}"));
                            self.error(if nombre == "quitar" && td.es_lista() { error.con_nota("para quitar un elemento de una lista: `sacar(lista, indice)`") } else { error });
                        }
                        return error;
                    };
                    let (hk, tkk) = self.expr_con_esperado(&args[1], amb, Some(tk));
                    let hk = self.coaccionar(hk, tkk, tk, &args[1].span, || format!("las claves de este diccionario son de tipo {tk}"));
                    let (lib, resultado) = if nombre == "tiene" { (Lib::Tiene, Tipo::Booleano) } else { (Lib::Quitar, Tipo::Nada) };
                    (Expr::Lib(lib, vec![hd, hk], resultado, Pos::de(&e.span)), resultado)
                }
                "ordenar" | "invertir" | "sacar" => {
                    if nombre == "sacar" && args.len() == 2 {
                        let (h, t) = self.expr(&args[0], amb);
                        let (hi, ti) = self.expr(&args[1], amb);
                        if t == Tipo::Error || ti == Tipo::Error { return error; }
                        let Some(elem) = t.elemento() else {
                            self.error(Diagnostico::new("`sacar` necesita una lista", args[0].span.clone(), format!("esto es {t}")));
                            return error;
                        };
                        if ti != Tipo::Entero {
                            self.error(Diagnostico::new("el índice de una lista debe ser entero", args[1].span.clone(), format!("esto es {ti}")));
                            return error;
                        }
                        return (Expr::Lib(Lib::SacarEn, vec![h, hi], elem, Pos::de(&e.span)), elem);
                    }
                    let (h, t) = self.un_argumento(nombre, args, &e.span, amb);
                    if t == Tipo::Error { return error; }
                    let Some(elem) = t.elemento() else {
                        self.error(Diagnostico::new(format!("`{nombre}` necesita una lista"), args[0].span.clone(), format!("esto es {t}")));
                        return error;
                    };
                    if nombre == "ordenar" && !matches!(elem, Tipo::Entero | Tipo::Decimal | Tipo::Texto | Tipo::Booleano) {
                        self.error(Diagnostico::new(format!("no se puede ordenar una lista de {elem}"), args[0].span.clone(), "solo se ordenan números, textos y booleanos"));
                        return error;
                    }
                    let (l, resultado) = match nombre.as_str() {
                        "ordenar" => (Lib::Ordenar, Tipo::Nada),
                        "invertir" => (Lib::Invertir, Tipo::Nada),
                        _ => (Lib::Sacar, elem),
                    };
                    (Expr::Lib(l, vec![h], resultado, Pos::de(&e.span)), resultado)
                }
                "contiene" | "en" => {
                    let es_en = nombre == "en";
                    if args.len() != 2 {
                        self.error(Diagnostico::new(format!("`contiene` espera 2 argumentos, pero recibe {}", args.len()), e.span.clone(), "número de argumentos incorrecto"));
                        return error;
                    }
                    let (ha, ta) = self.expr(&args[0], amb);
                    if ta == Tipo::Error {
                        self.expr(&args[1], amb);
                        return error;
                    }
                    if let (true, Some((tk, _))) = (es_en, ta.dic_tipos()) {
                        let (hk, tkk) = self.expr_con_esperado(&args[1], amb, Some(tk));
                        let hk = self.coaccionar(hk, tkk, tk, &args[1].span, || format!("las claves de este diccionario son de tipo {tk}"));
                        return (Expr::Lib(Lib::Tiene, vec![ha, hk], Tipo::Booleano, Pos::de(&e.span)), Tipo::Booleano);
                    }
                    let (lib, esperado) = match ta {
                        Tipo::Texto => (Lib::ContieneTexto, Tipo::Texto),
                        t => match t.elemento() {
                            Some(el @ (Tipo::Entero | Tipo::Decimal | Tipo::Texto | Tipo::Booleano | Tipo::Enumeracion(_))) => (Lib::ContieneLista, el),
                            _ => {
                                let donde = if es_en { "`en` busca en un texto, en un diccionario o en una lista de números, textos, booleanos o variantes" } else { "`contiene` busca en un texto o en una lista de números, textos, booleanos o variantes" };
                                self.error(Diagnostico::new(donde, args[0].span.clone(), format!("esto es {ta}")));
                                return error;
                            }
                        },
                    };
                    let (hb, tb) = self.expr_con_esperado(&args[1], amb, Some(esperado));
                    let hb = self.coaccionar(hb, tb, esperado, &args[1].span, || format!("aquí se busca un valor de tipo {esperado}"));
                    (Expr::Lib(lib, vec![ha, hb], Tipo::Booleano, Pos::de(&e.span)), Tipo::Booleano)
                }
                "rango" => {
                    self.error(Diagnostico::new("`rango` solo se puede usar en un bucle `para`", e.span.clone(), "aquí no")
                        .con_nota("ejemplo: `para i en rango(10):`"));
                    error
                }
                _ => {
                    if let Some(r) = self.llamada_de_juego(nombre, args, &e.span, amb) {
                        return r;
                    }
                    if self.clases_de_script.contains(nombre) {
                        return self.crear_de_clase(nombre, args, &e.span, amb);
                    }
                    // `Nodo(manejador)`: el objeto del anfitrión con ese manejador (lo contrario de `entero(objeto)`).
                    if let Some(&(d, _)) = self.ext.tipos.get(nombre) {
                        let (h, t) = self.un_argumento(nombre, args, &e.span, amb);
                        if t != Tipo::Entero && t != Tipo::Error {
                            self.error(Diagnostico::new("tipos incompatibles", args[0].span.clone(), format!("se esperaba entero, pero esto es {t}"))
                                .con_nota(format!("`{nombre}(...)` recibe un manejador (`entero`)")));
                        }
                        return (h, Tipo::Externo(d));
                    }
                    if self.estructuras.get(nombre).is_some_and(Estr::con_datos) {
                        for a in args { self.expr(a, amb); }
                        self.error(Diagnostico::new(format!("`{nombre}` es una enumeración: se crea con una de sus variantes"), nombre_span.clone(), "no se puede crear así")
                            .con_nota(format!("por ejemplo: `{nombre}.{}`", self.estructuras[nombre].variantes[0].0)));
                        return error;
                    }
                    if let Some(&indice) = self.constructores.get(nombre) {
                        let params = self.firmas[&format!("{nombre}.crear")].params[1..].to_vec();
                        if args.len() != params.len() {
                            self.error(Diagnostico::new(
                                format!("`{nombre}` espera {}, pero recibe {}", pistas::cuantos(params.len(), "argumento"), args.len()),
                                e.span.clone(), "número de argumentos incorrecto")
                                .con_nota(format!("`{nombre}` tiene constructor propio: recibe los argumentos de `crear`, sin `este`")));
                            return error;
                        }
                        let hs = args.iter().zip(&params).enumerate().map(|(i, (a, &tp))| {
                            let (h, t) = self.expr_con_esperado(a, amb, Some(tp));
                            self.coaccionar(h, t, tp, &a.span, || format!("el argumento {} de `{nombre}` es de tipo {tp}", i + 1))
                        }).collect();
                        let t = Tipo::Estructura(self.estructuras[nombre].nombre);
                        return (Expr::Llamar(indice, hs), t);
                    }
                    if let Some(est) = self.estructuras.get(nombre).cloned() {
                        if args.len() != est.campos.len() {
                            let campos: Vec<&str> = est.campos.iter().map(|(n, _)| n.as_str()).collect();
                            self.error(Diagnostico::new(
                                format!("`{nombre}` tiene {} ({}), pero recibe {}", pistas::cuantos(est.campos.len(), "campo"), campos.join(", "), pistas::cuantos(args.len(), "valor")),
                                e.span.clone(), "número de valores incorrecto")
                                .con_nota(format!("se crea con todos sus campos, en orden: `{nombre}({})`", campos.join(", "))));
                            return error;
                        }
                        let hs = args.iter().zip(&est.campos).map(|(a, (cn, tc))| {
                            let (h, t) = self.expr_con_esperado(a, amb, Some(*tc));
                            self.coaccionar(h, t, *tc, &a.span, || format!("el campo `{cn}` de `{nombre}` es de tipo {tc}"))
                        }).collect();
                        return (Expr::Nueva(est.indice, hs, Tipo::Estructura(est.nombre)), Tipo::Estructura(est.nombre));
                    }
                    let Some(firma) = self.firmas.get(nombre).cloned() else {
                        let mut d = Diagnostico::new(format!("la función `{nombre}` no existe"), nombre_span.clone(), "nombre desconocido");
                        let nota = pistas::nota_de_traduccion(nombre).or_else(|| {
                            // Primero las funciones del programa: si una se parece, es más probable que una integrada.
                            pistas::nota_de_parecido(nombre, self.firmas.keys().map(String::as_str))
                                .or_else(|| pistas::nota_de_parecido(nombre, pistas::FUNCIONES_COMUNES.iter().copied()))
                        });
                        if let Some(nota) = nota {
                            d = d.con_nota(nota);
                        }
                        self.error(d);
                        return error;
                    };
                    if args.len() != firma.params.len() {
                        self.error(Diagnostico::new(
                            format!("`{nombre}` espera {}, pero recibe {}", pistas::cuantos(firma.params.len(), "argumento"), args.len()),
                            e.span.clone(), "número de argumentos incorrecto"));
                        return error;
                    }
                    let hs = args.iter().zip(&firma.params).enumerate().map(|(i, (a, &tp))| {
                        let (h, t) = self.expr_con_esperado(a, amb, Some(tp));
                        self.coaccionar(h, t, tp, &a.span, || format!("el argumento {} de `{nombre}` es de tipo {tp}", i + 1))
                    }).collect();
                    (Expr::Llamar(firma.indice, hs), firma.retorno)
                }
            },
            ExprK::Campo(obj, nombre, nspan) if self.es_enum_datos(obj, amb).is_some() => {
                let en = self.es_enum_datos(obj, amb).expect("comprobado en la guarda");
                self.variante_con_datos(&en, nombre, nspan, None, &e.span, amb)
            }
            ExprK::Metodo { objeto, nombre, nombre_span, args } if self.es_enum_datos(objeto, amb).is_some() => {
                let en = self.es_enum_datos(objeto, amb).expect("comprobado en la guarda");
                self.variante_con_datos(&en, nombre, nombre_span, Some(args), &e.span, amb)
            }
            ExprK::Campo(obj, nombre, nspan) if self.es_enumeracion(obj, amb).is_some() => {
                let en = self.es_enumeracion(obj, amb).expect("comprobado en la guarda");
                match en.variantes.iter().position(|v| v == nombre) {
                    Some(i) => (Expr::Entero(i as i64), Tipo::Enumeracion(en.nombre)),
                    None => {
                        let d = Diagnostico::new(format!("la enumeración `{}` no tiene la variante `{nombre}`", en.nombre), nspan.clone(), "variante desconocida")
                            .con_nota(format!("sus variantes son: {}", en.variantes.join(", ")));
                        self.error(d);
                        error
                    }
                }
            }
            ExprK::Campo(obj, nombre, nspan) => match self.campo(obj, nombre, nspan, amb) {
                Some(Acceso::Campo(ho, _, indice, tc)) => (Expr::Campo(Box::new(ho), indice, tc, Pos::de(&e.span)), tc),
                Some(Acceso::Propiedad(ho, _, leer, _, tp)) => (self.externa(leer, vec![ho], tp, Pos::de(&e.span)), tp),
                None => error,
            },
            ExprK::Metodo { objeto, nombre, nombre_span, args } => {
                let (ho, to) = self.expr(objeto, amb);
                if to == Tipo::Error {
                    for a in args { self.expr(a, amb); }
                    return error;
                }
                if let Some(t) = juegos::es_externo(to) {
                    return self.metodo_externo(ho, t, nombre, nombre_span, args, &e.span, amb);
                }
                let Tipo::Estructura(estr) = to else {
                    self.error(Diagnostico::new(format!("solo las estructuras tienen métodos, y esto es {to}"), objeto.span.clone(), "no tiene métodos").con_nota(pistas::nota_de_miembro(nombre)));
                    return error;
                };
                if self.estructuras[estr].con_datos() {
                    for a in args { self.expr(a, amb); }
                    self.error(Diagnostico::new(format!("`{estr}` es una enumeración y no tiene métodos"), nombre_span.clone(), "método desconocido")
                        .con_nota("escribe una función que reciba el valor y use `segun`"));
                    return error;
                }
                let Some(firma) = self.firmas.get(&format!("{estr}.{nombre}")).cloned() else {
                    let campos: Vec<&str> = self.estructuras[estr].campos.iter().map(|(n, _)| n.as_str()).collect();
                    let mut d = Diagnostico::new(format!("la estructura `{estr}` no tiene el método `{nombre}`"), nombre_span.clone(), "método desconocido");
                    if campos.contains(&nombre.as_str()) {
                        d = d.con_nota(format!("`{nombre}` es un campo, no un método: escribe `.{nombre}` sin paréntesis"));
                    }
                    self.error(d);
                    return error;
                };
                if args.len() + 1 != firma.params.len() {
                    self.error(Diagnostico::new(
                        format!("`{nombre}` espera {}, pero recibe {}", pistas::cuantos(firma.params.len() - 1, "argumento"), args.len()),
                        e.span.clone(), "número de argumentos incorrecto"));
                    return error;
                }
                let mut hs = vec![ho];
                for (i, (a, &tp)) in args.iter().zip(&firma.params[1..]).enumerate() {
                    let (h, t) = self.expr_con_esperado(a, amb, Some(tp));
                    hs.push(self.coaccionar(h, t, tp, &a.span, || format!("el argumento {} de `{nombre}` es de tipo {tp}", i + 1)));
                }
                (Expr::Llamar(firma.indice, hs), firma.retorno)
            }
            ExprK::Lista(elementos) => self.lista_literal(elementos, &e.span, amb, None),
            ExprK::Dic(pares) => self.dic_literal(pares, &e.span, amb, None),
            ExprK::Indice(l, i) => match self.indice(l, i, amb) {
                Some((hl, hi, elem, _, _)) => (Expr::Indice(Box::new(hl), Box::new(hi), elem, Pos::de(&e.span)), elem),
                None => error,
            },
            ExprK::Unaria(op, x) => {
                let (h, t) = self.expr(x, amb);
                match (op, t) {
                    (_, Tipo::Error) => error,
                    (OpUn::Neg, Tipo::Entero) => (Expr::NegEntero(Box::new(h), Pos::de(&e.span)), Tipo::Entero),
                    (OpUn::Neg, Tipo::Decimal) => (Expr::NegDecimal(Box::new(h)), Tipo::Decimal),
                    (OpUn::No, Tipo::Booleano) => (Expr::No(Box::new(h)), Tipo::Booleano),
                    _ => {
                        let s = if *op == OpUn::Neg { "-" } else { "no" };
                        self.error(Diagnostico::new(format!("no se puede aplicar `{s}` a un valor {t}"), e.span.clone(), "operación no válida"));
                        error
                    }
                }
            }
            ExprK::Binaria(op @ (OpBin::Y | OpBin::O), a, b) => {
                let (ha, hb) = (self.condicion(a, amb), self.condicion(b, amb));
                let h = if *op == OpBin::Y { Expr::Y(Box::new(ha), Box::new(hb)) } else { Expr::O(Box::new(ha), Box::new(hb)) };
                (h, Tipo::Booleano)
            }
            ExprK::Binaria(op, a, b) => {
                // `lista == []` o `lista + []`: la lista vacía toma el tipo de la otra.
                let vacia = |x: &ast::Expr| matches!(&x.kind, ExprK::Lista(v) if v.is_empty());
                let con_listas = matches!(op, OpBin::Igual | OpBin::Distinto | OpBin::Suma);
                let ((ha, ta), (hb, tb)) = if con_listas && vacia(b) && !vacia(a) {
                    let ra = self.expr(a, amb);
                    let rb = self.expr_con_esperado(b, amb, Some(ra.1).filter(|t| t.es_lista()));
                    (ra, rb)
                } else if con_listas && vacia(a) && !vacia(b) {
                    let rb = self.expr(b, amb);
                    let ra = self.expr_con_esperado(a, amb, Some(rb.1).filter(|t| t.es_lista()));
                    (ra, rb)
                } else {
                    (self.expr(a, amb), self.expr(b, amb))
                };
                if ta == Tipo::Error || tb == Tipo::Error {
                    return error;
                }
                self.binaria(*op, ha, ta, hb, tb, &e.span)
            }
        }
    }

    /// Elige la operación concreta según los tipos. Es lo que CPython tiene que
    /// hacer en *cada* ejecución; Rau lo hace una sola vez, al compilar.
    fn binaria(&mut self, op: OpBin, a: Expr, ta: Tipo, b: Expr, tb: Tipo, span: &Span) -> (Expr, Tipo) {
        use Tipo::*;
        let pos = Pos::de(span);
        let bin = |o: Op, a: Expr, b: Expr| Expr::Binaria(o, Box::new(a), Box::new(b), pos);
        let promover = |a: Expr, t: Tipo| if t == Entero { entero_a_decimal(a) } else { a };
        let arit = match op {
            OpBin::Suma => Some(Arit::Suma),
            OpBin::Resta => Some(Arit::Resta),
            OpBin::Mult => Some(Arit::Mult),
            OpBin::Div => Some(Arit::Div),
            OpBin::DivEntera => Some(Arit::DivEntera),
            OpBin::Modulo => Some(Arit::Modulo),
            _ => None,
        };
        if let Some(ar) = arit {
            match (ta, tb) {
                (Texto, Texto) if ar == Arit::Suma => return (bin(Op::Concatenar, a, b), Texto),
                _ if ar == Arit::Suma && ta == tb && ta.es_lista() => return (bin(Op::ConcatLista(ta), a, b), ta),
                // `/` siempre da decimal, igual que en Python 3.
                (Entero, Entero) if ar != Arit::Div => return (bin(Op::AritEntero(ar), a, b), Entero),
                _ if ta.es_numero() && tb.es_numero() => return (bin(Op::AritDecimal(ar), promover(a, ta), promover(b, tb)), Decimal),
                _ => {}
            }
        } else {
            let cmp = match op {
                OpBin::Igual => Cmp::Igual,
                OpBin::Distinto => Cmp::Distinto,
                OpBin::Menor => Cmp::Menor,
                OpBin::MenorIg => Cmp::MenorIg,
                OpBin::Mayor => Cmp::Mayor,
                _ => Cmp::MayorIg,
            };
            let igualdad = matches!(cmp, Cmp::Igual | Cmp::Distinto);
            match (ta, tb) {
                (Entero, Entero) => return (bin(Op::CmpEntero(cmp), a, b), Booleano),
                _ if ta.es_numero() && tb.es_numero() => return (bin(Op::CmpDecimal(cmp), promover(a, ta), promover(b, tb)), Booleano),
                (Texto, Texto) => return (bin(Op::CmpTexto(cmp), a, b), Booleano),
                (Booleano, Booleano) if igualdad => return (bin(Op::CmpBooleano(cmp), a, b), Booleano),
                _ if igualdad && ta == tb && (ta.es_lista() || matches!(ta, Estructura(_))) && self.comparable(ta, &mut Vec::new()) => {
                    return (bin(Op::CmpProfundo(cmp, ta), a, b), Booleano);
                }
                (Enumeracion(x), Enumeracion(y)) if igualdad && x == y => return (bin(Op::CmpEntero(cmp), a, b), Booleano),
                (Externo(x), Externo(y)) if igualdad && (self.es_subtipo(x, y) || self.es_subtipo(y, x)) => return (juegos::comparar_externos(cmp, a, b, pos), Booleano),
                _ => {}
            }
        }
        let mut d = Diagnostico::new(format!("no se puede usar `{}` entre {ta} y {tb}", op.simbolo()), span.clone(), "tipos incompatibles");
        if op == OpBin::Suma && (ta == Texto || tb == Texto) {
            d = d.con_nota("inserta el valor dentro del texto, por ejemplo: `\"edad: {edad}\"`");
        } else if op == OpBin::Mult && ((ta == Texto && tb == Entero) || (ta == Entero && tb == Texto)) {
            d = d.con_nota("para repetir un texto usa `repetir(texto, veces)`");
        } else if matches!(op, OpBin::Igual | OpBin::Distinto) && ta == tb && (ta.es_lista() || matches!(ta, Estructura(_)) || ta.es_diccionario()) {
            d = d.con_nota("los diccionarios no se comparan con `==`, ni las listas o estructuras que los contienen");
        }
        self.error(d);
        (Expr::Entero(0), Error)
    }
}
