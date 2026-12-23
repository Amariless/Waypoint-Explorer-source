<p align="center">
  <img src="docs/banner.png" alt="Waypoint Explorer" width="100%">
</p>

> **Looking for the app?** Download it from **[Amariless/Waypoint-Explorer](https://github.com/Amariless/Waypoint-Explorer/releases/latest)**. This repository holds the source code.

<p>
  <img src="https://img.shields.io/badge/license-MIT-1f8ad2" alt="MIT license">
  <img src="https://img.shields.io/badge/Rust-stable-3d444d" alt="Rust">
  <img src="https://img.shields.io/badge/GTK-4.12+-3d444d" alt="GTK 4.12 or newer">
  <img src="https://img.shields.io/badge/relm4-UI-3d444d" alt="relm4">
</p>

Waypoint Explorer is a file manager for Linux written in Rust with GTK 4 and relm4. It is made for KDE Plasma on Wayland and works on any desktop with GTK 4.12 or newer.

## How it works

The code is split in two crates: a core with all the file system logic and no interface, and the GTK app on top of it.

```mermaid
flowchart LR
  A["app/<br/>GTK 4 + relm4 interface:<br/>window, lists, sidebar,<br/>split pane, preview, preferences"]
  C["core/<br/>listing, copy and move, trash,<br/>search, notes, bookmarks, tags,<br/>archives, installed apps"]
  X["Optional programs<br/>7z, ffmpeg, imagemagick,<br/>exiv2, poppler"]
  A --> C
  C -. "only if installed" .-> X
```

- **`core/`** has no GTK dependency, so it can be tested on its own.
- **`app/`** holds the interface. `app/src/main.rs` is the main window; the other modules are the command bar, lists, preferences, sidebar, split pane, preview and so on.
- **Optional programs** add features when they are installed. If one is missing, its feature does not show up.
- **Updates** download from the releases repository and are checked against a SHA-256 sum and a minisign signature before they are installed.

## Build it

You need a stable Rust toolchain ([rustup.rs](https://rustup.rs)), `pkg-config` and the GTK 4 development files, version 4.12 or newer.

| Distribution | Packages |
|---|---|
| Arch and derivatives | `sudo pacman -S rust gtk4 pkgconf base-devel` |
| Debian and Ubuntu | `sudo apt install build-essential pkg-config libgtk-4-dev` |
| Fedora | `sudo dnf install gcc pkgconf-pkg-config gtk4-devel` |

Then, from the repository folder:

```bash
./build.sh             # type check and release build
./build.sh --install   # the same, then install for your user
cargo run --release    # or just run it
```

The binary ends up in `target/release/waypoint-explorer`. `install.sh` copies it to `~/.local/bin` and adds the icon and an app menu entry without administrator rights; `uninstall.sh` undoes it. The `.deb`, `.rpm` and AppImage are built from `packaging/`.

## Project layout

```
core/            file system logic, no user interface
app/             GTK 4 interface on top of core/
  src/main.rs    main window
  i18n/          translations, one file per language
  fonts/         the optional Archivo font and its license
  icons-fallback/ built-in symbolic icons used when the system theme lacks one
icons/           application icon
packaging/       .deb, .rpm, AppImage and Arch PKGBUILD recipes
build.sh         type check and release build
install.sh       install for the current user
```

## Translations

The original text is in Spanish, inside the code. Each language in `app/i18n/` (English, Portuguese, French, German) is a text file with one line per phrase: the Spanish text, a tab, and the translation. `app/src/i18n.rs` explains how to add a phrase or a language.

The code comments are in Spanish.

## License and credit

MIT, see [LICENSE](LICENSE). If you fork the project or reuse part of its code, keep the copyright notice and give visible credit to *Waypoint Explorer by Amariless*, with a link to [github.com/Amariless/Waypoint-Explorer](https://github.com/Amariless/Waypoint-Explorer).

Third-party parts are listed in [CREDITOS.md](CREDITOS.md): Rust libraries under permissive licenses (GTK 4, relm4, syntect and others), the Archivo font (SIL OFL 1.1), the fallback icons from Material Design Icons (Apache 2.0) and minisign-verify (MIT). Papirus (GPL-3.0) is not included: users can download it from Preferences. The AppImage bundles GTK and related libraries under LGPL 2.1 or later.

Bugs and ideas are welcome in the [Issues of the downloads repository](https://github.com/Amariless/Waypoint-Explorer/issues/new/choose).
