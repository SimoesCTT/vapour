use std::path::PathBuf;
use std::time::Instant;
use vapour::*;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn usage() {
    println!(
        "Vapour {VERSION} — Steam itself, reimplemented in Rust. Lighter than Steam, obviously.\n\
Clean-room client: no Valve code/assets, no DRM bypass, your credentials never touch Vapour.\n\n\
USAGE:\n  vapour list [--json]              installed games across all Steam libraries\n\
  vapour search <query>             search installed games (ranked)\n\
  vapour info <appid|name>          game details, download + Proton status\n\
  vapour launch <appid|name> [--dry-run]\n\
  vapour store <query>              public Steam store search (no key needed)\n\
  vapour store-info <appid>         public store details for one app\n\
  vapour owned                      owned library (env STEAM_API_KEY + STEAM_ID64)\n\
  vapour friends                    friends list (env STEAM_API_KEY + STEAM_ID64)\n\
  vapour doctor                     roots, libraries, Proton, timings\n\
  vapour ui [out.html]              export a local library page (GUI seed)\n\
  vapour --version | --help\n\n\
ENV: VAPOUR_STEAM_ROOTS=/path1:/path2  STEAM_API_KEY  STEAM_ID64"
    );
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
        "owned" | "friends" => {
            let (key, id) = match api_key_id() { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 2; } };
            let url = if cmd == "owned" {
                format!("https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/?key={key}&steamid={id}&include_appinfo=1&include_played_free_games=1")
            } else {
                format!("https://api.steampowered.com/ISteamUser/GetFriendList/v1/?key={key}&steamid={id}&relationship=friend")
            };
            match http_get(&url) {
                Err(e) => { eprintln!("{e} (private profile?)"); 1 }
                Ok(json) => {
                    if cmd == "owned" {
                        let hits = extract_id_name_pairs(&json, "appid");
                        println!("{} owned games", hits.len());
                        for (appid, name) in hits { println!("{:>8}  {}", appid, name); }
                    } else {
                        let ids: Vec<&str> = json.split("\"steamid\":\"").skip(1)
                            .filter_map(|s| s.split('"').next()).collect();
                        println!("{} friends", ids.len());
                        for f in ids { println!("  https://steamcommunity.com/profiles/{f}"); }
                    }
                    0
                }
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
            println!("API key: {}", if std::env::var("STEAM_API_KEY").is_ok() { "set" } else { "not set (owned/friends disabled)" });
            0
        }
        "ui" => {
            let out = rest.first().map(|s| s.to_string()).unwrap_or_else(|| "vapour-library.html".into());
            let games = games();
            let mut cards = String::new();
            for g in &games {
                cards.push_str(&format!(
                    "<a class=card href=\"{}\"><h2>{}</h2><p>{} · {} · {}</p></a>",
                    g.launch_url(), html_escape(&g.name), g.appid, human_size(g.size_on_disk), g.platform_label()
                ));
            }
            let html = format!(
                "<!doctype html><meta charset=utf-8><title>Vapour library</title>\
<style>body{{background:#0b0f14;color:#dbe7f3;font-family:system-ui;margin:2rem}}\
.card{{display:block;background:#131c26;border:1px solid #233447;border-radius:12px;padding:1rem;margin:.6rem 0;color:inherit;text-decoration:none}}\
.card:hover{{border-color:#4da3ff}}h1{{font-weight:650}}</style>\
<h1>Vapour — {} games</h1><p>Steam itself, reimplemented in Rust. Click a game to launch.</p>{cards}",
                games.len()
            );
            match std::fs::write(PathBuf::from(&out), html) {
                Ok(_) => { println!("wrote {out} ({} games)", games.len()); 0 }
                Err(e) => { eprintln!("{e}"); 1 }
            }
        }
        other => { eprintln!("unknown command '{other}'\n"); usage(); 2 }
    }
}
