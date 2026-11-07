// Accesibilidad: los botones que solo tienen un ícono no tienen nombre para un lector de
// pantalla (leería solo "botón"). Les ponemos como nombre su texto de ayuda (tooltip), que ya
// describe lo que hacen. Se recorre el árbol de widgets de la ventana; es barato y se repite
// después de cargar carpetas para alcanzar los botones que se arman en el camino.
use gtk::prelude::*;

fn icon_only(w: &gtk::Widget) -> bool {
    if let Some(b) = w.downcast_ref::<gtk::Button>() {
        return b.label().is_none() && (b.icon_name().is_some() || b.child().is_some_and(|c| c.is::<gtk::Image>()));
    }
    if let Some(m) = w.downcast_ref::<gtk::MenuButton>() {
        return m.label().is_none() && m.icon_name().is_some();
    }
    false
}

fn walk(w: &gtk::Widget, depth: u32) {
    if depth > 40 {
        return;
    }
    if icon_only(w) {
        if let Some(tip) = w.tooltip_text() {
            w.update_property(&[gtk::accessible::Property::Label(&tip)]);
        }
    }
    let mut child = w.first_child();
    while let Some(c) = child {
        walk(&c, depth + 1);
        child = c.next_sibling();
    }
}

/// Pone nombre accesible (el tooltip) a todos los botones de solo ícono bajo `root`.
pub fn label_icon_buttons(root: &impl IsA<gtk::Widget>) {
    walk(root.upcast_ref(), 0);
}
