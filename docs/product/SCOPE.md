# Independent music app: product scope

This is a new product, not a renamed release or replacement installation of another application. Product name and branding are undecided.

The user selected **library, playback, safe imports, AI discovery, Wishlist, and external program use** for the first usable build. These workflows are specified below so implementation needs no access to the previous project.

## Boundaries

- Use a new repository, product name, application ID, data directory, credentials and release/update repository. Never reuse another product's identifiers or production profile.
- Start with empty app state. There is no database migration, credential transfer, updater bridge, old-app IPC, shared service, source-repository dependency or chat-to-chat coordination.
- Existing music stays read-only except for imports explicitly initiated by the user. Virtual metadata corrections do not rewrite audio tags.
- No accounts, telemetry, audio uploads, automatic paid AI generation, fabricated provider URLs or saved secrets exposed to the renderer/logs.
- Borrow feature requirements only. New layouts, branding, source structure and implementations are independent.

C = established core acceptance contract. B = optional backlog idea, not a mandatory parity obligation. Q = quality enhancement with separate evidence. Current implementation evidence and limits belong in [STATUS](STATUS.md) and linked notes. For patches, verify affected contracts; do not replay the whole core checklist.

## First usable build

| ID | Requirement and acceptance scenario |
| --- | --- |
| C-LIB-01 | Add multiple non-overlapping roots and scan incrementally. Unchanged files are not reparsed; successful walks prune removed files; unavailable roots retain their entries. A scan changes neither audio hashes nor modification times. Symlinks/junctions cannot escape roots or cause loops. |
| C-LIB-02 | Browse Albums, Artists, Tracks, and indexed root Folders. Expand groups inline; retain album/disc ordering, edition distinctions, and distinguish equal folder names by root path. Tagged and partially untagged Unicode paths remain useful; unknown artist/genre states are honest. |
| C-LIB-03 | Global search and genre/artist/year/favorite/rating filters combine correctly. Pagination or virtualization is bounded. Play/Shuffle acts on the complete matching selection across pages, never only the visible page. Large filters do not build a giant hidden DOM. |
| C-LIB-04 | Favorite/unfavorite tracks and edit ratings, tags, notes, and virtual title/artist/album/album-artist/genre/year/track/disc fields. Album right-click metadata editing applies selected album/album-artist/genre/year fields to the complete album, preserving unrelated per-track values. Changes persist and reach search, collection groups, and current queue without modifying file tags. Show technical metadata and file location. |
| C-PLAY-01 | Native full-track play/pause, next/previous, seek, volume, shuffle, and repeat off/one/all. Generated MP3, FLAC, M4A/AAC, Ogg Vorbis, Opus, WAV, and APE play and seek. Inventory all indexed formats separately; errors skip/report missing or unsupported files without a stuck queue. |
| C-PLAY-02 | Queue remains independent of browsing. Enqueue, reorder, remove, clear upcoming, preserve shuffle during ordinary selection, and restore queue/index/position/volume/modes paused after reopening when resume is enabled. Browsing another folder never replaces the queue implicitly. |
| C-PLAY-03 | Follow playing track locates it across collection/track pages within active filters; disabling follow permits free browsing. Clicking current artwork reveals the track and clears conflicting scopes. Basic transport/media shortcuts work without stealing text-input keystrokes. Opt-in custom global hotkeys for Play/Pause, Next, Previous, Stop, Volume Up/Down and Mute work unfocused/minimized while Selecta runs. Playback settings save bindings across restarts, permit unassignment/disabling, reject duplicates, and preserve working bindings when Windows reports a conflict. |
| C-PLAY-04 | Catalog previews suspend local playback and Return to your music restores the local session. Prevent overlapping local/preview sources. Existing-tag track/album ReplayGain with an off option remains available; report the actual output path and mode truthfully. |
| C-IMP-01 | Import page accepts selected/dropped music folders and ZIPs. Destinations come from actual directories under a chosen root, include the root and nested folders, and refresh. Genre-from-destination is independent and off by default; comment cleanup has its own option. Reject unsafe roots/destinations and inputs inside the destination. |
| C-IMP-02 | Stage copies outside watched destinations, tag only those copies, verify before publishing, and never overwrite existing albums. Folder imports preserve every regular sidecar and empty directory; remove originals only after verified success. ZIP originals remain. Reject traversal, unsafe archive entries, symlinks/junctions, and ambiguous sanitized-name collisions. Report failures and retained/recovery locations. Unsupported writers restore bytes and report the existing manifest fallback rather than corrupting output. |
| C-IMP-03 | Visible queued/running/complete/failed progress; after completion refresh the correct library roots and remove only newly owned matching Wishlist entries. Interrupted work is reported and recoverable without silently losing source or published output. |
| C-EXT-01 | User-configured external executable/arguments, custom or selected-root working directory, and explicit Run actions for a resolved record link or pasted HTTP/HTTPS URL. Preserve quoted Windows paths and literal {url}/{amazonUrl} substitution; insert URL after executable if no placeholder. Launch without a shell. Reject unsafe URL forms; report ambiguous root selection. |
| C-EXT-02 | FIFO execution, live bounded stdout/stderr with terminal formatting removed, exit status, Stop including process-tree cleanup, cancellation during URL lookup, and failure handling. Finished entries can be removed without deleting outputs; active/importing entries remain. Existing runs are session-scoped, not a promised persistent job history. |
| C-EXT-03 | Successful runs detect only new output under the working directory. Existing or modified existing files are excluded. Send to Import preselects generated folders/ZIPs/loose tracks and sidecars; optional auto-open opens review only. No tagging/moving occurs until Import program output. Failed/stopped runs skip handoff. Preserve scratch-held output on failure; one command/import chain runs at a time. |
| C-AI-01 | Optional Gemini, OpenAI, and local Ollama with per-provider configuration and credential separation. Provider/model choices persist. AI runs only on explicit generation/explanation; configuring controls or browsing never incurs a paid generation. Connection checks report real sanitized provider failures. |
| C-AI-02 | Personal picks use the complete deduplicated album corpus of the selected genre or folder, including subfolders, logical labels, relevant shelf feedback, distance, and optional direction. Review what is sent exposes metadata, not absolute paths, filenames, audio, or keys. Do not silently sample large scopes. |
| C-AI-03 | Validate structured responses; ground connections in owned albums; distinguish tracks/albums/EPs. Filter ownership, rejected editions, shelved items, duplicates, and prior batch results against the full collection. Inspect prompt/raw response/filter counts, cache results appropriately, and cancel stale work on scope changes. Provider errors stay visible; no silent catalog substitution. |
| C-AI-04 | Verify releases against Apple, Deezer, or MusicBrainz; match artist plus requested release/track/edition for previews. Unknowns remain explicitly unverified or unavailable, never fabricated. All records retains valid results without clips; With previews and Listen select actual matching clips. Hydrate progressively without overwriting early shelf choices. |
| C-AI-05 | Inspect running/retrying/success/failed/cancelled AI activity with attempts, durations, and reported input/output/total/cached/reasoning usage. Unknown usage is unknown, and subset tokens are not double-counted. Failures and retry delays do not freeze browsing or playback. |
| C-WISH-01 | Save to Wishlist, remove with Undo, multi-select/bulk removal, genre/folder grouping, and text/CSV export. Less like this records negative feedback; hidden records can be reviewed/restored. Preserve full source metadata and edition-aware owned/rejected filtering. CSV export neutralizes formulas. |
| C-LINK-01 | Resolve/copy/open Amazon Music release links from validated catalog mappings or user-confirmed Music editions; if absent, expose an explicitly labeled Amazon Music search fallback and retry. External programs receive the same resolved link as Copy. YouTube browser search and provider links remain available. Never turn a retail-store URL, different edition or AI-generated URL into an exact Music match. |
| C-DATA-01 | Start with a new, independent application profile and database. Persist this app's library references, annotations, queue, settings, Wishlist and encrypted provider credentials across restarts and its own future upgrades. Development/tests use isolated profiles. Never read, import or modify another app's database, settings or credentials implicitly. |
| C-UX-01 | A usable collection-first interface, separate Wishlist/imports/activity/settings navigation, a stable player, basic light/dark appearance, readable font scaling, keyboard focus, responsive errors, and bounded background activity. Sample-mode data is isolated if sample mode is present. No real-user-data access is needed to demonstrate the build. |

## Optional backlog

These ideas are recorded so they are not forgotten. They are not required before the first release unless the user selects them. Implementing the six core areas does not authorize expanding into the entire backlog.

| ID | Candidate behavior |
| --- | --- |
| B-LIST-01 | Manual and smart playlists, rename/edit/delete, stable order, favorite scopes, M3U import with unresolved-path reporting and M3U8 export. |
| B-LIKE-01 | Reviewed additive likes import from MusicBee/foobar2000 M3U8 exports; deduplicate matches, resolve relative/absolute/file URLs, report unresolved paths without title guessing; remember, manually refresh, and forget export sources without removing likes or modifying exports. |
| B-LIB-01 | Automatic rescan preference, opt-in coalesced folder watching with cooldown and scan fallback, and removing an index root without deleting music. Busy scans do not overlap. |
| B-LIB-02 | Duplicate candidates are review-only. Collection backup/restore preserves supported personal metadata and playlists, excludes audio/credentials/executable settings, validates input, and reports unresolved files. Reviewed moved-root recovery preserves IDs/playlist references without moving or rewriting audio. |
| B-PLAY-01 | Mini-player uses the same live session. Optional sequential crossfade and local listening counts/history controls persist. Clearing history does not remove favorites or notes. Crossfade must be evaluated separately from native gapless playback. |
| B-EQ-01 | Playback-only mpv/FFmpeg equalizer: ten precise bands, combined response, preamp/automatic headroom, true bypass, built-in and personal presets, bottom-bar modal and paused persistence. Rust validates all settings and owns filter commands; source files stay unchanged. Verify generated PCM response, live engine/session continuity, preview return, sample-rate bounds and responsive keyboard-accessible Windows UI. |
| B-DISC-01 | Catalog Explore mode: safe/adjacent/wildcard distance, folder/genre scope, collection gaps from artist discographies, progressive previews and caching. Artist/track ownership semantics remain distinct. |
| B-YT-01 | Visible official YouTube embed from a validated pasted URL; optional explicit API search with separate encrypted key, ranking/playability checks and cache. Closing/hiding/minimizing stops playback; reload does not autoplay. Browser fallback remains. No extraction/download of provider audio. |
| B-SC-01 | Public SoundCloud track/playlist/share-link validation, fixed official embed, optional API search with encrypted client credentials/tokens, manual saved links, and grounded SoundCloud AI candidates. Preserve source IDs/track-vs-EP distinctions; no mainstream-catalog prerequisite for confirmed SoundCloud picks. Closing/hiding/minimizing/out-of-view stops playback; no extraction. |
| B-DETAIL-01 | Release track lists and edition-specific counts identify their catalog source. Missing counts stay unknown and can retry. Alternate Amazon editions are offered without replacing the selected release. |
| B-TASTE-01 | Genre/artist/era collection profile, scoped taste, daily collection snapshots/drift, and explicit optional AI explanations. Collection counts must not be presented as listening history. |
| B-LOOK-01 | Multiple theme presets, custom readable data-only palettes with import/export, system appearance, density, font scale 80%-160%, artwork-derived accents, and startup view. Settings retain six clear categories and unsaved connection-change handling. |
| B-SAMPLE-01 | Clearly labeled sample collection and shelves isolated from personal data; predictable leave/recovery flow. Preserve discovery shortcuts, drag-to-save, Listen behavior, and appropriate focus/compact layouts. |
| B-UPDATE-01 | An independent per-user Windows installer and signed update system using only the new product identity and release repository. Stable checks exclude drafts/prereleases, installation is explicit, and active jobs block restart. No connection to another app's updater or installation. |

## Quality enhancements

| ID | Target and evidence |
| --- | --- |
| Q-PERF-01 | Indexed SQL browsing/search, background scans, bounded UI state, persistent artwork thumbnails. Evidence: Reproducible 50,000-track browse/play/scan traces and process measurements; targets in ARCHITECTURE.md. |
| Q-AUDIO-01 | Native gapless album playback, clear device selection, shared/exclusive modes, and accurate format/output information. Evidence: Generated boundary fixtures, mixed-rate behavior, device-switch/recovery checks. Qualify gaps when device format changes. |
| Q-AUDIO-02 | Optional verified bit-perfect path. Evidence: Separate hardware/output validation with matching rates/formats and processing/volume policy. No claim based merely on mpv, exclusive mode, Rust, or successful decoding. |

## Completion

All C rows need reproducible evidence on the new stack. Track status, test/scenario, observed result and limitations by ID. B rows remain optional and Q results are reported separately. A mockup or successful compilation does not prove working audio, safe imports or native process behavior.

Windows x64 is the initial platform. Mobile support, streaming-service implementation, audio extraction, embeddings/model training and general plugin systems are outside the initial scope. Preserve provider attribution, request pacing, cache expiry and honest error states when integrating online services.
