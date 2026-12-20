# Replacing Steam — the honest roadmap

**Aim:** replace the Steam *client layer* — the bloated Electron-class app you
stare at — with a native Rust client measured in kilobytes. Vapour is not a
completed Steam replacement yet, and this file says exactly where the line is.

## Done (v0.2.0)
- Library detection across roots/libraries, appmanifest parsing
- List/search/info/launch (`steam://rungameid/`), install requests
  (`steam://install/`)
- **Install verification** OK/BROKEN/UNKNOWN, manifest-vs-disk, with reasons
- Library app UI: exported page + localhost server, search, native/Proton/
  broken filters, verify badges, Deck mode. No Electron, no web framework
- Store search/details, wishlist + price-drop watch (public endpoints)
- Owned/recent/playtime, achievements, friends presence (your own API key)
- Proton discovery (official + GE-Proton), per-game prefixes, launch options
  in Vapour's own config
- Download queue surface, steamcmd detection
- JSON modes for scripting/TUI front-ends

## Next (client layer, all lawful clean-room)
- Native GUI on the same core (no web view), controller-first Deck shell
- Per-game Proton version selection + launch-options application via a native
  launcher path (steam:// cannot carry options today)
- Screenshots/artwork cache, collections/categories, family/library sharing views
- Workshop browsing via public endpoints; mod install where files are public
- Cloud-save *inspection* (local userdata), backup/restore of saves
- Price history, wishlist import from public profile, sale alerts
- Friends chat *presence* polish; notifications from local state changes

## Valve-only, by law or by physics — and the honest path for each
| Piece | Why it stays Valve's | Vapour's path |
|---|---|---|
| Game content delivery / depot protocol | Proprietary, authenticated, DRM-adjacent | Official `steam://install/`, steamcmd if user installed it; never bypass |
| DRM / licence enforcement | Circumvention is unlawful | None. Vapour never touches it |
| Account auth / passwords | Credentials must never touch Vapour | User's own Web API key; official client for sign-in |
| Chat network / overlay / invites | Valve's servers and protocol | Presence via public API; chat stays in official client |
| Anti-cheat (VAC/EAC/BattlEye) | Kernel/service components, publisher-controlled | Detect and report; never emulate or bypass |
| Content-hash file verification | Needs depot manifests/hashes | Manifest-vs-disk verify (v0.2.0) proves existence/completeness, not hashes |
| Purchases / payments | Valve's storefront and payment rails | Link out to store pages; wishlist/price watch locally |
| Steam Deck OS / Gamescope session | Valve's OS image | Deck-mode UI that runs on it |

The client layer does not need a browser, a 100 MB runtime, or hundreds of MB
resident to show you your own games. That part we are replacing. The network
behind it is Valve's, and pretending otherwise would be a lie.
