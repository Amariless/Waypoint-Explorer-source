//! Tareas en segundo plano de una ventana. Mientras quede alguna, cerrar la ventana pregunta y el
//! actualizador no reinicia: terminar una no puede apagar el aviso de las otras.

use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Task {
    /// Copiar, mover, comprimir o extraer con barra de progreso (una a la vez; las demás van en cola).
    Progress,
    /// Pegar hacia, desde o entre comprimidos.
    Archive,
    EmptyTrash,
    TrashForever,
}

#[derive(Default)]
pub(crate) struct Busy {
    tasks: Vec<(Task, &'static str)>,
    flag: Rc<Cell<bool>>,
}

impl Busy {
    pub(crate) fn start(&mut self, task: Task, label: &'static str) {
        self.tasks.push((task, label));
        self.flag.set(true);
    }

    pub(crate) fn end(&mut self, task: Task) {
        if let Some(i) = self.tasks.iter().position(|(t, _)| *t == task) {
            self.tasks.remove(i);
        }
        self.flag.set(!self.tasks.is_empty());
    }

    /// Rótulo para la barra de estado: el de la última tarea que empezó y sigue.
    pub(crate) fn label(&self) -> Option<&'static str> {
        self.tasks.last().map(|(_, label)| *label)
    }

    pub(crate) fn label_of(&self, task: Task) -> Option<&'static str> {
        self.tasks.iter().find(|(t, _)| *t == task).map(|(_, label)| *label)
    }

    /// «Hay algo en curso», para quien no tiene el modelo a mano (cierre de ventana, actualizador).
    pub(crate) fn flag(&self) -> Rc<Cell<bool>> {
        self.flag.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminar_una_tarea_no_apaga_las_otras() {
        for (first, second) in [(Task::TrashForever, Task::Progress), (Task::Progress, Task::TrashForever)] {
            let mut busy = Busy::default();
            let flag = busy.flag();
            busy.start(Task::Progress, "Copiando…");
            busy.start(Task::TrashForever, "Eliminando…");
            busy.end(first);
            assert!(flag.get(), "queda {second:?} en curso");
            assert!(busy.label_of(second).is_some());
            busy.end(second);
            assert!(!flag.get());
            assert_eq!(busy.label(), None);
        }
    }

    #[test]
    fn dos_del_mismo_tipo_y_fines_de_mas() {
        let mut busy = Busy::default();
        busy.start(Task::Archive, "Copiando…");
        busy.start(Task::Archive, "Moviendo…");
        busy.end(Task::Archive);
        assert!(busy.flag().get());
        assert_eq!(busy.label(), Some("Moviendo…"));
        busy.end(Task::EmptyTrash);
        assert!(busy.flag().get());
        busy.end(Task::Archive);
        busy.end(Task::Archive);
        assert!(!busy.flag().get());
    }
}
