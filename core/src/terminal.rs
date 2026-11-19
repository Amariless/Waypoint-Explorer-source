// "Abrir terminal acá" — prueba terminales conocidas en orden hasta que
// una arranque. Confirmado a mano: en esta máquina (KDE Plasma) solo está
// instalado konsole, por eso va primero; el resto queda como fallback
// razonable para otros entornos de escritorio.

/// Terminales conocidas: nombre, cómo pedirle una carpeta de trabajo (flag; si
/// `joined`, va pegado con `=`) y cómo pedirle que corra un comando (`sh -c`
/// va después). Se prueban en orden; antes que ellas, la que el usuario
/// declare en `$TERMINAL` y los lanzadores genéricos de cada distro.
struct Term {
    name: &'static str,
    wd: &'static [&'static str],
    joined: bool,
    exec: &'static [&'static str],
}

const TERMINALS: &[Term] = &[
    Term { name: "konsole", wd: &["--workdir"], joined: false, exec: &["-e"] },
    Term { name: "gnome-terminal", wd: &["--working-directory"], joined: true, exec: &["--"] },
    Term { name: "ptyxis", wd: &["--working-directory"], joined: true, exec: &["--"] },
    Term { name: "kgx", wd: &["--working-directory"], joined: true, exec: &["-e"] },
    Term { name: "xfce4-terminal", wd: &["--working-directory"], joined: true, exec: &["-x"] },
    Term { name: "mate-terminal", wd: &["--working-directory"], joined: true, exec: &["-x"] },
    Term { name: "lxterminal", wd: &["--working-directory"], joined: true, exec: &["-e"] },
    Term { name: "tilix", wd: &["--working-directory"], joined: true, exec: &["-e"] },
    Term { name: "terminator", wd: &["--working-directory"], joined: true, exec: &["-x"] },
    Term { name: "kitty", wd: &["--directory"], joined: false, exec: &[] },
    Term { name: "alacritty", wd: &["--working-directory"], joined: false, exec: &["-e"] },
    Term { name: "foot", wd: &["--working-directory"], joined: true, exec: &[] },
    Term { name: "wezterm", wd: &["start", "--cwd"], joined: false, exec: &["start", "--"] },
    Term { name: "x-terminal-emulator", wd: &[], joined: false, exec: &["-e"] },
    Term { name: "xterm", wd: &[], joined: false, exec: &["-e"] },
];

fn in_path(bin: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file()))
        .unwrap_or(false)
}

/// Terminales a probar, en orden: `$TERMINAL` (si existe) y luego la tabla.
fn terminals() -> Vec<Term> {
    let mut v = Vec::new();
    if let Ok(t) = std::env::var("TERMINAL") {
        let t = t.trim().to_string();
        if !t.is_empty() && in_path(&t) {
            // Nombre leído del entorno: se deja escapar una sola vez (vive todo el proceso).
            let name: &'static str = Box::leak(t.into_boxed_str());
            v.push(Term { name, wd: &[], joined: false, exec: &["-e"] });
        }
    }
    for t in TERMINALS {
        v.push(Term { name: t.name, wd: t.wd, joined: t.joined, exec: t.exec });
    }
    v
}

pub fn open_terminal(path: String) -> Result<(), String> {
    for t in terminals() {
        if !in_path(t.name) {
            continue;
        }
        let mut command = std::process::Command::new(t.name);
        if let Some((last, init)) = t.wd.split_last() {
            command.args(init);
            if t.joined {
                command.arg(format!("{last}={path}"));
            } else {
                command.arg(last).arg(&path);
            }
        } else {
            // Sin flag de carpeta: se entra a ella con un shell y se queda abierto.
            command.args(t.exec).args(["sh", "-c"]).arg(format!("cd {} && exec \"${{SHELL:-sh}}\"", shell_quote(&path)));
        }
        // Con cwd propio también por si la terminal lo hereda en vez de usar el flag.
        command.current_dir(&path);
        if crate::fs_ops::spawn_detached(command).is_ok() {
            return Ok(());
        }
    }
    Err("No encontré ninguna terminal instalada (probé $TERMINAL, konsole, gnome-terminal, ptyxis, xfce4-terminal, kitty, alacritty, foot, xterm y otras)".into())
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
    for t in terminals() {
        if !in_path(t.name) {
            continue;
        }
        let mut c = std::process::Command::new(t.name);
        c.args(t.exec).args(["sh", "-c"]).arg(&wrapped);
        if crate::fs_ops::spawn_detached(c).is_ok() {
            return Ok(());
        }
    }
    Err("No encontré ninguna terminal instalada".into())
}
