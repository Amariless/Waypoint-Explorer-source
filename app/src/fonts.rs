// Letra incluida: Archivo (SIL Open Font License 1.1, ver fonts/OFL-Archivo.txt). Se registra en
// fontconfig al arrancar, antes de que GTK arme su mapa de tipografias, y solo se USA si el
// usuario la elige en Preferencias: de fabrica la interfaz usa la letra del sistema.
// Se llama a fontconfig con dlopen para no depender de ella al enlazar (siempre esta donde hay GTK).
use std::ffi::{c_char, c_int, c_void, CString};

static ARCHIVO: &[u8] = include_bytes!("../fonts/Archivo.ttf");

pub fn register_bundled() {
    let dir = waypoint_core::sidecar::cache_dir().join("fonts");
    let path = dir.join("Archivo.ttf");
    let up_to_date = std::fs::metadata(&path).is_ok_and(|m| m.len() == ARCHIVO.len() as u64);
    if !up_to_date && (std::fs::create_dir_all(&dir).is_err() || std::fs::write(&path, ARCHIVO).is_err()) {
        return;
    }
    let Ok(file) = CString::new(path.to_string_lossy().as_bytes()) else { return };
    // SAFETY: dlopen/dlsym con nombres fijos; la funcion se llama con la firma de fontconfig
    // (FcConfig* NULL = configuracion actual, ruta C valida) y su resultado solo se mira.
    unsafe {
        let lib = libc::dlopen(c"libfontconfig.so.1".as_ptr(), libc::RTLD_LAZY);
        if lib.is_null() {
            return;
        }
        let sym = libc::dlsym(lib, c"FcConfigAppFontAddFile".as_ptr());
        if !sym.is_null() {
            let add: extern "C" fn(*mut c_void, *const c_char) -> c_int = std::mem::transmute(sym);
            add(std::ptr::null_mut(), file.as_ptr());
        }
    }
}
