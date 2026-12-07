//! Compilación JIT del programa completo a código máquina con Cranelift.
//!
//! Números y booleanos viven en registros. Los textos son punteros con conteo de
//! referencias (ver `soporte.rs`): cada expresión de texto produce una referencia
//! propia, y las funciones de soporte consumen las que reciben. Al salir de una
//! función se sueltan sus variables de texto.
//!
//! Se conservan las garantías de Rau: desbordamiento, división entre cero y
//! límite de recursión se comprueban en el propio código máquina.

use crate::soporte::{self, mensaje, Ctx, Descriptor, Fallo, PCtx, Texto};
use crate::{ErrorEjecucion, LIMITE_RECURSION};
use rau_semantica::hir::{Arit, Cmp, Expr, Funcion, Lib, Mat, Op, Pos, Programa, Sent};
use rau_semantica::tipos::Tipo;
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::{types, AbiParam, Block, FuncRef, InstBuilder, InstructionData, MemFlags, Opcode, StackSlotData, StackSlotKind, Type, Value};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{default_libcall_names, FuncId, Linkage, Module};
use std::cell::Cell;
use std::collections::HashMap;
use std::io::{BufRead, Write};

const OFF_ERROR: i32 = 0;
const OFF_POS: i32 = 16;
const OFF_VACIA: i32 = 24;


/// Compila y ejecuta el programa completo. Si se pasa `codigo`, guarda ahí lo que tardó generar el código máquina.
pub fn ejecutar(p: &Programa, salida: &mut dyn Write, entrada: &mut dyn BufRead, codigo: Option<&mut std::time::Duration>) -> Result<(), ErrorEjecucion> {
    if !p.externas.is_empty() {
        return Err(ErrorEjecucion(crate::SOLO_WASM.into(), None));
    }
    let t = std::time::Instant::now();
    let jit = Jit::nuevo(p).map_err(|e| ErrorEjecucion(format!("error interno del JIT: {e}"), None))?;
    if let Some(c) = codigo {
        *c = t.elapsed();
    }
    let mut ctx = Ctx::nuevo(salida, entrada);
    // SAFETY: `principal` se generó con la firma `fn(ctx, profundidad) -> u64`, y `ctx` vive
    // durante toda la llamada.
    unsafe { (jit.principal)(&mut ctx as *mut Ctx<'_> as PCtx, 0) };
    // Antes de soltar el código y los descriptores: lo que solo se sostiene en círculo se libera ahora.
    soporte::terminar_ciclos(ctx.error == 0);
    if ctx.error == 0 { Ok(()) } else { Err(ErrorEjecucion(mensaje(&ctx), Pos::desempaquetar(ctx.pos))) }
}

struct Jit {
    // El módulo debe vivir mientras se use el código que generó.
    _modulo: JITModule,
    principal: unsafe extern "C" fn(PCtx, u64) -> u64,
    literales: Vec<*mut Texto>,
    // Los descriptores deben vivir mientras el código pueda crear objetos (su dirección está en el código).
    _descriptores: Vec<Descriptor>,
    _enums: Vec<Descriptor>,
    // Memoria de las variables globales: una ranura de 8 bytes cada una; su dirección está en el código.
    _globales: Box<[Cell<u64>]>,
}

impl Drop for Jit {
    fn drop(&mut self) {
        for &p in &self.literales {
            soporte::rau_soltar(p);
        }
    }
}

/// Clase de ranura (para imprimir y liberar) de un valor de tipo `t`. Una variante guarda como clase la dirección
/// del descriptor de su enumeración (`enums`), para imprimirla con su nombre.
fn clase(t: Tipo, p: &Programa, enums: &[i64]) -> i64 {
    match t {
        Tipo::Enumeracion(n) => p.enumeraciones.iter().position(|e| e.nombre == n).map_or(soporte::ELEM_ENTERO, |i| enums[i]),
        Tipo::Decimal => soporte::ELEM_DECIMAL,
        Tipo::Texto => soporte::ELEM_TEXTO,
        Tipo::Booleano => soporte::ELEM_BOOLEANO,
        Tipo::Estructura(_) => soporte::ELEM_ESTRUCTURA,
        t if t.es_lista() => soporte::ELEM_LISTA,
        Tipo::Diccionario(_) => soporte::ELEM_DICCIONARIO,
        _ => soporte::ELEM_ENTERO,
    }
}

/// Lo que el traductor necesita saber del programa entero, además de la función que traduce.
struct Entorno<'a> {
    ids: &'a [FuncId],
    rt: &'a HashMap<&'static str, FuncId>,
    /// Dirección de cada descriptor de estructura.
    descs: &'a [i64],
    /// Dirección del descriptor de cada enumeración.
    enums: &'a [i64],
    /// Dirección de la ranura de la primera global.
    globales: i64,
    /// La función con el cuerpo de cada `paralelo para` (por la dirección de su sentencia en la HIR).
    paralelos: &'a HashMap<*const Sent, FuncId>,
}

/// Los `paralelo para` de `b` y de lo que contiene (no hay uno dentro de otro).
fn paralelos_de<'a>(b: &'a [Sent], salida: &mut Vec<&'a Sent>) {
    for s in b {
        match s {
            Sent::Paralelo { .. } => salida.push(s),
            Sent::Si(_, x, y) => {
                paralelos_de(x, salida);
                paralelos_de(y, salida);
            }
            Sent::Mientras(_, x) | Sent::ParaRango { cuerpo: x, .. } | Sent::ParaLista { cuerpo: x, .. } | Sent::Bloque(x) => paralelos_de(x, salida),
            _ => {}
        }
    }
}

fn tipo_cl(t: Tipo) -> Type {
    match t {
        Tipo::Decimal => types::F64,
        Tipo::Booleano => types::I8,
        _ => types::I64, // entero, texto (puntero) y nada
    }
}

/// Funciones de soporte: (nombre, dirección, parámetros, retorno).
fn soporte_tabla() -> Vec<(&'static str, *const u8, Vec<Type>, Option<Type>)> {
    use soporte::*;
    use types::{F64, I64};
    vec![
        ("rau_retener", rau_retener as *const u8, vec![I64], None),
        ("rau_soltar", rau_soltar as *const u8, vec![I64], None),
        ("rau_concatenar", rau_concatenar as *const u8, vec![I64, I64], Some(I64)),
        ("rau_texto_de_entero", rau_texto_de_entero as *const u8, vec![I64], Some(I64)),
        ("rau_texto_de_decimal", rau_texto_de_decimal as *const u8, vec![F64], Some(I64)),
        ("rau_texto_de_booleano", rau_texto_de_booleano as *const u8, vec![I64], Some(I64)),
        ("rau_comparar_textos", rau_comparar_textos as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_valores_iguales", rau_valores_iguales as *const u8, vec![I64, I64, I64, I64, I64], Some(I64)),
        ("rau_listas_concatenar", rau_listas_concatenar as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lista_extender", rau_lista_extender as *const u8, vec![I64, I64, I64, I64], None),
        ("rau_texto_a_entero", rau_texto_a_entero as *const u8, vec![I64, I64], Some(I64)),
        ("rau_texto_a_decimal", rau_texto_a_decimal as *const u8, vec![I64, I64], Some(F64)),
        ("rau_imprimir_entero", rau_imprimir_entero as *const u8, vec![I64, I64], None),
        ("rau_imprimir_decimal", rau_imprimir_decimal as *const u8, vec![I64, F64], None),
        ("rau_imprimir_booleano", rau_imprimir_booleano as *const u8, vec![I64, I64], None),
        ("rau_imprimir_texto", rau_imprimir_texto as *const u8, vec![I64, I64], None),
        ("rau_imprimir_espacio", rau_imprimir_espacio as *const u8, vec![I64], None),
        ("rau_imprimir_fin", rau_imprimir_fin as *const u8, vec![I64], None),
        ("rau_lista_nueva", rau_lista_nueva as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lista_push", rau_lista_push as *const u8, vec![I64, I64], None),
        ("rau_lista_agregar", rau_lista_agregar as *const u8, vec![I64, I64, I64], None),
        ("rau_lista_retener", rau_lista_retener as *const u8, vec![I64], None),
        ("rau_lista_soltar", rau_lista_soltar as *const u8, vec![I64], None),
        ("rau_dic_nuevo", rau_dic_nuevo as *const u8, vec![I64, I64], Some(I64)),
        ("rau_dic_poner", rau_dic_poner as *const u8, vec![I64, I64, I64, I64], None),
        ("rau_dic_obtener", rau_dic_obtener as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_dic_largo", rau_dic_largo as *const u8, vec![I64], Some(I64)),
        ("rau_dic_retener", rau_dic_retener as *const u8, vec![I64], None),
        ("rau_dic_soltar", rau_dic_soltar as *const u8, vec![I64], None),
        ("rau_texto_de_dic", rau_texto_de_dic as *const u8, vec![I64], Some(I64)),
        ("rau_imprimir_dic", rau_imprimir_dic as *const u8, vec![I64, I64], None),
        ("rau_lib_claves", rau_lib_claves as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_valores", rau_lib_valores as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_tiene", rau_lib_tiene as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lib_quitar", rau_lib_quitar as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_error_indice", rau_error_indice as *const u8, vec![I64, I64, I64], None),
        ("rau_texto_de_lista", rau_texto_de_lista as *const u8, vec![I64], Some(I64)),
        ("rau_imprimir_lista", rau_imprimir_lista as *const u8, vec![I64, I64], None),
        ("rau_estructura_nueva", rau_estructura_nueva as *const u8, vec![I64], Some(I64)),
        ("rau_estructura_retener", rau_estructura_retener as *const u8, vec![I64], None),
        ("rau_estructura_soltar", rau_estructura_soltar as *const u8, vec![I64], None),
        ("rau_error_sin_valor", rau_error_sin_valor as *const u8, vec![I64], None),
        ("rau_texto_de_estructura", rau_texto_de_estructura as *const u8, vec![I64], Some(I64)),
        ("rau_abs_entero", rau_abs_entero as *const u8, vec![I64, I64], Some(I64)),
        ("rau_raiz", rau_raiz as *const u8, vec![I64, F64], Some(F64)),
        ("rau_pot_entero", rau_pot_entero as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_pot_decimal", rau_pot_decimal as *const u8, vec![I64, F64, F64], Some(F64)),
        ("rau_piso", rau_piso as *const u8, vec![I64, F64], Some(I64)),
        ("rau_techo", rau_techo as *const u8, vec![I64, F64], Some(I64)),
        ("rau_redondear", rau_redondear as *const u8, vec![I64, F64], Some(I64)),
        ("rau_sen", rau_sen as *const u8, vec![F64], Some(F64)),
        ("rau_cos", rau_cos as *const u8, vec![F64], Some(F64)),
        ("rau_tan", rau_tan as *const u8, vec![F64], Some(F64)),
        ("rau_asen", rau_asen as *const u8, vec![F64], Some(F64)),
        ("rau_acos", rau_acos as *const u8, vec![F64], Some(F64)),
        ("rau_atan", rau_atan as *const u8, vec![F64], Some(F64)),
        ("rau_atan2", rau_atan2 as *const u8, vec![F64, F64], Some(F64)),
        ("rau_leer", rau_leer as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_leer_archivo", rau_lib_leer_archivo as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_escribir_archivo", rau_lib_escribir_archivo as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lib_agregar_archivo", rau_lib_agregar_archivo as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lib_tcp_escuchar", rau_lib_tcp_escuchar as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_tcp_puerto", rau_lib_tcp_puerto as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_tcp_aceptar", rau_lib_tcp_aceptar as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_tcp_esperar", rau_lib_tcp_esperar as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lib_tcp_leer", rau_lib_tcp_leer as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_tcp_enviar", rau_lib_tcp_enviar as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lib_tcp_enviar_archivo", rau_lib_tcp_enviar_archivo as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lib_modificado_archivo", rau_lib_modificado_archivo as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_http_pedir", rau_lib_http_pedir as *const u8, vec![I64, I64, I64, I64, I64], Some(I64)),
        ("rau_lib_http_obtener", rau_lib_http_obtener as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_crear_fecha", rau_lib_crear_fecha as *const u8, vec![I64, I64, I64, I64, I64, I64, I64], Some(I64)),
        ("rau_lib_formatear_fecha_en", rau_lib_formatear_fecha_en as *const u8, vec![I64, I64, I64, I64], Some(I64)),
        ("rau_lib_formatear_fecha", rau_lib_formatear_fecha as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lib_tamano_archivo", rau_lib_tamano_archivo as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_tcp_enviar_archivo_gzip", rau_lib_tcp_enviar_archivo_gzip as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lib_tcp_cerrar", rau_lib_tcp_cerrar as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_entorno", rau_lib_entorno as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_aleatorio", rau_lib_aleatorio as *const u8, vec![I64], Some(I64)),
        ("rau_lib_aleatorio_entre", rau_lib_aleatorio_entre as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lib_semilla", rau_lib_semilla as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_ahora", rau_lib_ahora as *const u8, vec![I64], Some(I64)),
        ("rau_lib_esperar", rau_lib_esperar as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_existe_archivo", rau_lib_existe_archivo as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_largo_texto", rau_lib_largo_texto as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_mayusculas", rau_lib_mayusculas as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_minusculas", rau_lib_minusculas as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_recortar", rau_lib_recortar as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_contiene_texto", rau_lib_contiene_texto as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lib_reemplazar", rau_lib_reemplazar as *const u8, vec![I64, I64, I64, I64], Some(I64)),
        ("rau_lib_dividir", rau_lib_dividir as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lib_unir", rau_lib_unir as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lib_ordenar", rau_lib_ordenar as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_invertir", rau_lib_invertir as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_contiene_lista", rau_lib_contiene_lista as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lib_sacar", rau_lib_sacar as *const u8, vec![I64, I64], Some(I64)),
        ("rau_texto_de_enum", rau_texto_de_enum as *const u8, vec![I64, I64], Some(I64)),
        ("rau_imprimir_estructura", rau_imprimir_estructura as *const u8, vec![I64, I64], None),
        ("rau_paralelo", rau_paralelo as *const u8, vec![I64; 7], None),
        ("rau_lib_bytes", rau_lib_bytes as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_texto_de_bytes", rau_lib_texto_de_bytes as *const u8, vec![I64; 4], Some(I64)),
        ("rau_lib_leer_bytes", rau_lib_leer_bytes as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_escribir_bytes", rau_lib_escribir_bytes as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lib_es_letra", rau_lib_es_letra as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_es_alfanumerico", rau_lib_es_alfanumerico as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_argumentos", rau_lib_argumentos as *const u8, vec![I64], Some(I64)),
        ("rau_lib_salir", rau_lib_salir as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_crear_carpeta", rau_lib_crear_carpeta as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_borrar_archivo", rau_lib_borrar_archivo as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_leer_entrada", rau_lib_leer_entrada as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_imprimir_error", rau_lib_imprimir_error as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_liberar_ciclos", rau_lib_liberar_ciclos as *const u8, vec![I64], Some(I64)),
        ("rau_lib_letras", rau_lib_letras as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_empieza_con", rau_lib_empieza_con as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lib_termina_con", rau_lib_termina_con as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lib_posicion", rau_lib_posicion as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lib_subtexto", rau_lib_subtexto as *const u8, vec![I64, I64, I64, I64], Some(I64)),
        ("rau_lib_sacar_en", rau_lib_sacar_en as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lib_insertar", rau_lib_insertar as *const u8, vec![I64, I64, I64, I64], Some(I64)),
        ("rau_lib_sublista", rau_lib_sublista as *const u8, vec![I64, I64, I64, I64], Some(I64)),
        ("rau_lib_repetir", rau_lib_repetir as *const u8, vec![I64, I64, I64], Some(I64)),
        ("rau_lib_suma", rau_lib_suma as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_minimo_lista", rau_lib_minimo_lista as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_maximo_lista", rau_lib_maximo_lista as *const u8, vec![I64, I64], Some(I64)),
        ("rau_lib_ejecutar_programa", rau_lib_ejecutar_programa as *const u8, vec![I64, I64, I64], Some(I64)),
    ]
}

impl Jit {
    #[allow(clippy::result_large_err)] // el error de Cranelift es grande, pero solo ocurre una vez al compilar
    fn nuevo(p: &Programa) -> Result<Jit, String> {
        let mut flags = settings::builder();
        flags.set("opt_level", "speed").map_err(|e| e.to_string())?;
        // El verificador solo revisa la IR durante la compilación: apagarlo ahorra tiempo sin cambiar el código.
        flags.set("enable_verifier", "false").map_err(|e| e.to_string())?;
        let isa = cranelift_native::builder()
            .map_err(|e| e.to_string())?
            .finish(settings::Flags::new(flags))
            .map_err(|e| e.to_string())?;
        let mut jb = JITBuilder::with_isa(isa, default_libcall_names());
        let tabla = soporte_tabla();
        for (nombre, dir, _, _) in &tabla {
            jb.symbol(*nombre, *dir);
        }
        let mut m = JITModule::new(jb);

        let mut rt = HashMap::new();
        for (nombre, _, params, ret) in &tabla {
            let mut s = m.make_signature();
            s.params.extend(params.iter().map(|t| AbiParam::new(*t)));
            s.returns.extend(ret.iter().map(|t| AbiParam::new(*t)));
            rt.insert(*nombre, m.declare_function(nombre, Linkage::Import, &s).map_err(|e| e.to_string())?);
        }

        // Todas las funciones: (ctx, profundidad, parámetros…) -> resultado, todo como i64. La profundidad de la
        // recursión viaja en un registro: contarla en memoria costaba dos lecturas y dos escrituras por llamada.
        let firma = |m: &JITModule, n: usize| {
            let mut s = m.make_signature();
            for _ in 0..n + 2 { s.params.push(AbiParam::new(types::I64)); }
            s.returns.push(AbiParam::new(types::I64));
            s
        };
        let ids: Vec<FuncId> = p.funciones.iter().enumerate()
            .map(|(i, f)| m.declare_function(&format!("rau_f{i}"), Linkage::Local, &firma(&m, f.n_params)))
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?;

        let enumeraciones: Vec<Descriptor> = p.enumeraciones.iter()
            .map(|e| Descriptor::nuevo(e.nombre.clone(), e.variantes.iter().map(|v| (v.clone(), 0)).collect(), Vec::new()))
            .collect();
        let enums: Vec<i64> = enumeraciones.iter().map(|d| d as *const Descriptor as i64).collect();
        // El vector no cambia después de esto: las direcciones de sus elementos son estables.
        let descriptores: Vec<Descriptor> = p.estructuras.iter()
            .map(|e| Descriptor::nuevo(e.nombre.clone(), e.campos.iter().map(|(n, t)| (n.clone(), clase(*t, p, &enums))).collect(), e.variantes.clone()))
            .collect();
        let descs: Vec<i64> = descriptores.iter().map(|d| d as *const Descriptor as i64).collect();
        let globales: Box<[Cell<u64>]> = (0..p.globales.len().max(1)).map(|_| Cell::new(0)).collect();
        // El cuerpo de cada `paralelo para` es una función aparte: (ctx, profundidad, desde, hasta, variables) -> 0.
        let mut cuerpos = Vec::new();
        for f in &p.funciones {
            let mut suyos = Vec::new();
            paralelos_de(&f.cuerpo, &mut suyos);
            cuerpos.extend(suyos.into_iter().map(|s| (f, s)));
        }
        let mut paralelos = HashMap::new();
        for (i, (_, s)) in cuerpos.iter().enumerate() {
            let id = m.declare_function(&format!("rau_paralelo{i}"), Linkage::Local, &firma(&m, 3)).map_err(|e| e.to_string())?;
            paralelos.insert(*s as *const Sent, id);
        }
        let entorno = Entorno { ids: &ids, rt: &rt, descs: &descs, enums: &enums, globales: globales.as_ptr() as i64, paralelos: &paralelos };

        let mut fbc = FunctionBuilderContext::new();
        let mut literales = Vec::new();
        for (i, f) in p.funciones.iter().enumerate() {
            let mut ctx = m.make_context();
            ctx.func.signature = firma(&m, f.n_params);
            {
                let b = FunctionBuilder::new(&mut ctx.func, &mut fbc);
                Traductor::traducir(b, &mut m, p, &entorno, &mut literales, f);
            }
            m.define_function(ids[i], &mut ctx).map_err(|e| format!("{e:?}"))?;
            m.clear_context(&mut ctx);
        }
        for (f, s) in &cuerpos {
            let mut ctx = m.make_context();
            ctx.func.signature = firma(&m, 3);
            {
                let b = FunctionBuilder::new(&mut ctx.func, &mut fbc);
                Traductor::traducir_paralelo(b, &mut m, p, &entorno, &mut literales, f, s);
            }
            m.define_function(paralelos[&(*s as *const Sent)], &mut ctx).map_err(|e| format!("{e:?}"))?;
            m.clear_context(&mut ctx);
        }
        m.finalize_definitions().map_err(|e| e.to_string())?;
        // SAFETY: la función principal no tiene parámetros: su firma es `fn(ctx, profundidad) -> u64`.
        let principal = unsafe { std::mem::transmute::<*const u8, unsafe extern "C" fn(PCtx, u64) -> u64>(m.get_finalized_function(ids[p.principal])) };
        Ok(Jit { _modulo: m, principal, literales, _descriptores: descriptores, _enums: enumeraciones, _globales: globales })
    }
}

struct Traductor<'a, 'b> {
    b: FunctionBuilder<'b>,
    m: &'a mut JITModule,
    p: &'a Programa,
    ids: &'a [FuncId],
    rt: &'a HashMap<&'static str, FuncId>,
    descs: &'a [i64],
    enums: &'a [i64],
    globales: i64,
    paralelos: &'a HashMap<*const Sent, FuncId>,
    literales: &'a mut Vec<*mut Texto>,
    tipos: &'a [Tipo],
    vars: Vec<Variable>,
    refs: HashMap<FuncId, FuncRef>,
    ctx: Value,
    /// La profundidad de recursión de las funciones a las que llama esta.
    prof: Value,
    salida: Block,
    bucles: Vec<(Block, Block)>,
    terminado: bool,
}

impl<'a, 'b> Traductor<'a, 'b> {
    fn traducir(
        mut b: FunctionBuilder<'b>, m: &'a mut JITModule, p: &'a Programa, entorno: &Entorno<'a>,
        literales: &'a mut Vec<*mut Texto>, f: &'a Funcion,
    ) {
        let entrada = b.create_block();
        b.append_block_params_for_function_params(entrada);
        b.switch_to_block(entrada);
        b.seal_block(entrada);
        let params: Vec<Value> = b.block_params(entrada).to_vec();
        let ctx = params[0];
        let salida = b.create_block();
        b.append_block_param(salida, types::I64);

        // Límite de recursión.
        let prof = params[1];
        let excede = b.ins().icmp_imm(IntCC::SignedGreaterThanOrEqual, prof, LIMITE_RECURSION as i64);
        let (b_rec, b_ok) = (b.create_block(), b.create_block());
        b.ins().brif(excede, b_rec, &[], b_ok, &[]);
        b.switch_to_block(b_rec);
        b.seal_block(b_rec);
        let codigo = b.ins().iconst(types::I64, Fallo::Recursion as i64);
        b.ins().store(MemFlags::trusted(), codigo, ctx, OFF_ERROR);
        let pos = b.ins().iconst(types::I64, f.pos.empaquetar() as i64);
        b.ins().store(MemFlags::trusted(), pos, ctx, OFF_POS);
        // Los parámetros de texto son propiedad de esta función: se sueltan también aquí.
        let mut t = Traductor { b, m, p, ids: entorno.ids, rt: entorno.rt, descs: entorno.descs, enums: entorno.enums, globales: entorno.globales, paralelos: entorno.paralelos, literales, tipos: &f.tipos_locales, vars: Vec::new(), refs: HashMap::new(), ctx, prof, salida, bucles: Vec::new(), terminado: false };
        for (i, ty) in f.tipos_locales.iter().enumerate().take(f.n_params) {
            t.soltar(params[i + 2], *ty);
        }
        let cero = t.b.ins().iconst(types::I64, 0);
        t.b.ins().return_(&[cero]);
        t.b.switch_to_block(b_ok);
        t.b.seal_block(b_ok);
        t.prof = t.b.ins().iadd_imm(prof, 1);

        for (i, ty) in f.tipos_locales.iter().enumerate() {
            let v = t.b.declare_var(tipo_cl(*ty));
            let inicial = if i < f.n_params {
                t.desde_crudo(params[i + 2], *ty)
            } else if *ty == Tipo::Decimal {
                t.b.ins().f64const(0.0)
            } else if ty.es_lista() {
                t.b.ins().load(types::I64, MemFlags::trusted(), ctx, OFF_VACIA) // la lista vacía compartida
            } else {
                t.b.ins().iconst(tipo_cl(*ty), 0) // también el texto vacío (puntero nulo)
            };
            t.b.def_var(v, inicial);
            t.vars.push(v);
        }

        t.bloque(&f.cuerpo);
        if !t.terminado {
            let cero = t.b.ins().iconst(types::I64, 0);
            t.b.ins().jump(t.salida, &[cero.into()]);
        }
        // Salida común: suelta las variables de texto y devuelve.
        t.b.switch_to_block(t.salida);
        t.b.seal_block(t.salida);
        let v = t.b.block_params(t.salida)[0];
        for (i, ty) in f.tipos_locales.iter().enumerate() {
            if ty.es_contado() {
                let s = t.b.use_var(t.vars[i]);
                t.soltar(s, *ty);
            }
        }
        t.b.ins().return_(&[v]);
        t.b.finalize();
    }

    /// El cuerpo de un `paralelo para` de `f`, como función aparte: ejecuta en orden las vueltas `[desde, hasta)`.
    /// Usa las mismas variables que `f`, con el valor que tenían al empezar el bucle (llegan en `variables`, una
    /// ranura de 64 bits por variable). Son prestadas: aquí no se cuenta ni se suelta ninguna referencia, y el
    /// comprobador garantiza que el cuerpo tampoco lo hace (ver `rau_semantica::paralelo`).
    fn traducir_paralelo(
        mut b: FunctionBuilder<'b>, m: &'a mut JITModule, p: &'a Programa, entorno: &Entorno<'a>,
        literales: &'a mut Vec<*mut Texto>, f: &'a Funcion, s: &'a Sent,
    ) {
        let Sent::Paralelo { var, cuerpo, .. } = s else { unreachable!("solo se llama con un bucle paralelo") };
        let entrada = b.create_block();
        b.append_block_params_for_function_params(entrada);
        b.switch_to_block(entrada);
        b.seal_block(entrada);
        let params: Vec<Value> = b.block_params(entrada).to_vec();
        let (ctx, prof, desde, hasta, variables) = (params[0], params[1], params[2], params[3], params[4]);
        let salida = b.create_block();
        b.append_block_param(salida, types::I64);
        let mut t = Traductor { b, m, p, ids: entorno.ids, rt: entorno.rt, descs: entorno.descs, enums: entorno.enums, globales: entorno.globales, paralelos: entorno.paralelos, literales, tipos: &f.tipos_locales, vars: Vec::new(), refs: HashMap::new(), ctx, prof, salida, bucles: Vec::new(), terminado: false };
        for (i, ty) in f.tipos_locales.iter().enumerate() {
            let v = t.b.declare_var(tipo_cl(*ty));
            let crudo = t.b.ins().load(types::I64, MemFlags::trusted(), variables, 8 * i as i32);
            let inicial = t.desde_crudo(crudo, *ty);
            t.b.def_var(v, inicial);
            t.vars.push(v);
        }
        t.para_rango(*var, desde, hasta, cuerpo);
        if !t.terminado {
            let cero = t.b.ins().iconst(types::I64, 0);
            t.b.ins().jump(t.salida, &[cero.into()]);
        }
        t.b.switch_to_block(t.salida);
        t.b.seal_block(t.salida);
        let v = t.b.block_params(t.salida)[0];
        t.b.ins().return_(&[v]);
        t.b.finalize();
    }

    /// `para var en rango(d, h)`. Contador oculto, como en Python: cambiar la variable no altera las vueltas.
    fn para_rango(&mut self, var: u32, d: Value, h: Value, cuerpo: &[Sent]) {
        let (vi, vh) = (self.b.declare_var(types::I64), self.b.declare_var(types::I64));
        self.b.def_var(vi, d);
        self.b.def_var(vh, h);
        let (b_cab, b_cuerpo, b_inc, b_fin) = (self.b.create_block(), self.b.create_block(), self.b.create_block(), self.b.create_block());
        self.saltar(b_cab, &[]);
        self.b.switch_to_block(b_cab);
        let (i, h) = (self.b.use_var(vi), self.b.use_var(vh));
        let sigue = self.b.ins().icmp(IntCC::SignedLessThan, i, h);
        self.b.ins().brif(sigue, b_cuerpo, &[], b_fin, &[]);
        self.b.switch_to_block(b_cuerpo);
        self.b.seal_block(b_cuerpo);
        self.terminado = false;
        let i = self.b.use_var(vi);
        self.b.def_var(self.vars[var as usize], i);
        self.bucles.push((b_inc, b_fin));
        self.bloque(cuerpo);
        self.bucles.pop();
        if !self.terminado { self.saltar(b_inc, &[]); }
        self.b.switch_to_block(b_inc);
        self.b.seal_block(b_inc);
        let i = self.b.use_var(vi);
        // i < h <= i64::MAX, así que i + 1 no puede desbordar.
        let i2 = self.b.ins().iadd_imm(i, 1);
        self.b.def_var(vi, i2);
        self.saltar(b_cab, &[]);
        self.b.seal_block(b_cab);
        self.b.switch_to_block(b_fin);
        self.b.seal_block(b_fin);
        self.terminado = false;
    }

    fn func_ref(&mut self, id: FuncId) -> FuncRef {
        if let Some(r) = self.refs.get(&id) {
            return *r;
        }
        let r = self.m.declare_func_in_func(id, self.b.func);
        self.refs.insert(id, r);
        r
    }

    fn llamar_rt(&mut self, nombre: &str, args: &[Value]) -> Option<Value> {
        let r = self.func_ref(self.rt[nombre]);
        let call = self.b.ins().call(r, args);
        self.b.inst_results(call).first().copied()
    }

    /// Tras un salto, el código siguiente (inalcanzable) va en un bloque nuevo.
    fn asegurar_bloque(&mut self) {
        if self.terminado {
            let blq = self.b.create_block();
            self.b.switch_to_block(blq);
            self.b.seal_block(blq);
            self.terminado = false;
        }
    }

    fn saltar(&mut self, destino: Block, args: &[Value]) {
        let args: Vec<_> = args.iter().map(|v| (*v).into()).collect();
        self.b.ins().jump(destino, &args);
        self.terminado = true;
    }

    /// Si `cond` es verdadera: guarda el código de error (si se da) y su posición, y sale de la función.
    /// La posición solo se escribe en la rama de error: el camino normal no paga nada.
    fn error_si(&mut self, cond: Value, codigo: Option<Fallo>, pos: Pos) {
        let (b_err, b_sigue) = (self.b.create_block(), self.b.create_block());
        self.b.ins().brif(cond, b_err, &[], b_sigue, &[]);
        self.b.switch_to_block(b_err);
        self.b.seal_block(b_err);
        if let Some(c) = codigo {
            let v = self.b.ins().iconst(types::I64, c as i64);
            self.b.ins().store(MemFlags::trusted(), v, self.ctx, OFF_ERROR);
        }
        self.guardar_pos(pos);
        let cero = self.b.ins().iconst(types::I64, 0);
        self.b.ins().jump(self.salida, &[cero.into()]);
        self.b.switch_to_block(b_sigue);
        self.b.seal_block(b_sigue);
    }

    fn guardar_pos(&mut self, pos: Pos) {
        if pos != Pos::NINGUNA {
            let v = self.b.ins().iconst(types::I64, pos.empaquetar() as i64);
            self.b.ins().store(MemFlags::trusted(), v, self.ctx, OFF_POS);
        }
    }

    /// Cuenta una referencia más a un texto, lista o estructura (para otros tipos no hace nada).
    /// Cuenta una referencia más, en línea: `rc += 1` (los nulos no se cuentan; los inmortales, como la lista vacía
    /// compartida, tienen una cuenta tan grande que nunca llega a cero). Sin llamar al runtime.
    fn retener(&mut self, v: Value, t: Tipo) {
        if !t.es_contado() {
            return;
        }
        let (b_contar, b_fin) = (self.b.create_block(), self.b.create_block());
        self.b.ins().brif(v, b_contar, &[], b_fin, &[]);
        self.b.switch_to_block(b_contar);
        self.b.seal_block(b_contar);
        let rc = self.b.ins().load(types::I64, MemFlags::trusted(), v, soporte::OFF_RC);
        let rc = self.b.ins().iadd_imm(rc, 1);
        self.b.ins().store(MemFlags::trusted(), rc, v, soporte::OFF_RC);
        self.b.ins().jump(b_fin, &[]);
        self.b.switch_to_block(b_fin);
        self.b.seal_block(b_fin);
    }

    fn dir_global(&mut self, i: u32) -> Value {
        self.b.ins().iconst(types::I64, self.globales + 8 * i as i64)
    }

    /// El contenido crudo (64 bits) de la global `i`.
    fn cargar_global(&mut self, i: u32) -> Value {
        let dir = self.dir_global(i);
        self.b.ins().load(types::I64, MemFlags::trusted(), dir, 0)
    }

    fn guardar_global(&mut self, i: u32, crudo: Value) {
        let dir = self.dir_global(i);
        self.b.ins().store(MemFlags::trusted(), crudo, dir, 0);
    }

    /// Suelta una referencia a un texto, lista o estructura (para otros tipos no hace nada).
    /// Suelta una referencia, en línea: `rc -= 1`; solo si llega a cero se llama al runtime, que libera el valor (y lo
    /// que contiene). Al runtime le llega con la cuenta en 1, sin tocar: la baja él a cero.
    fn soltar(&mut self, v: Value, t: Tipo) {
        let n = if t == Tipo::Texto {
            "rau_soltar"
        } else if t.es_lista() {
            "rau_lista_soltar"
        } else if t.es_diccionario() {
            "rau_dic_soltar"
        } else if matches!(t, Tipo::Estructura(_)) {
            "rau_estructura_soltar"
        } else {
            return;
        };
        let (b_bajar, b_liberar, b_guardar, b_fin) = (self.b.create_block(), self.b.create_block(), self.b.create_block(), self.b.create_block());
        self.b.ins().brif(v, b_bajar, &[], b_fin, &[]);
        self.b.switch_to_block(b_bajar);
        self.b.seal_block(b_bajar);
        let rc = self.b.ins().load(types::I64, MemFlags::trusted(), v, soporte::OFF_RC);
        let queda = self.b.ins().iadd_imm(rc, -1);
        self.b.ins().brif(queda, b_guardar, &[], b_liberar, &[]);
        self.b.switch_to_block(b_liberar);
        self.b.seal_block(b_liberar);
        self.llamar_rt(n, &[v]);
        self.b.ins().jump(b_fin, &[]);
        self.b.switch_to_block(b_guardar);
        self.b.seal_block(b_guardar);
        self.b.ins().store(MemFlags::trusted(), queda, v, soporte::OFF_RC);
        self.b.ins().jump(b_fin, &[]);
        self.b.switch_to_block(b_fin);
        self.b.seal_block(b_fin);
    }

    /// La clase de ranura de `t` como constante del código generado.
    fn const_clase(&mut self, t: Tipo) -> Value {
        let c = clase(t, self.p, self.enums);
        self.b.ins().iconst(types::I64, c)
    }

    /// Evalúa una lista sin tomar una referencia propia si ya está en una variable.
    /// Devuelve el valor y si hay que soltarlo después.
    fn expr_prestada(&mut self, e: &Expr) -> (Value, bool) {
        match e {
            Expr::Local(r) => (self.b.use_var(self.vars[*r as usize]), false),
            _ => (self.expr(e), true),
        }
    }

    /// Como `expr_prestada`, y además presta `variable.campo` (y `a.b.c`) sin contar una referencia cuando lo que
    /// se evalúa después mientras se usa (`despues`) no tiene efectos: nada puede cambiar ese campo ni soltar el
    /// objeto (ver `Expr::sin_efectos`). Así `yo.xs[i]` dentro de un bucle no llama al runtime para contar.
    fn expr_prestada_si(&mut self, e: &Expr, despues: &[&Expr]) -> (Value, bool) {
        if let Expr::Campo(objeto, indice, tc, pos) = e {
            if tc.es_contado() && objeto.es_cadena_de_campos() && despues.iter().all(|x| x.sin_efectos()) {
                let (ov, _) = self.expr_prestada_si(objeto, &[]);
                self.comprobar_con_valor(ov, *pos);
                let crudo = self.b.ins().load(types::I64, MemFlags::trusted(), ov, soporte::OFF_CAMPOS + 8 * *indice as i32);
                return (self.desde_crudo(crudo, *tc), false);
            }
        }
        self.expr_prestada(e)
    }

    /// Error de ejecución si `o` (una estructura) es nulo: una variable a la que nunca se asignó un objeto.
    fn comprobar_con_valor(&mut self, o: Value, pos: Pos) {
        let nulo = self.b.ins().icmp_imm(IntCC::Equal, o, 0);
        let (b_err, b_ok) = (self.b.create_block(), self.b.create_block());
        self.b.ins().brif(nulo, b_err, &[], b_ok, &[]);
        self.b.switch_to_block(b_err);
        self.b.seal_block(b_err);
        self.llamar_rt("rau_error_sin_valor", &[self.ctx]);
        self.guardar_pos(pos);
        let cero = self.b.ins().iconst(types::I64, 0);
        self.b.ins().jump(self.salida, &[cero.into()]);
        self.b.switch_to_block(b_ok);
        self.b.seal_block(b_ok);
    }

    /// Lo que se desplaza el índice para llegar a un elemento: las listas de booleanos son compactas (un byte por
    /// elemento); las demás, de ranuras de 8 bytes.
    fn escala(elem: Tipo) -> i64 {
        if matches!(elem, Tipo::Booleano) { 0 } else { 3 }
    }

    /// Lee el elemento (en crudo, de 64 bits) que hay en `dir`.
    fn cargar_elemento(&mut self, dir: Value, elem: Tipo) -> Value {
        if matches!(elem, Tipo::Booleano) {
            self.b.ins().uload8(types::I64, MemFlags::trusted(), dir, 0)
        } else {
            self.b.ins().load(types::I64, MemFlags::trusted(), dir, 0)
        }
    }

    /// Escribe el elemento (en crudo) en `dir`.
    fn guardar_elemento(&mut self, crudo: Value, dir: Value, elem: Tipo) {
        if matches!(elem, Tipo::Booleano) {
            self.b.ins().istore8(MemFlags::trusted(), crudo, dir, 0);
        } else {
            self.b.ins().store(MemFlags::trusted(), crudo, dir, 0);
        }
    }

    /// Dirección del elemento `i` de la lista `l` (de elementos `elem`), comprobando los límites. Los índices
    /// negativos cuentan desde el final, como en Python.
    fn direccion_elemento(&mut self, l: Value, i: Value, elem: Tipo, pos: Pos) -> Value {
        let largo = self.b.ins().load(types::I64, MemFlags::trusted(), l, soporte::OFF_LEN);
        let negativo = self.b.ins().icmp_imm(IntCC::SignedLessThan, i, 0);
        let desde_el_final = self.b.ins().iadd(i, largo);
        let idx = self.b.ins().select(negativo, desde_el_final, i);
        // Sin signo: un índice negativo que sigue siéndolo tras ajustar también cae fuera.
        let fuera = self.b.ins().icmp(IntCC::UnsignedGreaterThanOrEqual, idx, largo);
        let (b_err, b_ok) = (self.b.create_block(), self.b.create_block());
        self.b.ins().brif(fuera, b_err, &[], b_ok, &[]);
        self.b.switch_to_block(b_err);
        self.b.seal_block(b_err);
        self.llamar_rt("rau_error_indice", &[self.ctx, i, largo]);
        self.guardar_pos(pos);
        let cero = self.b.ins().iconst(types::I64, 0);
        self.b.ins().jump(self.salida, &[cero.into()]);
        self.b.switch_to_block(b_ok);
        self.b.seal_block(b_ok);
        let datos = self.b.ins().load(types::I64, MemFlags::trusted(), l, soporte::OFF_DATOS);
        let desplazamiento = self.b.ins().ishl_imm(idx, Self::escala(elem));
        self.b.ins().iadd(datos, desplazamiento)
    }

    /// Tras una llamada que puede fallar: si hay un error pendiente, sale de la función.
    /// `pos` es la de la operación que acaba de llamar, o `NINGUNA` si el error viene de otra función
    /// (que ya dejó su propia posición).
    fn propagar_error(&mut self, pos: Pos) {
        let err = self.b.ins().load(types::I64, MemFlags::trusted(), self.ctx, OFF_ERROR);
        let hay = self.b.ins().icmp_imm(IntCC::NotEqual, err, 0);
        self.error_si(hay, None, pos);
    }

    fn a_crudo(&mut self, v: Value, t: Tipo) -> Value {
        match t {
            Tipo::Decimal => self.b.ins().bitcast(types::I64, MemFlags::new(), v),
            Tipo::Booleano => self.b.ins().uextend(types::I64, v),
            _ => v,
        }
    }

    fn desde_crudo(&mut self, v: Value, t: Tipo) -> Value {
        match t {
            Tipo::Decimal => self.b.ins().bitcast(types::F64, MemFlags::new(), v),
            Tipo::Booleano => self.b.ins().ireduce(types::I8, v),
            _ => v,
        }
    }

    fn tipo(&self, e: &Expr) -> Tipo {
        match e {
            Expr::Entero(_) | Expr::AEntero(..) | Expr::NegEntero(..) => Tipo::Entero,
            Expr::Decimal(_) | Expr::ADecimal(..) | Expr::NegDecimal(_) => Tipo::Decimal,
            Expr::Texto(_) | Expr::ATexto(_) | Expr::EnumATexto(..) | Expr::Leer(..) => Tipo::Texto,
            Expr::Lib(_, _, t, _) | Expr::Externa(_, _, t, _) => *t,
            Expr::Mat(m, ..) => m.resultado(),
            Expr::Bool(_) | Expr::No(_) | Expr::Y(..) | Expr::O(..) => Tipo::Booleano,
            Expr::Local(r) => self.tipos[*r as usize],
            Expr::Global(_, t) => *t,
            Expr::Llamar(f, _) => self.p.funciones[*f as usize].retorno,
            Expr::Imprimir(_) | Expr::Agregar(..) | Expr::Extender(..) => Tipo::Nada,
            Expr::Lista(_, t) | Expr::Dic(_, t) | Expr::Indice(_, _, t, _) | Expr::Nueva(_, _, t) | Expr::Campo(_, _, t, _) => *t,
            Expr::Largo(_) => Tipo::Entero,
            Expr::Binaria(op, ..) => match op {
                Op::AritEntero(_) => Tipo::Entero,
                Op::AritDecimal(_) => Tipo::Decimal,
                Op::Concatenar => Tipo::Texto,
                Op::ConcatLista(t) => *t,
                _ => Tipo::Booleano,
            },
        }
    }

    // ---------- Sentencias ----------

    fn bloque(&mut self, b: &[Sent]) {
        for s in b {
            self.asegurar_bloque();
            self.sentencia(s);
        }
    }

    fn sentencia(&mut self, s: &Sent) {
        match s {
            Sent::Asignar(r, e) => {
                let nuevo = self.expr(e);
                let var = self.vars[*r as usize];
                let tipo = self.tipos[*r as usize];
                if tipo.es_contado() {
                    // El valor nuevo se calcula antes de soltar el viejo (`s = s + "x"`).
                    let viejo = self.b.use_var(var);
                    self.b.def_var(var, nuevo);
                    self.soltar(viejo, tipo);
                } else {
                    self.b.def_var(var, nuevo);
                }
            }
            Sent::AsignarGlobal(i, tipo, e, inicial) => {
                let nuevo = self.expr(e);
                // Igual que con una local: el valor nuevo se calcula antes de soltar el viejo.
                let viejo = (tipo.es_contado() && !inicial).then(|| self.cargar_global(*i));
                let crudo = self.a_crudo(nuevo, *tipo);
                self.guardar_global(*i, crudo);
                if let Some(v) = viejo {
                    self.soltar(v, *tipo);
                }
            }
            Sent::SoltarGlobal(i, tipo) => {
                let v = self.cargar_global(*i);
                self.soltar(v, *tipo);
            }
            Sent::Expr(e) => {
                let t = self.tipo(e);
                let v = self.expr(e);
                self.soltar(v, t);
            }
            Sent::Bloque(b) => self.bloque(b),
            Sent::AsignarCampo { objeto, indice, tipo, valor, pos } => {
                let (ov, propio) = self.expr_prestada_si(objeto, &[valor]);
                let vv = self.expr(valor);
                self.comprobar_con_valor(ov, *pos);
                let crudo = self.a_crudo(vv, *tipo);
                let desplazamiento = soporte::OFF_CAMPOS + 8 * *indice as i32;
                if tipo.es_contado() {
                    let viejo = self.b.ins().load(types::I64, MemFlags::trusted(), ov, desplazamiento);
                    self.b.ins().store(MemFlags::trusted(), crudo, ov, desplazamiento);
                    self.soltar(viejo, *tipo);
                } else {
                    self.b.ins().store(MemFlags::trusted(), crudo, ov, desplazamiento);
                }
                if propio { let t = self.tipo(objeto); self.soltar(ov, t); }
            }
            Sent::AsignarIndice { lista, indice, valor, pos } => {
                let tl = self.tipo(lista);
                let elem = tl.elemento().or(tl.dic_tipos().map(|d| d.1)).expect("la semántica solo indexa listas y diccionarios");
                let (lv, propia) = self.expr_prestada_si(lista, &[indice, valor]);
                let iv = self.expr(indice);
                let vv = self.expr(valor);
                if tl.es_diccionario() {
                    let crudo = self.a_crudo(vv, elem);
                    self.llamar_rt("rau_dic_poner", &[self.ctx, lv, iv, crudo]);
                    self.propagar_error(*pos);
                    if propia { self.soltar(lv, tl); }
                    return;
                }
                let dir = self.direccion_elemento(lv, iv, elem, *pos);
                let crudo = self.a_crudo(vv, elem);
                if elem.es_contado() {
                    let viejo = self.b.ins().load(types::I64, MemFlags::trusted(), dir, 0);
                    self.b.ins().store(MemFlags::trusted(), crudo, dir, 0);
                    self.soltar(viejo, elem);
                } else {
                    self.guardar_elemento(crudo, dir, elem);
                }
                if propia { let t = self.tipo(lista); self.soltar(lv, t); }
            }
            Sent::ParaLista { var, oculta, cuerpo } => {
                let elem = self.tipos[*var as usize];
                let vi = self.b.declare_var(types::I64);
                let cero = self.b.ins().iconst(types::I64, 0);
                self.b.def_var(vi, cero);
                let (b_cab, b_cuerpo, b_inc, b_fin) = (self.b.create_block(), self.b.create_block(), self.b.create_block(), self.b.create_block());
                self.saltar(b_cab, &[]);
                self.b.switch_to_block(b_cab);
                // El largo se lee en cada vuelta: si el cuerpo añade elementos, el bucle los recorre (como en Python).
                let (i, l) = (self.b.use_var(vi), self.b.use_var(self.vars[*oculta as usize]));
                let largo = self.b.ins().load(types::I64, MemFlags::trusted(), l, soporte::OFF_LEN);
                let sigue = self.b.ins().icmp(IntCC::SignedLessThan, i, largo);
                self.b.ins().brif(sigue, b_cuerpo, &[], b_fin, &[]);
                self.b.switch_to_block(b_cuerpo);
                self.b.seal_block(b_cuerpo);
                self.terminado = false;
                let datos = self.b.ins().load(types::I64, MemFlags::trusted(), l, soporte::OFF_DATOS);
                let desplazamiento = self.b.ins().ishl_imm(i, Self::escala(elem));
                let dir = self.b.ins().iadd(datos, desplazamiento);
                let crudo = self.cargar_elemento(dir, elem);
                let v = self.desde_crudo(crudo, elem);
                let var = self.vars[*var as usize];
                if elem.es_contado() {
                    self.retener(v, elem);
                    let viejo = self.b.use_var(var);
                    self.b.def_var(var, v);
                    self.soltar(viejo, elem);
                } else {
                    self.b.def_var(var, v);
                }
                self.bucles.push((b_inc, b_fin));
                self.bloque(cuerpo);
                self.bucles.pop();
                if !self.terminado { self.saltar(b_inc, &[]); }
                self.b.switch_to_block(b_inc);
                self.b.seal_block(b_inc);
                let i = self.b.use_var(vi);
                // i < largo <= i64::MAX, así que i + 1 no puede desbordar.
                let i2 = self.b.ins().iadd_imm(i, 1);
                self.b.def_var(vi, i2);
                self.saltar(b_cab, &[]);
                self.b.seal_block(b_cab);
                self.b.switch_to_block(b_fin);
                self.b.seal_block(b_fin);
                self.terminado = false;
            }
            Sent::Si(c, a, otro) => {
                let cv = self.expr(c);
                let (b_si, b_no, b_fin) = (self.b.create_block(), self.b.create_block(), self.b.create_block());
                self.b.ins().brif(cv, b_si, &[], b_no, &[]);
                for (blq, cuerpo) in [(b_si, a), (b_no, otro)] {
                    self.b.switch_to_block(blq);
                    self.b.seal_block(blq);
                    self.terminado = false;
                    self.bloque(cuerpo);
                    if !self.terminado { self.saltar(b_fin, &[]); }
                }
                self.b.switch_to_block(b_fin);
                self.b.seal_block(b_fin);
                self.terminado = false;
            }
            Sent::Mientras(c, cuerpo) => {
                let (b_cab, b_cuerpo, b_fin) = (self.b.create_block(), self.b.create_block(), self.b.create_block());
                self.saltar(b_cab, &[]);
                self.b.switch_to_block(b_cab);
                self.terminado = false;
                let cv = self.expr(c);
                self.b.ins().brif(cv, b_cuerpo, &[], b_fin, &[]);
                self.b.switch_to_block(b_cuerpo);
                self.b.seal_block(b_cuerpo);
                self.terminado = false;
                self.bucles.push((b_cab, b_fin));
                self.bloque(cuerpo);
                self.bucles.pop();
                if !self.terminado { self.saltar(b_cab, &[]); }
                self.b.seal_block(b_cab);
                self.b.switch_to_block(b_fin);
                self.b.seal_block(b_fin);
                self.terminado = false;
            }
            Sent::ParaRango { var, desde, hasta, cuerpo } => {
                let d = self.expr(desde);
                let h = self.expr(hasta);
                self.para_rango(*var, d, h, cuerpo);
            }
            Sent::Paralelo { desde, hasta, escritas, leidas, .. } => {
                let d = self.expr(desde);
                let h = self.expr(hasta);
                // Las variables de la función, tal como están ahora, para que cada hilo las lea.
                let ranura = self.b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 8 * self.vars.len().max(1) as u32, 3));
                for i in 0..self.vars.len() {
                    let v = self.b.use_var(self.vars[i]);
                    let crudo = self.a_crudo(v, self.tipos[i]);
                    self.b.ins().stack_store(crudo, ranura, 8 * i as i32);
                }
                let variables = self.b.ins().stack_addr(types::I64, ranura, 0);
                // Si una lista en la que se escribe es la misma que otra de las que usa el bucle (dos variables
                // para una sola lista), las vueltas podrían pisarse: entonces van en orden.
                let mut en_orden = self.b.ins().iconst(types::I64, 0);
                for (k, e) in escritas.iter().enumerate() {
                    for o in escritas[k + 1..].iter().chain(leidas) {
                        let (a, b) = (self.b.use_var(self.vars[*e as usize]), self.b.use_var(self.vars[*o as usize]));
                        let misma = self.b.ins().icmp(IntCC::Equal, a, b);
                        let misma = self.b.ins().uextend(types::I64, misma);
                        en_orden = self.b.ins().bor(en_orden, misma);
                    }
                }
                let fref = self.func_ref(self.paralelos[&(s as *const Sent)]);
                let cuerpo = self.b.ins().func_addr(types::I64, fref);
                self.llamar_rt("rau_paralelo", &[self.ctx, cuerpo, self.prof, variables, d, h, en_orden]);
                self.propagar_error(Pos::NINGUNA);
            }
            Sent::Devolver(Some(e)) => {
                let t = self.tipo(e);
                let v = self.expr(e);
                let crudo = self.a_crudo(v, t);
                self.saltar(self.salida, &[crudo]);
            }
            Sent::Devolver(None) => {
                let cero = self.b.ins().iconst(types::I64, 0);
                self.saltar(self.salida, &[cero]);
            }
            Sent::Romper => { let (_, fin) = *self.bucles.last().unwrap(); self.saltar(fin, &[]); }
            Sent::Continuar => { let (cont, _) = *self.bucles.last().unwrap(); self.saltar(cont, &[]); }
        }
    }

    // ---------- Expresiones ----------

    /// Evalúa una expresión. Si es de texto, el resultado es una referencia propia.
    fn expr(&mut self, e: &Expr) -> Value {
        match e {
            Expr::Externa(..) => unreachable!("`ejecutar` rechaza los programas con externas"),
            Expr::Entero(k) => self.b.ins().iconst(types::I64, *k),
            Expr::Decimal(x) => self.b.ins().f64const(*x),
            Expr::Bool(v) => self.b.ins().iconst(types::I8, *v as i64),
            Expr::Texto(s) => {
                let p = soporte::nuevo(s.to_string());
                let v = self.b.ins().iconst(types::I64, p as i64);
                if !p.is_null() {
                    self.literales.push(p);
                    self.llamar_rt("rau_retener", &[v]);
                }
                v
            }
            Expr::Local(r) => {
                let v = self.b.use_var(self.vars[*r as usize]);
                self.retener(v, self.tipos[*r as usize]);
                v
            }
            Expr::Global(i, t) => {
                let crudo = self.cargar_global(*i);
                let v = self.desde_crudo(crudo, *t);
                self.retener(v, *t);
                v
            }
            Expr::Llamar(f, args) => {
                let tipos_dest = &self.p.funciones[*f as usize].tipos_locales;
                let mut vals = vec![self.ctx, self.prof];
                for (a, t) in args.iter().zip(tipos_dest) {
                    let v = self.expr(a);
                    vals.push(self.a_crudo(v, *t));
                }
                let fref = self.func_ref(self.ids[*f as usize]);
                let call = self.b.ins().call(fref, &vals);
                let v = self.b.inst_results(call)[0];
                self.propagar_error(Pos::NINGUNA);
                let ret = self.p.funciones[*f as usize].retorno;
                self.desde_crudo(v, ret)
            }
            Expr::Mat(m, args, pos) => {
                let vs: Vec<Value> = args.iter().map(|a| self.expr(a)).collect();
                let nombre = match m {
                    Mat::AbsDecimal => return self.b.ins().fabs(vs[0]),
                    Mat::MinEntero => return self.b.ins().smin(vs[0], vs[1]),
                    Mat::MaxEntero => return self.b.ins().smax(vs[0], vs[1]),
                    // Como `min`/`max` de Python: gana el primero salvo que el segundo sea estrictamente menor/mayor.
                    Mat::MinDecimal | Mat::MaxDecimal => {
                        let cc = if *m == Mat::MinDecimal { FloatCC::LessThan } else { FloatCC::GreaterThan };
                        let segundo_gana = self.b.ins().fcmp(cc, vs[1], vs[0]);
                        return self.b.ins().select(segundo_gana, vs[1], vs[0]);
                    }
                    Mat::AbsEntero => "rau_abs_entero",
                    Mat::Raiz => "rau_raiz",
                    Mat::PotEntero => "rau_pot_entero",
                    Mat::PotDecimal => "rau_pot_decimal",
                    Mat::Piso => "rau_piso",
                    Mat::Techo => "rau_techo",
                    Mat::Redondear => "rau_redondear",
                    _ => return self.llamar_rt(m.trigonometrica().expect("trigonométrica"), &vs).unwrap(),
                };
                let mut a = vec![self.ctx];
                a.extend(vs);
                let r = self.llamar_rt(nombre, &a).unwrap();
                self.propagar_error(*pos);
                r
            }
            Expr::Lib(l, args, t, pos) => {
                let nombre = match l {
                    Lib::LeerArchivo => "rau_lib_leer_archivo",
                    Lib::EscribirArchivo => "rau_lib_escribir_archivo",
                    Lib::AgregarArchivo => "rau_lib_agregar_archivo",
                    Lib::ExisteArchivo => "rau_lib_existe_archivo",
                    Lib::LargoTexto => "rau_lib_largo_texto",
                    Lib::Mayusculas => "rau_lib_mayusculas",
                    Lib::Minusculas => "rau_lib_minusculas",
                    Lib::Recortar => "rau_lib_recortar",
                    Lib::ContieneTexto => "rau_lib_contiene_texto",
                    Lib::Reemplazar => "rau_lib_reemplazar",
                    Lib::Dividir => "rau_lib_dividir",
                    Lib::Unir => "rau_lib_unir",
                    Lib::Ordenar => "rau_lib_ordenar",
                    Lib::Invertir => "rau_lib_invertir",
                    Lib::ContieneLista => "rau_lib_contiene_lista",
                    Lib::Sacar => "rau_lib_sacar",
                    Lib::Claves => "rau_lib_claves",
                    Lib::Valores => "rau_lib_valores",
                    Lib::Tiene => "rau_lib_tiene",
                    Lib::Quitar => "rau_lib_quitar",
                    Lib::Aleatorio => "rau_lib_aleatorio",
                    Lib::AleatorioEntre => "rau_lib_aleatorio_entre",
                    Lib::Semilla => "rau_lib_semilla",
                    Lib::Ahora => "rau_lib_ahora",
                    Lib::Esperar => "rau_lib_esperar",
                    Lib::TcpEscuchar => "rau_lib_tcp_escuchar",
                    Lib::TcpPuerto => "rau_lib_tcp_puerto",
                    Lib::TcpAceptar => "rau_lib_tcp_aceptar",
                    Lib::TcpEsperar => "rau_lib_tcp_esperar",
                    Lib::TcpLeer => "rau_lib_tcp_leer",
                    Lib::TcpEnviar => "rau_lib_tcp_enviar",
                    Lib::TcpEnviarArchivo => "rau_lib_tcp_enviar_archivo",
                    Lib::TcpEnviarArchivoGzip => "rau_lib_tcp_enviar_archivo_gzip",
                    Lib::TamanoArchivo => "rau_lib_tamano_archivo",
                    Lib::ModificadoArchivo => "rau_lib_modificado_archivo",
                    Lib::HttpObtener => "rau_lib_http_obtener",
                    Lib::HttpPedir => "rau_lib_http_pedir",
                    Lib::CrearFecha => "rau_lib_crear_fecha",
                    Lib::FormatearFecha => "rau_lib_formatear_fecha",
                    Lib::FormatearFechaEn => "rau_lib_formatear_fecha_en",
                    Lib::TcpCerrar => "rau_lib_tcp_cerrar",
                    Lib::Entorno => "rau_lib_entorno",
                    Lib::Bytes => "rau_lib_bytes",
                    Lib::TextoDeBytes => "rau_lib_texto_de_bytes",
                    Lib::LeerBytes => "rau_lib_leer_bytes",
                    Lib::EscribirBytes => "rau_lib_escribir_bytes",
                    Lib::EsLetra => "rau_lib_es_letra",
                    Lib::EsAlfanumerico => "rau_lib_es_alfanumerico",
                    Lib::Argumentos => "rau_lib_argumentos",
                    Lib::Salir => "rau_lib_salir",
                    Lib::EjecutarPrograma => "rau_lib_ejecutar_programa",
                    Lib::CrearCarpeta => "rau_lib_crear_carpeta",
                    Lib::BorrarArchivo => "rau_lib_borrar_archivo",
                    Lib::LeerEntrada => "rau_lib_leer_entrada",
                    Lib::ImprimirError => "rau_lib_imprimir_error",
                    Lib::LiberarCiclos => "rau_lib_liberar_ciclos",
                    Lib::Letras => "rau_lib_letras",
                    Lib::EmpiezaCon => "rau_lib_empieza_con",
                    Lib::TerminaCon => "rau_lib_termina_con",
                    Lib::Posicion => "rau_lib_posicion",
                    Lib::Subtexto => "rau_lib_subtexto",
                    Lib::SacarEn => "rau_lib_sacar_en",
                    Lib::Insertar => "rau_lib_insertar",
                    Lib::Sublista => "rau_lib_sublista",
                    Lib::Repetir => "rau_lib_repetir",
                    Lib::Suma => "rau_lib_suma",
                    Lib::MinimoLista => "rau_lib_minimo_lista",
                    Lib::MaximoLista => "rau_lib_maximo_lista",
                };
                // Los textos se pasan con su propia referencia (la función los consume); las listas se prestan.
                let (mut vs, mut prestadas) = (vec![self.ctx], Vec::new());
                for (i, a) in args.iter().enumerate() {
                    let ta = self.tipo(a);
                    if ta.es_lista() || ta.es_diccionario() {
                        let despues: Vec<&Expr> = args[i + 1..].iter().collect();
                        let (v, propia) = self.expr_prestada_si(a, &despues);
                        if propia { prestadas.push((v, ta)); }
                        vs.push(v);
                    } else {
                        let v = self.expr(a);
                        vs.push(self.a_crudo(v, ta));
                    }
                }
                let r = self.llamar_rt(nombre, &vs).unwrap();
                self.propagar_error(*pos);
                for (v, ta) in prestadas { self.soltar(v, ta); }
                if *t == Tipo::Nada { self.b.ins().iconst(types::I64, 0) } else { self.desde_crudo(r, *t) }
            }
            Expr::Leer(mensaje, pos) => {
                let m = self.expr(mensaje);
                let r = self.llamar_rt("rau_leer", &[self.ctx, m]).unwrap();
                self.propagar_error(*pos);
                r
            }
            Expr::EnumATexto(x, i) => {
                let v = self.expr(x);
                let d = self.b.ins().iconst(types::I64, self.enums[*i as usize]);
                self.llamar_rt("rau_texto_de_enum", &[d, v]).unwrap()
            }
            Expr::Nueva(indice, valores, _) => {
                let desc = self.b.ins().iconst(types::I64, self.descs[*indice as usize]);
                let o = self.llamar_rt("rau_estructura_nueva", &[desc]).unwrap();
                for (i, valor) in valores.iter().enumerate() {
                    let tc = self.p.estructuras[*indice as usize].campos[i].1;
                    let v = self.expr(valor);
                    let crudo = self.a_crudo(v, tc);
                    self.b.ins().store(MemFlags::trusted(), crudo, o, soporte::OFF_CAMPOS + 8 * i as i32);
                }
                o
            }
            Expr::Campo(objeto, indice, tc, pos) => {
                let (ov, propio) = self.expr_prestada_si(objeto, &[]);
                self.comprobar_con_valor(ov, *pos);
                let crudo = self.b.ins().load(types::I64, MemFlags::trusted(), ov, soporte::OFF_CAMPOS + 8 * *indice as i32);
                let v = self.desde_crudo(crudo, *tc);
                // El campo leído es una referencia propia: se cuenta antes de soltar el objeto.
                self.retener(v, *tc);
                if propio { let t = self.tipo(objeto); self.soltar(ov, t); }
                v
            }
            Expr::Lista(items, tipo) => {
                let elem = tipo.elemento().expect("la semántica solo crea listas con tipo de lista");
                let (codigo, n) = (self.const_clase(elem), self.b.ins().iconst(types::I64, items.len() as i64));
                let l = self.llamar_rt("rau_lista_nueva", &[codigo, n]).unwrap();
                for it in items {
                    let v = self.expr(it);
                    let crudo = self.a_crudo(v, elem);
                    self.llamar_rt("rau_lista_push", &[l, crudo]);
                }
                l
            }
            Expr::Dic(pares, tipo) => {
                let (tk, tv) = tipo.dic_tipos().expect("la semántica solo crea diccionarios con tipo de diccionario");
                let (texto, clase_v) = (self.b.ins().iconst(types::I64, (tk == Tipo::Texto) as i64), self.const_clase(tv));
                let d = self.llamar_rt("rau_dic_nuevo", &[texto, clase_v]).unwrap();
                for (k, v) in pares {
                    let (kv, vv) = (self.expr(k), self.expr(v));
                    let crudo = self.a_crudo(vv, tv);
                    self.llamar_rt("rau_dic_poner", &[self.ctx, d, kv, crudo]);
                }
                d
            }
            Expr::Indice(lista, indice, elem, pos) => {
                let (lv, propia) = self.expr_prestada_si(lista, &[indice]);
                let iv = self.expr(indice);
                let crudo = if self.tipo(lista).es_diccionario() {
                    let r = self.llamar_rt("rau_dic_obtener", &[self.ctx, lv, iv]).unwrap();
                    self.propagar_error(*pos);
                    r
                } else {
                    let dir = self.direccion_elemento(lv, iv, *elem, *pos);
                    self.cargar_elemento(dir, *elem)
                };
                let v = self.desde_crudo(crudo, *elem);
                // El texto leído es una referencia propia: se cuenta antes de soltar la lista.
                self.retener(v, *elem);
                if propia { let t = self.tipo(lista); self.soltar(lv, t); }
                v
            }
            Expr::Largo(lista) => {
                let (lv, propia) = self.expr_prestada_si(lista, &[]);
                let largo = if self.tipo(lista).es_diccionario() {
                    self.llamar_rt("rau_dic_largo", &[lv]).unwrap()
                } else {
                    self.b.ins().load(types::I64, MemFlags::trusted(), lv, soporte::OFF_LEN)
                };
                if propia { let t = self.tipo(lista); self.soltar(lv, t); }
                largo
            }
            Expr::Agregar(lista, valor) => {
                let elem = self.tipo(lista).elemento().expect("la semántica solo agrega a listas");
                let (lv, propia) = self.expr_prestada_si(lista, &[valor]);
                let v = self.expr(valor);
                let crudo = self.a_crudo(v, elem);
                // Si cabe, se escribe en línea (lo normal: la capacidad crece al doble); si no, el runtime amplía
                // la lista o avisa de que es la lista vacía compartida (capacidad 0).
                let largo = self.b.ins().load(types::I64, MemFlags::trusted(), lv, soporte::OFF_LEN);
                let cap = self.b.ins().load(types::I64, MemFlags::trusted(), lv, soporte::OFF_CAP);
                let cabe = self.b.ins().icmp(IntCC::UnsignedLessThan, largo, cap);
                let (b_rapido, b_lento, b_fin) = (self.b.create_block(), self.b.create_block(), self.b.create_block());
                self.b.ins().brif(cabe, b_rapido, &[], b_lento, &[]);
                self.b.switch_to_block(b_rapido);
                self.b.seal_block(b_rapido);
                let datos = self.b.ins().load(types::I64, MemFlags::trusted(), lv, soporte::OFF_DATOS);
                let desp = self.b.ins().ishl_imm(largo, Self::escala(elem));
                let dir = self.b.ins().iadd(datos, desp);
                self.guardar_elemento(crudo, dir, elem);
                let largo2 = self.b.ins().iadd_imm(largo, 1);
                self.b.ins().store(MemFlags::trusted(), largo2, lv, soporte::OFF_LEN);
                self.b.ins().jump(b_fin, &[]);
                self.b.switch_to_block(b_lento);
                self.b.seal_block(b_lento);
                self.llamar_rt("rau_lista_agregar", &[self.ctx, lv, crudo]);
                self.propagar_error(Pos::NINGUNA);
                self.b.ins().jump(b_fin, &[]);
                self.b.switch_to_block(b_fin);
                self.b.seal_block(b_fin);
                if propia { let t = self.tipo(lista); self.soltar(lv, t); }
                self.b.ins().iconst(types::I64, 0)
            }
            Expr::Extender(lista, otra) => {
                let t = self.tipo(lista);
                let elem = t.elemento().expect("la semántica solo extiende listas");
                let (lv, propia) = self.expr_prestada_si(lista, &[otra]);
                let (ov, propia_o) = self.expr_prestada_si(otra, &[]);
                let k = self.const_clase(elem);
                self.llamar_rt("rau_lista_extender", &[self.ctx, lv, ov, k]);
                if propia { self.soltar(lv, t); }
                if propia_o { self.soltar(ov, t); }
                self.propagar_error(Pos::NINGUNA);
                self.b.ins().iconst(types::I64, 0)
            }
            Expr::Imprimir(args) => {
                for (i, a) in args.iter().enumerate() {
                    if i > 0 { self.llamar_rt("rau_imprimir_espacio", &[self.ctx]); }
                    let t = self.tipo(a);
                    let v = self.expr(a);
                    match t {
                        Tipo::Entero => { self.llamar_rt("rau_imprimir_entero", &[self.ctx, v]); }
                        Tipo::Decimal => { self.llamar_rt("rau_imprimir_decimal", &[self.ctx, v]); }
                        Tipo::Booleano => {
                            let w = self.b.ins().uextend(types::I64, v);
                            self.llamar_rt("rau_imprimir_booleano", &[self.ctx, w]);
                        }
                        t if t.es_lista() => { self.llamar_rt("rau_imprimir_lista", &[self.ctx, v]); }
                        t if t.es_diccionario() => { self.llamar_rt("rau_imprimir_dic", &[self.ctx, v]); }
                        Tipo::Estructura(_) => { self.llamar_rt("rau_imprimir_estructura", &[self.ctx, v]); }
                        _ => { self.llamar_rt("rau_imprimir_texto", &[self.ctx, v]); }
                    }
                }
                self.llamar_rt("rau_imprimir_fin", &[self.ctx]);
                self.propagar_error(Pos::NINGUNA);
                self.b.ins().iconst(types::I64, 0)
            }
            Expr::ATexto(x) => {
                let t = self.tipo(x);
                let v = self.expr(x);
                match t {
                    Tipo::Entero => self.llamar_rt("rau_texto_de_entero", &[v]).unwrap(),
                    Tipo::Decimal => self.llamar_rt("rau_texto_de_decimal", &[v]).unwrap(),
                    Tipo::Booleano => {
                        let w = self.b.ins().uextend(types::I64, v);
                        self.llamar_rt("rau_texto_de_booleano", &[w]).unwrap()
                    }
                    t if t.es_lista() => self.llamar_rt("rau_texto_de_lista", &[v]).unwrap(),
                    t if t.es_diccionario() => self.llamar_rt("rau_texto_de_dic", &[v]).unwrap(),
                    Tipo::Estructura(_) => self.llamar_rt("rau_texto_de_estructura", &[v]).unwrap(),
                    _ => v,
                }
            }
            Expr::AEntero(x, t, pos) => {
                let v = self.expr(x);
                match t {
                    Tipo::Booleano => self.b.ins().uextend(types::I64, v),
                    Tipo::Decimal => {
                        // Debe caber en [-2^63, 2^63); los NaN también cuentan como fuera de rango.
                        let (min, max) = (self.b.ins().f64const(-9_223_372_036_854_775_808.0), self.b.ins().f64const(9_223_372_036_854_775_808.0));
                        let (bajo, alto) = (self.b.ins().fcmp(FloatCC::UnorderedOrLessThan, v, min), self.b.ins().fcmp(FloatCC::UnorderedOrGreaterThanOrEqual, v, max));
                        let malo = self.b.ins().bor(bajo, alto);
                        self.error_si(malo, Some(Fallo::Conversion), *pos);
                        self.b.ins().fcvt_to_sint(types::I64, v)
                    }
                    Tipo::Texto => {
                        let r = self.llamar_rt("rau_texto_a_entero", &[self.ctx, v]).unwrap();
                        self.propagar_error(*pos);
                        r
                    }
                    _ => v,
                }
            }
            Expr::ADecimal(x, t, pos) => {
                let v = self.expr(x);
                match t {
                    Tipo::Booleano => { let w = self.b.ins().uextend(types::I64, v); self.b.ins().fcvt_from_sint(types::F64, w) }
                    Tipo::Entero => self.b.ins().fcvt_from_sint(types::F64, v),
                    Tipo::Texto => {
                        let r = self.llamar_rt("rau_texto_a_decimal", &[self.ctx, v]).unwrap();
                        self.propagar_error(*pos);
                        r
                    }
                    _ => v,
                }
            }
            Expr::NegEntero(x, pos) => {
                let v = self.expr(x);
                let es_min = self.b.ins().icmp_imm(IntCC::Equal, v, i64::MIN);
                self.error_si(es_min, Some(Fallo::Desbordamiento), *pos);
                self.b.ins().ineg(v)
            }
            Expr::NegDecimal(x) => { let v = self.expr(x); self.b.ins().fneg(v) }
            Expr::No(x) => { let v = self.expr(x); self.b.ins().bxor_imm(v, 1) }
            Expr::Y(a, c) | Expr::O(a, c) => {
                let va = self.expr(a);
                let (b_der, b_fin) = (self.b.create_block(), self.b.create_block());
                self.b.append_block_param(b_fin, types::I8);
                if matches!(e, Expr::Y(..)) {
                    self.b.ins().brif(va, b_der, &[], b_fin, &[va.into()]);
                } else {
                    self.b.ins().brif(va, b_fin, &[va.into()], b_der, &[]);
                }
                self.b.switch_to_block(b_der);
                self.b.seal_block(b_der);
                let vc = self.expr(c);
                self.b.ins().jump(b_fin, &[vc.into()]);
                self.b.switch_to_block(b_fin);
                self.b.seal_block(b_fin);
                self.b.block_params(b_fin)[0]
            }
            Expr::Binaria(Op::CmpProfundo(c, t), a, b, pos) => {
                let (x, propia_x) = self.expr_prestada_si(a, &[b]);
                let (y, propia_y) = self.expr_prestada_si(b, &[]);
                if matches!(t, Tipo::Estructura(_)) {
                    // Una variable de estructura sin valor es nula: compararla es un error, como leer un campo.
                    self.comprobar_con_valor(x, *pos);
                    self.comprobar_con_valor(y, *pos);
                }
                let k = self.b.ins().iconst(types::I64, i64::from(matches!(c, Cmp::Distinto)));
                let cl = self.const_clase(*t);
                let r = self.llamar_rt("rau_valores_iguales", &[self.ctx, x, y, cl, k]).unwrap();
                let r = self.b.ins().ireduce(types::I8, r);
                if propia_x { self.soltar(x, *t); }
                if propia_y { self.soltar(y, *t); }
                self.propagar_error(*pos);
                r
            }
            Expr::Binaria(Op::ConcatLista(t), a, b, _) => {
                let (x, propia_x) = self.expr_prestada_si(a, &[b]);
                let (y, propia_y) = self.expr_prestada_si(b, &[]);
                let elem = t.elemento().expect("la semántica solo concatena listas");
                let k = self.const_clase(elem);
                let r = self.llamar_rt("rau_listas_concatenar", &[x, y, k]).unwrap();
                if propia_x { self.soltar(x, *t); }
                if propia_y { self.soltar(y, *t); }
                r
            }
            Expr::Binaria(op, a, c, pos) => {
                let (x, y) = (self.expr(a), self.expr(c));
                self.binaria(*op, x, y, *pos)
            }
        }
    }

    /// El valor de `v` si es una constante entera escrita directamente (`iconst`).
    fn constante(&self, v: Value) -> Option<i64> {
        let dfg = &self.b.func.dfg;
        match dfg.value_def(v).inst().map(|i| &dfg.insts[i]) {
            Some(InstructionData::UnaryImm { opcode: Opcode::Iconst, imm }) => Some(imm.bits()),
            _ => None,
        }
    }

    /// `//` o `%` de 64 bits con redondeo hacia abajo, como en Python. Quien llama ya descartó `y == 0` y
    /// `i64::MIN // -1`. Una sola división: el resto sale del cociente (x - q·y).
    fn division_con_signo(&mut self, ar: Arit, x: Value, y: Value) -> Value {
        let q = self.b.ins().sdiv(x, y);
        let qy = self.b.ins().imul(q, y);
        let r = self.b.ins().isub(x, qy);
        // Ajuste de Python: el resto toma el signo del divisor.
        let nz = self.b.ins().icmp_imm(IntCC::NotEqual, r, 0);
        let xr = self.b.ins().bxor(r, y);
        let signos = self.b.ins().icmp_imm(IntCC::SignedLessThan, xr, 0);
        let ajusta = self.b.ins().band(nz, signos);
        if ar == Arit::DivEntera {
            let uno = self.b.ins().uextend(types::I64, ajusta);
            self.b.ins().isub(q, uno)
        } else {
            let r2 = self.b.ins().iadd(r, y);
            self.b.ins().select(ajusta, r2, r)
        }
    }

    fn binaria(&mut self, op: Op, x: Value, y: Value, pos: Pos) -> Value {
        let cc_int = |c: Cmp| match c {
            Cmp::Igual => IntCC::Equal, Cmp::Distinto => IntCC::NotEqual,
            Cmp::Menor => IntCC::SignedLessThan, Cmp::MenorIg => IntCC::SignedLessThanOrEqual,
            Cmp::Mayor => IntCC::SignedGreaterThan, Cmp::MayorIg => IntCC::SignedGreaterThanOrEqual,
        };
        match op {
            Op::AritEntero(ar) => match ar {
                Arit::Suma | Arit::Resta | Arit::Mult => {
                    let (r, of) = match ar {
                        Arit::Suma => self.b.ins().sadd_overflow(x, y),
                        Arit::Resta => self.b.ins().ssub_overflow(x, y),
                        _ => self.b.ins().smul_overflow(x, y),
                    };
                    self.error_si(of, Some(Fallo::Desbordamiento), pos);
                    r
                }
                Arit::DivEntera | Arit::Modulo => {
                    // Divisor constante distinto de 0 y de -1 (`n % 1000`, `x // 2`): no hacen falta las comprobaciones
                    // y Cranelift cambia la división por una multiplicación.
                    let k = self.constante(y);
                    if k.is_some_and(|k| k != 0 && k != -1) {
                        return self.division_con_signo(ar, x, y);
                    }
                    let cero = self.b.ins().icmp_imm(IntCC::Equal, y, 0);
                    self.error_si(cero, Some(Fallo::DivisionCero), pos);
                    // Camino rápido: si los dos caben en 32 bits sin signo (lo normal en bucles e índices), la
                    // división de 32 bits es varias veces más barata que la de 64 y no hace falta ajustar signos.
                    // Es el mismo truco que aplica LLVM en x86 (docs/LLVM.md).
                    let (b_rapido, b_lento, b_fin) = (self.b.create_block(), self.b.create_block(), self.b.create_block());
                    self.b.append_block_param(b_fin, types::I64);
                    let bits = self.b.ins().bor(x, y);
                    let altos = self.b.ins().ushr_imm(bits, 32);
                    let pequenos = self.b.ins().icmp_imm(IntCC::Equal, altos, 0);
                    self.b.ins().brif(pequenos, b_rapido, &[], b_lento, &[]);
                    self.b.switch_to_block(b_rapido);
                    self.b.seal_block(b_rapido);
                    let (x32, y32) = (self.b.ins().ireduce(types::I32, x), self.b.ins().ireduce(types::I32, y));
                    let v32 = if ar == Arit::DivEntera { self.b.ins().udiv(x32, y32) } else { self.b.ins().urem(x32, y32) };
                    let v = self.b.ins().uextend(types::I64, v32);
                    self.b.ins().jump(b_fin, &[v.into()]);
                    self.b.switch_to_block(b_lento);
                    self.b.seal_block(b_lento);
                    let es_min = self.b.ins().icmp_imm(IntCC::Equal, x, i64::MIN);
                    let es_m1 = self.b.ins().icmp_imm(IntCC::Equal, y, -1);
                    let ambos = self.b.ins().band(es_min, es_m1);
                    self.error_si(ambos, Some(Fallo::Desbordamiento), pos);
                    let v = self.division_con_signo(ar, x, y);
                    self.b.ins().jump(b_fin, &[v.into()]);
                    self.b.switch_to_block(b_fin);
                    self.b.seal_block(b_fin);
                    self.b.block_params(b_fin)[0]
                }
                Arit::Div => unreachable!("`/` entre enteros se compila como decimal"),
            },
            Op::AritDecimal(ar) => {
                if matches!(ar, Arit::Div | Arit::DivEntera | Arit::Modulo) {
                    let cero = self.b.ins().f64const(0.0);
                    let es_cero = self.b.ins().fcmp(FloatCC::Equal, y, cero);
                    self.error_si(es_cero, Some(Fallo::DivisionCero), pos);
                }
                match ar {
                    Arit::Suma => self.b.ins().fadd(x, y),
                    Arit::Resta => self.b.ins().fsub(x, y),
                    Arit::Mult => self.b.ins().fmul(x, y),
                    Arit::Div => self.b.ins().fdiv(x, y),
                    Arit::DivEntera => { let q = self.b.ins().fdiv(x, y); self.b.ins().floor(q) }
                    Arit::Modulo => {
                        let q = self.b.ins().fdiv(x, y);
                        let fq = self.b.ins().floor(q);
                        let p = self.b.ins().fmul(y, fq);
                        self.b.ins().fsub(x, p)
                    }
                }
            }
            Op::CmpEntero(c) | Op::CmpBooleano(c) => self.b.ins().icmp(cc_int(c), x, y),
            Op::CmpDecimal(c) => {
                let cc = match c {
                    Cmp::Igual => FloatCC::Equal, Cmp::Distinto => FloatCC::NotEqual,
                    Cmp::Menor => FloatCC::LessThan, Cmp::MenorIg => FloatCC::LessThanOrEqual,
                    Cmp::Mayor => FloatCC::GreaterThan, Cmp::MayorIg => FloatCC::GreaterThanOrEqual,
                };
                self.b.ins().fcmp(cc, x, y)
            }
            Op::CmpTexto(c) => {
                let codigo = match c {
                    Cmp::Igual => 0, Cmp::Distinto => 1, Cmp::Menor => 2,
                    Cmp::MenorIg => 3, Cmp::Mayor => 4, Cmp::MayorIg => 5,
                };
                let k = self.b.ins().iconst(types::I64, codigo);
                let r = self.llamar_rt("rau_comparar_textos", &[x, y, k]).unwrap();
                self.b.ins().ireduce(types::I8, r)
            }
            Op::CmpProfundo(..) | Op::ConcatLista(_) => unreachable!("las listas y estructuras se comparan y se concatenan en `expr`, que las toma prestadas"),
            Op::Concatenar => self.llamar_rt("rau_concatenar", &[x, y]).unwrap(),
        }
    }
}
