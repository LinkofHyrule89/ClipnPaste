# ClipnPaste

**Windows 11-style clipboard history** for Linux Mint Cinnamon, as a native GTK app. It runs on Wayland and on X11.

**Current version: 0.2.12** · [Changelog](CHANGELOG.md)

The panel is drawn with GTK 3. There is no webview. The previous webview app is on the [`webview`](https://github.com/LinkofHyrule89/ClipnPaste/tree/webview) branch.

## Features

- **Live clipboard history** — text and images appear in the Super+V list as you copy
- **Paste into the app you were using** — click a history item or an emoji. ClipnPaste puts it on the clipboard and sends Ctrl+V
- **Wayland and X11** — on Wayland, Ctrl+V is sent with `ydotool`. On X11 it is sent with `xdotool`
- **Pin**, delete, and clear unpinned items
- **Image thumbnails** in history; the full image is what gets pasted
- **Emoji picker** (`Super+;`) — offline search; choosing one pastes that character
- **Settings** — show or hide the Emoji and GIF tabs; open system keyboard shortcuts
- **Screenshots** (`Super+Shift+S`) — opens Mint’s screenshot tool. Copies made with Ctrl+Print show up in history
- Tray icon, no taskbar button, and the panel hides when you click away
- Local-only data (no network required at runtime)

## Screenshots

<p>
<img src="docs/screenshots/01-history.png" alt="Clipboard history" width="180" />
<img src="docs/screenshots/03-emoji.png" alt="Emoji picker" width="180" />
<img src="docs/screenshots/04-settings.png" alt="Settings" width="180" />
<img src="docs/screenshots/05-snip-toolbar.png" alt="Snip toolbar" width="180" />
</p>

## Hotkeys

| Shortcut | Action |
|----------|--------|
| `Super+V` | Open clipboard history |
| `Super+;` | Open emoji picker |
| `Super+Shift+S` | Open Mint’s screenshot tool |
| `Ctrl+V` | Normal paste. ClipnPaste also sends this when you click an item |

**How paste works:** copying in any app fills history. Choosing an item in Super+V writes it to the clipboard, moves it to the top of history, hides the panel, and sends Ctrl+V to the app you were using.

On Wayland that keystroke needs `ydotool` and its user service (`ydotoold`), which talks to `/dev/uinput`. Your user needs access to that device (the `input` group). On X11, `xdotool` is used instead. Cinnamon on Wayland does not offer the virtual-keyboard protocol, so `wtype` cannot deliver the paste.

On Cinnamon, Super shortcuts are registered under **System Settings → Keyboard → Shortcuts → Custom Shortcuts** so Mint Menu can keep Super.

## Install with apt (GitHub Pages repo)

Free community repo (not official Debian/Mint). **amd64** only. The package name is `clipn-paste`.

```bash
curl -fsSL https://linkofhyrule89.github.io/ClipnPaste/install.sh | sudo bash
```

Or manually:

```bash
echo 'deb [arch=amd64 trusted=yes] https://linkofhyrule89.github.io/ClipnPaste stable main' \
  | sudo tee /etc/apt/sources.list.d/clipnpaste.list
sudo apt update
sudo apt install clipn-paste
clipnpaste &
```

After new GitHub releases, `sudo apt update && sudo apt upgrade` picks up updates when the apt site is refreshed (automatic on each release via Actions).

## Install from GitHub release (.deb)

Download the latest `ClipnPaste_*_amd64.deb` from [Releases](https://github.com/LinkofHyrule89/ClipnPaste/releases):

```bash
sudo apt install ./ClipnPaste_*_amd64.deb
clipnpaste &
```

Or log out and back in so autostart picks up the app.

## Uninstall

Stop the app if it is running, then remove the package:

```bash
pkill -x clipnpaste 2>/dev/null || true
sudo apt remove clipn-paste
```

To also drop app data and the apt source (if you used the GitHub Pages repo):

```bash
sudo apt purge clipn-paste
sudo rm -f /etc/apt/sources.list.d/clipnpaste.list
sudo apt update
```

Optional: delete local history/settings (`~/.local/share/clipnpaste/`), a local build override (`~/.local/bin/clipnpaste`), and user autostart/desktop entries under `~/.local/share/applications/` and `~/.config/autostart/` if present.

## Requirements (build)

```bash
sudo apt install curl build-essential libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libssl-dev libx11-dev libxfixes-dev patchelf pkg-config \
  xdotool ydotool
```

The Rust crate still links the Tauri stack, so a full build also needs `libwebkit2gtk-4.1-dev`. Rust is required. Node is only needed for the old webview branch and the frontend tests.

Runtime on Wayland: GTK 3, `ydotool`, and `wtype` (installed, but Cinnamon does not use it for paste). Runtime on X11: GTK 3 and `xdotool`.

## Development

```bash
cd ClipnPaste/src-tauri
cargo build --release --bin clipnpaste
```

Unit tests (Rust + frontend; no display required):

```bash
npm test
# cargo: path/sanitize, IPC allowlist, snip region math, DB, clipboard policy, settings
# vitest: emoji skin groups, image data-URL helpers, settings defaults
```

Security notes (local threat model, IPC, Screenshots path rules): [SECURITY.md](SECURITY.md).

Local production install:

```bash
./scripts/build-release.sh
./scripts/install-local.sh
```

## Build Debian package

```bash
./scripts/build-deb.sh
```

Output: `src-tauri/target/release/bundle/deb/ClipnPaste_*_amd64.deb`

## Data location

All app data stays on disk locally (see [SECURITY.md](SECURITY.md) for permissions):

| Path | Purpose |
|------|---------|
| `~/.local/share/clipnpaste/history.db` | Clipboard history |
| `~/.local/share/clipnpaste/settings.json` | UI settings |
| `~/.local/share/clipnpaste/ipc.sock` | Hotkey / CLI IPC (owner-only) |

## CLI

With the app running:

```bash
clipnpaste-cli clipboard   # Super+V
clipnpaste-cli emoji       # Super+;
clipnpaste-cli snip        # Super+Shift+S
clipnpaste-cli settings    # Settings window
```

## License

See [LICENSE](LICENSE).
