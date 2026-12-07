#!/usr/bin/env python3
"""Rau contra Rust, quitando el ruido de la medida.

Los tiempos de reloj bailan (otros procesos, la frecuencia del procesador, la caché) y en los programas cortos pesa
sobre todo el arranque. Aquí, dos medidas:

  - ciclos estimados (`--ciclos`): callgrind ejecuta cada programa simulando la caché y cuenta instrucciones y fallos
    de caché; con eso se estiman los ciclos (instrucciones + 10 por fallo de la caché L1 + 100 por fallo de la última,
    como la fórmula de cachegrind). Es determinista: sale lo mismo cada vez, al ciclo. Ve lo que no ven las
    instrucciones solas (la memoria: `criba`).
  - tiempo de CPU (por defecto): cada programa en un solo núcleo fijo, el tiempo de CPU que gastó (no el del reloj:
    no cuenta las esperas; con el contador del núcleo de Linux, al nanosegundo, si se puede abrir; si no, el de
    `wait4`), varias veces tras calentar. El ruido solo puede sumar tiempo (otro proceso, la caché fría), así que lo
    más fiable es el mínimo; se da también la mediana y la dispersión (rango intercuartílico entre mediana). A cada
    lenguaje se le resta lo que tarda en arrancar un programa vacío.

    python3 herramientas/medir-sin-ruido.py                 # tiempo de CPU, 21 veces cada uno
    VECES=41 python3 herramientas/medir-sin-ruido.py        # más veces
    python3 herramientas/medir-sin-ruido.py --ciclos        # ciclos estimados (deterministas, más lento)
    python3 herramientas/medir-sin-ruido.py fib criba       # solo esos
"""
import ctypes, os, shutil, statistics, struct, subprocess, sys, tempfile

RAIZ = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RUNTIME = os.path.join(RAIZ, "runtime/wasm/rau_runtime.wasm")
VECES = int(os.environ.get("VECES", "21"))
# El último núcleo: el primero suele llevar más interrupciones del sistema.
NUCLEO = max(os.sched_getaffinity(0))


def construir(nombres, carpeta):
    """Los ejecutables de Rau (código máquina propio) y de Rust de cada benchmark, más los dos vacíos."""
    rau = os.environ.get("RAU", os.path.join(RAIZ, "target/rau-propio/rau"))
    if not os.path.exists(rau):
        raise SystemExit(f"falta {rau}: hazla con herramientas/construir.sh")
    ordenes = [f"runtime {RUNTIME}"]
    vacio_rau = os.path.join(carpeta, "vacio.rau")
    with open(vacio_rau, "w") as f:
        f.write("x = 0\n")
    vacio_rs = os.path.join(carpeta, "vacio.rs")
    with open(vacio_rs, "w") as f:
        f.write("fn main() {}\n")
    fuentes = {"vacio": (vacio_rau, vacio_rs)}
    for n in nombres:
        fuentes[n] = (os.path.join(RAIZ, "bench", n.replace("memoria_", "memoria/") + ".rau"), os.path.join(RAIZ, "bench/rust", n + ".rs"))
    for n, (fa, fr) in fuentes.items():
        w = os.path.join(carpeta, "w_" + n)
        subprocess.run([rau, "wasm", fa, "-o", w], cwd=RAIZ, check=True, capture_output=True)
        ordenes.append(f"nativo {w}/programa.wasm {RUNTIME} {carpeta}/rau_{n}")
        subprocess.run(["rustc", "-C", "opt-level=3", "-o", f"{carpeta}/rust_{n}", fr], check=True)
    r = subprocess.run([rau, "compilador/rau.rau"], cwd=RAIZ, input="\n".join(ordenes) + "\n", capture_output=True, text=True, check=True)
    for linea in r.stdout.splitlines():
        if linea.startswith("error"):
            raise SystemExit(f"no se pudo traducir: {linea}")
    for n in fuentes:
        os.chmod(f"{carpeta}/rau_{n}", 0o755)


def reloj_de_tareas():
    """El contador de software `task-clock` de Linux (perf_event_open) sobre este proceso y los que crea (`inherit`):
    el tiempo de CPU al nanosegundo. Devuelve su descriptor, o -1 si no se puede abrir."""
    try:
        libc = ctypes.CDLL(None, use_errno=True)
        atributos = bytearray(128)
        # PERF_TYPE_SOFTWARE, tamaño, PERF_COUNT_SW_TASK_CLOCK; y `inherit` en los bits de opciones.
        struct.pack_into("IIQ", atributos, 0, 1, 128, 1)
        struct.pack_into("Q", atributos, 40, 1 << 1)
        return libc.syscall(298, ctypes.create_string_buffer(bytes(atributos)), 0, -1, -1, 0)
    except Exception:
        return -1


RELOJ = reloj_de_tareas()


def tiempo_cpu(ruta):
    """El tiempo de CPU (en ms) de una ejecución, en el núcleo fijo."""
    antes = struct.unpack("Q", os.read(RELOJ, 8))[0] if RELOJ >= 0 else 0
    with open(os.devnull, "w") as nulo:
        p = subprocess.Popen([ruta], stdout=nulo, stderr=nulo, preexec_fn=lambda: os.sched_setaffinity(0, {NUCLEO}))
        _, estado, uso = os.wait4(p.pid, 0)
    if os.waitstatus_to_exitcode(estado) != 0:
        raise SystemExit(f"{ruta} falló")
    if RELOJ >= 0:
        # (Lo que el hijo sumó al terminar, más lo poco que gasta este proceso en lanzarlo: lo mismo para todos.)
        return (struct.unpack("Q", os.read(RELOJ, 8))[0] - antes) / 1e6
    return (uso.ru_utime + uso.ru_stime) * 1000


def medir_tiempo(ruta):
    """Mínimo, mediana y dispersión (rango intercuartílico entre mediana) de VECES ejecuciones, tras dos de
    calentamiento."""
    for _ in range(2):
        tiempo_cpu(ruta)
    ts = sorted(tiempo_cpu(ruta) for _ in range(VECES))
    q = statistics.quantiles(ts, n=4)
    mediana = statistics.median(ts)
    return ts[0], mediana, (q[2] - q[0]) / mediana if mediana > 0 else 0.0


def ciclos(ruta, carpeta):
    """Ciclos estimados (millones) con la caché simulada: instrucciones + 10 × fallos de L1 + 100 × de la última."""
    salida = os.path.join(carpeta, "cg.out")
    subprocess.run(["valgrind", "--tool=callgrind", "--cache-sim=yes", f"--callgrind-out-file={salida}", ruta],
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
    eventos, totales = None, None
    for linea in open(salida):
        if linea.startswith("events:"):
            eventos = linea.split()[1:]
        elif linea.startswith("summary:") or linea.startswith("totals:"):
            totales = [int(x) for x in linea.split()[1:]]
    v = dict(zip(eventos, totales))
    l1 = v.get("I1mr", 0) + v.get("D1mr", 0) + v.get("D1mw", 0)
    ll = v.get("ILmr", 0) + v.get("DLmr", 0) + v.get("DLmw", 0)
    return (v["Ir"] + 10 * l1 + 100 * ll) / 1e6


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    modo_ciclos = "--ciclos" in sys.argv
    todos = []
    for f in sorted(os.listdir(os.path.join(RAIZ, "bench/rust"))):
        if f.endswith(".rs"):
            todos.append(f[:-3])
    nombres = [n for n in todos if not args or n in args or n.replace("memoria_", "") in args]
    carpeta = tempfile.mkdtemp()
    try:
        construir(nombres, carpeta)
        # Que escriban lo mismo.
        for n in nombres:
            a = subprocess.run([f"{carpeta}/rau_{n}"], capture_output=True, text=True).stdout
            r = subprocess.run([f"{carpeta}/rust_{n}"], capture_output=True, text=True).stdout
            if a != r:
                raise SystemExit(f"¡{n} escribe distinto! Rau: {a!r} / Rust: {r!r}")
        if modo_ciclos:
            print(f"{'':24} {'Rau (M ciclos)':>15} {'Rust':>10} {'Rau/Rust':>9}   (estimados con la caché simulada: deterministas)")
            for n in nombres:
                a, r = ciclos(f"{carpeta}/rau_{n}", carpeta), ciclos(f"{carpeta}/rust_{n}", carpeta)
                print(f"{n:24} {a:15.1f} {r:10.1f} {a / r:8.2f}×", flush=True)
        else:
            arranque_rau = medir_tiempo(f"{carpeta}/rau_vacio")[0]
            arranque_rust = medir_tiempo(f"{carpeta}/rust_vacio")[0]
            fuente = "contador task-clock" if RELOJ >= 0 else "wait4"
            print(f"Arranque (programa vacío, restado): Rau {arranque_rau:.2f} ms, Rust {arranque_rust:.2f} ms")
            print(f"Núcleo {NUCLEO}, {VECES} veces cada uno, tiempo de CPU ({fuente}): el mínimo, la mediana y su dispersión.")
            print(f"{'':24} {'Rau mín':>8} {'mediana':>8} {'±':>4} {'Rust mín':>9} {'mediana':>8} {'±':>4} {'Rau/Rust':>9}")
            for n in nombres:
                am, amed, da = medir_tiempo(f"{carpeta}/rau_{n}")
                rm, rmed, dr = medir_tiempo(f"{carpeta}/rust_{n}")
                am, amed = max(am - arranque_rau, 0.01), max(amed - arranque_rau, 0.01)
                rm, rmed = max(rm - arranque_rust, 0.01), max(rmed - arranque_rust, 0.01)
                print(f"{n:24} {am:8.2f} {amed:8.2f} {da * 100:3.0f}% {rm:9.2f} {rmed:8.2f} {dr * 100:3.0f}% {am / rm:8.2f}×", flush=True)
    finally:
        shutil.rmtree(carpeta)


if __name__ == "__main__":
    main()
