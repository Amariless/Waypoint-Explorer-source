#!/usr/bin/env python3
"""Convierte las pilas de `app/src/perfil.rs` en un gráfico de llamas SVG.

Uso: llamas.py pilas.txt salida.svg "Título"
     llamas.py --resumen pilas.txt     (dónde se va el tiempo, en texto)
El ancho de cada caja es la parte de las muestras de CPU que pasó por esa función; al pasar el
ratón por encima sale el nombre completo y el porcentaje.
"""
import collections
import html
import re
import sys
import zlib

WIDTH, ROW, HZ = 1600, 16, 997


def read(path):
    stacks = []
    for line in open(path, encoding="utf-8", errors="replace"):
        stack, _, count = line.rstrip("\n").rpartition(" ")
        if stack:
            stacks.append(([re.sub(r"::h[0-9a-f]{16}$", "", f) for f in stack.split(";")], int(count)))
    return stacks


def render(stacks, out, title):
    tree = {}
    total = sum(n for _, n in stacks)
    for stack, n in stacks:
        level = tree
        for name in stack:
            node = level.setdefault(name, [0, {}])
            node[0] += n
            level = node[1]
    boxes, depth = [], 0

    def walk(level, x, d):
        nonlocal depth
        for name, (n, children) in sorted(level.items()):
            w = n * WIDTH / total
            if w >= 0.5:
                depth = max(depth, d)
                boxes.append((x, d, w, name, n))
                walk(children, x, d + 1)
            x += w

    walk(tree, 0, 0)
    height = (depth + 1) * ROW + 40
    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{height}" font-family="monospace" font-size="11">',
        f'<rect width="100%" height="100%" fill="#fff"/>',
        f'<text x="8" y="20" font-size="15">{html.escape(title)} ({total / HZ:.2f} s de CPU, {total} muestras)</text>',
    ]
    for x, d, w, name, n in boxes:
        y = height - (d + 1) * ROW
        mine = "waypoint" in name
        h = zlib.crc32(name.encode())
        color = f"hsl({200 + h % 30},70%,{68 + h % 12}%)" if mine else f"hsl({10 + h % 40},80%,{62 + h % 14}%)"
        label = name[: int(w / 6.7)] if w > 30 else ""
        parts.append(
            f'<g><title>{html.escape(name)} — {100 * n / total:.1f} % ({n})</title>'
            f'<rect x="{x:.1f}" y="{y}" width="{max(w - 0.3, 0.2):.1f}" height="{ROW - 1}" fill="{color}"/>'
            f'<text x="{x + 2:.1f}" y="{y + 11}">{html.escape(label)}</text></g>'
        )
    parts.append("</svg>")
    open(out, "w", encoding="utf-8").write("\n".join(parts))


def summary(stacks):
    total = sum(n for _, n in stacks)
    own, incl, mine, threads = (collections.Counter() for _ in range(4))
    for stack, n in stacks:
        threads[stack[0]] += n
        own[stack[-1]] += n
        for name in set(stack[1:]):
            incl[name] += n
            if "waypoint" in name:
                mine[name] += n
    print(f"total {total / HZ:.2f} s")
    for label, counter, top in (("hilos", threads, 8), ("propio", own, 15), ("nuestro (incluye lo llamado)", mine, 25)):
        print(f"--- {label}")
        for name, n in counter.most_common(top):
            print(f"{100 * n / total:5.1f}%  {name[:170]}")


if __name__ == "__main__":
    if sys.argv[1] == "--resumen":
        summary(read(sys.argv[2]))
    else:
        render(read(sys.argv[1]), sys.argv[2], sys.argv[3])
