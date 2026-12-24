#!/usr/bin/env python3
"""Mide cuanto tarda Waypoint Explorer en leer, ordenar y buscar en carpetas de 1.000, 10.000 y
50.000 archivos, y cuanta RAM usa. Imprime una tabla en Markdown con la mediana de las repeticiones.

Uso: python3 scripts/benchmark/run.py [--reps 11] [--sizes 1000,10000,50000] [--root CARPETA]
                                      [--bin RUTA/bench_folder] [--cold]

- Sin --root usa ~/.cache/waypoint-explorer-bench (se crea la primera vez y se puede borrar).
- Sin --bin compila el ejemplo `bench_folder` en modo release.
- Cada repeticion es un proceso nuevo; antes de medir se hace una pasada sin contar para dejar
  la cache del sistema caliente. Con --cold se intenta vaciar la cache del sistema antes de cada
  repeticion, pero eso necesita permiso de administrador (`sudo -n`); si no se puede, se avisa y
  esas filas no se publican.
- `ls -U` y `find -name` van como referencia de lo que cuesta solo leer la carpeta; no son
  exploradores de archivos.
- Si Dolphin o Nautilus estan instalados se avisa, pero no se miden: son aplicaciones graficas
  y sus tiempos de pantalla no se pueden sacar de la misma forma que los de aqui.
"""
import argparse
import os
import platform
import shutil
import statistics
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
QUERY = "informe"


def sh(cmd, **kw):
    return subprocess.run(cmd, capture_output=True, text=True, **kw)


def drop_caches() -> bool:
    r = subprocess.run(["sudo", "-n", "sh", "-c", "sync; echo 3 > /proc/sys/vm/drop_caches"], capture_output=True)
    return r.returncode == 0


def run_example(binary, mode, folder, query=None):
    cmd = [binary, mode, folder] + ([query] if query else [])
    out = sh(cmd).stdout.split()
    return [float(x) for x in out]


def run_external(cmd):
    """Tiempo de pared (ms) de un programa externo."""
    t = time.perf_counter()
    subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return ((time.perf_counter() - t) * 1000,)


def med(xs):
    return statistics.median(xs)


def fmt_ms(xs):
    return f"{med(xs):.0f}" if med(xs) >= 10 else f"{med(xs):.1f}"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--reps", type=int, default=11)
    ap.add_argument("--sizes", default="1000,10000,50000")
    ap.add_argument("--root", default=os.path.expanduser("~/.cache/waypoint-explorer-bench"))
    ap.add_argument("--bin")
    ap.add_argument("--cold", action="store_true")
    a = ap.parse_args()
    sizes = [int(s) for s in a.sizes.split(",")]

    binary = a.bin
    if not binary:
        subprocess.run(["cargo", "build", "--release", "-p", "waypoint-core", "--example", "bench_folder"], cwd=REPO, check=True)
        binary = os.path.join(REPO, "target", "release", "examples", "bench_folder")
    sh([sys.executable, "-I", os.path.join(HERE, "make_folders.py"), a.root] + [str(s) for s in sizes])

    cold = a.cold and drop_caches()
    if a.cold and not cold:
        print("AVISO: no se pudo vaciar la cache (hace falta sudo sin clave); solo se mide con cache caliente.\n")

    def reps(fn):
        out = []
        for i in range(a.reps + 1):
            if cold:
                drop_caches()
            r = fn()
            if i > 0 or cold:  # la primera pasada solo calienta la cache
                out.append(r)
        return out

    cpu = next((l.split(":", 1)[1].strip() for l in open("/proc/cpuinfo") if l.startswith("model name")), "?")
    mem = next((int(l.split()[1]) // 1024 for l in open("/proc/meminfo") if l.startswith("MemTotal")), 0)
    fstype = sh(["findmnt", "-no", "FSTYPE", "-T", a.root]).stdout.strip()
    version = sh([os.path.join(REPO, "target", "release", "waypoint-explorer"), "--version"]).stdout.strip() or "(binario de la app no compilado)"
    print(f"Equipo: {cpu}, {os.cpu_count()} hilos, {mem} MB de RAM; {platform.system()} {platform.release()}; sistema de archivos: {fstype}")
    print(f"Waypoint Explorer: {version}")
    print(f"Repeticiones: {a.reps} por medida (mediana; entre parentesis minimo-maximo). Cache del sistema: {'fria' if cold else 'caliente'}.")
    others = [n for n in ("dolphin", "nautilus", "thunar", "nemo", "pcmanfm", "caja") if shutil.which(n)]
    print("Otros exploradores instalados: " + (", ".join(others) if others else "ninguno (no hay con que comparar)"))
    print(f"Busqueda: el nombre contiene '{QUERY}' (1 % de los archivos), solo en esa carpeta.\n")

    print("| Archivos | Leer: primera tanda (ms) | Leer: lista completa, proceso recien abierto (ms) | Leer: lista completa, segunda vez (ms) | Ordenar nombre / tamano / fecha (ms) | Buscar por nombre (ms) | RAM pico al leer (MB) | RAM pico al buscar (MB) |")
    print("|---|---|---|---|---|---|---|---|")
    ref = []
    for n in sizes:
        folder = os.path.join(a.root, f"{n}-archivos")
        lst = reps(lambda: run_example(binary, "list", folder))
        srt = reps(lambda: run_example(binary, "sort", folder))
        sea = reps(lambda: run_example(binary, "search", folder, QUERY))
        col = lambda rows, i: [r[i] for r in rows]
        rng = lambda rows, i: f"{min(col(rows, i)):.0f}-{max(col(rows, i)):.0f}"
        print(
            f"| {n:,} | {fmt_ms(col(lst, 0))} ({rng(lst, 0)}) | {fmt_ms(col(lst, 1))} ({rng(lst, 1)}) | {fmt_ms(col(lst, 4))} ({rng(lst, 4)}) | "
            f"{fmt_ms(col(srt, 0))} / {fmt_ms(col(srt, 1))} / {fmt_ms(col(srt, 2))} | "
            f"{fmt_ms(col(sea, 1))} ({rng(sea, 1)}) | {med(col(lst, 3)) / 1024:.0f} | {med(col(sea, 3)) / 1024:.0f} |"
        )
        ls = reps(lambda: run_external(["ls", "-U", folder]))
        fd = reps(lambda: run_external(["find", folder, "-maxdepth", "1", "-name", f"*{QUERY}*"]))
        ref.append((n, fmt_ms([r[0] for r in ls]), fmt_ms([r[0] for r in fd])))

    print("\nReferencia (programas de linea de comandos, incluyen unos 2 ms de arranque del proceso):\n")
    print("| Archivos | `ls -U` (ms) | `find -name` (ms) |")
    print("|---|---|---|")
    for n, l, f in ref:
        print(f"| {n:,} | {l} | {f} |")


if __name__ == "__main__":
    main()
