// Mide cuanto tarda la miniatura de una portada .jpg grande (el cache va a un HOME temporal).
// cargo run --release -p waypoint-core --example cover_bench -- /ruta/folder.jpg
fn main() {
    let path = std::env::args().nth(1).expect("ruta de la portada");
    let home = std::env::temp_dir().join(format!("cover-bench-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    std::env::set_var("HOME", &home);
    let mut times = Vec::new();
    let mut last = String::new();
    for _ in 0..7 {
        let _ = std::fs::remove_dir_all(home.join(".cache"));
        let t = std::time::Instant::now();
        last = waypoint_core::icon_resolve::generate_cover_thumbnail(&path).unwrap();
        times.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!("mediana {:.1} ms (min {:.1}, max {:.1})", times[3], times[0], times[6]);
    let _ = std::fs::copy(&last, std::env::var("OUT").unwrap_or_else(|_| "/tmp/cover-out.png".into()));
    let _ = std::fs::remove_dir_all(&home);
}
