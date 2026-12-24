//! Prueba a mano las operaciones que pueden costar datos (copiar, mover, borrar), para
//! docs/banco-de-pruebas/datos.sh. Imprime `OK ...` o `ERR ...` y nada mas.
//!
//! Uso: datos_probe copy|move ORIGEN CARPETA_DESTINO [rename|overwrite|skip]
//!      datos_probe copy-cancel|move-cancel ORIGEN CARPETA_DESTINO MILISEGUNDOS
//!      datos_probe trash RUTA | delete RUTA

use std::sync::Arc;
use waypoint_core::fs_ops::{self, ConflictMode, OpProgress};

fn mode(s: Option<&String>) -> ConflictMode {
    match s.map(String::as_str) {
        Some("overwrite") => ConflictMode::Overwrite,
        Some("skip") => ConflictMode::Skip,
        _ => ConflictMode::AutoRename,
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let cmd = a.get(1).map(String::as_str).unwrap_or("");
    let report = |r: Result<String, String>| match r {
        Ok(s) => println!("OK {s}"),
        Err(e) => println!("ERR {e}"),
    };
    match cmd {
        "copy" => report(fs_ops::copy_paths_plan(vec![(a[2].clone(), mode(a.get(4)))], a[3].clone(), None).map(|v| format!("{v:?}"))),
        "move" => report(fs_ops::move_paths_plan(vec![(a[2].clone(), mode(a.get(4)))], a[3].clone(), None).map(|v| format!("{v:?}"))),
        "copy-cancel" | "move-cancel" => {
            let prog = Arc::new(OpProgress::default());
            let (p2, ms) = (prog.clone(), a[4].parse::<u64>().unwrap_or(100));
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(ms));
                p2.cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
            });
            let plan = vec![(a[2].clone(), ConflictMode::AutoRename)];
            let r = if cmd == "copy-cancel" {
                fs_ops::copy_paths_plan(plan, a[3].clone(), Some(&prog)).map(|v| format!("{v:?}"))
            } else {
                fs_ops::move_paths_plan(plan, a[3].clone(), Some(&prog)).map(|v| format!("{v:?}"))
            };
            report(r);
        }
        "trash" => report(fs_ops::delete_to_trash(vec![a[2].clone()]).map(|_| "papelera".into())),
        "delete" => report(fs_ops::delete_permanently(vec![a[2].clone()]).map(|_| "borrado".into())),
        _ => {
            eprintln!("uso: datos_probe copy|move|copy-cancel|move-cancel|trash|delete ...");
            std::process::exit(2);
        }
    }
}
