use std::path::PathBuf;
use std::time::Instant;
use vapour::*;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn usage() {
    println!("Vapour {VERSION} \u{2014} Steam itself, reimplemented in Rust. Lighter than Steam, obviously.");
    println!("Clean-room client: no Valve code/assets, no DRM bypass, your credentials never touch Vapour.\n");
    println!("USAGE:");
    println!("  vapour list [--json]              installed games across all Steam libraries");
    println!("  vapour search <query>             search installed games (ranked)");
    println!("  vapour info <appid|name>          details, download, Proton, verify status");
    println!("  vapour verify [game] [--json]     manifest-vs-disk check: OK/BROKEN/UNKNOWN");
    println!("  vapour launch <appid|name> [--dry-run]");
    println!("  vapour install <appid>            install/update via official steam:// protocol");
    println!("  vapour downloads                  download/update queue + steamcmd detection");
    println!("  vapour proton                     installed Proton versions + prefixes");
    println!("  vapour launch-options <game> [opts...]  Vapour-side launch options");
    println!("  vapour store <query>              public Steam store search (no key needed)");
    println!("  vapour store-info <appid>         public store details for one app");
    println!("  vapour wishlist add|list|remove|check [appid]  local wishlist + price watch");
    println!("  vapour owned                      owned library + playtime (API key)");
    println!("  vapour recent                     recently played + playtime (API key)");
    println!("  vapour achievements <appid>       achievement progress (API key)");
    println!("  vapour friends                    friends + presence (API key)");
    println!("  vapour doctor                     roots, libraries, Proton, verify, timings");
    println!("  vapour ui [out.html] [--deck]     export local library app page");
    println!("  vapour serve [--deck] [--port N]  serve library app on localhost");
    println!("  vapour --version | --help");
    println!("");
    println!("ENV: VAPOUR_STEAM_ROOTS=/path1:/path2  STEAM_API_KEY  STEAM_ID64");
}

fn games() -> Vec<InstalledGame> {
    let roots = default_steam_roots();
    scan_installed(&discover_libraries(&roots))
}
fn print_game(g: &InstalledGame) {
    let dl = g.download_percent().map(|p| format!("  downloading {p:.0}%")).unwrap_or_default();
    println!(
        "{:>8}  {:<42} {:>9}  {:<12} {}{}",
        g.appid,
        truncate(&g.name, 42),
        human_size(g.size_on_disk),
        g.platform_label(),
        g.state_label(),
        dl
    );
}
fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { s.chars().take(n - 1).collect::<String>() + "…" }
}
fn find<'a>(games: &'a [InstalledGame], q: &str) -> Option<&'a InstalledGame> {
    search_local(games, q).into_iter().next()
}
fn api_key_id() -> Result<(String, String), String> {
    let key = std::env::var("STEAM_API_KEY").map_err(|_| {
        "set STEAM_API_KEY (free at steamcommunity.com/dev/apikey) and STEAM_ID64".to_string()
    })?;
    let id = std::env::var("STEAM_ID64").map_err(|_| "set STEAM_ID64 (your 17-digit SteamID64)".to_string())?;
    Ok((key, id))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("list");
    let rest: Vec<&str> = args.iter().skip(1).map(|s| s.as_str()).collect();
    let code = run(cmd, &rest);
    std::process::exit(code);
}

fn run(cmd: &str, rest: &[&str]) -> i32 {
    match cmd {
        "--help" | "-h" | "help" => { usage(); 0 }
        "--version" | "-V" | "version" => { println!("vapour {VERSION}"); 0 }
        "list" => {
            let t = Instant::now();
            let games = games();
            if rest.contains(&"--json") {
                let items: Vec<String> = games.iter().map(|g| format!(
                    "{{\"appid\":{},\"name\":\"{}\",\"size\":{},\"state\":\"{}\",\"platform\":\"{}\"}}",
                    g.appid, json_escape(&g.name), g.size_on_disk, g.state_label(), g.platform_label()
                )).collect();
                println!("[{}]", items.join(","));
            } else if games.is_empty() {
                println!("No installed Steam games found. Run `vapour doctor` to see searched roots,");
                println!("or set VAPOUR_STEAM_ROOTS=/path/to/Steam");
            } else {
                for g in &games { print_game(g); }
                let total: u64 = games.iter().map(|g| g.size_on_disk).sum();
                println!("\n{} games, {} on disk, scanned in {:?}", games.len(), human_size(total), t.elapsed());
            }
            0
        }
        "search" => {
            let q = rest.join(" ");
            if q.is_empty() { eprintln!("usage: vapour search <query>"); return 2; }
            let games = games();
            let hits = search_local(&games, &q);
            if hits.is_empty() { println!("No installed match for '{q}'. Try: vapour store {q}"); 1 }
            else { for g in hits { print_game(g); } 0 }
        }
        "info" => {
            let q = rest.join(" ");
            let games = games();
            match find(&games, &q) {
                None => { eprintln!("not installed: {q}"); 1 }
                Some(g) => {
                    println!("{} ({})", g.name, g.appid);
                    println!("  state:      {} (flags {})", g.state_label(), g.state_flags);
                    println!("  platform:   {}", g.platform_label());
                    println!("  size:       {}", human_size(g.size_on_disk));
                    println!("  build:      {}", g.build_id);
                    println!("  library:    {}", g.library_path.display());
                    println!("  installdir: {}", g.install_dir);
                    if let Some(p) = g.download_percent() {
                        println!("  download:   {p:.1}% ({} / {})", human_size(g.bytes_downloaded), human_size(g.bytes_to_download));
                    }
                    let r = verify_game(g);
                    println!("  verify:     {} ({} files, {})", r.status.label(), r.file_count,
                        r.actual_size.map(human_size).unwrap_or_else(|| "missing".into()));
                    for reason in r.reasons.iter().chain(r.unknowns.iter()) { println!("              {reason}"); }
                    println!("  launch:     {}", g.launch_url());
                    println!("  store:      https://store.steampowered.com/app/{}/", g.appid);
                    0
                }
            }
        }
        "launch" => {
            let dry = rest.contains(&"--dry-run");
            let q: Vec<&str> = rest.iter().cloned().filter(|a| *a != "--dry-run").collect();
            let games = games();
            let appid = q.join(" ").parse::<u64>().ok()
                .or_else(|| find(&games, &q.join(" ")).map(|g| g.appid));
            match appid {
                None => { eprintln!("not installed: {}", q.join(" ")); 1 }
                Some(id) => {
                    let url = format!("steam://rungameid/{id}");
                    if dry { println!("would launch {url}"); return 0; }
                    println!("Launching {url} …");
                    let (prog, argv): (&str, Vec<String>) = if cfg!(target_os = "windows") {
                        ("cmd", vec!["/C".into(), "start".into(), url])
                    } else if cfg!(target_os = "macos") {
                        ("open", vec![url])
                    } else {
                        ("xdg-open", vec![url])
                    };
                    match std::process::Command::new(prog).args(&argv).spawn() {
                        Ok(_) => 0,
                        Err(e) => { eprintln!("launch failed ({e}); is Steam installed?"); 1 }
                    }
                }
            }
        }
        "store" => {
            let q = rest.join(" ");
            if q.is_empty() { eprintln!("usage: vapour store <query>"); return 2; }
            let url = format!("https://store.steampowered.com/api/storesearch/?term={}&cc=US&l=en", url_encode(&q));
            match http_get(&url) {
                Err(e) => { eprintln!("{e}"); 1 }
                Ok(json) => {
                    let hits = extract_id_name_pairs(&json, "id");
                    if hits.is_empty() { println!("No store results for '{q}'"); 1 }
                    else {
                        for (id, name) in hits {
                            println!("{:>8}  {:<42} https://store.steampowered.com/app/{id}/", id, truncate(&name, 42));
                        }
                        0
                    }
                }
            }
        }
        "store-info" => {
            let Some(id) = rest.first() else { eprintln!("usage: vapour store-info <appid>"); return 2; };
            let url = format!("https://store.steampowered.com/api/appdetails?appids={id}&cc=US&l=en");
            match http_get(&url) {
                Err(e) => { eprintln!("{e}"); 1 }
                Ok(json) => {
                    for (k, label) in [("name", "name"), ("short_description", "about"), ("developers", "developers")] {
                        if let Some(p) = json.find(&format!("\"{k}\":")) {
                            let seg = &json[p..(p + 300).min(json.len())];
                            if let Some(s) = seg.find('"').and_then(|a| seg[a + 1..].find('"').map(|b| &seg[a + 1..a + 1 + b])) {
                                println!("{label}: {s}");
                            }
                        }
                    }
                    println!("store: https://store.steampowered.com/app/{id}/");
                    0
                }
            }
        }
        "verify" => {
            let json = rest.contains(&"--json");
            let q: Vec<&str> = rest.iter().cloned().filter(|a| *a != "--json").collect();
            let t = Instant::now();
            let games = games();
            let selected: Vec<&InstalledGame> = if q.is_empty() {
                games.iter().collect()
            } else {
                match find(&games, &q.join(" ")) {
                    Some(g) => vec![g],
                    None => { eprintln!("not installed: {}", q.join(" ")); return 1; }
                }
            };
            if selected.is_empty() { println!("No installed Steam games found. Run `vapour doctor`."); return 0; }
            let reports: Vec<VerifyReport> = selected.iter().map(|g| verify_game(g)).collect();
            if json {
                let items: Vec<String> = reports.iter().map(verify_report_json).collect();
                println!("[{}]", items.join(","));
            } else {
                for r in &reports {
                    println!("{:<7} {:>8}  {:<42} {} files, {} (manifest {})",
                        r.status.label(), r.appid, truncate(&r.name, 42), r.file_count,
                        r.actual_size.map(human_size).unwrap_or_else(|| "missing".into()),
                        human_size(r.expected_size));
                    for reason in &r.reasons { println!("          BROKEN: {reason}"); }
                    for u in &r.unknowns { println!("          UNKNOWN: {u}"); }
                    for w in &r.warnings { println!("          note: {w}"); }
                }
                let (ok, broken, unknown) = (
                    reports.iter().filter(|r| r.status == VerifyStatus::Ok).count(),
                    reports.iter().filter(|r| r.status == VerifyStatus::Broken).count(),
                    reports.iter().filter(|r| r.status == VerifyStatus::Unknown).count(),
                );
                println!("\n{} OK, {} BROKEN, {} UNKNOWN — verified in {:?} (manifest-vs-disk, not Steam content-hash verification)",
                    ok, broken, unknown, t.elapsed());
            }
            if reports.iter().any(|r| r.status == VerifyStatus::Broken) { 1 }
            else if reports.iter().any(|r| r.status == VerifyStatus::Unknown) { 3 }
            else { 0 }
        }
        "owned" | "recent" => {
            let (key, id) = match api_key_id() { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 2; } };
            let url = if cmd == "owned" {
                format!("https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/?key={key}&steamid={id}&include_appinfo=1&include_played_free_games=1")
            } else {
                format!("https://api.steampowered.com/IPlayerService/GetRecentlyPlayedGames/v1/?key={key}&steamid={id}&count=20")
            };
            match http_get(&url) {
                Err(e) => { eprintln!("{e} (private profile?)"); 1 }
                Ok(json) => {
                    let mut hits = extract_owned_games(&json);
                    if cmd == "owned" { hits.sort_by_key(|g| std::cmp::Reverse(g.playtime_forever_min)); }
                    println!("{} {} games", hits.len(), if cmd == "owned" { "owned" } else { "recently played" });
                    for g in hits {
                        println!("{:>8}  {:<42} {:>7.1} h total{}", g.appid, truncate(&g.name, 42),
                            g.playtime_forever_min as f64 / 60.0,
                            if g.playtime_2weeks_min > 0 { format!("  ({:.1} h last 2 weeks)", g.playtime_2weeks_min as f64 / 60.0) } else { String::new() });
                    }
                    0
                }
            }
        }
        "achievements" => {
            let Some(appid) = rest.first() else { eprintln!("usage: vapour achievements <appid>"); return 2; };
            let (key, id) = match api_key_id() { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 2; } };
            let url = format!("https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/v1/?key={key}&steamid={id}&appid={appid}");
            match http_get(&url) {
                Err(e) => { eprintln!("{e} (private profile, or game has no achievements?)"); 1 }
                Ok(json) => {
                    let s = extract_achievements(&json);
                    if s.total == 0 { println!("No achievements reported for app {appid}"); 1 }
                    else {
                        println!("{}/{} achievements unlocked ({:.0}%)", s.unlocked, s.total,
                            s.unlocked as f64 / s.total as f64 * 100.0);
                        for n in &s.unlocked_names { println!("  unlocked: {n}"); }
                        0
                    }
                }
            }
        }
        "friends" => {
            let (key, id) = match api_key_id() { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 2; } };
            let url = format!("https://api.steampowered.com/ISteamUser/GetFriendList/v1/?key={key}&steamid={id}&relationship=friend");
            match http_get(&url) {
                Err(e) => { eprintln!("{e} (private profile?)"); 1 }
                Ok(json) => {
                    let ids: Vec<&str> = json.split("\"steamid\":\"").skip(1)
                        .filter_map(|s| s.split('"').next()).collect();
                    println!("{} friends", ids.len());
                    // Presence via GetPlayerSummaries (100 ids per call).
                    let mut shown = false;
                    for chunk in ids.chunks(100) {
                        let url = format!("https://api.steampowered.com/ISteamUser/GetPlayerSummaries/v2/?key={key}&steamids={}", chunk.join(","));
                        if let Ok(sum) = http_get(&url) {
                            for p in extract_player_summaries(&sum) {
                                shown = true;
                                println!("  {:<28} {:<16} {}", truncate(&p.persona_name, 28), p.state_label(),
                                    if p.game_name.is_empty() { String::new() } else { format!("playing {}", p.game_name) });
                            }
                        }
                    }
                    if !shown { for f in ids { println!("  https://steamcommunity.com/profiles/{f}"); } }
                    0
                }
            }
        }
        "wishlist" => {
            let path = wishlist_path();
            let mut entries = parse_wishlist(&std::fs::read_to_string(&path).unwrap_or_default());
            let save = |entries: &[WishlistEntry]| -> Result<(), String> {
                if let Some(parent) = path.parent() { std::fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
                std::fs::write(&path, format_wishlist(entries)).map_err(|e| e.to_string())
            };
            match rest.first().copied().unwrap_or("list") {
                "add" => {
                    let Some(appid) = rest.get(1).and_then(|s| s.parse::<u64>().ok()) else {
                        eprintln!("usage: vapour wishlist add <appid> [name]"); return 2; };
                    if entries.iter().any(|e| e.appid == appid) { println!("already on wishlist: {appid}"); return 0; }
                    entries.push(WishlistEntry { appid, name: rest[2..].join(" "), last_price_cents: None, currency: String::new() });
                    match save(&entries) { Ok(_) => { println!("added {appid} ({})", path.display()); 0 } Err(e) => { eprintln!("{e}"); 1 } }
                }
                "remove" => {
                    let Some(appid) = rest.get(1).and_then(|s| s.parse::<u64>().ok()) else {
                        eprintln!("usage: vapour wishlist remove <appid>"); return 2; };
                    entries.retain(|e| e.appid != appid);
                    match save(&entries) { Ok(_) => { println!("removed {appid}"); 0 } Err(e) => { eprintln!("{e}"); 1 } }
                }
                "check" => {
                    if entries.is_empty() { println!("Wishlist empty. Add: vapour wishlist add <appid>"); return 0; }
                    let mut drops = 0;
                    for e in entries.iter_mut() {
                        let url = format!("https://store.steampowered.com/api/appdetails?appids={}&cc=US&l=en&filters=price_overview,basic", e.appid);
                        match http_get(&url) {
                            Ok(json) => match extract_store_price(&json) {
                                Some(p) => {
                                    let drop = e.last_price_cents.map(|old| p.final_cents < old).unwrap_or(false);
                                    if drop { drops += 1; }
                                    println!("{:>8}  {:<36} {} {:.2}{} {}", e.appid, truncate(&e.name, 36),
                                        p.currency, p.final_cents as f64 / 100.0,
                                        if p.discount_percent > 0 { format!(" (-{}%)", p.discount_percent) } else { String::new() },
                                        if drop { "PRICE DROP" } else { "" });
                                    e.last_price_cents = Some(p.final_cents);
                                    e.currency = p.currency;
                                }
                                None => println!("{:>8}  {:<36} free / no price", e.appid, truncate(&e.name, 36)),
                            },
                            Err(err) => println!("{:>8}  check failed: {err}", e.appid),
                        }
                    }
                    let _ = save(&entries);
                    println!("{drops} price drop(s) since last check");
                    0
                }
                _ => {
                    if entries.is_empty() { println!("Wishlist empty ({}). Add: vapour wishlist add <appid>", path.display()); }
                    for e in &entries {
                        println!("{:>8}  {:<36} {}", e.appid, truncate(&e.name, 36),
                            e.last_price_cents.map(|c| format!("{} {:.2}", e.currency, c as f64 / 100.0)).unwrap_or_else(|| "price unchecked".into()));
                    }
                    0
                }
            }
        }
        "proton" => {
            let roots = default_steam_roots();
            let libs = discover_libraries(&roots);
            let versions = list_proton_versions(&roots, &libs);
            println!("Installed Proton versions: {}", versions.len());
            for v in &versions { println!("  {:<28} {} ({})", v.name, v.path.display(), v.source); }
            let games = scan_installed(&libs);
            let proton_games: Vec<_> = games.iter().filter(|g| g.proton_prefix).collect();
            println!("Games with Proton compatdata prefix: {}", proton_games.len());
            for g in proton_games { println!("  {:>8}  {}", g.appid, g.name); }
            0
        }
        "downloads" => {
            let games = games();
            let queue = download_queue(&games);
            match find_in_path("steamcmd") {
                Some(p) => println!("steamcmd: {} (detected, not bundled)", p.display()),
                None => println!("steamcmd: not found on PATH (optional; installs use steam:// protocol)"),
            }
            if queue.is_empty() { println!("Download queue empty: no game is downloading, paused, or staging."); }
            for d in &queue {
                println!("{:>8}  {:<42} {:<16} {}{}", d.appid, truncate(&d.name, 42), d.state_label,
                    d.percent.map(|p| format!("{p:.1}% ")).unwrap_or_default(),
                    if d.staging_bytes > 0 { format!("staging {}", human_size(d.staging_bytes)) } else { String::new() });
            }
            0
        }
        "install" => {
            let Some(appid) = rest.first().and_then(|s| s.parse::<u64>().ok()) else {
                eprintln!("usage: vapour install <appid>"); return 2; };
            let url = format!("steam://install/{appid}");
            println!("Requesting install via official protocol: {url}");
            println!("(Download/content delivery remains Valve's client; Vapour does not bypass it.)");
            let (prog, argv): (&str, Vec<String>) = if cfg!(target_os = "windows") {
                ("cmd", vec!["/C".into(), "start".into(), url])
            } else if cfg!(target_os = "macos") { ("open", vec![url]) } else { ("xdg-open", vec![url]) };
            match std::process::Command::new(prog).args(&argv).spawn() {
                Ok(_) => 0,
                Err(e) => { eprintln!("install request failed ({e}); is Steam installed?"); 1 }
            }
        }
        "launch-options" => {
            let Some(q) = rest.first() else { eprintln!("usage: vapour launch-options <game> [options...]"); return 2; };
            let games = games();
            let Some(g) = find(&games, q) else { eprintln!("not installed: {q}"); return 1; };
            let path = launch_options_path();
            let mut entries = parse_launch_options(&std::fs::read_to_string(&path).unwrap_or_default());
            if rest.len() > 1 {
                let opts = rest[1..].join(" ");
                entries.retain(|(id, _)| *id != g.appid);
                if !opts.trim().is_empty() { entries.push((g.appid, opts.clone())); }
                if let Some(parent) = path.parent() { let _ = std::fs::create_dir_all(parent); }
                match std::fs::write(&path, format_launch_options(&entries)) {
                    Ok(_) => { println!("{} ({}): {}", g.name, g.appid, opts);
                        println!("Stored in Vapour config ({}), Steam config untouched. Note: steam:// cannot carry options yet.", path.display()); 0 }
                    Err(e) => { eprintln!("{e}"); 1 }
                }
            } else {
                match entries.iter().find(|(id, _)| *id == g.appid) {
                    Some((_, opts)) => println!("{} ({}): {}", g.name, g.appid, opts),
                    None => println!("{} ({}): no launch options stored", g.name, g.appid),
                }
                0
            }
        }
        "doctor" => {
            let t = Instant::now();
            let roots = default_steam_roots();
            println!("Vapour {VERSION} doctor");
            println!("Steam roots found: {}", roots.len());
            for r in &roots { println!("  {}", r.display()); }
            let libs = discover_libraries(&roots);
            println!("Libraries: {}", libs.len());
            for l in &libs { println!("  {}", l.display()); }
            let games = scan_installed(&libs);
            let proton = games.iter().filter(|g| g.proton_prefix).count();
            let native = games.iter().filter(|g| g.platform_label() == "Linux native").count();
            println!("Installed games: {} ({} Proton, {} Linux native)", games.len(), proton, native);
            println!("Scan time: {:?}", t.elapsed());
            let reports = verify_library(&games);
            println!("Verify: {} OK, {} BROKEN, {} UNKNOWN",
                reports.iter().filter(|r| r.status == VerifyStatus::Ok).count(),
                reports.iter().filter(|r| r.status == VerifyStatus::Broken).count(),
                reports.iter().filter(|r| r.status == VerifyStatus::Unknown).count());
            println!("Proton versions: {}", list_proton_versions(&roots, &libs).len());
            println!("steamcmd: {}", find_in_path("steamcmd").map(|p| p.display().to_string()).unwrap_or_else(|| "not found (optional)".into()));
            println!("API key: {}", if std::env::var("STEAM_API_KEY").is_ok() { "set" } else { "not set (owned/friends disabled)" });
            0
        }
        "ui" => {
            let deck = rest.contains(&"--deck");
            let out = rest.iter().find(|a| !a.starts_with("--")).map(|s| s.to_string())
                .unwrap_or_else(|| "vapour-library.html".into());
            let games = games();
            let reports = verify_library(&games);
            let html = library_html(&games, &reports, deck);
            match std::fs::write(PathBuf::from(&out), html) {
                Ok(_) => { println!("wrote {out} ({} games{})", games.len(), if deck { ", deck mode" } else { "" }); 0 }
                Err(e) => { eprintln!("{e}"); 1 }
            }
        }
        "serve" => {
            use std::io::{Read, Write};
            let deck = rest.contains(&"--deck");
            let port: u16 = rest.windows(2).find(|w| w[0] == "--port")
                .and_then(|w| w[1].parse().ok()).unwrap_or(8787);
            let listener = match std::net::TcpListener::bind(("127.0.0.1", port)) {
                Ok(l) => l,
                Err(e) => { eprintln!("cannot bind 127.0.0.1:{port}: {e}"); return 1; }
            };
            println!("Vapour library app: http://127.0.0.1:{port}/{} (Ctrl-C to stop)",
                if deck { " [deck mode]" } else { "" });
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let games = games();
                let (ctype, body) = if req.starts_with("GET /api/games") {
                    let reports = verify_library(&games);
                    let items: Vec<String> = reports.iter().map(verify_report_json).collect();
                    ("application/json", format!("[{}]", items.join(",")))
                } else {
                    let reports = verify_library(&games);
                    ("text/html; charset=utf-8", library_html(&games, &reports, deck))
                };
                let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = stream.write_all(resp.as_bytes());
            }
            0
        }
        other => { eprintln!("unknown command '{other}'\n"); usage(); 2 }
    }
}
