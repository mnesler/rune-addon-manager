# WoW Forever Addon Manager, in Rune

The [Electron addon manager](../wow-addon-manager) rewritten as a native Rust app on
[Rune](https://github.com/anomalyco/rune), a GPU-rendered UI framework with its own renderer, text,
layout and springs. Same features, one small native binary, no browser engine.

![screenshot](docs/screenshot.png)

## Features

Everything the Electron version does:

- **Auto-discovery** of every addon in `_forever_\Interface\AddOns` from its `.toc`, with plugin
  folders grouped under their parent (`DBM-GUI` under `DBM-Core`), and one-click linking for addons
  that advertise a GitHub page.
- **Link from GitHub** by `owner/repo` or any GitHub URL (including `/tree/<tag>`).
- **Check, Update and Update All**, plus optional background auto-update on a schedule.
- **Per-addon update source**: Auto, Releases, Tags or Latest code.
- **Real-world repos**: `.pkgmeta` (`package-as`, `move-folders`), release zips built for other clients
  skipped (and the `.toc` checked when a name is ambiguous), fall back to source.
- **Safe installs**: staged and swapped in; `WTF` and saved variables are never touched. Uninstall asks
  first. Unlink leaves files in place.
- **Your existing links carry over.** It reads and writes the same database,
  `%APPDATA%\wow-addon-manager\addons.db`, with the same settings keys.

## Download

Windows builds are on the [Releases page](https://github.com/mnesler/rune-addon-manager/releases). Unzip
and run `rune-addon-manager.exe`. The build is not code-signed, so Windows may warn you the first time.

## Build from source

```powershell
winget install Rustlang.Rustup
winget install Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
cargo run --release
```

`rust-toolchain` is whatever Rune pins (1.99.1 at the time of writing); rustup fetches it for you the
first time Rune asks. Rune is pinned by commit in `Cargo.toml`: it is pre-release, so bump the `rev`
deliberately.

## Where Rune shows

| Rune feature | Where |
| --- | --- |
| `rune-kit` app shell: `SplitView`, resizable and collapsible `Sidebar` (⇧⌘B / Ctrl+Shift+B), `Toolbar` | `src/ui/mod.rs` |
| Themes from three seed colours (`Kit::from_palette`), light and dark, crossfaded on the calm spring | `src/theme.rs` |
| Cinzel and Inter embedded as app fonts | `src/theme.rs` |
| Radial and linear gradients, shadows, rims: the crest, the gold glow behind rows with an update | `src/ui/parts.rs`, `src/ui/card.rs` |
| `virtual_rows` on a growth stack: only visible rows are built, rows spring in and out | `src/ui/pages.rs` |
| Rolling button labels (`Button::rolling`) for "Checking 3/9" and "Updating 1/2" | `src/ui/mod.rs` |
| Springing `Progress`, indeterminate `Progress` and `Spinner` on busy rows | `src/ui/card.rs`, `pages.rs` |
| Menus with checked items, a submenu, a danger item, anchored to their trigger; `Dialog`; `Toast`s | `src/ui/mod.rs` |
| `Select`, `SegmentedControl`, `Switch`, secure `TextInput` | `src/ui/pages.rs` |
| Native folder picker (`tx.open_folder`) that never blocks the window | `src/ui/pages.rs` |
| `AppHandle::update` landing work from threads, `on_ready` for slow start-up, `poll` that only reports real changes (an idle window draws nothing) | `src/app.rs`, `src/main.rs` |
| Animation speed and Reduce motion, live (`cx.time_scale`, `cx.reduced_motion`) | Settings |

## Check the UI without a window

Rune renders headlessly, so the UI can be checked from the command line. `--scene` picks a state
(`demo`, `demo-updates`, `demo-link`, `demo-settings`, or `real`, which reads your actual folder):

```powershell
cargo build
target\debug\rune-addon-manager --snap out.png --scene demo --theme dark --size 1120x740
target\debug\rune-addon-manager --snap out.png --scene demo --script script.json --at 1.8
target\debug\rune-addon-manager --tree tree.json --scene demo
```

`script.json` drives input, for example `{"events": [{"t": 0.2, "type": "tap", "key": "more-Details-trigger"}]}`.

## Tests

```powershell
cargo test                       # 20 offline tests: toc, grouping, install, pkgmeta, storage, status
cargo test -- --ignored          # 3 more that talk to the real GitHub
```

## Make a release

Set `version` in `Cargo.toml`, merge, then push a matching tag such as `v0.1.0`. GitHub Actions tests and
builds it, then creates a **draft** release for you to check and publish.

## Layout

| Path | What |
| --- | --- |
| `src/wow.rs`, `src/github.rs`, `src/install.rs`, `src/store.rs`, `src/service.rs` | The backend: a port of the Electron app's `main/` folder. Blocking, no UI. |
| `src/app.rs` | App state, and the glue that runs backend work on threads and lands results back with `AppHandle::update`. |
| `src/ui/` | The views: `mod.rs` (shell, sidebar, toolbar, overlays), `pages.rs`, `card.rs`, `parts.rs`. |
| `src/theme.rs`, `src/icons.rs`, `src/wowicons.rs` | Colours and fonts, the app's own SVG icons, and which WoW game icon an addon gets. |

Not affiliated with or endorsed by Blizzard Entertainment. World of Warcraft is a trademark of
Blizzard Entertainment, Inc.
