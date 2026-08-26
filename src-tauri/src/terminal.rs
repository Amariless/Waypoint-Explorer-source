// "Abrir terminal acá" — prueba terminales conocidas en orden hasta que
// una arranque. Confirmado a mano: en esta máquina (KDE Plasma) solo está
// instalado konsole, por eso va primero; el resto queda como fallback
// razonable para otros entornos de escritorio.

#[tauri::command]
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
        if command.spawn().is_ok() {
            return Ok(());
        }
    }

    // Último recurso genérico: casi todas las terminales entienden -e.
    if std::process::Command::new("xterm")
        .arg("-e")
        .arg(format!("cd '{path}' && exec $SHELL"))
        .spawn()
        .is_ok()
    {
        return Ok(());
    }

    Err("No encontré ninguna terminal instalada (probé konsole, gnome-terminal, xfce4-terminal, kitty, alacritty, xterm)".into())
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
