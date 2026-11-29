// Inyecta mouse/teclado en el KWin virtual de pruebas (org_kde_kwin_fake_input).
// Uso: vinput M x y | D | U | C (clic) | R (clic derecho) | I (rueda apretada) | B (boton atras) | K code 1/0 | W n (rueda, + abajo) | S ms (espera)
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <wayland-client.h>
#include "fake-input-client.h"
static struct org_kde_kwin_fake_input *fi;
static void reg(void *d, struct wl_registry *r, uint32_t name, const char *iface, uint32_t ver) {
    if (!strcmp(iface, "org_kde_kwin_fake_input")) fi = wl_registry_bind(r, name, &org_kde_kwin_fake_input_interface, ver < 5 ? ver : 5);
}
static void rem(void *d, struct wl_registry *r, uint32_t n) {}
static const struct wl_registry_listener rl = { reg, rem };
int main(int argc, char **argv) {
    struct wl_display *dpy = wl_display_connect("wl-vtest");
    if (!dpy) { fprintf(stderr, "no conecta\n"); return 1; }
    struct wl_registry *r = wl_display_get_registry(dpy);
    wl_registry_add_listener(r, &rl, NULL);
    wl_display_roundtrip(dpy);
    if (!fi) { fprintf(stderr, "sin fake_input\n"); return 2; }
    org_kde_kwin_fake_input_authenticate(fi, "vinput", "pruebas");
    wl_display_roundtrip(dpy);
    for (int i = 1; i < argc; i++) {
        const char *a = argv[i];
        if (!strcmp(a, "M")) { double x = atof(argv[++i]), y = atof(argv[++i]); org_kde_kwin_fake_input_pointer_motion_absolute(fi, wl_fixed_from_double(x), wl_fixed_from_double(y)); }
        else if (!strcmp(a, "D")) org_kde_kwin_fake_input_button(fi, 0x110, 1);
        else if (!strcmp(a, "U")) org_kde_kwin_fake_input_button(fi, 0x110, 0);
        else if (!strcmp(a, "C")) { org_kde_kwin_fake_input_button(fi, 0x110, 1); wl_display_roundtrip(dpy); usleep(60000); org_kde_kwin_fake_input_button(fi, 0x110, 0); }
        else if (!strcmp(a, "R")) { org_kde_kwin_fake_input_button(fi, 0x111, 1); wl_display_roundtrip(dpy); usleep(60000); org_kde_kwin_fake_input_button(fi, 0x111, 0); }
        else if (!strcmp(a, "I")) { org_kde_kwin_fake_input_button(fi, 0x112, 1); wl_display_roundtrip(dpy); usleep(60000); org_kde_kwin_fake_input_button(fi, 0x112, 0); }
        else if (!strcmp(a, "B")) { org_kde_kwin_fake_input_button(fi, 0x113, 1); wl_display_roundtrip(dpy); usleep(80000); org_kde_kwin_fake_input_button(fi, 0x113, 0); }
        else if (!strcmp(a, "K")) { int code = atoi(argv[++i]); int st = atoi(argv[++i]); org_kde_kwin_fake_input_keyboard_key(fi, code, st); }
        else if (!strcmp(a, "W")) { double n = atof(argv[++i]); org_kde_kwin_fake_input_axis(fi, 0, wl_fixed_from_double(n * 15.0)); }
        else if (!strcmp(a, "S")) { wl_display_roundtrip(dpy); usleep(atoi(argv[++i]) * 1000); continue; }
        wl_display_roundtrip(dpy);
        usleep(30000);
    }
    wl_display_roundtrip(dpy);
    return 0;
}
