<p align="center">
  <img src="docs/icon.png" width="96" alt="Waypoint Explorer icon">
</p>

<h1 align="center">Waypoint Explorer</h1>

<p align="center">
  A file manager for Linux that does the things other file managers leave to you.
</p>

<p align="center">
  <a href="https://github.com/Amariless/waypoint-explorer-releases/releases/latest/download/waypoint-explorer-linux-x86_64.tar.gz"><img src="https://img.shields.io/badge/Linux-Download_.tar.gz-17161c?style=for-the-badge&labelColor=1f8ad2&logo=linux&logoColor=white" alt="Download for Linux"></a>
</p>

<p align="center">
  <img src="docs/screenshot.png" width="820" alt="Waypoint Explorer showing a 3D project, with each texture and Blender file grouped with its related files">
</p>

## What makes it different

<table>
  <tr>
    <td width="50%">
      <h3>Rename any app on your system</h3>
      <p>Some launchers have names that tell you nothing. Right-click any installed app and give it a name you'll recognize, even Waypoint itself, so it can show up simply as "File Explorer".</p>
      <p>The new name appears everywhere: the app menu, search and "Open with", not just inside Waypoint. The original app isn't touched.</p>
    </td>
    <td width="50%">
      <h3>Files that belong together stay together</h3>
      <p>A <code>.blend</code> file and its backups, or a texture and its normal, roughness and metallic maps, show up as a single item with a small counter. Open it to see the rest.</p>
      <p>Moving or deleting the main file can take its companions along. You can write your own rules for any kind of file.</p>
    </td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/apps.png" alt="Installed apps and games listed below the Downloads folder"></td>
    <td width="50%">
      <h3>Your apps and games, right in Downloads</h3>
      <p>Below your downloads, Waypoint lists everything you have installed: Steam and Heroic games with their own icons, Flatpaks, AppImages and regular apps.</p>
      <p>Open them, jump to where they're installed, rename them or uninstall them from the same place.</p>
    </td>
  </tr>
</table>

**Also unique to Waypoint**

- **Notes on any file or folder**, to remember what something is or what's left to do with it.
- **Hide files without renaming them.** No need to add a dot to the name.
- **Your own icon for any folder**, and full custom icon themes.

## Everything else you'd expect

<details>
<summary><b>Getting around</b></summary>
<br>

- Tabs you can drag out into their own window, and a split view with two panes.
- A path bar where you can type or paste any address.
- Search by name or by content, ignoring case and accents, with wildcards like `*.png`. If nothing matches because of a typo, it shows the names that are close.
- Keyboard shortcuts you can change.
- Quick preview with the space bar.
- In Git projects, marks for modified, new, staged, conflicted and ignored files, plus the current branch. It only reads: nothing in the project is changed, and a project cannot run programs just by being opened.
- A command palette (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd>) with every action, and "Go to folder" (<kbd>Ctrl</kbd>+<kbd>P</kbd>) with your most used folders first.
- Set it as your default file manager. In KDE Plasma it also takes over <kbd>Meta</kbd>+<kbd>E</kbd>, and "Show in folder" from your browser, Discord or Steam opens a tab in Waypoint.

</details>

<details>
<summary><b>Working with files</b></summary>
<br>

- Copy, move and drag with a progress bar and a cancel button.
- A real trash bin with restore, batch renaming and undo.
- Paste a copied image or text straight into a folder as a new file.
- Put the selected files into a new folder in one step, or send them to the other pane of the split view.
- Open archives (zip, 7z, tar and more) as if they were folders.
- Thumbnails for photos, videos, album covers and Blender files, including AVIF, HEIC and camera RAW.

</details>

<details>
<summary><b>Built-in tools</b></summary>
<br>

- A duplicate file finder.
- A disk usage analyzer to see what's taking up space.
- Properties with permissions, checksums and details for each type of file.

</details>

## Download

Waypoint Explorer runs on 64-bit Linux with GTK 4.12 or newer and glibc 2.39 or newer. That covers Arch and its derivatives, Ubuntu 24.04 or later, Linux Mint 22, Debian 13, Fedora 40 or later and openSUSE Tumbleweed. Older releases such as Ubuntu 22.04 or Debian 12 can't run it.

It's made for KDE Plasma but works on any desktop. The interface is available in Spanish, English, Portuguese, French and German.

1. [Download the .tar.gz](https://github.com/Amariless/waypoint-explorer-releases/releases/latest/download/waypoint-explorer-linux-x86_64.tar.gz).
2. Extract it and run the installer:

```bash
mkdir waypoint-explorer && tar -xzf waypoint-explorer-linux-x86_64.tar.gz -C waypoint-explorer
cd waypoint-explorer
./instalar.sh
```

It doesn't ask for an administrator password: it installs into your home folder and adds itself to the app menu. To make it your default file manager, go to *Preferences → System*.

To uninstall it, run `./desinstalar.sh` from the same folder. Your notes, bookmarks and preferences stay in `~/.local/share/waypoint-explorer` in case you come back.

When there's a new version, Waypoint shows a notice with an **Install and restart** button. To find out, the app asks GitHub; you can turn this off in *Preferences → System → Notify me when a new version is available*. You can also look for updates by hand in *Preferences → System → Check for updates*, or from a terminal:

```bash
waypoint-explorer --update
```

<details>
<summary><b>Optional programs for extra features</b></summary>
<br>

Some features use other programs. If one isn't installed, that feature just doesn't show up.

| Program | Used for |
|---|---|
| `p7zip` | Opening and editing archives |
| `ffmpeg`, `ffmpegthumbnailer` | Video thumbnails and unusual formats |
| `imagemagick`, `librsvg`, `libavif` | Thumbnails for PSD, RAW, SVG and AVIF |
| `exiv2`, `poppler` | Photo and PDF details |

On Arch and its derivatives you can install all of them with:

```bash
sudo pacman -S p7zip ffmpeg ffmpegthumbnailer imagemagick librsvg libavif exiv2 poppler
```

</details>

## Source code

The source code is open. [Download the source (.tar.gz)](https://github.com/Amariless/waypoint-explorer-releases/releases/latest/download/waypoint-explorer-source.tar.gz). It's a snapshot of the code behind each release, without the development history, and its `README.md` explains how to build it.

GitHub adds its own "Source code" links to every release in this repository. Ignore those: they only contain this page. The real source is the file above.

## License

Waypoint Explorer is free and open source, released under the MIT license. You can use it, change it and share it. If you fork it or reuse part of its code, keep the copyright notice and give visible credit to Waypoint Explorer by Amariless, with a link to this page. The full text comes with both downloads, in the `LICENSE` and `CREDITOS.md` files.

## Feedback

Found a bug, have an idea or just want to say something? Each button opens a short form.

<p>
  <a href="https://github.com/Amariless/waypoint-explorer-releases/issues/new?template=bug.yml"><img src="https://img.shields.io/badge/Report_a_bug-1f8ad2?style=for-the-badge" alt="Report a bug"></a>
  <a href="https://github.com/Amariless/waypoint-explorer-releases/issues/new?template=idea.yml"><img src="https://img.shields.io/badge/Suggest_an_idea-1f8ad2?style=for-the-badge" alt="Suggest an idea"></a>
  <a href="https://github.com/Amariless/waypoint-explorer-releases/issues/new?template=comment.yml"><img src="https://img.shields.io/badge/Leave_a_comment-1f8ad2?style=for-the-badge" alt="Leave a comment"></a>
</p>

---

<sub>This repository hosts the downloads. The source code comes as a package with every release.</sub>
