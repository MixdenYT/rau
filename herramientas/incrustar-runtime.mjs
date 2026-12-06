// Escribe `compilador/runtime_incrustado.rau`: el runtime de consola (`crates/rau_wasm/runtime/rau_runtime_sistema.wasm`)
// en base64, para que la orden `rau` escrita en Rau (`compilador/orden.rau`) lo lleve dentro y no dependa de
// encontrar el archivo. Lo llama `herramientas/runtime-rau.sh` cada vez que recompila el runtime; la prueba
// `el_runtime_incrustado_esta_al_dia` de `crates/rau_cli/tests/orden_en_rau.rs` avisa si se queda viejo.
//
//     node herramientas/incrustar-runtime.mjs
import { readFileSync, writeFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const raiz = join(dirname(fileURLToPath(import.meta.url)), '..');
const runtime = readFileSync(join(raiz, 'crates/rau_wasm/runtime/rau_runtime_sistema.wasm'));
const b64 = runtime.toString('base64');
const texto = `# Lo escribe \`herramientas/incrustar-runtime.mjs\`: no lo cambies a mano.
#
# El runtime de consola (\`rau_runtime_sistema.wasm\`, ${runtime.length} bytes) en base64. Con él la orden \`rau\` escrita en
# Rau sabe qué funciones tiene el runtime y lo traduce a código máquina junto a cada programa.
const RUNTIME_SISTEMA = "${b64}"

func valor_base64(c: entero) -> entero:
    si c >= 65 y c <= 90:
        devolver c - 65
    si c >= 97 y c <= 122:
        devolver c - 71
    si c >= 48 y c <= 57:
        devolver c + 4
    si c == 43:
        devolver 62
    si c == 47:
        devolver 63
    devolver -1

# Los bytes del runtime de consola.
func runtime_sistema_incrustado() -> lista[entero]:
    letras = bytes(RUNTIME_SISTEMA)
    r: lista[entero] = []
    i = 0
    mientras i + 3 < largo(letras):
        a = valor_base64(letras[i])
        b = valor_base64(letras[i + 1])
        c = valor_base64(letras[i + 2])
        d = valor_base64(letras[i + 3])
        agregar(r, a * 4 + b // 16)
        si c >= 0:
            agregar(r, (b % 16) * 16 + c // 4)
        si d >= 0:
            agregar(r, (c % 4) * 64 + d)
        i += 4
    devolver r
`;
writeFileSync(join(raiz, 'compilador/runtime_incrustado.rau'), texto);
console.log(`compilador/runtime_incrustado.rau: ${runtime.length} bytes del runtime`);
