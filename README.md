# Vapour

> **Buy Vapour on Payhip — US$14.99, instant download:** https://payhip.com/b/lu3YH?utm_source=github&utm_medium=readme&utm_campaign=vapour

**Steam itself, reimplemented in Rust. Lighter than Steam, obviously.**

Vapour is a clean-room, native Rust Steam client core: your installed library,
store search, owned games, friends, download status and Proton detection —
in a single **~570 KB** binary with **zero dependencies** (pure `std`).
No Electron. No Chromium. No web view pretending to be an app.

> Vapour is not affiliated with Valve. Steam is a trademark of Valve
> Corporation; the name is used nominatively for compatibility only.
> No Valve code or assets. No DRM bypass. Your Steam password never
> touches Vapour — account features use your own free Steam Web API key.

## What works in v0.2.0

- **Library detection** — finds Steam roots (Linux, Flatpak, Windows) and every
  library folder in `libraryfolders.vdf`, parses all `appmanifest_*.acf`
- **List / search / info** — ranked local search, size, build, state flags,
  download progress %, Linux-native vs Windows vs **Proton** (compatdata)
- **Launch** — installed games via the official `steam://rungameid/` protocol
- **Store** — public store search + app details, no API key needed
- **Owned / friends** — via your own `STEAM_API_KEY` + `STEAM_ID64`
  (free key: steamcommunity.com/dev/apikey)
- **Verify** — `vapour verify` classifies every install **OK / BROKEN /
  UNKNOWN** from manifest-vs-disk evidence (missing/empty dir, partial size,
  incomplete download, leftover staging, Windows exe without Proton prefix),
  with specific reasons and JSON mode. Read-only; not Steam's content-hash
  verification, and it says so
- **Library app** — `vapour ui` exports / `vapour serve` serves on localhost a
  searchable, filterable (native/Proton/broken) library page with verify
  badges and launch buttons; `--deck` for fullscreen Deck mode. No Electron
- **Account** — owned + playtime, recently played, achievements, friends
  presence via your own `STEAM_API_KEY` + `STEAM_ID64`
- **Wishlist / price watch** — local wishlist, public store prices, drop alerts
- **Proton** — installed versions (official + GE-Proton), per-game prefixes,
  launch options in Vapour's own config (Steam config never edited)
- **Downloads** — queue from manifests/staging, steamcmd detection,
  `vapour install` via the official `steam://install/` protocol
- **Doctor** — roots, libraries, Proton, verify counts, timings
- **JSON mode** — `vapour list --json`, `vapour verify --json`, `/api/games`

```sh
vapour list
vapour search half-life
vapour info 570
vapour launch dota
vapour verify
vapour serve --deck
vapour wishlist check
vapour store "baldur's gate"
vapour doctor
STEAM_API_KEY=... STEAM_ID64=7656... vapour owned
```

## Numbers (measured, v0.2.0 release build)

| | Vapour | Typical Electron/Chromium client |
|---|---|---|
| Binary | **~570 KB** (v0.2.0) | 100 MB+ before your games |
| Dependencies | **0 crates** | a browser |
| Cold start | **~1 ms** | seconds |
| Library scan | **196 µs** (7-game fixture) | — |
| Full verify, 7 games | **379 µs** | minutes of hash checking |
| Tests | **24** | — |
| Idle RAM | process exits | hundreds of MB resident |

Honest scope: the aim is to replace the Steam **client layer**. v0.2.0 is a
bigger step, not a completed replacement. Downloads/content delivery, DRM,
account auth, chat network, overlay and anti-cheat remain Valve's — Vapour
integrates via the official `steam://` protocol, public store endpoints and
your own API key, and never bypasses any of it. See
[REPLACING-STEAM.md](REPLACING-STEAM.md) for done/next/Valve-only, honestly.

## Roadmap

See [REPLACING-STEAM.md](REPLACING-STEAM.md): native GUI + controller-first
Deck shell, per-game Proton selection, artwork/collections, workshop browsing,
cloud-save inspection — and what stays Valve-only, and why.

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
