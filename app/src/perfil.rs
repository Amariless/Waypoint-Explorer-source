//! Muestreo de CPU para los gráficos de llamas; solo existe con `--features perfil`. Desenrollar la
//! pila desde la señal puede, raras veces, dejar el programa colgado: se repite la medición. (Excluir
//! libc lo evita, pero borra del gráfico las lecturas de disco y la memoria.)
//! `WAYPOINT_PERFIL=archivo` muestrea desde el arranque; cada SIGUSR2 para y escribe las pilas
//! (una por línea, «hilo;raíz;…;hoja veces»), o vuelve a empezar si estaba parado.
//! `scripts/benchmark/llamas.py` las convierte en SVG.

use gtk::glib;
use std::cell::RefCell;
use std::fmt::Write;

const HZ: i32 = 997;

fn dump(guard: pprof::ProfilerGuard<'static>, path: &str) {
    let Ok(report) = guard.report().build() else { return };
    let mut out = String::new();
    for (frames, count) in &report.data {
        let thread = if frames.thread_name.is_empty() { "hilo" } else { &frames.thread_name };
        out.push_str(thread);
        for symbol in frames.frames.iter().rev().flat_map(|f| f.iter().rev()) {
            let _ = write!(out, ";{}", symbol.name().replace(';', ":"));
        }
        let _ = writeln!(out, " {count}");
    }
    if let Err(e) = std::fs::write(path, out) {
        eprintln!("perfil: {path}: {e}");
    }
}

pub fn install() {
    let Ok(path) = std::env::var("WAYPOINT_PERFIL") else { return };
    let start = || pprof::ProfilerGuard::new(HZ).map_err(|e| eprintln!("perfil: {e}")).ok();
    let guard = RefCell::new(start());
    glib::unix_signal_add_local(libc::SIGUSR2, move || {
        let current = guard.borrow_mut().take();
        match current {
            Some(g) => dump(g, &path),
            None => *guard.borrow_mut() = start(),
        }
        eprintln!("perfil: {}", if guard.borrow().is_some() { "muestreando" } else { "escrito" });
        glib::ControlFlow::Continue
    });
}
