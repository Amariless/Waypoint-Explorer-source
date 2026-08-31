// Misma idea que entry_row.rs pero para la vista de grilla (Gtk::FlowBox
// en vez de Gtk::ListBox): ícono grande arriba, nombre centrado abajo. La
// activación (doble clic) y el clic derecho se manejan en el FlowBox del
// padre (main.rs), igual que ya se hace para la lista — mismo patrón,
// mismo motivo (mapear posición → índice → EntryMeta desde afuera).
use crate::entry_row::EntryInit;
use explorador_core::fs_ops::EntryMeta;
use gtk::prelude::*;
use relm4::factory::{DynamicIndex, FactoryComponent, FactorySender};
use relm4::prelude::*;

pub struct GridEntryRow {
    pub entry: EntryMeta,
    icon_file: Option<String>,
    secondary_count: usize,
    icon_size: i32,
}

fn fallback_icon_file(is_dir: bool) -> Option<String> {
    let display = gtk::gdk::Display::default()?;
    let theme = gtk::IconTheme::for_display(&display);
    let name = if is_dir { "folder" } else { "text-x-generic" };
    let paintable = theme.lookup_icon(name, &[], 48, 1, gtk::TextDirection::None, gtk::IconLookupFlags::empty());
    paintable.file()?.path().map(|p| p.to_string_lossy().to_string())
}

#[relm4::factory(pub)]
impl FactoryComponent for GridEntryRow {
    type Init = EntryInit;
    type Input = ();
    type Output = ();
    type CommandOutput = ();
    type ParentWidget = gtk::FlowBox;

    view! {
        #[root]
        gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 4,
            set_margin_all: 8,
            set_width_request: (self.icon_size + 48).max(96),
            set_tooltip_text: self.entry.note.as_deref(),

            gtk::Overlay {
                set_halign: gtk::Align::Center,
                #[wrap(Some)]
                set_child = &gtk::Image {
                    set_pixel_size: self.icon_size,
                    set_from_file: self.icon_file.as_deref(),
                },
                add_overlay = &gtk::Label {
                    set_label: &self.secondary_count.to_string(),
                    set_visible: self.secondary_count > 0,
                    set_halign: gtk::Align::End,
                    set_valign: gtk::Align::End,
                    add_css_class: "relation-badge",
                },
            },

            gtk::Label {
                set_label: &self.entry.name,
                set_ellipsize: gtk::pango::EllipsizeMode::End,
                set_max_width_chars: 14,
                set_lines: 2,
                set_wrap: true,
                set_justify: gtk::Justification::Center,
            },
        }
    }

    fn init_model(init: Self::Init, _index: &DynamicIndex, _sender: FactorySender<Self>) -> Self {
        let EntryInit { entry, secondary_count, icon_size, .. } = init;
        let icon_file = entry.icon_path.clone().or_else(|| fallback_icon_file(entry.is_dir));
        Self { entry, icon_file, secondary_count, icon_size }
    }
}
