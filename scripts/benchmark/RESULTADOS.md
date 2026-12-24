# Speed measurements: Waypoint Explorer 1.0.0 (2026-12-24)

Machine: AMD Ryzen 7 8700F (16 threads), 64 GB RAM, Linux 7.4 (CachyOS). Test folders on btrfs on an
NVMe drive. Warm system cache, machine mostly idle. Cairo renderer (what the app picks by itself without a GPU), in a virtual
KWin session. Folder: N mixed files (4 % subfolders). These are the figures in the README.

| Files | List ready in the window (ms) | Name search, engine only (ms) | App RSS (MB) | App PSS (MB) |
|---|---|---|---|---|
| empty | 15 | | 82 | 51 |
| 1,000 | 74 (71-91) | 7.5 (7-9) | 106 | 74 |
| 10,000 | 137 (113-158) | 13 (12-14) | 130 | 97 |
| 50,000 | 246 (236-276) | 33 (32-34) | 229 | 197 |

Window: median of 7 runs (min-max). Search: median of 11. Cold cache not measured (needs administrator rights);
no comparison with other file managers (none installed on this machine). Reading only, engine, folder already
visited: 4.3 / 18 / 70 ms (`ls -U`: 0.7 / 2.2 / 9.2 ms).

# Earlier measurements (2026-12-23, Waypoint Explorer 0.3.1 + data-safety fixes (now 1.0.0))

Machine: AMD Ryzen 7 8700F (16 threads), 64 GB RAM, Linux 7.4 (CachyOS). Test folders on ext4 on a
rotational disk (`/dev/sda1`, mounted rw,relatime). Warm system cache; other programs were running, so
the larger maxima are noise.
Median of 11 runs (min-max in brackets). Folder: N mixed files (4 % subfolders), search for a name
matching 1 % of them, current folder only. No Dolphin or Nautilus installed on this machine, so there is
no comparison with them; `ls -U` and `find -name` are given only as the floor of plain reading.
Cold cache was not measured (needs administrator rights to drop the cache).
Repeat with: `python3 scripts/benchmark/run.py` (core) and `scripts/benchmark/app-paint.sh` (whole app).

| Files | First batch (ms) | Full list, fresh process (ms) | Full list, window already open (ms) | Sort name / size / date (ms) | Name search (ms) | Peak RAM list / search (MB) |
|---|---|---|---|---|---|---|
| 1,000 | 11 | 64 | 4.8 | 0.1 / 0.2 / 0.1 | 9.5 | 7 / 6 |
| 10,000 | 18 | 84 | 22 | 0.7 / 2.1 / 1.8 | 14 | 11 / 9 |
| 50,000 | 62 | 156 | 100 | 3.2 / 15 / 13 | 39 | 18 / 22 |

`ls -U`: 0.7 / 3.4 / 18 ms. `find -name`: 0.8 / 4.8 / 40 ms (1,000 / 10,000 / 50,000 files).
They are faster at reading names because they build no icons, types or sizes.

## What each number includes

- **First batch / full list** (`core/examples/bench_folder.rs`): reading the folder (`read_dir`), natural
  sort by name, and building the full record of every entry (type, size, date, icon name, tags, notes).
  It stops when the last batch is handed to the interface. It does not include grouping, sorting by
  another column, or drawing. "Fresh process" pays one-time costs such as loading the icon theme;
  "window already open" is a second read in the same process.
- **Sort**: grouping related files plus the sort the window applies, on an already-read list.
- **Name search**: `search_dir_progressive` in the folder, until the last result is delivered.
- **Whole app, "list painted"**: from the start of the load to the moment the rows are handed to the list
  view (the app's own `WAYPOINT_DEBUG_TIMING` line). It includes reading, grouping and sorting, but not the
  compositor's last frame. It is the first folder the process opens, so it includes start-up work.

## Whole app (virtual KWin, 7 runs, median)

Memory is the app's resident memory (RSS) and proportional memory (PSS: shared libraries counted once
across processes) read from `/proc` 2 s after the list appears. It depends strongly on the renderer, which
is why an older measurement (about 90 MB empty and 123 MB with 5,000 files, cairo renderer) does not
contradict this one:

| Files | Default renderer (OpenGL, software in the virtual session): painted ms / RSS MB / PSS MB | `GSK_RENDERER=cairo`: painted ms / RSS MB / PSS MB |
|---|---|---|
| empty | 149 / 179 / 96 | 20 / 82 / 52 |
| 1,000 | 182 / 202 / 119 | 108 / 106 / 75 |
| 10,000 | 169 / 224 / 142 | 177 / 127 / 96 |
| 50,000 | 263 / 320 / 237 | 358 / 220 / 188 |

With cairo and 5,000 files, RSS was 115 MB (123 MB in the earlier measurement). The app picks cairo by
itself when there is no GPU; with a real GPU the OpenGL numbers on a real desktop were not measured
here (that would need the user's own session). Times in this table were taken while the machine was
busy with other work and vary between runs more than the core table above.
