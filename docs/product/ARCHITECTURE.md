# Independent application architecture

## Product identity and isolation

The product name is Selecta; the release repository is undecided. This independent repository is `C:\Dev\Crate` (the folder predates the name), with application ID `dev.selecta.a1e48c8e`, which replaced the provisional `dev.crate.m0.a1e48c8e` in December 2026 with no profile compatibility. The identifier belongs to this application; it is retained across its own milestones. Never reuse another app's brand, identifiers, data directory, registry/installer identity or update feed. Development profiles remain explicit and isolated.

The app starts empty and indexes only music roots chosen by its user. It owns its own encrypted credentials and settings. There is no legacy database/credential migration, compatibility layer, updater bridge, background connection or dependency on another source repository. An ordinary file/playlist import is a user-directed operation, not automatic state sharing.

## Responsibilities

| Layer | Owns |
| --- | --- |
| Svelte 5 + TypeScript + Vite | Presentation, dialogs, scope selection, keyboard/focus and bounded reactive view state |
| Tauri 2 | Windows integration, windows, permissions and application lifecycle |
| Rust | Canonical playback queue/session, library services, jobs, file validation, provider clients, credentials and process execution |
| SQLite | Indexed collection queries, annotations, playlists, settings, Wishlist, histories and recovery records |
| mpv | Local decoding, seeking, timing, ReplayGain and device/output control |

Start with modules in one desktop backend. No network microservices or generic plugin architecture is needed.

The native library service owns `library.sqlite3`, read-only scanning, indexed folder/track queries and a persistent thumbnail cache. Root scan writes use WAL transactions; browsing uses independent read snapshots, and playback has a separate lock/session. The M0 synthetic diagnostics catalog is separate from the actual filesystem library. M2 adds source metadata plus annotation/virtual overlays and a versioned SQLite playback snapshot. A Rust pump owns progression and checkpointing; startup restores paused without spawning mpv. Queue pages are bounded and revisions guard edits. One engine arbitrates local playback and the local preview interface; provider cache previews use this same engine. Transient diagnostic players cannot overwrite the canonical saved session.

Album metadata editing uses the existing caller-checked collection command. Rust returns a fixed-size common/mixed summary for the complete indexed album and accepts a typed patch for album title, album artist, genre and year. An immediate transaction checks opaque native digests of album membership and the selected fields, then patches every member's latest annotations, preserves unselected fields and personal state, rebuilds search/group summaries once and refreshes current playback metadata. Unrelated global revisions (artwork, likes or other albums) are not editing conflicts. Real conflicts retain the draft through explicit Reload. Cleared selected fields restore each track's source values. No renderer track enumeration, source-tag writes, capability or CSP expansion is involved.

## Interfaces and performance

Use typed commands/responses and focused versioned events with request IDs, structured errors and cancellation. The renderer receives bounded result pages and credential-presence flags; it gets no arbitrary filesystem/process authority or saved secret values.

Keep scanning, image resizing, database work and blocking operations off interactive paths. Use indexed SQL filtering/grouping/sorting and paging instead of decoding the whole catalog in the frontend. Define substring/Unicode search semantics deliberately; ordinary token-only FTS is not automatically equivalent to substring search. Verify query plans.

Separate playback, browsing and job state. Background playback checkpoints use a zero-wait SQLite write attempt; contention defers saving and other checkpoint errors report a warning without closing mpv. The audio pump retries checkpointing independently of fatal engine errors. Position changes update only dependent player views. Cache bounded artwork thumbnails persistently with invalidation. Resolve large play selections in the backend so playback spans all matching pages without transferring every track's metadata to the UI.

Opt-in global playback hotkeys use the existing pinned `windows-sys` library and Windows `RegisterHotKey` with repeat suppression. One native worker owns seven allowlisted bindings, its Windows message queue and registration cleanup. A bounded command channel applies settings in `preferences.sqlite3`: acquire every new chord, persist, then release obsolete registrations. Conflicts/storage failures release partial acquisitions and retain the working set. Startup conflicts are visible in Playback settings and the player error stream. The local-main-window-only `global_hotkeys` command grants configuration/status for these seven actions, with no arbitrary input, shell, path or remote authority. Actions use the canonical session and playback gate; mute persists separately from volume, and volume adjustment unmutes. Renderer polling/focus/visibility is irrelevant to dispatch.

Explicit genre playback selects the complete native genre queue and presents that genre as albums. Its current track, and subsequent shuffled track changes while Library is visible, use the existing bounded native locate/browse commands to expand and reveal the album. The requested shuffle reveal applies even with ordinary Follow disabled; other pages stay open. The renderer owns saved collection padding, artwork corners and orientation-based album layout; Rust retains queue, shuffle and Follow preferences.

Collection workflow refinement keeps the native 50-result query bound and uses a rolling renderer window of at most 150 collection rows, loading adjacent chunks in either direction with viewport anchoring. Opened albums present a continuous complete tracklist: automatic native pages fill up to 150 retained rows, and larger albums use full-height spacers with automatic forward/reverse window replacement. Artist/folder groups retain bounded paging. Rust retains strict per-page revision checks. The renderer restarts complete bounded album/collection windows on revision races and refreshes retained rows before resuming scrolling; it never appends mismatched snapshots. Explicit Play/Enqueue resolves the current requested scope in a fresh native read snapshot. Destructive reviewed actions retain their revision protection. Volume writes use a separate coalescing UI pipeline and never replace the renderer's transport snapshot with a volume response.

Liked only is an explicit renderer browsing filter respected by native genre/all-genre playback selections. A bounded read-only collection action reports liked availability for at most 50 visible genre names and a total across roots, without granting path or query authority. Browse width is a saved renderer preference with zoom-aware pointer capture and keyboard resizing; Queue is an icon beside footer volume with native queue ownership unchanged.

The native collection service owns database-only likes, reviewed M3U match plans, grouping preferences and artwork palettes. Playlist matching reads the full index; the renderer receives only counts and bounded unresolved examples. Atomic application rejects stale plans and preserves unrelated annotations. Folder reveal takes a validated indexed track ID and calls the Windows Shell API; no renderer path or generic opener is accepted. These actions share the exact local-main-window caller guard and a single scoped capability.

Album keys retain root and physical edition folder, normalized title and catalog edition. Folder grouping chooses a common normalized album artist or a canonical Various artists identity and excludes inconsistent per-track years from the key. Artist-named storage directories and explicit disc title/folder markers normalize to the release before grouping; normal folder grouping takes explicit virtual disc edits first, then numbered child-folder parts, then source-tag disc numbers. Source snapshots stay unchanged; strict grouping restores source-tag disc values. Disc/CD/Disk and Volume/Vol markers accept totals, subtitles and codec decorations and resolve to the release parent; grouping version 4 rebuilds older keys and effective disc numbers on startup. Album pages expose at most 256 numeric disc boundaries, and renderer spacers/viewport mapping account for disc-heading heights while retaining at most 150 tracks. Strict grouping restores artist/year distinctions. Original metadata and stable track IDs remain intact. AI ownership/context deduplication uses that canonical identity instead of reintroducing track-level fragments. Only this app's derived index/cache keys are rebuilt.

Library reliability adds persisted Windows volume/file identities and short-lived identity lookups for roots/folders. A background path check reconnects same-volume renames without metadata rescans; it validates the recovered paths and commits reference/group changes atomically. It takes no long-lived child-directory handles. Filesystem detection runs in a read snapshot; a revision-checked short transaction applies path changes. Steady synchronization takes no writer lock and yields to occupied writers; mutating read/write transactions reserve the writer before reading. This avoids WAL snapshot promotion failures during simultaneous personal-state writes. Renderer revision checks refresh bounded collection results after background or import changes.

Artwork uses a versioned, aspect-preserving native master cache up to 2048px plus persistent lossless display-sized variants. Rust precomputes 96/192/384px centered crops during ingestion; larger variants are on demand. A guarded local image protocol exposes only content keys and allowlisted sizes, with private immutable browser caching and image-only CSP access. Physical display pixels select the size. Six renderer admissions prioritize visible covers, limit speculative prefetch to two and discard abandoned queued work; pending deduplication is separate from a 64 MiB decoded-image LRU. Shared observers track viewport, geometry and scale. Older own-app covers display immediately while a bounded single native worker upgrades available source artwork, preserving explicit selected artwork; palettes use cached small variants. See [artwork performance](FEATURES.md). Explicit Apple Music artwork search/selection remains native-only, fixed-endpoint and size/host bounded; selected image pointers persist by track ID without source-tag writes. Recent ordering uses native added timestamps with ID ties. Discovery references are typed native track/album/artist/genre scopes; reviewable metadata context and explicit generation remain separate.

Artwork quality audit v4 rechecks older cached entries against their actual sources in the background. Native selection ranks recognized local front-cover files and bounded embedded front covers by usable square resolution, and full scan/repair both compare disc-local and parent album covers. Successful repair advances the collection revision atomically with artwork pointers and preserves the correct source origin; explicit selected artwork stays selected. Retry markers are versioned so a previous poor repair cannot suppress this audit. No source-tag writes, new capability or CSP expansion are required. See [quality repair](FEATURES.md).

Source-audit completion is now separate from master-format markers and uses versioned success/retry records. Bounded native browse results enqueue audits even when immutable browser image caching bypasses the image protocol. Repairs resolve shared preview keys per source folder, preserve each folder's actual sidecar cache/stamp, and avoid quality downgrades. Renderer background synchronization retains bounded collection and expanded pages atomically with viewport anchoring; it neither enters the foreground loading state nor requests playback/album reveal. Superseding navigation and user edits discard stale results. [Artwork and scroll stability](FEATURES.md).

## Native audio

The M7 discovery workspace adds a bounded native same-release track cache in `preferences.sqlite3`. The renderer selects a record ID and an opaque catalog track key; Rust verifies release/edition membership and media hosts, validates/caches audio and uses the existing preview arbitration. Release lists return at most 50 rows, retain at most 200 tracks, expire after one hour and are scoped to catalog identity and country. See [workspace behavior](FEATURES.md).

Discovery records retain their own origin scope. The native workflow resolver offers real canonical import destinations and remembers an explicit per-scope selection. Send requires an exact resolved provider release and snapshots scope/release/destination onto the queued native program job, then onto its import job. AI history clearing retains one bounded native completion snapshot independently, so the next renderer poll can still consume the current generation and keep its finds. The renderer's global activity dock never changes canonical job/session ownership; automatic handoff prepares a review without importing or redirecting the main page. Existing FIFO/review barriers and filesystem validation remain authoritative. A read-only configuration check resolves executable/arguments without execution. Existing local caller guards and capabilities cover these typed subactions; CSP and renderer authority are unchanged.

Prototype a pinned bundled mpv sidecar behind a player adapter; choose libmpv if measured packaging/binding benefits justify it. Record binary provenance, checksum and applicable licenses. No user-installed player, Python or FFmpeg is required for playback.

Rust resolves track IDs to validated music paths and owns session intent. The renderer never forwards arbitrary mpv commands. Use restricted local/private IPC, clean engine shutdown and recovery from missing files, removed devices, sleep/resume and process failure.

Use shared output initially. Gapless playback, output-device selection and exclusive mode have explicit checks. Crossfade and mixed-rate transitions require separate design. Never claim bit-perfect playback solely because mpv or exclusive mode is enabled. Preview arbitration preserves local queue/position and prevents overlapping sources.

The optional equalizer uses one app-labeled mpv lavfi graph with double-precision FFmpeg peaking filters and preamp. Rust owns ten bounded gains, response calculation, sampled combined-curve headroom and filter commands; the renderer cannot submit filter expressions. Existing filters are preserved; bypass removes only this app's graph. Runtime commands update gain without replacing the process or queue; track loads rebuild the graph before unpausing and omit bands at/above source Nyquist. Local and cached catalog previews share the global EQ. Small EQ settings and at most twelve named presets live in `preferences.sqlite3`, independent of the library scan writer. Failures restore the previous sound/settings, or pause if recovery fails. EQ processing does not provide a bit-perfect path; automatic headroom is a frequency-response allowance, not a true-peak limiter.

## Safe imports and external tools

Reuse maintained metadata/tagging libraries after checking read/write coverage against the formats in SCOPE.md. Do not write custom codec/tag parsers.

Import stages outside watched destinations, verifies copies before edits, validates intentionally tagged output, preserves sidecars, publishes without overwriting albums and removes folder sources only after verified success. Retain ZIP originals. Journal recovery states and retained paths. Import indexing visits only verified publications and their ancestors, never pruning unvisited tracks; scan ownership waits are bounded and deferred indexing is reported explicitly. Reject unsafe archives, destinations and symlink/junction escapes.

Configured external commands launch directly with correct Windows argument handling, never via an interpolated shell. Preserve literal URL placeholders, working-directory rules, FIFO execution, bounded output and process-tree cancellation. Detect only new output; auto-open means open import review, not import automatically.

The full-command editor uses Windows `CommandLineToArgvW` parsing in Rust before URL substitution. Executables resolve to validated pinned paths when saved; no shell, variable expansion or pipeline parser is introduced. The in-app output terminal displays the existing bounded, sanitized stdout/stderr stream, status/exit and Stop, with no interactive stdin authority.

M3 implements these boundaries in the native `transfer` service. A single worker serializes commands and their import chains. Native pickers/drop events create review/choice IDs; the UI receives bounded status, directory choices and logs. SQLite import journals retain recovery and planned/published paths. Tag writes use locked, identity-checked staging handles; publication uses verified same-volume sibling staging and no-overwrite rename. External children start suspended and enter a kill-on-close Windows job before resuming. Before/after program snapshots record paths and file identities; only selected new output is hashed/copied into held recovery storage. M4 connects successful publication to newly owned Wishlist reconciliation and record links to the same validated native run queue.

Synthetic program-output containers publish verified children directly under the selected destination. Every published child has an import-owned content snapshot. Explicit removal accepts only unchanged completed publications, journals the recovery location before moving them outside watched roots, and refreshes the collection. Recovery files and ZIP originals remain; the profile copy of a program run's output (`program-output/<run>`) is freed once its import is published and verified (the program's own working output stays). Older jobs without snapshots cannot grant removal authority. See [Library reliability](FEATURES.md).

## Privacy and native boundaries

Use narrowly scoped Tauri capabilities/CSP and backend validation of calling windows, inputs and canonical paths. Provider embeds receive no native authority. Provider credentials live in this app's own secure backend storage. AI generation is explicit; network tests use stubs and dummy keys.

Provider configurations, DPAPI ciphertext, selected provider and appearance now use a separate `preferences.sqlite3` WAL database in this app's profile. Library scans retain their atomic library transaction without blocking these small settings writes. Provider key/model/selection changes commit together. Existing own-app rows are copied once from `library.sqlite3` without decrypting keys or changing profile/provider entropy. Legacy rows remain an ignored backup and cannot resurrect deleted keys after the copy marker is committed. Library records, shelves, feedback and discovery result caches remain in the library database.

Development watchers exclude `.local`, `.cache` and build artifacts. Vite watches frontend sources without following symlinks/junctions, scans dependencies from `index.html` only and refuses HTTP access to runtime profiles. Tauri has matching `.taurignore` exclusions; Rust source watching remains enabled.

M4 adds a native discovery service using reqwest with Windows TLS, no redirects or proxies, fixed cloud/catalog endpoints and loopback-only Ollama. DPAPI current-user encryption uses application/profile/provider entropy. Complete metadata-only context is reviewed before explicit requests; generation jobs carry cancellation, bounded retries and nullable reported usage. Catalog hydration and shelf choices use separate SQL writes. Catalog previews are validated/downloaded by Rust and played as local cache files. User-supplied exact Music editions require confirmation; Copy and Run share the resolver described below. No renderer HTTP or generic clipboard/shell authority is added.

The opt-in M5 verification harness is gated by an environment mode and this repository's isolated generated profiles. It opens a hidden, unfocused native window, uses bundled frontend/native IPC and writes bounded reports before exiting. Loopback transport overrides exist only in native test construction and accept dummy credentials. Normal scenarios do not drive desktop input. The explicit `hotkeys`/`hotkeys-restore` scenarios send only fixed Ctrl+Alt+Shift+F13–F19 chords after their successful registration, then check the real session while unfocused/minimized. They expose no configurable input-injection command.

Discover's functional rework retains the caller-validated command boundary. Native generation starts hydration; bounded renderer polling publishes clips before optional artwork completes. Catalog-only atomic JSON updates preserve shelf choices. Rust owns artist/release/edition matching, fixed Apple/Deezer endpoints, versioned/region-aware caches, allowlisted media downloads and bounded artwork decoding. Only thumbnail data URLs reach the renderer; CSP/capabilities do not expand. Small discovery choices use the preferences database.

One native Music resolver maps validated catalog IDs through bounded public album.link/song.link data, never executing remote content. Redirects permit only known sharing hosts; metadata and Amazon Music resource paths are validated. Copy/Open/Run share its cache; failed mappings yield labeled Music searches. Old own-app retail mappings are ignored. Preview switches retain the first local session and native EOF drives Listen. [Details](FEATURES.md).

## Independent releases

Use the new repository/feed and product-specific per-user Windows installer. Tauri updater signatures are separate from Windows Authenticode signing. Do not add compatibility artifacts for another product. Public releases require authorization; internal builds must not modify any installed application. Keep exact reproducible build/update commands in a new RELEASING.md when distribution is implemented.

## Provisional quality goals

Record reference hardware, Windows/WebView2 versions, release-build mode and fixture definitions before treating budgets as acceptance thresholds. Measure the whole process tree, including WebView2, mpv and helpers; report p50/p95 and cold/warm separately.

- 50,000-track / 5,000-album synthetic catalog with representative generated audio/artwork; one 100,000-track scale scenario.
- Usable library within 2 seconds cold; search result p95 within 250 ms including debounce; warm backend query p95 within 50 ms.
- No reproducible app-caused foreground stalls over 100 ms during browsing with playback/background work.
- Paused settled CPU below 1%; initial browsing goal below 250 MiB aggregate private working set. Report provider-embed increments separately.
- No app-caused audio underruns under representative stress; separate generated boundary fixtures for gapless claims.

These are starting targets, not measured results or promises. Calibrate transparently with evidence rather than silently weakening them.

## Public references

- [Tauri frontend](https://v2.tauri.app/start/frontend/)
- [Tauri capabilities](https://v2.tauri.app/security/capabilities/)
- [Tauri updater](https://v2.tauri.app/plugin/updater/)
- [Svelte state](https://svelte.dev/docs/svelte/$state)
- [mpv manual](https://mpv.io/manual/stable/)
