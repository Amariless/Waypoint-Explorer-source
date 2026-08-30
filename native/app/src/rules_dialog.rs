// Administrador de reglas de relación (agrupar .blend+backups, texturas
// PBR, o lo que el usuario quiera armar) — mismo estilo a mano que
// icon_theme_dialog.rs: una ventana con la lista + un editor aparte para
// crear/modificar una regla puntual.
use explorador_core::relations::{self, RelationRule, RuleKind};
use gtk::prelude::*;
use relm4::RelmWidgetExt;
use uuid::Uuid;

pub fn show_rules_manager(parent: &gtk::Window, on_changed: impl Fn() + 'static + Clone + 'static) {
    let win = gtk::Window::builder().transient_for(parent).modal(true).title("Reglas de relación entre archivos").default_width(480).default_height(420).build();

    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.set_margin_all(12);
    root.append(
        &gtk::Label::builder()
            .label("Agrupa archivos relacionados (ej. un .blend con sus copias de seguridad, o texturas con su base) — solo se ve el \"principal\", el resto queda como \"Abrir también\" en el menú.")
            .halign(gtk::Align::Start)
            .wrap(true)
            .css_classes(["dim-label", "caption"])
            .build(),
    );

    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    scroll.set_child(Some(&list));
    root.append(&scroll);

    let new_btn = gtk::Button::with_label("+ Nueva regla");
    new_btn.set_halign(gtk::Align::Start);
    root.append(&new_btn);

    let close = gtk::Button::with_label("Cerrar");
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
            }
        })
    };

    {
        let rebuild = rebuild.clone();
        list.connect_row_activated(move |_, _| rebuild());
    }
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
    let name_lbl = gtk::Label::new(Some(&rule.name));
    name_lbl.set_halign(gtk::Align::Start);
    let kind_lbl = gtk::Label::new(Some(&kind_summary(&rule.kind)));
    kind_lbl.set_halign(gtk::Align::Start);
    kind_lbl.add_css_class("dim-label");
    kind_lbl.add_css_class("caption");
    text.append(&name_lbl);
    text.append(&kind_lbl);
    row.append(&text);

    let edit_btn = gtk::Button::from_icon_name("document-edit");
    edit_btn.set_tooltip_text(Some("Editar"));
    let delete_btn = gtk::Button::from_icon_name("user-trash");
    delete_btn.set_tooltip_text(Some("Eliminar"));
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
    let win = gtk::Window::builder().transient_for(parent).modal(true).title(if existing.is_some() { "Editar regla" } else { "Nueva regla" }).default_width(380).build();

    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_margin_all(16);

    body.append(&gtk::Label::builder().label("Nombre:").halign(gtk::Align::Start).build());
    let name_entry = gtk::Entry::new();
    name_entry.set_text(existing.as_ref().map(|r| r.name.as_str()).unwrap_or(""));
    body.append(&name_entry);

    body.append(&gtk::Label::builder().label("Tipo:").halign(gtk::Align::Start).margin_top(6).build());
    let kind_group = gtk::CheckButton::with_label("Mismo nombre, distinta extensión (ej. .blend + .blend1)");
    let kind_suffix = gtk::CheckButton::with_label("Nombre con sufijo agrupado (ej. textura_normal + textura_basecolor)");
    kind_suffix.set_group(Some(&kind_group));
    if is_suffix_default {
        kind_suffix.set_active(true);
    } else {
        kind_group.set_active(true);
    }
    body.append(&kind_group);
    body.append(&kind_suffix);

    let list_label = gtk::Label::new(Some("Extensiones (separadas por coma, sin el punto):"));
    list_label.set_halign(gtk::Align::Start);
    list_label.set_margin_top(6);
    body.append(&list_label);
    {
        let kind_suffix = kind_suffix.clone();
        let list_label = list_label.clone();
        kind_suffix.connect_toggled(move |c| {
            list_label.set_label(if c.is_active() {
                "Sufijos a agrupar (separados por coma, con el _ si corresponde):"
            } else {
                "Extensiones (separadas por coma, sin el punto):"
            });
        });
    }
    let list_entry = gtk::Entry::new();
    let initial_list = match existing.as_ref().map(|r| &r.kind) {
        Some(RuleKind::SameStem { extensions }) => extensions.join(", "),
        Some(RuleKind::SuffixGroup { strip_suffixes }) => strip_suffixes.join(", "),
        None => String::new(),
    };
    list_entry.set_text(&initial_list);
    body.append(&list_entry);

    let cascade_delete = gtk::CheckButton::with_label("Eliminar los agrupados junto con el principal");
    cascade_delete.set_active(existing.as_ref().map(|r| r.cascade_delete).unwrap_or(false));
    cascade_delete.set_margin_top(8);
    let cascade_move = gtk::CheckButton::with_label("Mover/copiar los agrupados junto con el principal");
    cascade_move.set_active(existing.as_ref().map(|r| r.cascade_move).unwrap_or(true));
    body.append(&cascade_delete);
    body.append(&cascade_move);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    buttons.set_margin_top(10);
    let cancel_btn = gtk::Button::with_label("Cancelar");
    let save_btn = gtk::Button::with_label("Guardar");
    save_btn.add_css_class("suggested-action");
    buttons.append(&cancel_btn);
    buttons.append(&save_btn);
    body.append(&buttons);

    win.set_child(Some(&body));

    {
        let win = win.clone();
        cancel_btn.connect_clicked(move |_| win.close());
    }
    {
        let win = win.clone();
        let existing_id = existing.map(|r| r.id);
        save_btn.connect_clicked(move |_| {
            let name = name_entry.text().to_string();
            if name.trim().is_empty() {
                return;
            }
            let items: Vec<String> = list_entry.text().split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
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
