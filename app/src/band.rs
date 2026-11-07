use super::*;

/// Goma elástica de selección anclada al CONTENIDO: el punto donde se empezó a arrastrar se queda
/// pegado al archivo (no a la pantalla), así que al hacer scroll con la rueda, o al acercar el mouse
/// al borde (se desplaza solo), se seleccionan también los que ya salieron de la vista.
#[derive(Clone)]
pub(crate) struct Band(std::rc::Rc<BandInner>);

pub(crate) struct BandInner {
    grid: bool,
    active: std::cell::Cell<bool>,
    start: std::cell::Cell<(f64, f64)>,
    start_scroll: std::cell::Cell<f64>,
    offset: std::cell::Cell<(f64, f64)>,
    tick: std::cell::RefCell<Option<gtk::glib::SourceId>>,
    wrap: std::cell::RefCell<Option<gtk::Widget>>,
    rect: std::cell::RefCell<Option<gtk::Widget>>,
    list: std::cell::RefCell<Option<vlist::FileList>>,
}

impl Band {
    pub(crate) fn new(grid: bool) -> Self {
        Band(std::rc::Rc::new(BandInner {
            grid,
            active: Default::default(),
            start: Default::default(),
            start_scroll: Default::default(),
            offset: Default::default(),
            tick: Default::default(),
            wrap: Default::default(),
            rect: Default::default(),
            list: Default::default(),
        }))
    }

    /// Se llama una vez armada la ventana: la caja envoltura (donde está el gesto), el rectángulo
    /// visible de la goma y la lista/grilla.
    pub(crate) fn attach(&self, wrap: &impl IsA<gtk::Widget>, rect: &impl IsA<gtk::Widget>, list: &vlist::FileList) {
        *self.0.wrap.borrow_mut() = Some(wrap.clone().upcast());
        *self.0.rect.borrow_mut() = Some(rect.clone().upcast());
        *self.0.list.borrow_mut() = Some(list.clone());
        if let Some(adj) = list.vadjustment() {
            let me = self.clone();
            adj.connect_value_changed(move |_| {
                if me.0.active.get() {
                    me.refresh();
                }
            });
        }
    }

    pub(crate) fn scroll_now(&self) -> f64 {
        self.0.list.borrow().as_ref().and_then(|l| l.vadjustment()).map(|a| a.value()).unwrap_or(0.0)
    }

    pub(crate) fn begin(&self, x: f64, y: f64) {
        self.0.active.set(true);
        self.0.start.set((x, y));
        self.0.offset.set((0.0, 0.0));
        self.0.start_scroll.set(self.scroll_now());
        // Desplazamiento automático mientras el mouse esté cerca (o más allá) del borde de arriba/abajo.
        let me = self.clone();
        let id = gtk::glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
            if !me.0.active.get() {
                return gtk::glib::ControlFlow::Break;
            }
            let Some(wrap) = me.0.wrap.borrow().clone() else { return gtk::glib::ControlFlow::Continue };
            let bh = wrap.height() as f64;
            let y = me.0.start.get().1 - (me.scroll_now() - me.0.start_scroll.get());
            let _ = y; // el mouse real se calcula con el offset guardado
            let (_, sy0) = me.0.start.get();
            let pointer_y = sy0 + me.0.offset.get().1;
            let zone = 36.0;
            let dy = if pointer_y < zone {
                -((zone - pointer_y) * 0.45).clamp(2.0, 45.0)
            } else if pointer_y > bh - zone {
                ((pointer_y - (bh - zone)) * 0.45).clamp(2.0, 45.0)
            } else {
                0.0
            };
            if dy != 0.0 {
                if let Some(adj) = me.0.list.borrow().as_ref().and_then(|l| l.vadjustment()) {
                    let max = (adj.upper() - adj.page_size()).max(0.0);
                    adj.set_value((adj.value() + dy).clamp(0.0, max));
                }
            }
            gtk::glib::ControlFlow::Continue
        });
        *self.0.tick.borrow_mut() = Some(id);
    }

    pub(crate) fn update(&self, ox: f64, oy: f64) {
        self.0.offset.set((ox, oy));
        self.refresh();
    }

    pub(crate) fn end(&self) {
        self.0.active.set(false);
        if let Some(id) = self.0.tick.borrow_mut().take() {
            id.remove();
        }
        if let Some(r) = self.0.rect.borrow().as_ref() {
            r.set_visible(false);
        }
    }

    pub(crate) fn refresh(&self) {
        let (Some(wrap), Some(rect), Some(list)) = (self.0.wrap.borrow().clone(), self.0.rect.borrow().clone(), self.0.list.borrow().clone()) else { return };
        let (bw, bh) = (wrap.width() as f64, wrap.height() as f64);
        let (sx, sy0) = self.0.start.get();
        let (ox, oy) = self.0.offset.get();
        let scroll = self.scroll_now();
        let sy = sy0 - (scroll - self.0.start_scroll.get()); // dónde cae hoy el punto de partida en la pantalla
        let cx = (sx + ox).clamp(0.0, bw);
        let cy = (sy0 + oy).clamp(0.0, bh);
        // Rectángulo visible (recortado a lo que se ve).
        let (vy0, vy1) = (sy.clamp(0.0, bh), cy);
        let (left, w) = (sx.min(cx), (cx - sx).abs());
        let (top, h) = (vy0.min(vy1), (vy1 - vy0).abs());
        rect.set_margin_start(left as i32);
        rect.set_margin_top(top as i32);
        rect.set_size_request(w as i32, h as i32);
        rect.set_visible(true);
        // Selección: en coordenadas de CONTENIDO, sin recortar el punto de partida.
        let Some((vx, vy)) = wrap.translate_coordinates(list.widget(), 0.0, 0.0) else { return };
        let (yc_start, yc_cur) = (sy0 + vy + self.0.start_scroll.get(), cy + vy + scroll);
        if self.0.grid {
            let hits = list.indices_in_content_rect(left + vx, left + w + vx, yc_start, yc_cur);
            list.select_only(&hits);
        } else if let (Some(a), Some(b)) = (list.index_at_content_y(yc_start), list.index_at_content_y(yc_cur)) {
            list.select_range(a.min(b) as i32, a.max(b) as i32);
        }
    }
}
