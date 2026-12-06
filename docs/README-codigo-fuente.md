# Waypoint Explorer: source code

This package is a snapshot of the source code behind a Waypoint Explorer release. It has no development history.

Waypoint Explorer is a file manager for Linux written in Rust with GTK4 and relm4. It is made for KDE Plasma on Wayland, but works on any desktop with GTK 4.12 or newer.

## Build

You need a recent stable Rust toolchain (<https://rustup.rs>), `pkg-config` and the GTK 4 development files, version 4.12 or newer. Package names depend on the distribution:

| Distribution | Packages |
|---|---|
| Arch and derivatives | `sudo pacman -S rust gtk4 pkgconf base-devel` |
| Debian and Ubuntu | `sudo apt install build-essential pkg-config libgtk-4-dev` |
| Fedora | `sudo dnf install gcc pkgconf-pkg-config gtk4-devel` |

Then, from this folder:

```bash
./build.sh             # type check and release build
./build.sh --install   # the same, then install for your user
```

The program ends up in `target/release/waypoint-explorer`. `install.sh` copies it to `~/.local/bin`, adds the icon and an entry in the app menu (it doesn't need administrator rights), and `uninstall.sh` undoes it. You can also just run `cargo run --release`.

Some features use optional programs (`7z`, `ffmpeg`, `imagemagick`, `poppler` and others). If one is missing, that feature simply doesn't show up. The list is on the download page: <https://github.com/Amariless/waypoint-explorer-releases>

## Layout

- `core/`: the file system logic, with no user interface (listing, copy and move, trash, search, notes, bookmarks, tags, archives, installed apps).
- `app/`: the GTK4 interface on top of `core/`. `app/src/main.rs` is the main window; the rest are modules for each part (command bar, lists, preferences, sidebar, split pane, preview and so on).
- `app/i18n/`: translations. The original text is in Spanish, inside the code. Each language is a file with one line per phrase: the Spanish text, a tab, and the translation. To add a phrase or a language, see `app/src/i18n.rs`.
- `icons/`: the application icon.

The user interface and the code comments are in Spanish. Comments sometimes mention a development notes file that is not part of this package.

## License and credit

MIT license (see `LICENSE`). If you fork the project or reuse part of its code, keep the copyright notice and give visible credit to Waypoint Explorer by Amariless, with a link to <https://github.com/Amariless/waypoint-explorer-releases>. More details in `CREDITOS.md`.

Bugs and ideas are welcome in the Issues tab of that repository.
