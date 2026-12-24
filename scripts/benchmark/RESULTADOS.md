# Speed measurements (2026-12-23, Waypoint Explorer 0.3.1 + data-safety fixes)

Machine: AMD Ryzen 7 8700F (16 threads), 64 GB RAM, Linux 7.4 (CachyOS), ext4. Warm system cache.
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

Whole app (virtual KWin, software rendering, 7 runs): list painted 137 ms (empty folder), 141 / 146 / 222 ms
(1,000 / 10,000 / 50,000 files); app RAM 179 MB (empty) and 202 / 225 / 321 MB.
