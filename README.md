# Vapour

> **Buy Vapour on Payhip — US$14.99, instant download:** https://payhip.com/b/lu3YH?utm_source=github&utm_medium=readme&utm_campaign=vapour

**Steam itself, reimplemented in Rust. Lighter than Steam, obviously.**

Vapour is a clean-room, native Rust Steam client core: your installed library,
store search, owned games, friends, download status and Proton detection —
in a single **458 KB** binary with **zero dependencies** (pure `std`).
No Electron. No Chromium. No web view pretending to be an app.

> Vapour is not affiliated with Valve. Steam is a trademark of Valve
> Corporation; the name is used nominatively for compatibility only.
> No Valve code or assets. No DRM bypass. Your Steam password never
> touches Vapour — account features use your own free Steam Web API key.

## What works in v0.1.0

- **Library detection** — finds Steam roots (Linux, Flatpak, Windows) and every
  library folder in `libraryfolders.vdf`, parses all `appmanifest_*.acf`
- **List / search / info** — ranked local search, size, build, state flags,
  download progress %, Linux-native vs Windows vs **Proton** (compatdata)
- **Launch** — installed games via the official `steam://rungameid/` protocol
- **Store** — public store search + app details, no API key needed
- **Owned / friends** — via your own `STEAM_API_KEY` + `STEAM_ID64`
  (free key: steamcommunity.com/dev/apikey)
- **Doctor** — roots, libraries, Proton/native counts, scan timing
- **UI seed** — `vapour ui` exports a local library page; click to launch
- **JSON mode** — `vapour list --json` for scripting / TUI front-ends

```sh
vapour list
vapour search half-life
vapour info 570
vapour launch dota
vapour store "baldur's gate"
vapour doctor
STEAM_API_KEY=... STEAM_ID64=7656... vapour owned
```

## Numbers (measured, v0.1.0 release build)

| | Vapour | Typical Electron/Chromium client |
|---|---|---|
| Binary | **458 KB** | 100 MB+ before your games |
| Dependencies | **0 crates** | a browser |
| Cold start | **~1 ms** | seconds |
| Library scan | **82 µs** (1-game fixture) | — |
| Idle RAM | process exits | hundreds of MB resident |

Honest scope: v0.1.0 is the fast core + CLI. Downloads still go through the
official client (Steam's content protocol/DRM is Valve's, and Vapour does not
bypass it), chat/overlay/achievements are roadmap. The point is proven:
the client layer does not need a browser.

## Roadmap

- Native GUI on the same core (no web view)
- Achievements / playtime / recently played via Web API
- Proton version management, per-game launch options
- Friends presence, wishlist, price watch
- Deck mode

## Build

```sh
cargo build --release   # Rust 1.70+, no dependencies to fetch
cargo test --release    # ACF/VDF parser, search, store JSON fixtures
```

Store/API calls use system `curl` for TLS (std has none); everything local
works without it.

## Licence

Source-Available Licence 1.0 — individual use/modification/redistribution
allowed; Linux distributions may not package/redistribute without prior
written permission. See [LICENSE](LICENSE).

By [SimoesCTT](https://github.com/SimoesCTT).
