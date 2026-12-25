// Administrador de reglas de relación (agrupar .blend+backups, texturas
// PBR, o lo que el usuario quiera armar) — mismo estilo a mano que
// icon_theme_dialog.rs: una ventana con la lista + un editor aparte para
// crear/modificar una regla puntual.
use waypoint_core::relations::{self, RelationRule, RuleKind};
use gtk::prelude::*;
use relm4::RelmWidgetExt;
use std::cell::RefCell;
use std::rc::Rc;
use uuid::Uuid;

pub fn show_rules_manager(parent: &gtk::Window, on_changed: impl Fn() + 'static + Clone + 'static) {
    let win = gtk::Window::builder().transient_for(parent).modal(true).icon_name("waypoint-explorer").title(crate::i18n::tr("Reglas de relación entre archivos")).default_width(480).default_height(420).build();
    crate::dialogs::bind_escape_to_close(&win);
    crate::dialogs::slim_titlebar(&win, &win.title().unwrap_or_default());

    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.set_margin_all(12);
    root.append(
        &gtk::Label::builder()
            .label(crate::i18n::tr("Agrupa archivos relacionados (ej. un .blend con sus copias de seguridad, o texturas con su base), solo se ve el \"principal\", el resto queda como \"Abrir también\" en el menú."))
            .halign(gtk::Align::Start)
            .wrap(true)
            .css_classes(["dim-label", "caption"])
            .build(),
    );

    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    let list = gtk::ListBox::new();
    // Las filas no se eligen: con selección, la primera salía marcada al abrir la ventana.
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("no-hover");
    list.add_css_class("boxed-list");
    scroll.set_child(Some(&list));
    root.append(&scroll);

    let new_btn = gtk::Button::with_label(crate::i18n::tr("+ Nueva regla"));
    new_btn.set_halign(gtk::Align::Start);
    root.append(&new_btn);

    let close = gtk::Button::with_label(crate::i18n::tr("Cerrar"));
    close.set_halign(gtk::Align::End);
    root.append(&close);

    win.set_child(Some(&root));

    let rebuild: std::rc::Rc<dyn Fn()> = {
        let list = list.clone();
        let win = win.clone();
        let on_changed = on_changed.clone();
        std::rc::Rc::new(move || {
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
            for rule in relations::list_relation_rules() {
                list.append(&rule_row(&win, rule, on_changed.clone()));
                // Al clicar la fila no pasa nada (se usan sus botones): que tampoco lo aparente.
                if let Some(row) = list.last_child().and_downcast::<gtk::ListBoxRow>() {
                    row.set_activatable(false);
                }
            }
        })
    };

    {
        let win = win.clone();
        let on_changed = on_changed.clone();
        let rebuild = rebuild.clone();
        new_btn.connect_clicked(move |_| {
            let on_changed = on_changed.clone();
            let rebuild = rebuild.clone();
            show_rule_editor(&win, None, move || {
                on_changed();
                rebuild();
            });
        });
    }
    {
        let win = win.clone();
        close.connect_clicked(move |_| win.close());
    }

    rebuild();
    win.present();
}

fn kind_summary(kind: &RuleKind) -> String {
    match kind {
        RuleKind::SameStem { extensions } => format!("Mismo nombre, extensiones: {}", extensions.join(", ")),
        RuleKind::SuffixGroup { strip_suffixes } => format!("Sufijos agrupados: {}", strip_suffixes.join(", ")),
    }
}

fn rule_row(parent: &gtk::Window, rule: RelationRule, on_changed: impl Fn() + 'static + Clone) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_margin_all(6);

    let enabled_check = gtk::CheckButton::new();
    enabled_check.set_active(rule.enabled);
    row.append(&enabled_check);

    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text.set_hexpand(true);
    let name_lbl = gtk::Label::new(Some(&crate::i18n::tr_dyn(&rule.name)));
    name_lbl.set_halign(gtk::Align::Start);
    let kind_lbl = gtk::Label::new(Some(&kind_summary(&rule.kind)));
    kind_lbl.set_halign(gtk::Align::Start);
    // La lista de sufijos es larga: en varias lineas, no cortada por el borde.
    kind_lbl.set_wrap(true);
    kind_lbl.set_xalign(0.0);
    kind_lbl.set_max_width_chars(48);
    kind_lbl.add_css_class("dim-label");
    kind_lbl.add_css_class("caption");
    text.append(&name_lbl);
    text.append(&kind_lbl);
    row.append(&text);

    let edit_btn = gtk::Button::from_icon_name("document-edit-symbolic");
    edit_btn.set_tooltip_text(Some(crate::i18n::tr("Editar")));
    let delete_btn = gtk::Button::from_icon_name("user-trash-symbolic");
    delete_btn.set_tooltip_text(Some(crate::i18n::tr("Eliminar")));
    edit_btn.set_valign(gtk::Align::Center);
    delete_btn.set_valign(gtk::Align::Center);
    row.append(&edit_btn);
    row.append(&delete_btn);

    {
        let r = rule.clone();
        let on_changed = on_changed.clone();
        enabled_check.connect_toggled(move |c| {
            let mut updated = r.clone();
            updated.enabled = c.is_active();
            let _ = relations::save_relation_rule(updated);
            on_changed();
        });
    }
    {
        let parent = parent.clone();
        let rule = rule.clone();
        let on_changed = on_changed.clone();
        edit_btn.connect_clicked(move |_| {
            show_rule_editor(&parent, Some(rule.clone()), on_changed.clone());
        });
    }
    {
        let parent = parent.clone();
        let id = rule.id.clone();
        delete_btn.connect_clicked(move |_| {
            let id = id.clone();
            let on_changed = on_changed.clone();
            crate::dialogs::confirm(&parent, "Eliminar regla", "¿Eliminar esta regla de relación?", "Eliminar", true, move || {
                let _ = relations::delete_relation_rule(id.clone());
                on_changed();
            });
        });
    }

    row
}

/// Editor de una regla — sirve para crear (existing=None) o modificar. Las
/// extensiones/sufijos son una lista separada por comas (no un chip-input
/// de verdad todavía) — suficiente para andar, más simple de sacar
/// andando bien.
fn show_rule_editor(parent: &gtk::Window, existing: Option<RelationRule>, on_saved: impl Fn() + 'static) {
    let is_suffix_default = matches!(existing.as_ref().map(|r| &r.kind), Some(RuleKind::SuffixGroup { .. }));
    let win = gtk::Window::builder().transient_for(parent).modal(true).icon_name("waypoint-explorer").title(crate::i18n::tr(if existing.is_some() { "Editar regla" } else { "Nueva regla" })).default_width(380).build();
    crate::dialogs::bind_escape_to_close(&win);
    crate::dialogs::slim_titlebar(&win, &win.title().unwrap_or_default());

    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_margin_all(16);

    body.append(&gtk::Label::builder().label(crate::i18n::tr("Nombre:")).halign(gtk::Align::Start).build());
    let name_entry = gtk::Entry::new();
    name_entry.set_text(existing.as_ref().map(|r| r.name.as_str()).unwrap_or(""));
    // Pedido real (revisión de comodidad): "Enter no hace nada en el
    // editor de reglas" — a diferencia de renombrar/renombrar en lote,
    // que sí confirman con Enter.
    name_entry.set_activates_default(true);
    body.append(&name_entry);

    body.append(&gtk::Label::builder().label(crate::i18n::tr("Tipo:")).halign(gtk::Align::Start).margin_top(6).build());
    let kind_group = gtk::CheckButton::with_label(crate::i18n::tr("Mismo nombre, distinta extensión (ej. .blend + .blend1)"));
    let kind_suffix = gtk::CheckButton::with_label(crate::i18n::tr("Nombre con sufijo agrupado (ej. textura_normal + textura_basecolor)"));
    kind_suffix.set_group(Some(&kind_group));
    if is_suffix_default {
        kind_suffix.set_active(true);
    } else {
        kind_group.set_active(true);
    }
    body.append(&kind_group);
    body.append(&kind_suffix);

    // Pedido real: "en vez de separar las extensiones por una ',', pon una
    // caja que tenga 'file.' en gris al inicio, y frente a el uno escribe
    // la extension, y que sean 2 cajas de predeterminado pero uno puede
    // poner un + abajo para añadir mas". Una fila por extensión/sufijo, en
    // vez de un solo Entry con comas — el prefijo gris (label, no
    // editable) cambia solo según el tipo de regla elegido arriba.
    let list_label = gtk::Label::new(Some(crate::i18n::tr("Extensiones:")));
    list_label.set_halign(gtk::Align::Start);
    list_label.set_margin_top(6);
    body.append(&list_label);

    let items_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    body.append(&items_box);

    fn prefix_text(suffix_mode: bool) -> &'static str {
        if suffix_mode {
            "archivo_"
        } else {
            "archivo."
        }
    }

    // (label del prefijo, entry de la extensión/sufijo) por fila — hace
    // falta la lista para poder actualizar el prefijo de TODAS las filas
    // ya creadas cuando se cambia entre "extensión" y "sufijo" arriba.
    let rows: Rc<RefCell<Vec<(gtk::Label, gtk::Entry)>>> = Rc::new(RefCell::new(Vec::new()));

    let add_row: Rc<dyn Fn(&str)> = {
        let items_box = items_box.clone();
        let rows = rows.clone();
        let kind_suffix = kind_suffix.clone();
        Rc::new(move |initial: &str| {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            let prefix = gtk::Label::new(Some(prefix_text(kind_suffix.is_active())));
            prefix.add_css_class("dim-label");
            let entry = gtk::Entry::new();
            entry.set_text(initial);
            entry.set_hexpand(true);
            let remove_btn = gtk::Button::from_icon_name("edit-delete-symbolic");
            remove_btn.add_css_class("flat");
            remove_btn.set_tooltip_text(Some(crate::i18n::tr("Quitar")));
            row.append(&prefix);
            row.append(&entry);
            row.append(&remove_btn);
            items_box.append(&row);
            rows.borrow_mut().push((prefix, entry.clone()));

            {
                let items_box = items_box.clone();
                let rows = rows.clone();
                let row = row.clone();
                remove_btn.connect_clicked(move |_| {
                    items_box.remove(&row);
                    rows.borrow_mut().retain(|(_, e)| e != &entry);
                });
            }
        })
    };

    let initial_items: Vec<String> = match existing.as_ref().map(|r| &r.kind) {
        Some(RuleKind::SameStem { extensions }) => extensions.clone(),
        Some(RuleKind::SuffixGroup { strip_suffixes }) => strip_suffixes.clone(),
        None => Vec::new(),
    };
    if initial_items.is_empty() {
        // 2 cajas de predeterminado — pedido real.
        add_row("");
        add_row("");
    } else {
        for item in &initial_items {
            add_row(item);
        }
    }

    let add_item_btn = gtk::Button::with_label(crate::i18n::tr("+ Extensión"));
    add_item_btn.set_halign(gtk::Align::Start);
    add_item_btn.set_margin_top(2);
    body.append(&add_item_btn);
    {
        let add_row = add_row.clone();
        add_item_btn.connect_clicked(move |_| add_row(""));
    }

    // Cambiar entre "mismo nombre"/"sufijo agrupado" actualiza la
    // etiqueta, el texto del botón "+" y el prefijo gris de CADA fila ya
    // armada — todos leen el mismo criterio (prefix_text) así quedan
    // siempre consistentes entre sí.
    {
        let list_label = list_label.clone();
        let add_item_btn = add_item_btn.clone();
        let rows = rows.clone();
        kind_suffix.connect_toggled(move |c| {
            let suffix_mode = c.is_active();
            list_label.set_label(crate::i18n::tr(if suffix_mode { "Sufijos a agrupar:" } else { "Extensiones:" }));
            add_item_btn.set_label(crate::i18n::tr(if suffix_mode { "+ Sufijo" } else { "+ Extensión" }));
            for (prefix, _) in rows.borrow().iter() {
                prefix.set_label(prefix_text(suffix_mode));
            }
        });
    }

    let cascade_delete = gtk::CheckButton::with_label(crate::i18n::tr("Eliminar los agrupados junto con el principal"));
    cascade_delete.set_active(existing.as_ref().map(|r| r.cascade_delete).unwrap_or(false));
    cascade_delete.set_margin_top(8);
    let cascade_move = gtk::CheckButton::with_label(crate::i18n::tr("Mover/copiar los agrupados junto con el principal"));
    cascade_move.set_active(existing.as_ref().map(|r| r.cascade_move).unwrap_or(true));
    body.append(&cascade_delete);
    body.append(&cascade_move);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    buttons.set_margin_top(10);
    let cancel_btn = gtk::Button::with_label(crate::i18n::tr("Cancelar"));
    let save_btn = gtk::Button::with_label(crate::i18n::tr("Guardar"));
    save_btn.add_css_class("suggested-action");
    buttons.append(&cancel_btn);
    buttons.append(&save_btn);
    body.append(&buttons);

    win.set_child(Some(&body));
    win.set_default_widget(Some(&save_btn));

    {
        let win = win.clone();
        cancel_btn.connect_clicked(move |_| win.close());
    }
    {
        let win = win.clone();
        let existing_id = existing.map(|r| r.id);
        let rows = rows.clone();
        save_btn.connect_clicked(move |_| {
            let name = name_entry.text().to_string();
            if name.trim().is_empty() {
                return;
            }
            let items: Vec<String> = rows.borrow().iter().map(|(_, e)| e.text().trim().to_string()).filter(|s| !s.is_empty()).collect();
            let kind = if kind_suffix.is_active() {
                RuleKind::SuffixGroup { strip_suffixes: items }
            } else {
                RuleKind::SameStem { extensions: items }
            };
            let rule = RelationRule {
                id: existing_id.clone().unwrap_or_else(|| Uuid::new_v4().to_string()),
                name,
                kind,
                cascade_delete: cascade_delete.is_active(),
                cascade_move: cascade_move.is_active(),
                enabled: true,
            };
            let _ = relations::save_relation_rule(rule);
            on_saved();
            win.close();
        });
    }

    win.present();
}
