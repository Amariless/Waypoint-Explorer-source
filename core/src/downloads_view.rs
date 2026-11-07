// "Vista simple": en vez de mostrar la maraña real de carpetas que Linux
// (y las apps) van tirando solas, arma dos listas claras: lo que el
// usuario bajó a mano (~/Descargas) y las apps/juegos que quedaron
// instalados por steam/heroic/flatpak/appimage (con su nombre, no la
// carpeta técnica).

use crate::fs_ops::EntryMeta;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
}

/// Lee XDG_DOWNLOAD_DIR de user-dirs.dirs si existe (así funciona aunque el
/// usuario tenga la carpeta en otro idioma o la haya movido), si no prueba
/// los nombres típicos.
fn downloads_dir() -> Option<PathBuf> {
    let config = home().join(".config/user-dirs.dirs");
    if let Ok(content) = fs::read_to_string(&config) {
        for line in content.lines() {
            if let Some(rest) = line.strip_prefix("XDG_DOWNLOAD_DIR=") {
                let cleaned = rest.trim().trim_matches('"').replace("$HOME", &home().to_string_lossy());
                let p = PathBuf::from(cleaned);
                if p.is_dir() {
                    return Some(p);
                }
            }
        }
    }
    for candidate in ["Descargas", "Downloads"] {
        let p = home().join(candidate);
        if p.is_dir() {
            return Some(p);
        }
    }
    None
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AppGroup {
    pub source: String, // "Steam" | "Heroic" | "Flatpak" | "AppImage"
    pub items: Vec<InstalledItem>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct InstalledItem {
    pub name: String,
    pub path: String,
    pub icon_path: Option<String>,
    // Identificador real para poder LANZARLO (no solo navegar a la
    // carpeta) — el appid de Steam, o el app_name/hash de Legendary para
    // Heroic. None para Flatpak (el id ya viene embebido en `path` como
    // "flatpak://<id>") y AppImage (path ES el ejecutable).
    pub app_id: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SimpleView {
    pub downloads_dir: Option<String>,
    pub downloads: Vec<EntryMeta>,
    pub installed: Vec<AppGroup>,
}

fn list_child_dirs(dir: &Path) -> Vec<InstalledItem> {
    fs::read_dir(dir)
        .map(|read| {
            read.flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| InstalledItem {
                    name: e.file_name().to_string_lossy().to_string(),
                    path: e.path().to_string_lossy().to_string(),
                    icon_path: None,
                    app_id: None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Valor de un campo de un .acf de Steam (formato VDF simple: pares
/// "clave"	"valor" con tabs de por medio) — no hace falta un parser de VDF
/// entero para esto, con leer línea por línea alcanza.
fn acf_field(content: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    for line in content.lines() {
        if let Some(rest) = line.trim().strip_prefix(&needle) {
            let mut parts = rest.splitn(3, '"');
            if let Some(value) = parts.nth(1) {
                return Some(value.to_string());
            }
        }
    }
    None
}

/// Mapa "nombre de carpeta en steamapps/common/" → appid, leyendo los
/// appmanifest_*.acf que Steam deja al lado de common/. Con el appid se
/// puede pedir el ícono real que el propio Steam ya instaló en el tema de
/// íconos del sistema (steam_icon_<appid>, bajo ~/.local/share/icons/
/// hicolor/*/apps/ — lo hace solo para cada juego, no hay que ir a buscar
/// nada más raro como el caché de imágenes de la tienda).
fn steam_installdir_to_appid(steamapps: &Path) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let Ok(read) = fs::read_dir(steamapps) else { return map };
    for entry in read.flatten() {
        let path = entry.path();
        let is_manifest = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.starts_with("appmanifest_") && n.ends_with(".acf"))
            .unwrap_or(false);
        if !is_manifest {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else { continue };
        if let (Some(appid), Some(installdir)) = (acf_field(&content, "appid"), acf_field(&content, "installdir")) {
            map.insert(installdir, appid);
        }
    }
    map
}

/// Carpetas que Steam deja en steamapps/common/ que NO son juegos —
/// runtimes de compatibilidad (Proton, "SteamLinuxRuntime*") y librerías
/// compartidas que algunos juegos instalan aparte. Se cuelan ahí mismo
/// junto con los juegos de verdad, así que hay que filtrarlos a mano por
/// nombre (reporte real: "se están colando cosas como Steam Linux
/// Runtime/Proton - Experimental/Steamworks Shared").
fn is_steam_junk(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.starts_with("steamlinuxruntime")
        || lower.starts_with("steam linux runtime")
        || lower.starts_with("proton")
        || lower.contains("steamworks")
        || lower.contains("easyanticheat")
        || lower.contains("battleye")
}

fn steam_games() -> Vec<InstalledItem> {
    // TODAS las librerías, no solo la primera que exista: steamapps vive en
    // ~ Steam/steamapps, pero las librerías adicionales (otro disco, una
    // partición de juegos) se anuncian en libraryfolders.vdf — antes solo
    // se miraban las 3 rutas fijas y un juego instalado en un segundo disco
    // jamás aparecía. Se leen las rutas de ese .vdf (claves "path" en
    // [libraryfolders]) SUMADAS a las fijas, deduplicadas.
    let mut roots = vec![
        home().join(".local/share/Steam/steamapps"),
        home().join(".steam/steam/steamapps"),
        home().join(".steam/root/steamapps"),
    ];
    for library_path in steam_extra_library_paths() {
        let candidate = PathBuf::from(&library_path).join("steamapps");
        if !roots.contains(&candidate) {
            roots.push(candidate);
        }
    }
    let mut out = Vec::new();
    let mut seen_names: std::collections::HashSet<String> = std::collections::HashSet::new();
    // Mapa installdir→appid GLOBAL (todos los manifests de TODAS las
    // librerías en un solo mapa) — bug real: el mapa era POR-LIBRERÍA, y un
    // juego cuya carpeta vive en una librería pero cuyo manifest está en
    // otra (o viceversa: la carpeta quedó en la librería default después de
    // mover el juego) quedaba con app_id=None → "Abrir" fallaba en silencio
    // ("No se pudo identificar el juego de Steam" tragado por el let _ =).
    let mut installdir_to_appid: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for steamapps in &roots {
        for (dir, appid) in steam_installdir_to_appid(steamapps) {
            installdir_to_appid.entry(dir).or_insert(appid);
        }
    }
    for steamapps in roots {
        let common = steamapps.join("common");
        if !common.is_dir() {
            continue;
        }
        for mut item in list_child_dirs(&common).into_iter().filter(|item| !is_steam_junk(&item.name)) {
            // Un juego puede verse desde varias rutas (symlinks de .steam) —
            // no duplicar por nombre.
            if !seen_names.insert(item.name.clone()) {
                continue;
            }
            let dirname = Path::new(&item.path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&item.name)
                .to_string();
            if let Some(appid) = installdir_to_appid.get(&dirname) {
                item.icon_path = crate::icon_resolve::resolve(&format!("steam_icon_{appid}"), 128);
                item.app_id = Some(appid.clone());
            } else {
                // Sin manifest en NINGUNA librería = carpeta huérfana (juego
                // desinstalado que dejó la carpeta, o instalación a medias).
                // Steam tampoco puede lanzarla (no hay appid para
                // steam://rungameid) — mostrarla solo generaba ítems que
                // "no abrían nada" y que "decían que no los encuentra" al
                // borrar (bug real reportado). Fuera; la carpeta sigue
                // accesible por el listado normal de archivos.
                continue;
            }
            out.push(item);
        }
    }
    out
}

/// Rutas de librerías EXTRA de Steam, parseando libraryfolders.vdf (un INI
/// pseudo-JSON de Valve: bloques "1" { "path" "ruta" ... }) — cualquier
/// disco/partición donde Steam tenga juegos instalados. Falla en silencio
/// si no existe (no hay librerías extra).
fn steam_extra_library_paths() -> Vec<String> {
    let vdf = home().join(".local/share/Steam/steamapps/libraryfolders.vdf");
    let Ok(content) = fs::read_to_string(&vdf) else { return Vec::new() };
    let mut out = Vec::new();
    for line in content.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("\"path\"") {
            if let Some(path) = rest.trim_start().strip_prefix('"') {
                if let Some(path) = path.strip_suffix('"') {
                    out.push(path.replace("\\\\", "\\"));
                }
            }
        }
    }
    out
}

/// install_path → ícono cacheado, leyendo el installed.json de legendary
/// (el launcher de Epic que usa Heroic por dentro) — el "app_name" que usa
/// como clave es EXACTAMENTE el nombre del archivo que Heroic ya dejó
/// bajado en ~/.config/heroic/icons/. Nada de esto aplica a GOG (otro
/// launcher adentro de Heroic, con su propio esquema) — se deja para más
/// adelante si hace falta, no hay ningún juego de GOG instalado para
/// probarlo bien ahora.
struct HeroicInfo {
    app_name: String,
    icon_path: Option<String>,
}

/// install_path → (app_name de legendary, ícono cacheado si hay). El
/// app_name es el mismo hash que hace falta para lanzarlo de verdad vía
/// el protocolo heroic://launch (ver launch_installed_item más abajo).
fn heroic_legendary_info() -> std::collections::HashMap<String, HeroicInfo> {
    let mut map = std::collections::HashMap::new();
    let installed_json = home().join(".config/heroic/legendaryConfig/legendary/installed.json");
    let Ok(content) = fs::read_to_string(&installed_json) else { return map };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) else { return map };
    let Some(obj) = json.as_object() else { return map };
    let icons_dir = home().join(".config/heroic/icons");
    for (app_name, info) in obj {
        let Some(install_path) = info.get("install_path").and_then(|v| v.as_str()) else { continue };
        let mut icon_path = None;
        for ext in ["jpg", "jpeg", "png"] {
            let candidate = icons_dir.join(format!("{app_name}.{ext}"));
            if candidate.is_file() {
                icon_path = Some(candidate.to_string_lossy().to_string());
                break;
            }
        }
        map.insert(install_path.to_string(), HeroicInfo { app_name: app_name.clone(), icon_path });
    }
    map
}

fn heroic_games() -> Vec<InstalledItem> {
    for candidate in [home().join("Games/Heroic"), home().join("Juegos/Heroic")] {
        if candidate.is_dir() {
            let info_map = heroic_legendary_info();
            return list_child_dirs(&candidate)
                .into_iter()
                // "Prefixes" es la carpeta fija donde Heroic guarda los
                // prefijos de Wine — no es un juego (reporte real).
                .filter(|item| !item.name.eq_ignore_ascii_case("prefixes"))
                .map(|mut item| {
                    if let Some(info) = info_map.get(&item.path) {
                        item.icon_path = info.icon_path.clone();
                        item.app_id = Some(info.app_name.clone());
                    }
                    item
                })
                .collect();
        }
    }
    Vec::new()
}

/// El .desktop REAL que Flatpak exporta para `app_id` — pedido real: "el
/// botón de 'abrir ubicación' en una app con el modo simple, no funciona,
/// da un error diciendo 'No se ha podido leer el archivo
/// flatpak://...'". `path` para un item de Flatpak es la URI sintética
/// "flatpak://<id>" (ver flatpak_apps más abajo) — nunca fue una ruta de
/// archivo de verdad, así que pedirle a `open_path` que la abra directo
/// tenía que fallar siempre. Acá se resuelve a un archivo que SÍ existe
/// en disco: el .desktop que el propio Flatpak deja en la carpeta de
/// exports (spec de Flatpak — cada app instalada tiene el suyo, sistema o
/// por-usuario según cómo se haya instalado).
pub fn flatpak_desktop_path(app_id: &str) -> Option<String> {
    for candidate in [
        format!("/var/lib/flatpak/exports/share/applications/{app_id}.desktop"),
        home().join(".local/share/flatpak/exports/share/applications").join(format!("{app_id}.desktop")).to_string_lossy().to_string(),
    ] {
        if Path::new(&candidate).is_file() {
            return Some(candidate);
        }
    }
    None
}

fn flatpak_apps() -> Vec<InstalledItem> {
    let output = std::process::Command::new("flatpak")
        .args(["list", "--app", "--columns=name,application"])
        .output();
    match output {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter_map(|line| {
                let mut parts = line.splitn(2, '\t');
                let name = parts.next()?.trim().to_string();
                let app_id = parts.next()?.trim().to_string();
                if name.is_empty() {
                    return None;
                }
                // Los Flatpak instalan su ícono en el tema del sistema con
                // el mismo nombre que el application id (spec de
                // freedesktop) — vale la pena probar antes de resignarse al
                // glifo genérico de "paquete".
                let icon_path = crate::icon_resolve::resolve(&app_id, 128);
                Some(InstalledItem { name, path: format!("flatpak://{app_id}"), icon_path, app_id: Some(app_id) })
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// El resto de las apps instaladas de verdad (.desktop real en
/// /usr/share/applications y afines) — pedido real: "todavía no se ven
/// muchas apps, solo las de flatpak y juegos" (Android Studio, la
/// calculadora, el editor de texto, el gestor de contraseñas...). Reusa
/// apps::list_apps() completo (mismo listado que ya alimenta "Abrir
/// con..."), sacando las que YA aparecen en la categoría Flatpak de acá
/// arriba (is_flatpak) para no duplicarlas con otro ícono/mecanismo.
///
/// A diferencia de Steam/Heroic/AppImage, estas SÍ tienen un .desktop real
/// — por eso su `app_id` es el id de ESE archivo (ver apps::rename_app):
/// renombrar desde acá reescribe el .desktop de verdad (override local en
/// ~/.local/share/applications), así que el nombre nuevo se ve en
/// CUALQUIER lugar que lea ese .desktop (buscador de KDE, "Abrir con...",
/// etc.), no solo en esta vista — pedido real: "que el cambiar nombre
/// afecte cómo se ve la app en todos lados, no solo en esa vista".
fn installed_regular_apps() -> Vec<InstalledItem> {
    crate::apps::list_apps()
        .into_iter()
        .filter(|a| !a.is_flatpak)
        // Accesos que Steam/Heroic crean para sus juegos: ya salen en sus
        // propias categorías, no tienen que repetirse en "Aplicaciones".
        .filter(|a| !a.exec.contains("steam://") && !a.exec.contains("heroic://") && !a.id.starts_with("steam_app_"))
        .map(|a| InstalledItem { name: a.name, path: a.path, icon_path: a.icon_path, app_id: Some(a.id) })
        .collect()
}

fn appimages() -> Vec<InstalledItem> {
    let mut out = Vec::new();
    for dir in [home().join("Applications"), home().join(".local/bin")] {
        if let Ok(read) = fs::read_dir(&dir) {
            for entry in read.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("appimage")).unwrap_or(false) {
                    out.push(InstalledItem {
                        name: p.file_stem().unwrap_or_default().to_string_lossy().to_string(),
                        path: p.to_string_lossy().to_string(),
                        // El ícono de un AppImage está EMBEBIDO adentro del
                        // propio ejecutable (imagen SquashFS) — extraerlo
                        // implica montar/desempaquetar el AppImage, no hay
                        // atajo razonable acá. Se deja el glifo genérico.
                        icon_path: None,
                        app_id: None,
                    });
                }
            }
        }
    }
    out
}

// Carpetas/archivos "de sistema" que un usuario normal no anda mirando
// dentro de Descargas cuando pide la vista simple (metadata de gestores de
// descarga, partes a medio bajar, etc).
const NOISE_NAMES: &[&str] = &[".~lock", "desktop.ini", ".directory"];
const NOISE_EXTENSIONS: &[&str] = &["part", "crdownload", "download"];

pub fn get_simple_view() -> SimpleView {
    let dl_dir = downloads_dir();
    let downloads = dl_dir
        .as_ref()
        .and_then(|d| crate::fs_ops::list_dir(d.to_string_lossy().to_string()).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|e| {
            if NOISE_NAMES.iter().any(|n| e.name == *n) {
                return false;
            }
            if let Some(ext) = &e.extension {
                if NOISE_EXTENSIONS.contains(&ext.as_str()) {
                    return false;
                }
            }
            true
        })
        .collect();

    // "Ocultar" desde el menú contextual de vista simple reusa el MISMO
    // mecanismo que ocultar un archivo cualquiera (hidden.rs) — la clave
    // es el `path` tal cual (para Flatpak eso es "flatpak://<id>", no una
    // ruta real, pero sidecar::canon_key cae de vuelta al string literal
    // si no puede canonicalizarlo, así que funciona igual).
    let hidden = crate::hidden::hidden_set();
    let not_hidden = |item: &InstalledItem| !hidden.contains(&crate::sidecar::canon_key(&item.path));
    // Nombre personalizado (clic derecho > "Cambiar nombre") — cosmético
    // nada más, guardado aparte por ruta (ver installed_overrides.rs): la
    // mayoría de estos ítems (Steam/Heroic/AppImage) ni siquiera TIENEN un
    // .desktop real para pisar como sí hace apps::rename_app con las
    // aplicaciones instaladas de verdad, así que no toca nada del
    // juego/app real ni puede llegar a afectar una actualización.
    let apply_override = |mut item: InstalledItem| {
        if let Some(custom) = crate::installed_overrides::get(&item.path) {
            item.name = custom;
        }
        item
    };

    // Steam/Heroic/Flatpak/AppImage/Aplicaciones ya NO se meten directo
    // en un `installed` (se arma al final del dedupe, ver el shadowing de
    // `installed` más abajo) — primero se arman todos y después pasan por
    // el filtro de ítems muertos + dedupe (ver el comentario grande ahí).
    let steam: Vec<_> = steam_games().into_iter().filter(not_hidden).map(apply_override).collect();
    let heroic: Vec<_> = heroic_games().into_iter().filter(not_hidden).map(apply_override).collect();
    let flatpak: Vec<_> = flatpak_apps().into_iter().filter(not_hidden).map(apply_override).collect();
    let appimg: Vec<_> = appimages().into_iter().filter(not_hidden).map(apply_override).collect();
    // Nombre personalizado NO se aplica acá (apply_override, cosmético
    // nada más) — estas apps ya tienen su propio nombre real reescrito de
    // verdad por apps::rename_app si el usuario lo cambió, no hace falta
    // ni corresponde superponer otro mecanismo encima.
    let apps: Vec<_> = installed_regular_apps().into_iter().filter(not_hidden).collect();

    // Auditoría de datos (bugs reportados: "un segundo Blender que al
    // borrar dice que no lo encuentra", "Affinity está en Aplicaciones
    // Y en AppImage sin ícono", "varios juegos de Steam duplicados"):
    //
    // 1) Ítems muertos fuera — un .desktop huérfano (la app se
    //    desinstaló y quedó el archivo) se listaba igual, y "Eliminar"
    //    fallaba con "no se encuentra" y "Abrir" fallaba en silencio.
    //    Basta con exigir que la ruta exista para las que la tienen real
    //    (los URI sintéticos flatpak:// no la tienen y pasan igual).
    // 2) Un mismo nombre en DOS grupos (ej. una AppImage que también se
    //    auto-registró como .desktop) se muestra UNA sola vez. Gana el
    //    origen con mejor dato: Aplicaciones (.desktop real, con ícono y
    //    desinstalado correcto) > Flatpak > Steam > Heroic > AppImage
    //    (la que menos: sin ícono propio). Dentro de Steam ya deduplica
    //    steam_games().
    let alive = |item: &InstalledItem| {
        item.path.starts_with("flatpak://") || std::path::Path::new(&item.path).exists()
    };
    let priority_of = |source: &str| match source {
        "Aplicaciones" => 0,
        "Flatpak" => 1,
        "Steam" => 2,
        "Heroic (Epic/GOG)" => 3,
        _ => 4,
    };
    // Clave APROXIMADA para dedupe entre orígenes: "Affinity-3.2.0-x86_64"
    // (AppImage) y "Affinity" (.desktop autorregistrado) son LA MISMA app
    // con nombres distintos — el dedupe exacto por nombre no los juntaba
    // (bug real reportado). Corta sufijos de versión/arquitectura: lo que
    // sigue a un "-dígito", "_dígito", " dígito", o marcadores x86/x64/
    // appimage. "Half-Life 2" sobrevive ('-' seguido de letra).
    let truncated_key = |name: &str| -> String {
        let mut s = name.to_lowercase();
        let mut cut = s.len();
        for marker in [" x86", "_x86", "-x86", " x64", "_x64", "-x64", ".appimage", " appimage"] {
            if let Some(i) = s.find(marker) {
                cut = cut.min(i);
            }
        }
        let bytes = s.as_bytes();
        for i in 0..bytes.len().saturating_sub(1) {
            if (bytes[i] == b'-' || bytes[i] == b'_' || bytes[i] == b' ') && bytes[i + 1].is_ascii_digit() {
                cut = cut.min(i);
                break;
            }
        }
        s.truncate(cut);
        s.trim_end_matches(['-', '_', ' ', '.']).to_string()
    };
    let mut dedup: std::collections::HashMap<String, (usize, InstalledItem)> = std::collections::HashMap::new();
    let mut trunc_seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (source, items) in [
        ("Aplicaciones", apps),
        ("Flatpak", flatpak),
        ("Steam", steam),
        ("Heroic (Epic/GOG)", heroic),
        ("AppImage", appimg),
    ] {
        for item in items {
            if !alive(&item) {
                continue;
            }
            // La clave aproximada se evalúa EN ORDEN DE PRIORIDAD: la
            // "Affinity" de Aplicaciones entra primero y la variante
            // AppImage se salta acá mismo.
            if !trunc_seen.insert(truncated_key(&item.name)) {
                continue;
            }
            let key = item.name.to_lowercase();
            match dedup.get(&key) {
                Some((prio, _)) if *prio <= priority_of(source) => {}
                _ => {
                    dedup.insert(key, (priority_of(source), item));
                }
            }
        }
    }
    // Rearmados en el ORDEN DE SIEMPRE (Steam primero, como los venía
    // armando el código original), ordenados por nombre para que el
    // resultado sea estable entre escaneos.
    let mut rebuilt = Vec::new();
    for (source, prio) in [("Steam", 2), ("Heroic (Epic/GOG)", 3), ("Flatpak", 1), ("AppImage", 4), ("Aplicaciones", 0)] {
        let mut items: Vec<InstalledItem> = dedup
            .values()
            .filter(|(p, _)| *p == prio)
            .map(|(_, item)| item.clone())
            .collect();
        items.sort_by(|a, b| crate::fs_ops::natural_cmp(&a.name, &b.name));
        if !items.is_empty() {
            rebuilt.push(AppGroup { source: source.into(), items });
        }
    }
    let installed = rebuilt;

    SimpleView {
        downloads_dir: dl_dir.map(|d| d.to_string_lossy().to_string()),
        downloads,
        installed,
    }
}

/// Lanza un juego/app de "vista simple" de verdad (no solo navega a la
/// carpeta) — el mecanismo depende de dónde viene, cada launcher tiene el
/// suyo:
/// - Steam: protocolo steam://rungameid/<appid> (lo maneja el propio
///   cliente de Steam, no hace falta que esté al frente).
/// - Heroic: protocolo heroic://launch?appName=<id>&runner=legendary —
///   documentado en la wiki/issues del proyecto, mismo patrón que usan
///   integraciones de terceros (ej. Nexus Mods) para pedirle a Heroic que
///   arranque un juego sin abrir su ventana a mano.
/// - Flatpak: `flatpak run <app id>` directo.
/// - AppImage: el propio archivo YA es el ejecutable.
/// Abre archivos CON una app de la sección (soltarlos sobre su ícono). Solo las apps normales,
/// Flatpak y AppImage aceptan archivos; los juegos de Steam/Heroic no.
pub fn launch_installed_item_with_files(source: String, path: String, app_id: Option<String>, files: &[String]) -> Result<(), String> {
    match source.as_str() {
        "Aplicaciones" => {
            let id = app_id.ok_or("No se pudo identificar la app")?;
            let exec = crate::apps::get_app_by_id(&id).map(|a| a.exec).ok_or("No se encontró la app")?;
            crate::apps::open_with_many(exec, files)
        }
        "Flatpak" => {
            let id = app_id.ok_or("No se pudo identificar la app de Flatpak")?;
            std::process::Command::new("flatpak").arg("run").arg(&id).args(files).spawn().map(|_| ()).map_err(|e| e.to_string())
        }
        "AppImage" => crate::fs_ops::spawn_detached({
            let mut c = std::process::Command::new(&path);
            c.args(files);
            c
        }),
        _ => Err("Esta app no recibe archivos".to_string()),
    }
}

pub fn launch_installed_item(source: String, path: String, app_id: Option<String>) -> Result<(), String> {
    match source.as_str() {
        "Steam" => {
            let id = app_id.ok_or("No se pudo identificar el juego de Steam")?;
            crate::fs_ops::spawn_detached({
                let mut c = std::process::Command::new("xdg-open");
                c.arg(format!("steam://rungameid/{id}"));
                c
            })
            .map_err(|e| e.to_string())
        }
        "Heroic (Epic/GOG)" => {
            let id = app_id.ok_or("No se pudo identificar el juego de Heroic")?;
            crate::fs_ops::spawn_detached({
                let mut c = std::process::Command::new("xdg-open");
                c.arg(format!("heroic://launch?appName={id}&runner=legendary"));
                c
            })
            .map_err(|e| e.to_string())
        }
        "Flatpak" => {
            let id = app_id.ok_or("No se pudo identificar la app de Flatpak")?;
            std::process::Command::new("flatpak")
                .args(["run", &id])
                .spawn()
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
        "AppImage" => crate::fs_ops::spawn_detached(std::process::Command::new(&path)),
        "Aplicaciones" => {
            let id = app_id.ok_or("No se pudo identificar la app")?;
            // get_app_by_id (no list_apps): esto ya sabe cuál app quiere —
            // no hace falta reparsear TODOS los .desktop del sistema para
            // encontrar uno solo (bug real de rendimiento).
            let exec = crate::apps::get_app_by_id(&id).map(|a| a.exec).ok_or("No se encontró la app")?;
            crate::apps::launch_app(exec)
        }
        _ => Err(format!("Origen desconocido: {source}")),
    }
}

/// "Eliminar" desde vista simple — deep clean, cada origen tiene su forma
/// real de hacerlo bien:
/// - Steam: el protocolo steam://uninstall/<appid> abre el flujo de
///   desinstalación DEL PROPIO Steam — es la única forma de sacar el juego
///   sin dejar la base de datos de Steam (biblioteca, saves en la nube,
///   etc.) inconsistente; borrar la carpeta a mano NO alcanza.
/// - Flatpak: reusa el mismo mecanismo que ya tiene el administrador de
///   aplicaciones completo (`flatpak uninstall -y`).
/// - Heroic/AppImage: no existe un protocolo de desinstalación limpia
///   para estos — se manda la carpeta/archivo entero a la papelera DE
///   VERDAD (reversible, no un borrado permanente) en vez de fingir una
///   desinstalación que no se puede hacer bien.
pub fn uninstall_installed_item(source: String, path: String, app_id: Option<String>) -> Result<String, String> {
    match source.as_str() {
        "Steam" => {
            let id = app_id.ok_or("No se pudo identificar el juego de Steam")?;
            crate::fs_ops::spawn_detached({
                let mut c = std::process::Command::new("xdg-open");
                c.arg(format!("steam://uninstall/{id}"));
                c
            })
            .map_err(|e| e.to_string())?;
            Ok("Se abrió Steam para confirmar la desinstalación ahí.".into())
        }
        "Flatpak" => {
            let id = app_id.ok_or("No se pudo identificar la app de Flatpak")?;
            crate::apps::uninstall_app(id, true)
        }
        "Heroic (Epic/GOG)" | "AppImage" => {
            crate::fs_ops::delete_to_trash(vec![path])?;
            Ok("Enviado a la papelera.".into())
        }
        // Reusa el mismo mecanismo que ya tiene el resto de la app para
        // desinstalar una app "de verdad" (ver apps::uninstall_app) —
        // pacman abre una terminal con el comando listo y pide su propia
        // confirmación, nunca corre nada con privilegios solo.
        "Aplicaciones" => {
            let id = app_id.ok_or("No se pudo identificar la app")?;
            crate::apps::uninstall_app(id, false)
        }
        _ => Err(format!("Origen desconocido: {source}")),
    }
}
