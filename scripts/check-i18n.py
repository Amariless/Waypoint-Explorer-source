#!/usr/bin/env python3
"""Busca textos visibles en español que no pasan por tr()/trf()/tr_dyn() y frases tr("...") sin traducción.
Uso: python3 scripts/check-i18n.py   (sale con 1 si encuentra algo; lo corre también `cargo test`)."""
import re, sys, pathlib

root = pathlib.Path(__file__).resolve().parent.parent
LANGS = ["en", "pt", "fr", "de"]
# Funciones/métodos cuyo argumento de texto es visible para el usuario.
SINKS = r"(?:\.set_label|\.set_text|\.set_title|\.set_tooltip_text|\.set_tooltip_markup|\.set_placeholder_text|\.set_description|\.set_subtitle|\.set_markup|\.set_heading|\.set_body|\.set_button_label|\.set_secondary_text|\.set_primary_text|\.set_content_description|\.set_accessible_label|\.append_text|\.prepend_text|\.add_titled|\badd_response|\bslim_titlebar|\badd_row|\badd_removable_row|\.with_label|Label::new|\.add_response|\bshow_toast|\btoast|\.set_text_with|\.label|\.tooltip_text|\.title|\.placeholder_text|\.text|\bflyout|\bicon_button|\blabeled_menu_button|\bconfirm_two_choices|\bmenu_button|\bicon_slot_row|\bsetting_row|\bspinner_box|\bshow_diff|\bcard_with_sub|XXX)"
OLD = r"(?:set_label|set_text|set_title|set_tooltip_text|set_tooltip_markup|set_placeholder_text|set_description|set_subtitle|set_markup|add_titled|slim_titlebar|add_row|with_label|Label::new|Button::with_label|CheckButton::with_label|set_heading|set_body|add_response|set_button_label|set_secondary_text|set_primary_text|toast|show_toast|set_content_description|set_accessible_label|append_text|prepend_text|set_text_with)"
LIT = r'"((?:[^"\\]|\\.)*)"'
HAS_ES = re.compile(r"[áéíóúñÁÉÍÓÚÑ¿¡]|\b(?:el|la|los|las|de|del|para|con|sin|una?|se|que|en|por|Abrir|Nuevo|Nueva|Cerrar|Copiar|Cortar|Pegar|Eliminar|Buscar|Mostrar|Ocultar|Archivo|Carpeta|Preferencias|Aplicar|Cancelar|Guardar|Aceptar|Ordenar|Ver|Crear|Quitar|Añadir|Elegir|Seleccionar|Renombrar|Propiedades|Papelera|Descargas|Recientes|Cargando|Error|No)\b")

def unescape(s): return s.replace("\\u{2026}", "…").replace('\\"', '"').replace("\\n", "\n").replace("\\'", "'").replace("\\\\", "\\")

def load(lang):
    keys = set()
    for line in (root / f"app/i18n/{lang}.txt").read_text().splitlines():
        if "\t" in line and not line.startswith("#"):
            keys.add(line.split("\t", 1)[0])
    return keys

ALLOW = set((root / "scripts/i18n-allow.txt").read_text().splitlines()) if (root / "scripts/i18n-allow.txt").exists() else set()
problems = []
tables = {l: load(l) for l in LANGS}
WRAP = re.compile(r"\b(?:tr|trf|tr_dyn|with_hint)\(")

def call_args(body, start):
    """Texto entre el paréntesis que abre en `start` y su cierre (respeta comillas)."""
    depth = 0; i = start; instr = False
    while i < len(body):
        c = body[i]
        if instr:
            if c == "\\": i += 1
            elif c == '"': instr = False
        elif c == '"': instr = True
        elif c == "'" and i + 2 < len(body) and body[i+2] == "'": i += 2
        elif c == "(": depth += 1
        elif c == ")":
            depth -= 1
            if depth == 0: return body[start+1:i]
        i += 1
    return ""

def strip_wrapped(args):
    """Quita las llamadas tr(...)/trf(...)/tr_dyn(...) completas."""
    while True:
        m = WRAP.search(args)
        if not m: return args
        inner = call_args(args, m.end() - 1)
        args = args[:m.start()] + args[m.end() + len(inner) + 1:]

def looks_spanish(lit):
    if lit.endswith("…") and lit[:1].isupper() and len(lit) > 3: return True
    if lit in tables["en"]: return True   # es una frase de la interfaz con traducción conocida
    if re.search(r"[áéíóúñÁÉÍÓÚÑ¿¡]", lit): return True
    words = re.findall(r"[A-Za-zÁÉÍÓÚáéíóúñ]+", lit)
    return len(words) >= 2 and bool(HAS_ES.search(lit)) and " " in lit

MACRO = re.compile(r"\b(?:set_label|set_tooltip_text|set_title|set_placeholder_text|set_text|set_tooltip_markup|set_markup)\s*:\s*(?:Some\()?\s*" + LIT)
for path in sorted((root / "app/src").glob("*.rs")):
    text = path.read_text()
    for mm in MACRO.finditer(text):
        lit = unescape(mm.group(1))
        if looks_spanish(lit) and lit not in ALLOW:
            problems.append(f"{path.name}:{text.count(chr(10), 0, mm.start()) + 1}: sin tr() (view!): {lit!r}")
    cut = text.find("#[cfg(test)]")
    body = text if cut < 0 else text[:cut]
    for m in re.finditer(SINKS + r"\s*\(", body):
        args = call_args(body, m.end() - 1)
        line = body.count("\n", 0, m.start()) + 1
        rest = strip_wrapped(args)
        for lm in re.finditer(LIT, rest):
            lit = unescape(lm.group(1))
            if looks_spanish(lit) and lit not in ALLOW and not lit.startswith("<"):
                problems.append(f"{path.name}:{line}: sin tr(): {lit!r}")
    for n, ln in enumerate(body.splitlines(), 1):
        if ln.strip().startswith("//"): continue
        for m in re.finditer(r'\b(?:tr|trf)\(\s*' + LIT, ln):
            lit = unescape(m.group(1))
            miss = [l for l in LANGS if lit not in tables[l]]
            if miss and lit not in ALLOW and looks_spanish(lit):
                problems.append(f"{path.name}:{n}: tr() sin traducción en {','.join(miss)}: {lit!r}")
for p in sorted(set(problems)): print(p)
print(f"{len(set(problems))} problema(s)")
sys.exit(1 if problems else 0)
