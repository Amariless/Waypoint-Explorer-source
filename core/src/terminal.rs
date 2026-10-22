// "Abrir terminal acá" — prueba terminales conocidas en orden hasta que
// una arranque. Confirmado a mano: en esta máquina (KDE Plasma) solo está
// instalado konsole, por eso va primero; el resto queda como fallback
// razonable para otros entornos de escritorio.

pub fn open_terminal(path: String) -> Result<(), String> {
    let candidates: &[(&str, &[&str])] = &[
        ("konsole", &["--workdir"]),
        ("gnome-terminal", &["--working-directory"]),
        ("xfce4-terminal", &["--working-directory"]),
        ("kitty", &["--directory"]),
        ("alacritty", &["--working-directory"]),
    ];

    for (cmd, flag_parts) in candidates {
        let mut command = std::process::Command::new(cmd);
        // konsole/kitty/alacritty toman "--flag valor" separado; gnome-
        // terminal/xfce4-terminal quieren "--flag=valor" pegado.
        if flag_parts[0].starts_with("--working-directory") {
            command.arg(format!("{}={}", flag_parts[0], path));
        } else {
            command.args(*flag_parts).arg(&path);
        }
        if crate::fs_ops::spawn_detached(command).is_ok() {
            return Ok(());
        }
    }

    // Último recurso genérico: casi todas las terminales entienden -e.
    // shell_quote (no comillas simples a mano como antes) — una carpeta
    // con un apóstrofe legítimo en el nombre (ej. "L'appartement", nombre
    // de archivo válido en Linux) rompía el comando a la mitad, y en el
    // peor caso (una carpeta con comillas puestas a propósito, ej. una
    // extraída de un .zip descargado con un nombre armado para esto) esto
    // era una inyección de shell de verdad — el resto de este archivo
    // (run_in_terminal, más abajo) ya usaba shell_quote para exactamente
    // este mismo tipo de caso, esto había quedado afuera.
    if crate::fs_ops::spawn_detached({
        let mut c = std::process::Command::new("xterm");
        c.arg("-e")
            .arg(format!("cd {} && exec $SHELL", shell_quote(&path)));
        c
    })
    .is_ok()
    {
        return Ok(());
    }

    Err("No encontré ninguna terminal instalada (probé konsole, gnome-terminal, xfce4-terminal, kitty, alacritty, xterm)".into())
}

/// Comilla un valor para pasarlo seguro dentro de `sh -c "..."` — comillas
/// simples, escapando cualquier comilla simple que el valor ya traiga
/// (el truco de siempre: cerrar la comilla, meter una escapada, reabrir).
pub(crate) fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// "Ejecutar en la consola" del menú contextual — entra a la carpeta del
/// archivo y lo corre desde ahí (para que rutas relativas que el propio
/// script/binario use adentro sigan funcionando como si se hubiera
/// ejecutado a mano).
pub fn run_in_terminal(path: String) -> Result<(), String> {
    let p = std::path::Path::new(&path);
    let dir = p.parent().ok_or("Ruta inválida")?.to_string_lossy().to_string();
    let file_name = p.file_name().ok_or("Ruta inválida")?.to_string_lossy().to_string();
    let cmd = format!("cd {} && ./{}", shell_quote(&dir), shell_quote(&file_name));
    open_terminal_with_command(&cmd)
}

/// Igual que open_terminal pero corriendo un comando puntual en vez de
/// abrir un shell interactivo — usado para desinstalar apps de pacman
/// (necesitan sudo, así que se termina de confirmar a mano en la propia
/// terminal). Deja la terminal abierta después con `exec $SHELL` para que
/// el usuario vea el resultado en vez de que la ventana se cierre sola.
pub fn open_terminal_with_command(command: &str) -> Result<(), String> {
    let wrapped = format!("{command}; echo; echo 'Presioná Enter para cerrar...'; read _");
    let candidates: &[(&str, &[&str])] = &[
        ("konsole", &["-e", "sh", "-c"]),
        ("gnome-terminal", &["--", "sh", "-c"]),
        ("xfce4-terminal", &["-x", "sh", "-c"]),
        ("kitty", &["sh", "-c"]),
        ("alacritty", &["-e", "sh", "-c"]),
        ("xterm", &["-e", "sh", "-c"]),
    ];
    for (cmd, args) in candidates {
        if std::process::Command::new(cmd).args(*args).arg(&wrapped).spawn().is_ok() {
            return Ok(());
        }
    }
    Err("No encontré ninguna terminal instalada".into())
}
