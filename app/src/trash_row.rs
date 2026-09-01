// Una fila de la vista de Papelera — igual que entry_row.rs pero para
// `TrashEntry` (nombre + de dónde vino), con un botón de Restaurar. A
// diferencia de la versión web, acá no hay "eliminar para siempre" por
// fila — mismo alcance que ya tiene fs_ops.rs (list_trash/
// restore_trash_item nada más), no se inventó nada nuevo.
use explorador_core::fs_ops::TrashEntry;
use gtk::prelude::*;
use relm4::factory::{DynamicIndex, FactoryComponent, FactorySender};
use relm4::prelude::*;

pub struct TrashRow {
    pub entry: TrashEntry,
}

#[derive(Debug)]
pub enum TrashRowOutput {
    Restore(TrashEntry),
}

#[relm4::factory(pub)]
impl FactoryComponent for TrashRow {
    type Init = TrashEntry;
    type Input = ();
    type Output = TrashRowOutput;
    type CommandOutput = ();
    type ParentWidget = gtk::ListBox;

    view! {
        #[root]
        gtk::Box {
            set_orientation: gtk::Orientation::Horizontal,
            set_spacing: 10,
            set_margin_top: 4,
            set_margin_bottom: 4,
            set_margin_start: 8,
            set_margin_end: 8,

            gtk::Image {
                set_icon_name: Some("user-trash"),
                set_pixel_size: 20,
            },

            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                set_hexpand: true,
                set_valign: gtk::Align::Center,

                gtk::Label {
                    set_label: &self.entry.name,
                    set_halign: gtk::Align::Start,
                    set_ellipsize: gtk::pango::EllipsizeMode::End,
                },
                gtk::Label {
                    set_label: &format!("Estaba en: {}", self.entry.original_path),
                    set_halign: gtk::Align::Start,
                    set_ellipsize: gtk::pango::EllipsizeMode::Middle,
                    add_css_class: "dim-label",
                    add_css_class: "caption",
                },
            },

            gtk::Button {
                set_icon_name: "edit-undo",
                set_tooltip_text: Some("Restaurar"),
                connect_clicked[sender, entry = self.entry.clone()] => move |_| {
                    let _ = sender.output(TrashRowOutput::Restore(entry.clone()));
                }
            },
        }
    }

    fn init_model(entry: Self::Init, _index: &DynamicIndex, _sender: FactorySender<Self>) -> Self {
        Self { entry }
    }
}
