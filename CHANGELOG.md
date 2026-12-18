# Changelog

All notable changes to ClipnPaste are documented in this file.

## [0.2.13] - 2026-12-17

### Changed

- Clipboard text wraps inside the panel. The panel width stays put. A shortened item ends with …; click that text to show the rest.
- WebP copies are stored as images and shown as thumbnails. The check does not launch `wl-paste`.

## [0.2.12] - 2026-12-17

### Changed

- The panel is a native GTK window. Super+V still opens clipboard history, and clicking an item pastes it into the focused app.
- On Cinnamon Wayland, paste uses `ydotool` because the compositor does not accept `wtype`. Screenshots use Mint's screenshot tool.
- The window stays off the taskbar, hides when you click away, and has a tray menu. Settings open inside the panel. The panel remembers its size and position. Emoji can use Google, Fluent, or system art.
- The `.deb` package name stays `clipn-paste`. It no longer depends on WebKit. It installs `clipnpaste` and `clipnpaste-cli`.
- GIF search is not part of this app.

The previous webview build, including GIF and the snipping editor, remains on the `webview` branch.

## [0.2.11] - 2026-07-15

### Added

- **About** section in Settings: shows the installed app version and a link to the [GitHub project page](https://github.com/LinkofHyrule89/ClipnPaste)

## [0.2.10] - 2026-07-15

### Added

- **Edit history images** in the Snip editor (✎ on image items → same crop/pen/blur tools as a snip)
- `get_last_snip_capture` so the editor can pull the latest capture if the open event is missed
- **Security hardening**: screenshot save paths restricted to `$XDG_PICTURES_DIR/Screenshots`; PNG decode size capped; IPC socket/dir and history DB file modes tightened (`0600`/`0700`)
- `SECURITY.md` threat model and local data notes
- CI unit-test workflow (`.github/workflows/test.yml`) for Rust + Vitest on push/PR
- Expanded automated tests (path/sanitize, IPC allowlist, snip region math, DB edges, image data-URL helpers)

### Fixed

- Toast **Click to edit** reliability: retry `editor-image` emits, window-targeted events, and pull-on-mount/focus so the editor is not left empty

### Security

- Reject arbitrary filesystem writes from `save_edited_snip` / `save_png` (path traversal / absolute path escape)
- Bound large base64 image payloads before decode to reduce memory pressure

## [0.2.9] - 2026-07-12

### Fixed

- Emoji and text paste use **clipboard + Ctrl+V** instead of `xdotool type`, so multi-codepoint sequences (skin tones, ZWJ emoji) paste as a single glyph instead of only the base character

## [0.2.8] - 2026-07-12

### Added

- **Emoji style** setting: Google Noto Color Emoji (default), Microsoft Fluent UI, or system font
- Offline assets for both Google and Fluent packs (`public/assets/emoji/{google,fluent}/`)
- Full Unicode emoji coverage in the picker (~3.5k fully-qualified glyphs; all categories)
- **Skin-tone grouping**: base emoji in the grid; long-press or right-click opens a variant sheet (remembers last choice)
- Unit tests for skin-tone grouping and multi-codepoint paste payloads (`npm run test:unit`)

### Fixed

- Clicking skin-tone-capable emoji now pastes reliably (pointer-up paste path)
- Emoji category strip spacing so the horizontal scrollbar is harder to hit by accident

### Changed

- Emoji index v2 uses shared metadata + pack folders instead of Fluent-only flat SVGs
- Removed the 900-emoji cap so Nature, Food, Travel, Objects, Symbols, Flags, etc. are included

## [0.2.7] - 2026-07-12

### Added

- **Snip & Sketch editor** opens from the post-capture toast (click to edit)
- Editor tools: **pen**, **highlighter**, **blur** (region), **crop**, multi-color palette, and **undo**
- Snips auto-save under **`$XDG_PICTURES_DIR/Screenshots`** (usually `~/Pictures/Screenshots`)
- **Save** in the editor updates the system clipboard, clipboard history, and overwrites the saved screenshot file when known

### Fixed

- Rectangle snip region capture on HiDPI / fractional scaling (`Xft.dpi`): crop used xcap logical geometry against a physical image buffer
- Selection chrome (blue box / dim overlay) no longer appears in region captures (hide overlay + XSync + settle before grab)
- Toast **Click to edit** did nothing because the editor window was never created; editor is preloaded and opened via `open_snip_editor`
- Snip mode stuck on window list after a prior window snip when choosing rectangle again

### Changed

- Editor **Save** / auto-save use Screenshots instead of `Pictures/ClipnPaste`

## [0.2.6] - 2026-07-10

### Fixed

- Mint / GNOME application menu icon: install full Freedesktop hicolor sizes (16–512) and a proper desktop entry (`Icon=clipnpaste`, Utility categories) so the menu no longer falls back to a generic icon

## [0.2.5] - 2026-07-10

### Fixed

- After **Clear all** (or delete), the list stays empty; the live system clipboard is marked “seen” so it is not re-inserted, while **new** copies still appear without restarting
- Clipboard monitor tracks **text and image hashes separately** so Ctrl+C/X text is not ignored when X11 still exposes a stale image target
- New text copies win over stale images; image is preferred only when the accompanying text looks incidental (URL/path)
- Monitor only stamps hashes after a successful history insert
- History text wraps in the content column instead of clipping under edit/delete/pin buttons

### Tests

- Expanded unit tests for clear-all (no flash), copy-after-clear, pin, edit, promote-on-select, emoji text, and text-vs-image capture policy

## [0.2.4] - 2026-07-10

### Added

- Edit text clipboard items from history (✎ next to delete/pin): load full text, Save/Cancel, updated preview returns to the list
- `clipnpaste-cli settings` opens the settings window
- README screenshots and demo seed/capture scripts under `scripts/` and `docs/screenshots/`

### Note

Also includes 0.2.2–0.2.3 work shipped in this release train: live history sync, image-first capture, promote-on-select for Ctrl+V, unit tests, and documentation.

## [0.2.3] - 2026-07-10

### Added

- Rust unit tests for history DB, previews, types, and settings (`npm test` / `cargo test`)

### Fixed

- Selecting an item from Super+V history now **promotes** it to the top and sets the system clipboard, so **Ctrl+V** pastes that item again (Windows 11-style)
- Snip editor **Copy** updates both the system clipboard and clipboard history

### Changed

- Documented Super+V vs Ctrl+V: ClipnPaste never intercepts Ctrl+V; history selection only updates the OS clipboard first

## [0.2.2] - 2026-07-10

### Fixed

- Clipboard history now updates live while the panel is open (`history-changed` events)
- Super+V always reloads history when reusing the existing panel window
- Image copies are captured even when the clipboard also has text (image preferred)
- Re-copying the same content bumps it to the top instead of silently dropping it
- App clipboard writes (paste/snip) coordinate with the monitor hash gate to avoid thrashing
- History list no longer loads full item content blobs (summaries + image thumbnails)

### Changed

- Image history previews use downscaled thumbnails (full image still used for paste)

## [0.2.1] - 2026-06-30

### Added

- Settings window (tray menu and clipboard panel gear icon)
- Toggles to show or hide Emoji and GIF tabs (persisted in `settings.json`)
- **Keyboard shortcuts…** link opens Cinnamon Keyboard → Shortcuts (Custom Shortcuts)

### Changed

- `Super+;` does nothing when the Emoji tab is disabled
- Clipboard tab bar hides when only History is enabled
- Selecting history items or emoji inserts into the previously focused app (not clipboard-only)

### Fixed

- Emoji and clipboard history now paste into text fields across apps (`xdotool` type / Ctrl+V)
- Focus target captured in `clipnpaste-cli` when the hotkey fires (before the panel steals focus)
- Settings window close button and Escape key (missing Tauri window capability)

## [0.2.0] - 2026-06-30

### Added

- Tabbed clipboard panel: **History**, **Emoji**, and **GIF** (stub)
- `Super+;` opens the panel on the Emoji tab (Cinnamon custom shortcut + X11 fallback)
- Offline emoji picker with search and category filters (Microsoft Fluent UI Emoji visuals, Unicode paste)
- `clipnpaste-cli emoji` IPC command for the emoji hotkey
- `copy_text_to_clipboard` for emoji selection

### Planned

- GIF search via Klipy API (app-embedded key, no user configuration) in a future release

## [0.1.0] - 2026-06-30

First public release for Linux Mint / Cinnamon (X11).

### Added

- Clipboard history panel with text and image previews (`Super+V`)
- Pin, delete, and clear-unpinned clipboard items
- Snipping toolbar with fullscreen, window, and region capture (`Super+Shift+S`)
- Snip toast preview and annotation editor entry point
- System tray icon with quick actions
- Cinnamon custom shortcut registration (Mint Menu can keep Super)
- Local-only UI and data (embedded assets, strict CSP, no external hosting)
- Debian package (`.deb`) for amd64
- Local install script (`scripts/install-local.sh`) and system install script (`scripts/install-system.sh`)

### Changed

- Clipboard panel opens in the bottom-right corner by default
- Clipboard panel is draggable from its header
- Snip toolbar is compact, transparent, and draggable

### Fixed

- Production builds embed the frontend correctly (no `localhost:1420` white screen)
- `Super+V` works with Mint Menu still bound to Super (Cinnamon keybindings + menu dismiss)
- Normal `s` key typing no longer blocked while the app is running
- Cinnamon Settings shows ClipnPaste under Custom Shortcuts

[0.2.11]: https://github.com/LinkofHyrule89/ClipnPaste/releases/tag/v0.2.11
[0.2.10]: https://github.com/LinkofHyrule89/ClipnPaste/releases/tag/v0.2.10
[0.2.9]: https://github.com/LinkofHyrule89/ClipnPaste/releases/tag/v0.2.9
[0.2.8]: https://github.com/LinkofHyrule89/ClipnPaste/releases/tag/v0.2.8
[0.2.7]: https://github.com/LinkofHyrule89/ClipnPaste/releases/tag/v0.2.7
[0.2.6]: https://github.com/LinkofHyrule89/ClipnPaste/releases/tag/v0.2.6
[0.2.5]: https://github.com/LinkofHyrule89/ClipnPaste/releases/tag/v0.2.5
[0.2.4]: https://github.com/LinkofHyrule89/ClipnPaste/releases/tag/v0.2.4
[0.2.3]: https://github.com/LinkofHyrule89/ClipnPaste/releases/tag/v0.2.3
[0.2.2]: https://github.com/LinkofHyrule89/ClipnPaste/releases/tag/v0.2.2
[0.2.1]: https://github.com/LinkofHyrule89/ClipnPaste/releases/tag/v0.2.1
[0.2.0]: https://github.com/LinkofHyrule89/ClipnPaste/releases/tag/v0.2.0
[0.1.0]: https://github.com/LinkofHyrule89/ClipnPaste/releases/tag/v0.1.0