//! Marcas de Git en la lista: cómo se ven y cuándo se consultan (la lectura está en
//! `waypoint_core::git_status`). Cada panel tiene su `Tracker`.
use crate::i18n::{tr, trf};
use std::path::Path;
pub use waypoint_core::git_status::{FolderStatus, Mark};

/// (signo, clase CSS). Lo ignorado no lleva signo: solo se atenúa el nombre.
pub fn badge(mark: Mark) -> Option<(&'static str, &'static str)> {
    match mark {
        Mark::Modified => Some(("●", "git-modified")),
        Mark::New => Some(("+", "git-new")),
        Mark::Staged => Some(("✓", "git-staged")),
        Mark::Conflict => Some(("!", "git-conflict")),
        Mark::Ignored => None,
    }
}

/// Lo que dice el recuadro al dejar el mouse encima.
pub fn describe(mark: Mark, is_dir: bool) -> &'static str {
    match (mark, is_dir) {
        (Mark::Modified, false) => "Modificado",
        (Mark::Modified, true) => "Hay cambios adentro",
        (Mark::New, _) => "Nuevo, Git aún no lo sigue",
        (Mark::Staged, _) => "Marcado para la próxima versión",
        (Mark::Conflict, false) => "Conflicto sin resolver",
        (Mark::Conflict, true) => "Hay conflictos adentro",
        (Mark::Ignored, _) => "Git lo ignora",
    }
}

/// Texto para la barra inferior.
pub fn summary(s: &FolderStatus) -> String {
    let branch = if s.branch.is_empty() { trf("sin rama ({})", &[&s.commit]) } else { trf("rama {}", &[&s.branch]) };
    let changes = match s.changes {
        0 => tr("sin cambios").to_string(),
        1 => tr("1 cambio").to_string(),
        n => trf("{} cambios", &[&n.to_string()]),
    };
    if s.folder_ignored {
        format!("{branch} · {changes} · {}", tr("carpeta ignorada por Git"))
    } else {
        format!("{branch} · {changes}")
    }
}

#[derive(Default)]
pub struct Tracker {
    /// Carpeta consultada y lo que se obtuvo.
    current: Option<(String, FolderStatus)>,
    busy: bool,
    again: bool,
}

impl Tracker {
    /// Estado conocido de `dir` (nada si lo guardado es de otra carpeta).
    pub fn of(&self, dir: &str) -> Option<&FolderStatus> {
        self.current.as_ref().filter(|(d, _)| d == dir).map(|(_, s)| s)
    }

    /// Marca de un archivo que está directamente en `dir`.
    pub fn mark(&self, dir: &str, path: &str, name: &str) -> Option<Mark> {
        let status = self.of(dir)?;
        (Path::new(path).parent() == Some(Path::new(dir))).then(|| status.mark_for(name)).flatten()
    }

    /// Consulta `dir` en otro hilo y entrega el resultado a `done`. De a una por vez: si ya hay
    /// una en curso, `finished` avisa que hay que volver a pedir.
    pub fn request(&mut self, dir: &str, done: impl FnOnce(String, Option<FolderStatus>) + Send + 'static) {
        if self.busy {
            self.again = true;
            return;
        }
        self.busy = true;
        let dir = dir.to_string();
        std::thread::spawn(move || {
            let status = waypoint_core::git_status::folder_status(&dir);
            done(dir, status);
        });
    }

    /// Guarda un resultado. Devuelve (cambió lo que se ve en `here`, hay que volver a pedir).
    pub fn finished(&mut self, dir: String, status: Option<FolderStatus>, here: &str) -> (bool, bool) {
        self.busy = false;
        let again = std::mem::take(&mut self.again);
        if dir != here {
            return (false, again);
        }
        let new = status.map(|s| (dir, s));
        let changed = self.of(here) != new.as_ref().map(|(_, s)| s);
        self.current = new;
        (changed, again)
    }

    /// Olvida lo guardado; devuelve si había algo (hay que redibujar).
    pub fn clear(&mut self) -> bool {
        self.current.take().is_some()
    }
}
