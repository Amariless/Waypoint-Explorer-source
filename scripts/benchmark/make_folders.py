#!/usr/bin/env python3
"""Genera carpetas de prueba con N archivos, siempre iguales (semilla fija).

Uso: make_folders.py CARPETA_RAIZ N [N ...]
Crea CARPETA_RAIZ/N-archivos/ con una mezcla de nombres, tamanos (0 a 8 KB) y fechas
(ultimos 3 anos). El 4 % son subcarpetas y el 1 % lleva la palabra 'informe' en el
nombre (es lo que busca la medicion de busqueda).
"""
import os
import random
import sys
import time

PATTERNS = [
    (40, "IMG_{:05d}.jpg"),
    (15, "Documento {}.pdf"),
    (14, "notas-{}.txt"),
    (10, "musica_{}.mp3"),
    (8, "Presentación {}.pptx"),
    (6, "proyecto_{}.rs"),
    (6, "Hoja de cálculo {}.xlsx"),
]


def make(root: str, n: int) -> str:
    target = os.path.join(root, f"{n}-archivos")
    if os.path.isdir(target) and len(os.listdir(target)) == n:
        return target
    os.makedirs(target, exist_ok=True)
    rng = random.Random(n)
    weights = [w for w, _ in PATTERNS]
    now = time.time()
    for i in range(n):
        roll = rng.random()
        if roll < 0.04:
            os.makedirs(os.path.join(target, f"Carpeta {i}"), exist_ok=True)
            continue
        name = f"informe-{i}.odt" if roll < 0.05 else rng.choices(PATTERNS, weights)[0][1].format(i)
        path = os.path.join(target, name)
        with open(path, "wb") as f:
            f.write(bytes(rng.randrange(256) for _ in range(rng.randrange(0, 64))) * rng.randrange(0, 128))
        age = rng.randrange(0, 3 * 365 * 86400)
        os.utime(path, (now - age, now - age))
    # Si hubo choques de nombre faltan entradas: se completan con relleno.
    k = 0
    while len(os.listdir(target)) < n:
        open(os.path.join(target, f"relleno-{k}.dat"), "wb").close()
        k += 1
    return target


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    for count in sys.argv[2:]:
        print(make(sys.argv[1], int(count)))
