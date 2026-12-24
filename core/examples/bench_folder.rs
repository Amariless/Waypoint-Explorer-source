//! Medicion de una sola operacion sobre una carpeta, para scripts/benchmark.sh.
//!
//! Uso: bench_folder MODO CARPETA [TEXTO]
//!   MODO = list   leer la carpeta como lo hace la ventana (primera tanda y lista completa)
//!        = sort   agrupar y ordenar por nombre, tamano y fecha (lista ya leida)
//!        = search buscar TEXTO en el nombre (solo esa carpeta, sin entrar en subcarpetas)
//!
//! Imprime una linea: `ms_primera_tanda ms_total ms_extra pico_ram_kib`; `list` agrega al final los
//! ms de una segunda lectura en el mismo proceso.
//! Para `sort`, la primera columna es por nombre, la segunda por tamano y la tercera por fecha.
//! Cada ejecucion es un proceso nuevo, asi la RAM pico es la de esa operacion sola.

use std::time::Instant;
use waypoint_core::fs_ops;

fn peak_rss_kib() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmHWM:")).map(str::to_string))
        .and_then(|l| l.split_whitespace().nth(1).and_then(|n| n.parse().ok()))
        .unwrap_or(0)
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("uso: bench_folder list|sort|search CARPETA [TEXTO]");
        std::process::exit(2);
    }
    let (mode, dir) = (args[1].as_str(), args[2].clone());
    match mode {
        "list" => {
            let t = Instant::now();
            let mut first = None;
            let mut rows = 0usize;
            fs_ops::list_dir_progressive(dir, |batch| {
                if first.is_none() {
                    first = Some(ms(t));
                }
                rows += batch.len();
            })
            .expect("no se pudo leer la carpeta");
            let total = ms(t);
            let peak = peak_rss_kib();
            // Segunda lectura en el mismo proceso: lo que se ve con la ventana ya abierta
            // (la primera paga tareas de una sola vez, como cargar los iconos del tema).
            let t2 = Instant::now();
            let dir2 = std::env::args().nth(2).unwrap_or_default();
            fs_ops::list_dir_progressive(dir2, |_| {}).expect("no se pudo leer la carpeta");
            println!("{:.1} {:.1} {} {} {:.1}", first.unwrap_or(total), total, rows, peak, ms(t2));
        }
        "sort" => {
            let mut flat = Vec::new();
            fs_ops::list_dir_progressive(dir, |b| flat.extend(b)).expect("no se pudo leer la carpeta");
            let rules = waypoint_core::relations::list_relation_rules();
            let mut groups = waypoint_core::relations::compute_groups(&flat, &rules);
            // Igual que AppModel::sort_groups: carpetas primero y luego el campo elegido.
            let mut sort = |f: &dyn Fn(&fs_ops::EntryMeta, &fs_ops::EntryMeta) -> std::cmp::Ordering| {
                let t = Instant::now();
                groups.sort_by(|a, b| b.primary.is_dir.cmp(&a.primary.is_dir).then_with(|| f(&a.primary, &b.primary)));
                ms(t)
            };
            let by_name = sort(&|a, b| fs_ops::natural_cmp(&a.name, &b.name));
            let by_size = sort(&|a, b| a.size.cmp(&b.size));
            let by_date = sort(&|a, b| a.modified.cmp(&b.modified));
            println!("{:.1} {:.1} {:.1} {}", by_name, by_size, by_date, peak_rss_kib());
        }
        "search" => {
            let query = args.get(3).cloned().unwrap_or_default();
            let t = Instant::now();
            let mut first = None;
            let mut found = 0usize;
            fs_ops::search_dir_progressive(dir, query, false, false, false, fs_ops::SearchOpts::default(), || false, |batch| {
                if first.is_none() {
                    first = Some(ms(t));
                }
                found += batch.len();
            })
            .expect("fallo la busqueda");
            let total = ms(t);
            println!("{:.1} {:.1} {} {}", first.unwrap_or(total), total, found, peak_rss_kib());
        }
        _ => {
            eprintln!("modo desconocido: {mode}");
            std::process::exit(2);
        }
    }
}
