// Piso de prueba de la migración a GTK4 + relm4 (ver CLAUDE.md /
// conversación sobre la transición) — NO es todavía el explorador de
// verdad. El único objetivo de este binario es confirmar, en ESTA
// máquina (KDE Plasma, Wayland, NVIDIA), tres cosas a la vez:
//   1. Que gtk4-rs + relm4 compilan y levantan una ventana sin drama.
//   2. Que `explorador-core` (la lógica de fs_ops ya portada, sin nada de
//      Tauri) se puede llamar desde acá tal cual.
//   3. Que no aparece ninguna variante del bug de WebKitGTK+NVIDIA+Wayland
//      documentado en CLAUDE.md — acá no debería, porque no hay ningún
//      motor de navegador de por medio, pero vale confirmarlo antes de
//      construir nada más encima.
use explorador_core::fs_ops;
use gtk::prelude::*;
use relm4::prelude::*;

struct AppModel {
    summary: String,
}

#[derive(Debug)]
enum AppMsg {}

#[relm4::component]
impl SimpleComponent for AppModel {
    type Init = ();
    type Input = AppMsg;
    type Output = ();

    view! {
        gtk::Window {
            set_title: Some("Explorador (GTK4 — piso de prueba)"),
            set_default_width: 480,
            set_default_height: 360,

            gtk::ScrolledWindow {
                set_vexpand: true,

                gtk::Label {
                    set_margin_all: 16,
                    set_valign: gtk::Align::Start,
                    set_halign: gtk::Align::Start,
                    set_wrap: true,
                    set_selectable: true,
                    #[watch]
                    set_label: &model.summary,
                }
            }
        }
    }

    fn init(_init: Self::Init, root: Self::Root, _sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
        let summary = match fs_ops::list_dir(home.clone()) {
            Ok(entries) => {
                let mut lines = vec![format!(
                    "list_dir() de explorador-core anduvo bien.\n{} de \"{home}\":\n",
                    entries.len()
                )];
                for e in entries.iter().take(15) {
                    lines.push(format!("{}  {}", if e.is_dir { "📁" } else { "📄" }, e.name));
                }
                if entries.len() > 15 {
                    lines.push(format!("… y {} más", entries.len() - 15));
                }
                lines.join("\n")
            }
            Err(e) => format!("list_dir() falló: {e}"),
        };
        let model = AppModel { summary };
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }
}

fn main() {
    let app = RelmApp::new("com.explorador.gtk.poc");
    app.run::<AppModel>(());
}
