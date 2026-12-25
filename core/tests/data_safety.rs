//! Cada prueba reproduce una forma concreta de perder o pisar archivos. Todo ocurre en
//! `target/tmp` y con los datos de la app (notas, papelera) apuntados ahí: no toca nada real.

use std::path::{Path, PathBuf};
use waypoint_core::{archive, fs_ops};

/// Carpeta limpia para una prueba. Los datos de la app y la papelera quedan en `target/tmp/xdg`.
fn sandbox(name: &str) -> PathBuf {
    static ENV: std::sync::Once = std::sync::Once::new();
    let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join("data-safety");
    ENV.call_once(|| {
        std::env::set_var("XDG_DATA_HOME", base.join("xdg"));
        std::env::set_var("XDG_CACHE_HOME", base.join("cache"));
    });
    let dir = base.join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| format!("<no está: {e}>"))
}

fn s(p: &Path) -> String {
    p.to_string_lossy().to_string()
}

/// Todos los archivos bajo `dir` (ruta relativa), ordenados.
fn tree(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            if std::fs::symlink_metadata(e.path()).unwrap().is_dir() {
                stack.push(e.path());
            } else {
                out.push(s(e.path().strip_prefix(dir).unwrap()));
            }
        }
    }
    out.sort();
    out
}

/// Un zip con `files` (ruta interna, contenido) y la carpeta donde se armó.
fn make_zip(dir: &Path, files: &[(&str, &str)]) -> String {
    let src = dir.join("zip-src");
    for (name, text) in files {
        write(&src.join(name), text);
    }
    let zip = dir.join("a.zip");
    let paths: Vec<String> = std::fs::read_dir(&src).unwrap().flatten().map(|e| s(&e.path())).collect();
    archive::compress_paths(&paths, &s(&zip), None).unwrap();
    s(&zip)
}

/// Contenido del zip extraído entero en una carpeta nueva.
fn unzip(dir: &Path, zip: &str) -> (PathBuf, Vec<String>) {
    let copy = dir.join("check").join("copia.zip");
    let _ = std::fs::remove_dir_all(copy.parent().unwrap());
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    std::fs::copy(zip, &copy).unwrap();
    let out = PathBuf::from(archive::extract_archive_here(s(&copy), None).unwrap());
    let files = tree(&out);
    (out, files)
}

fn inside(zip: &str, internal: &str) -> String {
    format!("{zip}!/{internal}")
}

// ---------- comprimidos ----------

#[test]
fn zip_mover_a_la_misma_carpeta_no_borra() {
    let d = sandbox("zip-misma-carpeta");
    let zip = make_zip(&d, &[("sub/importante.txt", "contenido")]);
    let _ = archive::move_paths_smart(vec![inside(&zip, "sub/importante.txt")], inside(&zip, "sub"));
    assert_eq!(unzip(&d, &zip).1, ["sub/importante.txt"]);
}

#[test]
fn zip_mover_una_carpeta_dentro_de_si_misma_no_borra() {
    let d = sandbox("zip-dentro-de-si");
    let zip = make_zip(&d, &[("sub/importante.txt", "contenido"), ("sub/otra/b.txt", "b")]);
    let r = archive::move_paths_smart(vec![inside(&zip, "sub")], inside(&zip, "sub/otra"));
    assert!(r.is_err(), "se tenía que rechazar");
    assert_eq!(unzip(&d, &zip).1, ["sub/importante.txt", "sub/otra/b.txt"]);
}

#[test]
fn zip_agregar_no_pisa_lo_que_ya_habia() {
    let d = sandbox("zip-no-pisa");
    let zip = make_zip(&d, &[("nota.txt", "la de dentro"), ("carpeta/x.txt", "x de dentro")]);
    write(&d.join("fuera/nota.txt"), "la de fuera");
    write(&d.join("fuera/carpeta/x.txt"), "x de fuera");
    archive::add_entries(&zip, &[s(&d.join("fuera/nota.txt")), s(&d.join("fuera/carpeta"))], "").unwrap();
    let (out, files) = unzip(&d, &zip);
    let texts: Vec<String> = files.iter().map(|f| read(&out.join(f))).collect();
    for wanted in ["la de dentro", "la de fuera", "x de dentro", "x de fuera"] {
        assert!(texts.iter().any(|t| t == wanted), "falta '{wanted}' en {files:?}");
    }
}

#[test]
fn zip_sacar_un_archivo_no_arrastra_sus_carpetas() {
    let d = sandbox("zip-sacar");
    let zip = make_zip(&d, &[("uno/dos/hoja.txt", "hoja")]);
    let out = d.join("salida");
    archive::move_paths_smart(vec![inside(&zip, "uno/dos/hoja.txt")], s(&out)).unwrap();
    assert_eq!(tree(&out), ["hoja.txt"]);
}

#[test]
fn zip_renombrar_a_un_nombre_ocupado_se_rechaza() {
    let d = sandbox("zip-renombrar");
    let zip = make_zip(&d, &[("a.txt", "a"), ("b.txt", "b")]);
    assert!(archive::rename_entry(&zip, "a.txt", "b.txt").is_err());
    assert_eq!(unzip(&d, &zip).1, ["a.txt", "b.txt"]);
}

#[test]
fn zip_borrar_no_alcanza_a_los_homonimos_de_otras_carpetas() {
    let d = sandbox("zip-homonimos");
    let zip = make_zip(&d, &[("a.txt", "raíz"), ("sub/a.txt", "otra"), ("sub/dir/b.txt", "b"), ("dir/c.txt", "c")]);
    archive::delete_entries(&zip, &["a.txt".into(), "dir".into()]).unwrap();
    assert_eq!(unzip(&d, &zip).1, ["sub/a.txt", "sub/dir/b.txt"]);
}

#[test]
fn zip_renombrar_una_carpeta_conserva_su_contenido() {
    let d = sandbox("zip-renombrar-carpeta");
    let zip = make_zip(&d, &[("vieja/a.txt", "a"), ("vieja/b/c.txt", "c"), ("otra/vieja/d.txt", "d")]);
    archive::rename_entry(&zip, "vieja", "nueva").unwrap();
    assert_eq!(unzip(&d, &zip).1, ["nueva/a.txt", "nueva/b/c.txt", "otra/vieja/d.txt"]);
}

#[test]
fn comprimir_dos_homonimos_no_pierde_uno_en_silencio() {
    let d = sandbox("comprimir-homonimos");
    write(&d.join("uno/foto.jpg"), "uno");
    write(&d.join("dos/foto.jpg"), "dos");
    let paths = [s(&d.join("uno/foto.jpg")), s(&d.join("dos/foto.jpg"))];
    let zip = d.join("a.zip");
    if archive::compress_paths(&paths, &s(&zip), None).is_ok() {
        let out = d.join("out");
        std::fs::create_dir_all(&out).unwrap();
        assert!(std::process::Command::new("bsdtar").args(["-xf", &s(&zip), "-C", &s(&out)]).status().unwrap().success());
        assert_eq!(tree(&out).len(), 2, "falta una de las dos fotos");
    }
}

#[test]
fn nombres_que_parecen_ordenes_se_comprimen_como_archivos() {
    let d = sandbox("zip-nombres-raros");
    let names = ["-r", "@lista", "normal"];
    for n in names {
        write(&d.join("src").join(n), n);
    }
    let paths: Vec<String> = names.iter().map(|n| s(&d.join("src").join(n))).collect();
    for format in archive::CompressFormat::ALL {
        let zip = d.join(format!("a.{}", format.extension()));
        let opts = archive::CompressOptions { format, ..Default::default() };
        archive::compress_paths_with(&paths, &s(&zip), &opts, None).unwrap_or_else(|e| panic!("{format:?}: {e}"));
        let out = d.join(format!("out-{}", format.extension()));
        std::fs::create_dir_all(&out).unwrap();
        let ok = std::process::Command::new("bsdtar").args(["-xf", &s(&zip), "-C", &s(&out)]).status().unwrap();
        assert!(ok.success());
        assert_eq!(tree(&out), ["-r", "@lista", "normal"], "{format:?}");
    }
}

#[test]
fn comprimir_tar_no_ejecuta_nombres_de_archivo() {
    let d = sandbox("tar-inyeccion");
    let names = ["--checkpoint=1", "--checkpoint-action=exec=touch PWNED", "dato"];
    for n in names {
        write(&d.join("src").join(n), "x");
    }
    let paths: Vec<String> = names.iter().map(|n| s(&d.join("src").join(n))).collect();
    let opts = archive::CompressOptions { format: archive::CompressFormat::TarGz, ..Default::default() };
    let _ = archive::compress_paths_with(&paths, &s(&d.join("a.tar.gz")), &opts, None);
    assert!(!d.join("src/PWNED").exists() && !d.join("PWNED").exists() && !Path::new("PWNED").exists(), "tar ejecutó un nombre de archivo");
}

#[test]
fn comprimir_no_toca_un_archivo_que_ya_existe() {
    let d = sandbox("comprimir-existente");
    write(&d.join("src/dato"), "nuevo");
    write(&d.join("a.tar.gz"), "de otra ventana");
    let opts = archive::CompressOptions { format: archive::CompressFormat::TarGz, ..Default::default() };
    let _ = archive::compress_paths_with(&[s(&d.join("src/dato"))], &s(&d.join("a.tar.gz")), &opts, None);
    assert_eq!(read(&d.join("a.tar.gz")), "de otra ventana");
}

// ---------- enlaces rotos y nombres ocupados ----------

#[test]
fn copiar_sobre_un_enlace_roto_no_escribe_en_su_destino() {
    let d = sandbox("enlace-roto-copia");
    write(&d.join("src/a.txt"), "datos");
    std::fs::create_dir_all(d.join("dst")).unwrap();
    std::os::unix::fs::symlink(d.join("fuera.txt"), d.join("dst/a.txt")).unwrap();
    fs_ops::copy_paths(vec![s(&d.join("src/a.txt"))], s(&d.join("dst")), fs_ops::ConflictMode::AutoRename).unwrap();
    assert!(!d.join("fuera.txt").exists(), "se escribió a través del enlace");
    assert!(std::fs::symlink_metadata(d.join("dst/a.txt")).unwrap().file_type().is_symlink(), "se perdió el enlace");
    assert_eq!(read(&d.join("dst/a 1.txt")), "datos");
}

#[test]
fn renombrar_sobre_un_enlace_roto_se_rechaza() {
    let d = sandbox("enlace-roto-nombre");
    write(&d.join("a.txt"), "datos");
    std::os::unix::fs::symlink("/no/existe", d.join("b.txt")).unwrap();
    assert!(fs_ops::rename_path(s(&d.join("a.txt")), "b.txt".into()).is_err());
    assert!(std::fs::symlink_metadata(d.join("b.txt")).unwrap().file_type().is_symlink());
}

#[test]
fn crear_no_vacia_un_archivo_que_ya_existe() {
    let d = sandbox("crear-existente");
    write(&d.join("notas.txt"), "no borrar");
    assert!(fs_ops::create_file(s(&d), "notas.txt".into()).is_err());
    assert_eq!(read(&d.join("notas.txt")), "no borrar");
}

#[test]
fn dos_movimientos_a_la_vez_con_el_mismo_nombre_no_se_pisan() {
    let d = sandbox("carrera");
    let dst = d.join("dst");
    std::fs::create_dir_all(&dst).unwrap();
    const N: usize = 300;
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(4));
    let workers: Vec<_> = (0..4)
        .map(|w| {
            let barrier = barrier.clone();
            let paths: Vec<String> = (0..N)
                .map(|i| {
                    let p = d.join(format!("src{w}/{i}/foto{i}.jpg"));
                    write(&p, &format!("{w}-{i}"));
                    s(&p)
                })
                .collect();
            let dst = s(&dst);
            std::thread::spawn(move || {
                for p in paths {
                    // Los cuatro a la vez sobre el mismo nombre.
                    barrier.wait();
                    let mode = fs_ops::ConflictMode::AutoRename;
                    if w % 2 == 0 {
                        fs_ops::move_paths(vec![p], dst.clone(), mode).unwrap();
                    } else {
                        fs_ops::copy_paths(vec![p], dst.clone(), mode).unwrap();
                    }
                }
            })
        })
        .collect();
    for w in workers {
        w.join().unwrap();
    }
    assert_eq!(std::fs::read_dir(&dst).unwrap().count(), N * 4);
}

// ---------- mover entre discos ----------

/// Una carpeta en otro disco (tmpfs) para forzar el camino de copiar y borrar.
fn other_disk(name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let dir = Path::new("/tmp").join(format!("waypoint-data-safety-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).ok()?;
    let here = std::fs::metadata(env!("CARGO_TARGET_TMPDIR")).ok()?.dev();
    (std::fs::metadata(&dir).ok()?.dev() != here).then_some(dir)
}

#[test]
fn mover_entre_discos_no_borra_lo_que_aparecio_durante_la_copia() {
    let d = sandbox("aparece-durante");
    let Some(src) = other_disk("aparece") else { return };
    write(&src.join("carpeta/primero.bin"), &"x".repeat(1000));
    std::env::set_var("WAYPOINT_DEBUG_SLOW_COPY_MS", "300");
    let (from, to) = (s(&src.join("carpeta")), s(&d));
    let dst = d.join("carpeta/primero.bin");
    let late = src.join("carpeta/llega-tarde.txt");
    let worker = std::thread::spawn(move || {
        let prog = fs_ops::OpProgress::default();
        fs_ops::move_paths_progress(vec![from], to, fs_ops::ConflictMode::AutoRename, Some(&prog))
    });
    // Cuando la copia ya empezó (la carpeta de origen ya se leyó), aparece un archivo más.
    while !dst.exists() {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    write(&late, "nuevo");
    let _ = worker.join().unwrap();
    std::env::remove_var("WAYPOINT_DEBUG_SLOW_COPY_MS");
    assert!(late.exists() || d.join("carpeta/llega-tarde.txt").exists(), "el archivo nuevo se borró sin copiarse");
    let _ = std::fs::remove_dir_all(&src);
}

#[test]
fn mover_entre_discos_un_fifo_no_se_cuelga() {
    let d = sandbox("fifo");
    let Some(src) = other_disk("fifo") else { return };
    let fifo = src.join("tubo");
    assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let (from, to) = (s(&fifo), s(&d));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(fs_ops::move_paths(vec![from], to, fs_ops::ConflictMode::AutoRename).map(|_| ())));
    let r = rx.recv_timeout(std::time::Duration::from_secs(5));
    assert!(r.is_ok(), "mover un FIFO a otro disco se quedó colgado");
    let _ = std::fs::remove_dir_all(&src);
}

// ---------- reemplazar ----------

#[test]
fn reemplazar_la_carpeta_que_contiene_el_origen_se_rechaza() {
    let d = sandbox("reemplazar-padre");
    write(&d.join("x/x/dato.txt"), "datos");
    write(&d.join("x/otro.txt"), "otro");
    let r = fs_ops::move_paths(vec![s(&d.join("x/x"))], s(&d), fs_ops::ConflictMode::Overwrite);
    assert!(r.is_err());
    assert_eq!(read(&d.join("x/x/dato.txt")), "datos");
    assert_eq!(read(&d.join("x/otro.txt")), "otro");
}

#[test]
fn reemplazar_con_uno_mismo_por_un_enlace_no_lo_tira() {
    let d = sandbox("reemplazar-mismo");
    write(&d.join("real/a.txt"), "datos");
    std::os::unix::fs::symlink(d.join("real"), d.join("atajo")).unwrap();
    let _ = fs_ops::copy_paths(vec![s(&d.join("real/a.txt"))], s(&d.join("atajo")), fs_ops::ConflictMode::Overwrite);
    assert_eq!(read(&d.join("real/a.txt")), "datos");
}

#[test]
fn reemplazar_que_falla_devuelve_lo_reemplazado() {
    use std::os::unix::fs::PermissionsExt;
    let d = sandbox("reemplazar-falla");
    write(&d.join("src/a.txt"), "nuevo");
    write(&d.join("dst/a.txt"), "el de antes");
    std::fs::set_permissions(d.join("src/a.txt"), std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::File::open(d.join("src/a.txt")).is_ok() {
        return; // como root los permisos no frenan nada
    }
    let r = fs_ops::copy_paths(vec![s(&d.join("src/a.txt"))], s(&d.join("dst")), fs_ops::ConflictMode::Overwrite);
    assert!(r.is_err());
    assert_eq!(read(&d.join("dst/a.txt")), "el de antes");
}

// ---------- renombrar en lote ----------

#[test]
fn renombrar_en_lote_que_falla_no_deja_nombres_temporales() {
    let d = sandbox("lote");
    let long = format!("{}.txt", "a".repeat(240));
    write(&d.join("uno.txt"), "1");
    write(&d.join(&long), "2");
    let paths = vec![s(&d.join("uno.txt")), s(&d.join(&long))];
    let _ = fs_ops::batch_rename(paths, "nuevo".into());
    let files = tree(&d);
    assert!(files.iter().all(|f| !f.contains("waypoint-batch")), "quedaron temporales: {files:?}");
    assert_eq!(files.len(), 2);
}

/// En una orden del sistema caben unos 2 MB de nombres. Pasado eso, comprimir, pegar dentro, sacar y
/// borrar fallaban con «la lista de argumentos es demasiado larga». Nombres largos para llegar pronto.
#[test]
fn comprimir_pegar_y_sacar_no_tienen_tope_de_nombres() {
    const N: usize = 12_000;
    let dir = sandbox("muchos-nombres");
    let src = dir.join("src");
    std::fs::create_dir_all(&src).unwrap();
    let names: Vec<String> = (0..N).map(|i| format!("{i:06} {}", "n".repeat(190))).collect();
    for name in &names {
        std::fs::write(src.join(name), "x").unwrap();
    }
    let sources: Vec<String> = names.iter().map(|n| s(&src.join(n))).collect();

    // Comprimir el contenido de la carpeta (cada archivo va nombrado).
    let zip = dir.join("grande.zip");
    archive::compress_dir_contents(&s(&src), &s(&zip), None).unwrap();
    assert_eq!(archive::list_archive_dir(&s(&zip), "").unwrap().len(), N);

    // Con tar, repartido en dos carpetas y con un nombre que parece una orden.
    let tar = dir.join("grande.tar.gz");
    write(&dir.join("otra/--checkpoint=1"), "x");
    let mut paths = sources.clone();
    paths.push(s(&dir.join("otra/--checkpoint=1")));
    let opts = archive::CompressOptions { format: archive::CompressFormat::TarGz, level: 1, password: None };
    archive::compress_paths_with(&paths, &s(&tar), &opts, None).unwrap();
    let listed = std::process::Command::new("tar").arg("-tzf").arg(&tar).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&listed.stdout).lines().count(), N + 1);

    // Pegar dentro de un comprimido.
    let zip = dir.join("pegar.zip");
    std::fs::create_dir_all(dir.join("vacia/carpeta")).unwrap();
    archive::compress_paths(&[s(&dir.join("vacia/carpeta"))], &s(&zip), None).unwrap();
    archive::add_entries(&s(&zip), &sources, "carpeta").unwrap();
    assert_eq!(archive::list_archive_dir(&s(&zip), "carpeta").unwrap().len(), N);

    // Sacar una selección enorme.
    let internals: Vec<String> = names.iter().map(|n| format!("carpeta/{n}")).collect();
    let out = dir.join("fuera");
    archive::extract_entries_keeping_existing(&s(&zip), &internals, &s(&out)).unwrap();
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), N);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn borrar_una_carpeta_con_60000_entradas_de_un_comprimido() {
    const N: usize = 60_000;
    let dir = sandbox("borrar-60000");
    write(&dir.join("src/queda.txt"), "queda");
    std::fs::create_dir_all(dir.join("src/carpeta")).unwrap();
    for i in 0..N {
        std::fs::write(dir.join(format!("src/carpeta/archivo de prueba {i:06}.txt")), "x").unwrap();
    }
    // El comprimido se arma sin pasar por la app.
    let zip = dir.join("a.zip");
    let made = std::process::Command::new("7z").args(["a", "-bso0", "-bsp0"]).arg(&zip).args(["carpeta", "queda.txt"]).current_dir(dir.join("src")).status().unwrap();
    assert!(made.success());

    archive::delete_entries(&s(&zip), &["carpeta".to_string()]).unwrap();
    let left: Vec<String> = archive::list_archive_dir(&s(&zip), "").unwrap().into_iter().map(|e| e.name).collect();
    assert_eq!(left, ["queda.txt"]);
    assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(".waypoint-")));
    let _ = std::fs::remove_dir_all(&dir);
}
