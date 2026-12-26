//! Copias chicas de las fotos grandes, hechas fuera del hilo de la interfaz. Lo último pedido (lo
//! que está a la vista) sale primero; lo que deja de verse antes de empezar se descarta. Los hilos
//! duermen mientras no haya nada que hacer.

use gtk::glib;
use gtk::prelude::*;
use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::{Condvar, Mutex, OnceLock};

#[derive(Default)]
struct Jobs {
    pending: Vec<String>,
    working: HashSet<String>,
}

#[derive(Default)]
struct Queue {
    jobs: Mutex<Jobs>,
    wake: Condvar,
}

thread_local! {
    /// Widgets que esperan su copia, con la ruta que pidió cada uno.
    static WAITING: RefCell<Vec<(glib::WeakRef<gtk::Picture>, String)>> = const { RefCell::new(Vec::new()) };
}

fn queue() -> &'static Queue {
    static QUEUE: OnceLock<&'static Queue> = OnceLock::new();
    QUEUE.get_or_init(|| {
        let queue: &'static Queue = Box::leak(Box::default());
        // Dos a la vez: cada una tiene la foto abierta mientras la reduce.
        for _ in 0..2 {
            std::thread::spawn(move || work(queue));
        }
        queue
    })
}

fn work(queue: &'static Queue) {
    loop {
        let path = {
            let mut jobs = queue.jobs.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(path) = jobs.pending.pop() {
                    jobs.working.insert(path.clone());
                    break path;
                }
                jobs = queue.wake.wait(jobs).unwrap_or_else(|e| e.into_inner());
            }
        };
        let thumb = waypoint_core::icon_resolve::generate_cover_thumbnail(&path).ok();
        queue.jobs.lock().unwrap_or_else(|e| e.into_inner()).working.remove(&path);
        glib::MainContext::default().invoke(move || deliver(path, thumb));
    }
}

/// Pone en los widgets que la esperaban la copia chica (o el original, si no se pudo hacer).
fn deliver(path: String, thumb: Option<String>) {
    let pictures: Vec<gtk::Picture> = WAITING.with_borrow_mut(|waiting| {
        let mut ready = Vec::new();
        waiting.retain(|(picture, wanted)| {
            let matches = *wanted == path;
            if matches {
                ready.extend(picture.upgrade());
            }
            !matches
        });
        ready
    });
    for picture in pictures {
        crate::vlist::show_file(&picture, &path, thumb.as_deref().unwrap_or(&path));
    }
}

pub fn request(picture: &gtk::Picture, path: &str) {
    WAITING.with_borrow_mut(|waiting| waiting.push((picture.downgrade(), path.to_string())));
    let queue = queue();
    let mut jobs = queue.jobs.lock().unwrap_or_else(|e| e.into_inner());
    if !jobs.working.contains(path) && !jobs.pending.iter().any(|p| p == path) {
        jobs.pending.push(path.to_string());
        queue.wake.notify_one();
    }
}

/// El widget va a mostrar otra cosa: deja de esperar.
pub fn forget(picture: &gtk::Picture) {
    let dropped = WAITING.with_borrow_mut(|waiting| {
        if waiting.is_empty() {
            return None;
        }
        let at = waiting.iter().position(|(p, _)| p.upgrade().as_ref() == Some(picture))?;
        let (_, path) = waiting.swap_remove(at);
        (!waiting.iter().any(|(_, p)| *p == path)).then_some(path)
    });
    if let Some(path) = dropped {
        queue().jobs.lock().unwrap_or_else(|e| e.into_inner()).pending.retain(|p| *p != path);
    }
}
