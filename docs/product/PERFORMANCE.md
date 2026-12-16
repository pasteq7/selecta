# Performance

Measured numbers for Selecta, how they were taken and how to repeat them. The [README](../../README.md) quotes the headline figures from this page.

Two libraries were measured:

- **A real library**, to show what using Selecta is like: 20,200 tracks (19,888 files, some split by CUE sheets), 1,840 albums, 1,825 of them with cover art. It holds 481 GB: 83% FLAC, 11% APE, the rest MP3, M4A, WAV and Opus. It sits on a USB hard disk (Seagate One Touch, NTFS).
- **A generated library**, which anyone can rebuild to compare versions or machines: 20,000 tagged WAV files (2,000 albums, 500 artists, 8 genres) with no cover art, on the internal NVMe SSD.

## Test setup

| | |
| --- | --- |
| Version | 0.2.3 + unreleased changes (after commit `1e194e0`, with the CPU fixes below), release build |
| Machine | Intel Core i5-12450H (8 cores, 12 threads), 16 GB RAM, Windows 11, on mains power |
| Date | 8 December 2026 |

Unless a figure says otherwise, it is a median of repeated runs: three for the generated library benchmark, six launches for startup, three or more 20-second samples for CPU and memory. The real library was scanned once, because a first scan can only be cold once. Results vary by roughly ±30% between runs on this laptop, so treat them as orders of magnitude, not exact values.

## Results

### Size

| | |
| --- | --- |
| Installer (`Selecta_0.2.3_x64-setup.exe`) | 40.1 MB |
| Portable zip | 54.5 MB |

Most of the download is the bundled mpv player. `selecta.exe` itself is about 27 MB.

### Startup

| | Real library | Generated library |
| --- | --- | --- |
| Launch → first paint (splash) | 0.93 s | 1.02 s |
| Launch → library shown and usable | 1.11 s (1.07–1.24 s) | 1.19 s (1.18–1.30 s) |

The first launch after scanning the real library took 3.6 s, with a cold disk and thumbnails still to make.

### Library

| | Real library (USB hard disk) | Generated library (NVMe SSD) |
| --- | --- | --- |
| First scan | 16.5 min (20 tracks/s) | 44 s (456 tracks/s) |
| Rescan with nothing changed | 1 min 17 s | 6.5 s |
| Search, per keystroke (one page of 50 results) | 38 ms median, 263 ms p95 | 46 ms median, 133 ms p95 |
| Album grid, first page | 12 ms | 0.7 ms |
| Library database on disk | 80 MB (4.0 KB per track) | 55 MB (2.8 KB per track) |

On the hard disk, scanning is limited by the disk, not the processor: each file means seeks to read its tags and cover. Expect much faster scans from an internal SSD. The rescan figures were taken with 0.2.4. On the hard disk, a rescan right after a large first scan is slower while the disk cache warms up; after that it takes about 6 s. Search covers typing four queries one letter at a time in the Tracks and Albums views, including single letters that match thousands of tracks. The real library was searched for generic words ("love", "night", "the best").

### Memory and CPU (whole app: Selecta, its WebView2 processes and mpv)

| State | Real library: memory | Real library: CPU (one core / whole CPU) | Generated library: memory | Generated library: CPU (one core / whole CPU) |
| --- | --- | --- | --- | --- |
| Window open, nothing playing | 116 MB | 4.7% / 0.4% | 128 MB | 1.6% / 0.1% |
| Window minimized, nothing playing | 30 MB | 3.7% / 0.3% | 32 MB | 0.5% / under 0.1% |
| Playing, window open | 160–220 MB | 21% / 1.8% (range 12–29% / 1.0–2.4%) | 144 MB | 13% / 1.1% |
| Playing, window minimized | 44 MB | 4.3% / 0.4% | 42 MB | 4% / 0.3% |

Memory is the private working set, which Task Manager's Memory column shows. Committed memory (private bytes) is about 205–500 MB depending on state.

CPU is given in two units. **One core** is the share of a single logical processor; the rest of this page uses it. **Whole CPU** is the share of all 12 logical processors, the unit Task Manager uses, so it is the one-core figure divided by 12. Task Manager can still read somewhat lower: it shows one moment, refreshed about once a second, while these figures are averages over 20 s that include the spikes; and its Processes tab scales CPU time by clock speed, which is below base speed under light load.

- **Minimized**, WebView2 stops painting and releases memory, and its CPU use drops to zero.
- **While playing**, mpv decoding uses about 2% of a core. With the window open, the backend and WebView2 also drive the live playhead and visuals. Changing track jumps the library to the new album and loads its full-size cover, which causes the spikes.
- **Libraries on a USB drive** cost about 3–4% of a core even when nothing happens. Selecta can't keep a change watcher on a USB drive (it would stop Windows ejecting it), so it checks the drive's folders on a timer instead, paced to stay under about 5% of a core. Libraries on an internal disk are watched and cost almost nothing.

These figures exclude the first-run mood and loudness analysis, which was paused for the measurement. After you add music, that analysis decodes part of each track in Windows background mode at a low duty cycle until every track is done. You can pause it in **Settings › Library**.

Taking these measurements found three background costs, fixed in 0.2.4 (see the [0.2.x changelog](../changelog/0.2.md)). Before them, the app used about 15% of a core while idle.

## Repeat the measurements

```powershell
npm run desktop:build
cargo test --release --locked --manifest-path src-tauri/Cargo.toml library::bench_tests -- --ignored --nocapture
node scripts/measure-startup.mjs bench-20000 6
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/run.ps1 -Profile bench-20000
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/measure-process.ps1 -Profile bench-20000 -Phase idle -Seconds 20
```

- The library benchmark (`src-tauri/src/library/bench_tests.rs`) generates the library under `.local/bench` on its first run, then prints `SELECTA_BENCH` lines. Set `SELECTA_BENCH_TRACKS` for another size. It leaves an app profile with that library in `.local/profiles/bench-<tracks>`, including a 10-minute CD-quality track named Benchmark Playback for the playing measurements.
- To measure your own music instead, set `SELECTA_BENCH_ROOT` to its folder (`$env:SELECTA_BENCH_ROOT = 'E:\Music'` before the `cargo test` line). The folder is only read, as for any library. The profile goes to `.local/profiles/bench-real`; use `bench-real` with the other commands.
- To time search alone, set `SELECTA_BENCH_PROFILE` to a copy of an indexed profile and run `library::bench_tests::search_benchmark` the same way. It also prints each keystroke.
- `measure-startup.mjs` launches the release build with WebView2's DevTools port turned on for its own runs only. It reads first paint and the moment the library is ready from the page.
- `measure-process.ps1` adds up CPU and memory across the app's whole process tree. It reports CPU in both units: `cpuPercentOfOneCore` and `cpuPercentOfWholeCpu`. Run it once per state you want to measure (idle, playing, minimized), with only one copy of the release build running.
