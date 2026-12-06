#!/usr/bin/env python3
"""Mide cada variante de Rau (y Python como referencia). Se queda con el mejor de N intentos."""
import subprocess, sys, time, json, os

RAIZ = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PROGRAMAS = ["fib", "primos", "pi", "textos", "criba", "bandada", "objetos", "juego"]
INTENTOS = int(os.environ.get("INTENTOS", "5"))

def medir(cmd):
    mejor, salida = None, None
    for _ in range(INTENTOS):
        t = time.perf_counter()
        r = subprocess.run(cmd, capture_output=True, text=True, cwd=RAIZ)
        dt = time.perf_counter() - t
        if r.returncode != 0:
            raise SystemExit(f"falló {cmd}: {r.stderr}")
        salida = r.stdout.strip()
        mejor = dt if mejor is None else min(mejor, dt)
    return mejor, salida

def main():
    variantes = json.loads(sys.argv[1])  # [[nombre, [cmd...]], ...]
    resultados = {}
    for nombre, cmd in variantes:
        fila = {}
        for p in PROGRAMAS:
            ruta = f"bench/{p}.py" if cmd[0] == "python3" else f"bench/{p}.rau"
            fila[p] = medir(cmd + [ruta])
        resultados[nombre] = fila
        print(nombre.ljust(26), "  ".join(f"{p}={fila[p][0]:.3f}s" for p in PROGRAMAS), flush=True)
    # Todas las variantes deben imprimir lo mismo.
    for p in PROGRAMAS:
        salidas = {n: f[p][1] for n, f in resultados.items() if not n.startswith("python")}
        if len(set(salidas.values())) != 1:
            raise SystemExit(f"¡salidas distintas en {p}! {salidas}")
    json.dump({n: {p: v[0] for p, v in f.items()} for n, f in resultados.items()}, open("/tmp/resultados.json", "w"), indent=1)
    print("✔ todas las variantes producen la misma salida")

main()
