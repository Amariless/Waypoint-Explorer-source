#!/usr/bin/env python3
"""Servicio org.kde.kglobalaccel de mentira para probar «Sí, usar Waypoint» + Meta+E sin tocar el KDE real.
Corre SOLO en un bus de mensajes privado. Guarda el estado en el archivo que se le pase (JSON) cada vez
que cambia, para que la prueba lo lea. Empieza con Meta+E asignado a Dolphin, como en un KDE recien instalado."""
import json, sys
from gi.repository import Gio, GLib

STATE_FILE = sys.argv[1]
state = {"org.kde.dolphin.desktop/_launch": [268435525], "calls": []}
key = lambda a: a[0] + "/" + a[1]
XML = """<node><interface name='org.kde.KGlobalAccel'>
<method name='doRegister'><arg type='as' direction='in'/></method>
<method name='shortcut'><arg type='as' direction='in'/><arg type='ai' direction='out'/></method>
<method name='setForeignShortcut'><arg type='as' direction='in'/><arg type='ai' direction='in'/></method>
<method name='unregister'><arg type='s' direction='in'/><arg type='s' direction='in'/><arg type='b' direction='out'/></method>
</interface></node>"""

def save():
    json.dump(state, open(STATE_FILE, "w"), indent=1)

def call(conn, sender, path, iface, method, params, inv):
    args = params.unpack()
    state["calls"].append([method, list(args)])
    if method == "doRegister":
        state.setdefault(key(args[0]), [])
        inv.return_value(None)
    elif method == "shortcut":
        inv.return_value(GLib.Variant("(ai)", (state.get(key(args[0]), []),)))
    elif method == "setForeignShortcut":
        state[key(args[0])] = list(args[1])
        inv.return_value(None)
    elif method == "unregister":
        state.pop(args[0] + "/" + args[1], None)
        inv.return_value(GLib.Variant("(b)", (True,)))
    save()

def on_bus(conn, name):
    node = Gio.DBusNodeInfo.new_for_xml(XML)
    conn.register_object("/kglobalaccel", node.interfaces[0], call, None, None)

save()
Gio.bus_own_name(Gio.BusType.SESSION, "org.kde.kglobalaccel", Gio.BusNameOwnerFlags.NONE, on_bus, None, None)
GLib.MainLoop().run()
