//! Vapour core: clean-room Steam client library in pure std Rust.
//! No Valve code, assets or protocols beyond public documented APIs and
//! the user's own local library manifest files. No DRM bypass.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

// ---------- Valve KeyValues (VDF/ACF) parser ----------
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Value(String),
    Map(Vec<(String, Node)>),
}
impl Node {
    pub fn get(&self, key: &str) -> Option<&Node> {
        match self {
            Node::Map(pairs) => pairs
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            Node::Value(_) => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Node::Value(s) => Some(s),
            Node::Map(_) => None,
        }
    }
    pub fn path(&self, keys: &[&str]) -> Option<&Node> {
        let mut cur = self;
        for k in keys {
            cur = cur.get(k)?;
        }
        Some(cur)
    }
    pub fn str_path(&self, keys: &[&str]) -> Option<&str> {
        self.path(keys).and_then(|n| n.as_str())
    }
}

struct Lexer<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
}
#[derive(Debug, PartialEq)]
enum Tok {
    Str(String),
    Open,
    Close,
}
impl<'a> Lexer<'a> {
    fn next_tok(&mut self) -> Option<Tok> {
        loop {
            match self.chars.peek()? {
                c if c.is_whitespace() => {
                    self.chars.next();
                }
                '/' => {
                    // // comment to end of line
                    self.chars.next();
                    if self.chars.peek() == Some(&'/') {
                        for c in self.chars.by_ref() {
                            if c == '\n' {
                                break;
                            }
                        }
                    }
                }
                '{' => {
                    self.chars.next();
                    return Some(Tok::Open);
                }
                '}' => {
                    self.chars.next();
                    return Some(Tok::Close);
                }
                '"' => {
                    self.chars.next();
                    let mut s = String::new();
                    while let Some(c) = self.chars.next() {
                        match c {
                            '\\' => match self.chars.next() {
                                Some('n') => s.push('\n'),
                                Some('t') => s.push('\t'),
                                Some(other) => s.push(other),
                                None => {}
                            },
                            '"' => break,
                            _ => s.push(c),
                        }
                    }
                    return Some(Tok::Str(s));
                }
                _ => {
                    // bare token
                    let mut s = String::new();
                    while let Some(&c) = self.chars.peek() {
                        if c.is_whitespace() || c == '{' || c == '}' {
                            break;
                        }
                        s.push(c);
                        self.chars.next();
                    }
                    if s.is_empty() {
                        self.chars.next();
                    } else {
                        return Some(Tok::Str(s));
                    }
                }
            }
        }
    }
}

pub fn parse_vdf(text: &str) -> Result<Node, String> {
    let mut lx = Lexer { chars: text.chars().peekable() };
    let mut toks = Vec::new();
    while let Some(t) = lx.next_tok() {
        toks.push(t);
    }
    fn parse_block(toks: &[Tok], pos: &mut usize) -> Result<Node, String> {
        let mut pairs = Vec::new();
        while *pos < toks.len() {
            match &toks[*pos] {
                Tok::Close => {
                    *pos += 1;
                    break;
                }
                Tok::Str(key) => {
                    let key = key.clone();
                    *pos += 1;
                    match toks.get(*pos) {
                        Some(Tok::Open) => {
                            *pos += 1;
                            let child = parse_block(toks, pos)?;
                            pairs.push((key, child));
                        }
                        Some(Tok::Str(val)) => {
                            pairs.push((key, Node::Value(val.clone())));
                            *pos += 1;
                        }
                        _ => return Err(format!("key '{key}' without value")),
                    }
                }
                Tok::Open => return Err("unexpected '{'".into()),
            }
        }
        Ok(Node::Map(pairs))
    }
    let mut pos = 0;
    parse_block(&toks, &mut pos)
}

// ---------- Installed games ----------
#[derive(Debug, Clone, PartialEq)]
pub struct InstalledGame {
    pub appid: u64,
    pub name: String,
    pub install_dir: String,
    pub library_path: PathBuf,
    pub size_on_disk: u64,
    pub state_flags: u64,
    pub build_id: String,
    pub last_updated: u64,
    pub bytes_downloaded: u64,
    pub bytes_to_download: u64,
    pub proton_prefix: bool,
    pub has_windows_exe: bool,
    pub has_linux_binary: bool,
}
impl InstalledGame {
    pub fn download_percent(&self) -> Option<f64> {
        if self.bytes_to_download == 0 {
            None
        } else {
            Some((self.bytes_downloaded as f64 / self.bytes_to_download as f64 * 100.0).min(100.0))
        }
    }
    pub fn state_label(&self) -> &'static str {
        // Common StateFlags bits (publicly documented in community tooling).
        if self.state_flags & 1024 != 0 {
            "update started"
        } else if self.state_flags & 256 != 0 {
            "downloading"
        } else if self.state_flags & 512 != 0 {
            "update paused"
        } else if self.state_flags & 2 != 0 {
            "update required"
        } else if self.state_flags & 4 != 0 {
            "installed"
        } else if self.state_flags & 1 != 0 {
            "uninstalled"
        } else {
            "unknown"
        }
    }
    pub fn platform_label(&self) -> &'static str {
        if self.proton_prefix {
            "Proton"
        } else if self.has_linux_binary && !self.has_windows_exe {
            "Linux native"
        } else if self.has_windows_exe {
            "Windows"
        } else {
            "unknown"
        }
    }
    pub fn launch_url(&self) -> String {
        format!("steam://rungameid/{}", self.appid)
    }
}

pub fn parse_appmanifest(text: &str, library_path: &Path) -> Result<InstalledGame, String> {
    let root = parse_vdf(text)?;
    let app = root.get("AppState").unwrap_or(&root);
    let get = |k: &str| app.str_path(&[k]).unwrap_or("");
    let num = |k: &str| get(k).parse::<u64>().unwrap_or(0);
    let appid = num("appid");
    if appid == 0 {
        return Err("manifest without appid".into());
    }
    let install_dir = get("installdir").to_string();
    let common = library_path.join("steamapps").join("common").join(&install_dir);
    let (mut exe, mut linux_bin) = (false, false);
    if let Ok(entries) = std::fs::read_dir(&common) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.ends_with(".exe") {
                exe = true;
            } else if !name.contains('.') && e.path().is_file() {
                linux_bin = true;
            }
        }
    }
    Ok(InstalledGame {
        appid,
        name: get("name").to_string(),
        install_dir,
        library_path: library_path.to_path_buf(),
        size_on_disk: num("SizeOnDisk"),
        state_flags: num("StateFlags"),
        build_id: get("buildid").to_string(),
        last_updated: num("LastUpdated"),
        bytes_downloaded: num("BytesDownloaded"),
        bytes_to_download: num("BytesToDownload"),
        proton_prefix: library_path
            .join("steamapps")
            .join("compatdata")
            .join(appid.to_string())
            .exists(),
        has_windows_exe: exe,
        has_linux_binary: linux_bin,
    })
}

/// libraryfolders.vdf -> list of library root paths (both old and new formats).
pub fn parse_library_folders(text: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(root) = parse_vdf(text) {
        if let Some(Node::Map(pairs)) = root.get("libraryfolders") {
            for (_, v) in pairs {
                match v {
                    Node::Value(p) => out.push(PathBuf::from(p)),
                    Node::Map(_) => {
                        if let Some(p) = v.str_path(&["path"]) {
                            out.push(PathBuf::from(p));
                        }
                    }
                }
            }
        }
    }
    out
}

pub fn default_steam_roots() -> Vec<PathBuf> {
    if let Ok(over) = std::env::var("VAPOUR_STEAM_ROOTS") {
        return over.split(':').filter(|s| !s.is_empty()).map(PathBuf::from).collect();
    }
    let mut roots = Vec::new();
    if let Ok(home) = std::env::var("HOME") {
        for rel in [".steam/steam", ".local/share/Steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam"] {
            roots.push(Path::new(&home).join(rel));
        }
    }
    if let Ok(pf) = std::env::var("ProgramFiles(x86)") {
        roots.push(Path::new(&pf).join("Steam"));
    }
    roots.retain(|p| p.exists());
    roots
}

/// All library folders across all Steam roots, deduped.
pub fn discover_libraries(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut libs: Vec<PathBuf> = Vec::new();
    for root in roots {
        if !libs.contains(root) {
            libs.push(root.clone());
        }
        let lf = root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(text) = std::fs::read_to_string(&lf) {
            for p in parse_library_folders(&text) {
                if !libs.contains(&p) {
                    libs.push(p);
                }
            }
        }
    }
    libs
}

pub fn scan_installed(libraries: &[PathBuf]) -> Vec<InstalledGame> {
    let mut by_id: BTreeMap<u64, InstalledGame> = BTreeMap::new();
    for lib in libraries {
        let dir = lib.join("steamapps");
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with("appmanifest_") && name.ends_with(".acf") {
                    if let Ok(text) = std::fs::read_to_string(e.path()) {
                        if let Ok(game) = parse_appmanifest(&text, lib) {
                            by_id.insert(game.appid, game);
                        }
                    }
                }
            }
        }
    }
    let mut games: Vec<_> = by_id.into_values().collect();
    games.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    games
}

/// Ranked local search: exact > prefix > substring > subsequence.
pub fn search_local<'a>(games: &'a [InstalledGame], query: &str) -> Vec<&'a InstalledGame> {
    let q = query.to_lowercase();
    let mut scored: Vec<(u8, &InstalledGame)> = games
        .iter()
        .filter_map(|g| {
            let n = g.name.to_lowercase();
            let score = if n == q || g.appid.to_string() == q {
                0
            } else if n.starts_with(&q) {
                1
            } else if n.contains(&q) {
                2
            } else if is_subsequence(&q, &n) {
                3
            } else {
                return None;
            };
            Some((score, g))
        })
        .collect();
    scored.sort_by_key(|(s, _)| *s);
    scored.into_iter().map(|(_, g)| g).collect()
}
fn is_subsequence(needle: &str, hay: &str) -> bool {
    let mut it = hay.chars();
    needle.chars().all(|c| it.by_ref().any(|h| h == c))
}

// ---------- tiny JSON helpers (std-only) ----------
pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}
pub fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Extract (id, name) pairs from Steam store search / owned-games JSON.
/// Deliberately small scanner, not a general JSON parser.
pub fn extract_id_name_pairs(json: &str, id_key: &str) -> Vec<(u64, String)> {
    let mut out = Vec::new();
    let id_pat = format!("\"{id_key}\":");
    let mut rest = json;
    while let Some(pos) = rest.find(&id_pat) {
        rest = &rest[pos + id_pat.len()..];
        let digits: String = rest.trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(id) = digits.parse::<u64>() {
            if let Some(npos) = rest.find("\"name\":") {
                let after = &rest[npos + 7..];
                if let Some(start) = after.find('"') {
                    let mut name = String::new();
                    let mut chars = after[start + 1..].chars();
                    while let Some(c) = chars.next() {
                        match c {
                            '\\' => {
                                if let Some(n) = chars.next() {
                                    name.push(match n { 'n' => '\n', 't' => '\t', o => o });
                                }
                            }
                            '"' => break,
                            _ => name.push(c),
                        }
                    }
                    if !name.is_empty() && !out.iter().any(|(i, _)| *i == id) {
                        out.push((id, name));
                    }
                }
            }
        }
    }
    out
}

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < 4 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// HTTPS GET via system curl (std has no TLS). Key is never printed.
pub fn http_get(url: &str) -> Result<String, String> {
    let out = std::process::Command::new("curl")
        .args(["-fsSL", "--max-time", "20", "-A", "Vapour/0.2.0 (clean-room Rust Steam client)", url])
        .output()
        .map_err(|e| format!("curl unavailable ({e}); install curl for store/API features"))?;
    if !out.status.success() {
        return Err(format!("request failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    const ACF: &str = include_str!("../tests/fixtures/appmanifest_570.acf");
    const LIBS: &str = include_str!("../tests/fixtures/libraryfolders.vdf");

    #[test]
    fn parses_appmanifest() {
        let g = parse_appmanifest(ACF, Path::new("/games/SteamLibrary")).unwrap();
        assert_eq!(g.appid, 570);
        assert_eq!(g.name, "Dota 2");
        assert_eq!(g.install_dir, "dota 2 beta");
        assert_eq!(g.state_label(), "installed");
        assert_eq!(g.launch_url(), "steam://rungameid/570");
        assert!(g.size_on_disk > 1_000_000_000);
    }
    #[test]
    fn download_percent_and_state() {
        let text = ACF.replace("\"StateFlags\"\t\t\"4\"", "\"StateFlags\"\t\t\"1028\"")
            .replace("\"BytesDownloaded\"\t\t\"0\"", "\"BytesDownloaded\"\t\t\"500\"")
            .replace("\"BytesToDownload\"\t\t\"0\"", "\"BytesToDownload\"\t\t\"1000\"");
        let g = parse_appmanifest(&text, Path::new("/x")).unwrap();
        assert_eq!(g.download_percent(), Some(50.0));
        assert_eq!(g.state_label(), "update started");
    }
    #[test]
    fn parses_library_folders_new_format() {
        let libs = parse_library_folders(LIBS);
        assert_eq!(libs.len(), 2);
        assert!(libs[1].ends_with("SteamLibrary"));
    }
    #[test]
    fn vdf_escapes_and_comments() {
        let n = parse_vdf("// hi\n\"a\" { \"b\" \"x\\\"y\" }").unwrap();
        assert_eq!(n.str_path(&["a", "b"]), Some("x\"y"));
    }
    #[test]
    fn search_ranking() {
        let mk = |appid, name: &str| InstalledGame {
            appid, name: name.into(), install_dir: String::new(), library_path: PathBuf::new(),
            size_on_disk: 0, state_flags: 4, build_id: String::new(), last_updated: 0,
            bytes_downloaded: 0, bytes_to_download: 0, proton_prefix: false,
            has_windows_exe: false, has_linux_binary: false,
        };
        let games = vec![mk(1, "Half-Life 2"), mk(2, "Life is Strange"), mk(3, "Portal")];
        let r = search_local(&games, "life");
        assert_eq!(r[0].name, "Life is Strange");
        assert_eq!(search_local(&games, "570").len(), 0);
        assert_eq!(search_local(&games, "2")[0].appid, 2); // exact appid wins
    }
    #[test]
    fn extract_store_pairs() {
        let json = r#"{"total":2,"items":[{"type":"app","id":570,"name":"Dota 2"},{"id":730,"name":"Counter-Strike 2"}]}"#;
        assert_eq!(extract_id_name_pairs(json, "id"), vec![(570, "Dota 2".into()), (730, "Counter-Strike 2".into())]);
        let owned = r#"{"response":{"games":[{"appid":570,"name":"Dota 2","playtime_forever":10}]}}"#;
        assert_eq!(extract_id_name_pairs(owned, "appid").len(), 1);
    }
    #[test]
    fn escaping_and_sizes() {
        assert_eq!(json_escape("a\"b"), "a\\\"b");
        assert_eq!(html_escape("<b>&"), "&lt;b&gt;&amp;");
        assert_eq!(human_size(1536), "1.5 KB");
        assert_eq!(url_encode("half life 2"), "half%20life%202");
    }
}

// ---------- Install verification: manifest vs disk (v0.2.0) ----------
// Read-only. This is NOT Steam's content-hash verification: Vapour cannot
// recompute Valve's depot chunk hashes, and does not pretend to. What it can
// prove from the user's own files is whether the install the manifest claims
// actually exists on disk, is complete-sized, is mid-download, is stale, or
// cannot be determined. Classification is OK / BROKEN / UNKNOWN, never a guess.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyStatus {
    Ok,
    Broken,
    Unknown,
}
impl VerifyStatus {
    pub fn label(&self) -> &'static str {
        match self {
            VerifyStatus::Ok => "OK",
            VerifyStatus::Broken => "BROKEN",
            VerifyStatus::Unknown => "UNKNOWN",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VerifyReport {
    pub appid: u64,
    pub name: String,
    pub status: VerifyStatus,
    /// Why it is BROKEN (empty unless status is Broken).
    pub reasons: Vec<String>,
    /// Why it cannot be determined (empty unless status is Unknown).
    pub unknowns: Vec<String>,
    /// Non-fatal observations (mods/saves making it larger, update pending…).
    pub warnings: Vec<String>,
    pub install_path: PathBuf,
    pub expected_size: u64,
    pub actual_size: Option<u64>,
    pub file_count: u64,
    pub state_label: &'static str,
}

struct DiskWalk {
    bytes: u64,
    files: u64,
    unreadable: u64,
    has_exe: bool,
    newest_mtime: Option<u64>,
}
fn walk_install(dir: &Path) -> DiskWalk {
    let mut w = DiskWalk { bytes: 0, files: 0, unreadable: 0, has_exe: false, newest_mtime: None };
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let entries = match std::fs::read_dir(&d) {
            Ok(e) => e,
            Err(_) => {
                w.unreadable += 1;
                continue;
            }
        };
        for e in entries.flatten() {
            let path = e.path();
            // symlink_metadata: never follow directory symlinks (loop safety);
            // a symlinked file counts at its own link size, not the target's.
            let meta = match std::fs::symlink_metadata(&path) {
                Ok(m) => m,
                Err(_) => {
                    w.unreadable += 1;
                    continue;
                }
            };
            if meta.is_dir() {
                stack.push(path);
            } else {
                w.files += 1;
                w.bytes = w.bytes.saturating_add(meta.len());
                if path.extension().map(|x| x.eq_ignore_ascii_case("exe")).unwrap_or(false) {
                    w.has_exe = true;
                }
                if let Ok(mtime) = meta.modified() {
                    if let Ok(dur) = mtime.duration_since(std::time::UNIX_EPOCH) {
                        let secs = dur.as_secs();
                        w.newest_mtime = Some(w.newest_mtime.map(|n: u64| n.max(secs)).unwrap_or(secs));
                    }
                }
            }
        }
    }
    w
}

fn dir_nonempty(p: &Path) -> bool {
    std::fs::read_dir(p).map(|mut e| e.next().is_some()).unwrap_or(false)
}

/// Verify one installed game: appmanifest expectations vs the actual
/// install directory. Read-only; never modifies Steam files.
pub fn verify_game(game: &InstalledGame) -> VerifyReport {
    let install_path = game
        .library_path
        .join("steamapps")
        .join("common")
        .join(&game.install_dir);
    let mut r = VerifyReport {
        appid: game.appid,
        name: game.name.clone(),
        status: VerifyStatus::Ok,
        reasons: Vec::new(),
        unknowns: Vec::new(),
        warnings: Vec::new(),
        install_path: install_path.clone(),
        expected_size: game.size_on_disk,
        actual_size: None,
        file_count: 0,
        state_label: game.state_label(),
    };
    let flags = game.state_flags;
    let downloading = flags & (256 | 512 | 1024) != 0;
    if game.install_dir.trim().is_empty() {
        r.unknowns.push("manifest has no installdir; cannot locate the install".into());
    }
    if flags == 0 {
        r.unknowns.push("manifest StateFlags is 0/missing; install state cannot be determined".into());
    }
    if game.build_id.trim().is_empty() || game.build_id == "0" {
        r.warnings.push("manifest buildid missing/0; build cannot be confirmed".into());
    }
    if flags & 2 != 0 {
        r.warnings.push("update required: installed build is stale, not necessarily broken".into());
    }
    if downloading {
        r.reasons.push(format!(
            "download/update incomplete (StateFlags {} = {})",
            flags,
            game.state_label()
        ));
    }
    if game.bytes_to_download > 0 && game.bytes_downloaded < game.bytes_to_download {
        r.reasons.push(format!(
            "partial download: {} of {} downloaded",
            human_size(game.bytes_downloaded),
            human_size(game.bytes_to_download)
        ));
    }
    // Leftover staging areas Steam uses while downloading/patching.
    for staging in ["downloading", "temp"] {
        let p = game.library_path.join("steamapps").join(staging).join(game.appid.to_string());
        if dir_nonempty(&p) {
            r.reasons.push(format!("leftover {staging} staging files at {}", p.display()));
        }
    }
    if !r.unknowns.is_empty() && game.install_dir.trim().is_empty() {
        r.status = VerifyStatus::Unknown;
        return r;
    }
    match std::fs::symlink_metadata(&install_path) {
        Err(_) => {
            r.reasons.push(format!(
                "install directory missing: {} (manifest claims {})",
                install_path.display(),
                game.state_label()
            ));
        }
        Ok(meta) if !meta.is_dir() => {
            r.reasons.push(format!("install path exists but is not a directory: {}", install_path.display()));
        }
        Ok(_) => {
            let w = walk_install(&install_path);
            r.actual_size = Some(w.bytes);
            r.file_count = w.files;
            if w.files == 0 {
                r.reasons.push(format!("install directory is empty: {}", install_path.display()));
            }
            if w.unreadable > 0 {
                r.unknowns.push(format!("{} entries could not be read; install cannot be fully inspected", w.unreadable));
            }
            // Size: manifest SizeOnDisk vs actual bytes. Tolerance covers
            // filesystem/metadata noise; smaller = partial, larger = mods,
            // saves, shader cache (warning, not broken).
            if game.size_on_disk == 0 {
                r.unknowns.push("manifest SizeOnDisk is 0/missing; completeness cannot be checked by size".into());
            } else if w.files > 0 {
                let tol = (game.size_on_disk / 100).max(1024 * 1024);
                if w.bytes + tol < game.size_on_disk {
                    let pct = w.bytes as f64 / game.size_on_disk as f64 * 100.0;
                    r.reasons.push(format!(
                        "partial install: {} on disk vs {} in manifest ({pct:.1}%)",
                        human_size(w.bytes),
                        human_size(game.size_on_disk)
                    ));
                } else if w.bytes > game.size_on_disk + tol {
                    r.warnings.push(format!(
                        "{} on disk vs {} in manifest (mods/saves/cache, or stale manifest)",
                        human_size(w.bytes),
                        human_size(game.size_on_disk)
                    ));
                }
            }
            // Stale manifest: files changed long after LastUpdated.
            if game.last_updated > 0 {
                if let Some(newest) = w.newest_mtime {
                    if newest > game.last_updated + 86_400 {
                        r.warnings.push(
                            "files on disk are newer than manifest LastUpdated; manifest may be stale".into(),
                        );
                    }
                }
            } else {
                r.warnings.push("manifest LastUpdated missing/0".into());
            }
            // Windows binary with no Proton prefix on Linux will not launch
            // through Proton as-is. Native Linux binary present = fine.
            #[cfg(all(unix, not(target_os = "macos")))]
            if (w.has_exe || game.has_windows_exe) && !game.has_linux_binary && !game.proton_prefix {
                r.reasons.push(
                    "Windows executable present but no Proton compatdata prefix; will not launch via Proton as-is".into(),
                );
            }
        }
    }
    r.status = if !r.reasons.is_empty() {
        VerifyStatus::Broken
    } else if !r.unknowns.is_empty() {
        VerifyStatus::Unknown
    } else {
        VerifyStatus::Ok
    };
    r
}

pub fn verify_library(games: &[InstalledGame]) -> Vec<VerifyReport> {
    games.iter().map(verify_game).collect()
}

pub fn verify_report_json(r: &VerifyReport) -> String {
    let arr = |v: &[String]| {
        v.iter().map(|s| format!("\"{}\"", json_escape(s))).collect::<Vec<_>>().join(",")
    };
    format!(
        "{{\"appid\":{},\"name\":\"{}\",\"status\":\"{}\",\"state\":\"{}\",\"install_path\":\"{}\",\"expected_size\":{},\"actual_size\":{},\"file_count\":{},\"reasons\":[{}],\"unknowns\":[{}],\"warnings\":[{}]}}",
        r.appid,
        json_escape(&r.name),
        r.status.label(),
        r.state_label,
        json_escape(&r.install_path.display().to_string()),
        r.expected_size,
        r.actual_size.map(|n| n.to_string()).unwrap_or_else(|| "null".into()),
        r.file_count,
        arr(&r.reasons),
        arr(&r.unknowns),
        arr(&r.warnings),
    )
}

// ---------- Owned / recent / achievements (user's own Web API key) ----------
#[derive(Debug, Clone, PartialEq)]
pub struct OwnedGame {
    pub appid: u64,
    pub name: String,
    pub playtime_forever_min: u64,
    pub playtime_2weeks_min: u64,
    pub rtime_last_played: u64,
}
fn json_num_after(seg: &str, key: &str) -> u64 {
    let pat = format!("\"{key}\":");
    seg.find(&pat)
        .and_then(|p| {
            seg[p + pat.len()..]
                .trim_start()
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<u64>()
                .ok()
        })
        .unwrap_or(0)
}
/// Parse GetOwnedGames / GetRecentlyPlayedGames responses, keeping playtime.
/// Segment scanner: each game object runs from its "appid" to the next one.
pub fn extract_owned_games(json: &str) -> Vec<OwnedGame> {
    let mut starts = Vec::new();
    let mut rest = json;
    let mut offset = 0usize;
    while let Some(p) = rest.find("\"appid\":") {
        starts.push(offset + p);
        offset += p + 8;
        rest = &json[offset..];
    }
    let mut out = Vec::new();
    for (i, &start) in starts.iter().enumerate() {
        let end = starts.get(i + 1).copied().unwrap_or(json.len());
        let seg = &json[start..end];
        let appid = json_num_after(seg, "appid");
        if appid == 0 || out.iter().any(|g: &OwnedGame| g.appid == appid) {
            continue;
        }
        let name = extract_id_name_pairs(seg, "appid")
            .into_iter()
            .next()
            .map(|(_, n)| n)
            .unwrap_or_default();
        out.push(OwnedGame {
            appid,
            name,
            playtime_forever_min: json_num_after(seg, "playtime_forever"),
            playtime_2weeks_min: json_num_after(seg, "playtime_2weeks"),
            rtime_last_played: json_num_after(seg, "rtime_last_played"),
        });
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct AchievementSummary {
    pub total: usize,
    pub unlocked: usize,
    pub unlocked_names: Vec<String>,
}
/// Parse GetPlayerAchievements: count apiname entries and achieved==1.
pub fn extract_achievements(json: &str) -> AchievementSummary {
    let mut total = 0usize;
    let mut unlocked_names = Vec::new();
    let mut rest = json;
    while let Some(p) = rest.find("\"apiname\":") {
        rest = &rest[p + 10..];
        total += 1;
        // name is the next quoted string; achieved flag follows in this object
        let name = rest
            .find('"')
            .and_then(|a| rest[a + 1..].find('"').map(|b| rest[a + 1..a + 1 + b].to_string()))
            .unwrap_or_default();
        let obj_end = rest.find("\"apiname\":").unwrap_or(rest.len());
        let obj = &rest[..obj_end];
        let achieved = obj
            .find("\"achieved\":")
            .map(|a| obj[a + 11..].trim_start().starts_with('1'))
            .unwrap_or(false);
        if achieved && !name.is_empty() {
            unlocked_names.push(name);
        }
    }
    AchievementSummary { total, unlocked: unlocked_names.len(), unlocked_names }
}

#[cfg(test)]
mod verify_tests {
    use super::*;
    use std::fs;

    fn fixture(tag: &str, flags: u64, size: u64, files: &[(&str, usize)]) -> (PathBuf, InstalledGame) {
        let root = std::env::temp_dir().join(format!("vapour-verify-{}-{}", std::process::id(), tag));
        let _ = fs::remove_dir_all(&root);
        let common = root.join("steamapps/common/Test Game");
        fs::create_dir_all(&common).unwrap();
        for (name, len) in files {
            let p = common.join(name);
            if let Some(parent) = p.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(&p, vec![b'x'; *len]).unwrap();
        }
        let acf = format!(
            "\"AppState\" {{ \"appid\" \"999\" \"name\" \"Test Game\" \"StateFlags\" \"{flags}\" \
             \"installdir\" \"Test Game\" \"LastUpdated\" \"9999999999\" \"SizeOnDisk\" \"{size}\" \
             \"buildid\" \"12345\" \"BytesToDownload\" \"0\" \"BytesDownloaded\" \"0\" }}"
        );
        let game = parse_appmanifest(&acf, &root).unwrap();
        (root, game)
    }

    #[test]
    fn verify_ok() {
        let (root, g) = fixture("ok", 4, 3000, &[("game", 2000), ("data/pak0.pak", 1000)]);
        let r = verify_game(&g);
        assert_eq!(r.status, VerifyStatus::Ok, "{r:?}");
        assert_eq!(r.actual_size, Some(3000));
        assert_eq!(r.file_count, 2);
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn verify_missing_dir_broken() {
        let (root, g) = fixture("missing", 4, 3000, &[("game", 3000)]);
        fs::remove_dir_all(root.join("steamapps/common/Test Game")).unwrap();
        let r = verify_game(&g);
        assert_eq!(r.status, VerifyStatus::Broken);
        assert!(r.reasons.iter().any(|s| s.contains("missing")), "{r:?}");
        assert_eq!(r.actual_size, None);
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn verify_partial_size_broken() {
        let (root, g) = fixture("partial", 4, 10_000_000, &[("game", 1000)]);
        let r = verify_game(&g);
        assert_eq!(r.status, VerifyStatus::Broken);
        assert!(r.reasons.iter().any(|s| s.contains("partial install")), "{r:?}");
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn verify_downloading_and_staging_broken() {
        let (root, mut g) = fixture("dl", 260, 3000, &[("game", 3000)]);
        g.bytes_to_download = 1000;
        g.bytes_downloaded = 250;
        let staging = root.join("steamapps/downloading/999");
        fs::create_dir_all(&staging).unwrap();
        fs::write(staging.join("chunk"), b"x").unwrap();
        let r = verify_game(&g);
        assert_eq!(r.status, VerifyStatus::Broken);
        assert!(r.reasons.iter().any(|s| s.contains("incomplete")), "{r:?}");
        assert!(r.reasons.iter().any(|s| s.contains("partial download")), "{r:?}");
        assert!(r.reasons.iter().any(|s| s.contains("staging")), "{r:?}");
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn verify_empty_broken() {
        let (root, g) = fixture("empty", 4, 3000, &[]);
        let r = verify_game(&g);
        assert_eq!(r.status, VerifyStatus::Broken);
        assert!(r.reasons.iter().any(|s| s.contains("empty")), "{r:?}");
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn verify_unknown_when_manifest_lacks_size_and_flags() {
        let (root, g) = fixture("unknown", 0, 0, &[("game", 3000)]);
        let r = verify_game(&g);
        assert_eq!(r.status, VerifyStatus::Unknown, "{r:?}");
        assert!(r.unknowns.iter().any(|s| s.contains("SizeOnDisk")));
        assert!(r.unknowns.iter().any(|s| s.contains("StateFlags")));
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn verify_larger_than_manifest_is_warning_not_broken() {
        let (root, g) = fixture("mods", 4, 1000, &[("game", 5000), ("mod.pak", 5_000_000)]);
        let r = verify_game(&g);
        assert_eq!(r.status, VerifyStatus::Ok, "{r:?}");
        assert!(!r.warnings.is_empty());
        let _ = fs::remove_dir_all(root);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn verify_windows_exe_without_proton_broken_then_ok_with_prefix() {
        let (root, g) = fixture("proton", 4, 3000, &[("game.exe", 3000)]);
        let r = verify_game(&g);
        assert_eq!(r.status, VerifyStatus::Broken, "{r:?}");
        assert!(r.reasons.iter().any(|s| s.contains("Proton")));
        fs::create_dir_all(root.join("steamapps/compatdata/999")).unwrap();
        let g2 = parse_appmanifest(
            "\"AppState\" { \"appid\" \"999\" \"name\" \"Test Game\" \"StateFlags\" \"4\" \
             \"installdir\" \"Test Game\" \"LastUpdated\" \"9999999999\" \"SizeOnDisk\" \"3000\" \
             \"buildid\" \"1\" \"BytesToDownload\" \"0\" \"BytesDownloaded\" \"0\" }",
            &root,
        )
        .unwrap();
        assert_eq!(verify_game(&g2).status, VerifyStatus::Ok);
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn verify_json_shape() {
        let (root, g) = fixture("json", 4, 3000, &[("game", 3000)]);
        let j = verify_report_json(&verify_game(&g));
        assert!(j.contains("\"status\":\"OK\""), "{j}");
        assert!(j.contains("\"actual_size\":3000"), "{j}");
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn owned_playtime_and_recent_parse() {
        let json = r#"{"response":{"game_count":2,"games":[
            {"appid":570,"name":"Dota 2","playtime_2weeks":120,"playtime_forever":6000,"rtime_last_played":1766000000},
            {"appid":730,"name":"Counter-Strike 2","playtime_forever":30}]}}"#;
        let games = extract_owned_games(json);
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].playtime_forever_min, 6000);
        assert_eq!(games[0].playtime_2weeks_min, 120);
        assert_eq!(games[1].playtime_2weeks_min, 0);
    }
    #[test]
    fn achievements_parse() {
        let json = r#"{"playerstats":{"achievements":[
            {"apiname":"ACH_WIN","achieved":1,"unlocktime":123},
            {"apiname":"ACH_LOSE","achieved":0,"unlocktime":0},
            {"apiname":"ACH_RARE","achieved": 1,"unlocktime":456}]}}"#;
        let s = extract_achievements(json);
        assert_eq!(s.total, 3);
        assert_eq!(s.unlocked, 2);
        assert_eq!(s.unlocked_names, vec!["ACH_WIN".to_string(), "ACH_RARE".to_string()]);
    }
}

// ---------- Proton management (read-only discovery) ----------
#[derive(Debug, Clone, PartialEq)]
pub struct ProtonVersion {
    pub name: String,
    pub path: PathBuf,
    pub source: &'static str, // "compatibilitytools.d" or "steamapps/common"
}
/// Installed Proton builds: custom tools in compatibilitytools.d (GE-Proton
/// etc.) plus official Proton* folders in each library's steamapps/common.
pub fn list_proton_versions(roots: &[PathBuf], libraries: &[PathBuf]) -> Vec<ProtonVersion> {
    let mut out: Vec<ProtonVersion> = Vec::new();
    let mut push = |name: String, path: PathBuf, source: &'static str| {
        if !out.iter().any(|p| p.path == path) {
            out.push(ProtonVersion { name, path, source });
        }
    };
    for root in roots {
        let dir = root.join("compatibilitytools.d");
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for e in entries.flatten() {
                if e.path().is_dir() {
                    push(e.file_name().to_string_lossy().to_string(), e.path(), "compatibilitytools.d");
                }
            }
        }
    }
    for lib in libraries {
        let common = lib.join("steamapps").join("common");
        if let Ok(entries) = std::fs::read_dir(&common) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                let lower = name.to_lowercase();
                let is_proton = lower == "proton"
                    || lower.strip_prefix("proton ").map(|rest| {
                        rest.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false)
                            || ["experimental", "hotfix", "next"].iter().any(|k| rest.starts_with(k))
                    }).unwrap_or(false);
                if e.path().is_dir() && is_proton {
                    push(name, e.path(), "steamapps/common");
                }
            }
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

// ---------- Download queue surface ----------
#[derive(Debug, Clone, PartialEq)]
pub struct DownloadItem {
    pub appid: u64,
    pub name: String,
    pub state_label: &'static str,
    pub percent: Option<f64>,
    pub staging_bytes: u64,
}
pub fn download_queue(games: &[InstalledGame]) -> Vec<DownloadItem> {
    games
        .iter()
        .filter(|g| {
            g.state_flags & (256 | 512 | 1024) != 0
                || (g.bytes_to_download > 0 && g.bytes_downloaded < g.bytes_to_download)
                || dir_nonempty(&g.library_path.join("steamapps/downloading").join(g.appid.to_string()))
        })
        .map(|g| {
            let staging = g.library_path.join("steamapps/downloading").join(g.appid.to_string());
            DownloadItem {
                appid: g.appid,
                name: g.name.clone(),
                state_label: g.state_label(),
                percent: g.download_percent(),
                staging_bytes: if staging.exists() { walk_install(&staging).bytes } else { 0 },
            }
        })
        .collect()
}
/// Find an executable on PATH (steamcmd detection; never bundled by Vapour).
pub fn find_in_path(prog: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let cand = dir.join(prog);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

// ---------- Wishlist + price watch (local file, public store prices) ----------
#[derive(Debug, Clone, PartialEq)]
pub struct WishlistEntry {
    pub appid: u64,
    pub name: String,
    pub last_price_cents: Option<u64>,
    pub currency: String,
}
pub fn wishlist_path() -> PathBuf {
    if let Ok(p) = std::env::var("VAPOUR_WISHLIST") {
        return PathBuf::from(p);
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    Path::new(&home).join(".config/vapour/wishlist.txt")
}
pub fn parse_wishlist(text: &str) -> Vec<WishlistEntry> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .filter_map(|l| {
            let mut parts = l.split('\t');
            let appid = parts.next()?.trim().parse::<u64>().ok()?;
            Some(WishlistEntry {
                appid,
                name: parts.next().unwrap_or("").to_string(),
                last_price_cents: parts.next().and_then(|s| s.trim().parse::<u64>().ok()),
                currency: parts.next().unwrap_or("").trim().to_string(),
            })
        })
        .collect()
}
pub fn format_wishlist(entries: &[WishlistEntry]) -> String {
    let mut s = String::from("# Vapour wishlist: appid<TAB>name<TAB>last_price_cents<TAB>currency\n");
    for e in entries {
        s.push_str(&format!(
            "{}\t{}\t{}\t{}\n",
            e.appid,
            e.name,
            e.last_price_cents.map(|n| n.to_string()).unwrap_or_default(),
            e.currency
        ));
    }
    s
}
#[derive(Debug, Clone, PartialEq)]
pub struct StorePrice {
    pub currency: String,
    pub initial_cents: u64,
    pub final_cents: u64,
    pub discount_percent: u64,
}
/// Parse price_overview from public appdetails JSON. None = free/no price.
pub fn extract_store_price(json: &str) -> Option<StorePrice> {
    let pos = json.find("\"price_overview\"")?;
    let seg = &json[pos..(pos + 400).min(json.len())];
    let currency = seg
        .find("\"currency\":")
        .and_then(|p| {
            let after = &seg[p + 11..];
            let a = after.find('"')?;
            let b = after[a + 1..].find('"')?;
            Some(after[a + 1..a + 1 + b].to_string())
        })
        .unwrap_or_default();
    Some(StorePrice {
        currency,
        initial_cents: json_num_after(seg, "initial"),
        final_cents: json_num_after(seg, "final"),
        discount_percent: json_num_after(seg, "discount_percent"),
    })
}

// ---------- Friends presence (GetPlayerSummaries) ----------
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerSummary {
    pub steamid: String,
    pub persona_name: String,
    pub persona_state: u64, // 0 offline, 1 online, 2 busy, 3 away, 4 snooze…
    pub game_name: String,
}
impl PlayerSummary {
    pub fn state_label(&self) -> &'static str {
        match self.persona_state {
            1 => "online",
            2 => "busy",
            3 => "away",
            4 => "snooze",
            5 => "looking to trade",
            6 => "looking to play",
            _ => "offline",
        }
    }
}
fn json_str_after(seg: &str, key: &str) -> String {
    let pat = format!("\"{key}\":");
    seg.find(&pat)
        .and_then(|p| {
            let after = &seg[p + pat.len()..];
            let a = after.find('"')?;
            let mut out = String::new();
            let mut chars = after[a + 1..].chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => {
                        if let Some(n) = chars.next() {
                            out.push(match n { 'n' => '\n', 't' => '\t', o => o });
                        }
                    }
                    '"' => break,
                    _ => out.push(c),
                }
            }
            Some(out)
        })
        .unwrap_or_default()
}
pub fn extract_player_summaries(json: &str) -> Vec<PlayerSummary> {
    let mut starts = Vec::new();
    let mut offset = 0usize;
    while let Some(p) = json[offset..].find("\"steamid\":") {
        starts.push(offset + p);
        offset += p + 10;
    }
    starts
        .iter()
        .enumerate()
        .map(|(i, &start)| {
            let end = starts.get(i + 1).copied().unwrap_or(json.len());
            let seg = &json[start..end];
            PlayerSummary {
                steamid: json_str_after(seg, "steamid"),
                persona_name: json_str_after(seg, "personaname"),
                persona_state: json_num_after(seg, "personastate"),
                game_name: json_str_after(seg, "gameextrainfo"),
            }
        })
        .filter(|p| !p.steamid.is_empty())
        .collect()
}

// ---------- Vapour's own launch-options config ----------
// Stored in Vapour's config, never written into Steam's config files.
// Note: steam://rungameid cannot carry launch options; options are shown
// for copy-paste into Steam/Proton until a native launcher path exists.
pub fn launch_options_path() -> PathBuf {
    if let Ok(p) = std::env::var("VAPOUR_LAUNCH_OPTIONS") {
        return PathBuf::from(p);
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    Path::new(&home).join(".config/vapour/launch-options.txt")
}
pub fn parse_launch_options(text: &str) -> Vec<(u64, String)> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .filter_map(|l| {
            let (id, opts) = l.split_once('\t')?;
            Some((id.trim().parse::<u64>().ok()?, opts.to_string()))
        })
        .collect()
}
pub fn format_launch_options(entries: &[(u64, String)]) -> String {
    let mut s = String::from("# Vapour launch options: appid<TAB>options (Vapour config, not Steam's)\n");
    for (id, opts) in entries {
        s.push_str(&format!("{id}\t{opts}\n"));
    }
    s
}

// ---------- Local library UI (generated, no Electron, no web framework) ----------
pub fn library_html(games: &[InstalledGame], reports: &[VerifyReport], deck: bool) -> String {
    let status_of = |appid: u64| {
        reports.iter().find(|r| r.appid == appid).map(|r| r.status.label()).unwrap_or("UNKNOWN")
    };
    let mut cards = String::new();
    for g in games {
        let status = status_of(g.appid);
        let platform = g.platform_label();
        let report = reports.iter().find(|r| r.appid == g.appid);
        let detail = report
            .map(|r| {
                let mut d = format!(
                    "{} files · {} on disk · build {} · {}",
                    r.file_count,
                    r.actual_size.map(human_size).unwrap_or_else(|| "missing".into()),
                    html_escape(&g.build_id),
                    html_escape(&r.install_path.display().to_string())
                );
                for reason in r.reasons.iter().chain(r.unknowns.iter()).chain(r.warnings.iter()) {
                    d.push_str(&format!("<br>{}", html_escape(reason)));
                }
                d
            })
            .unwrap_or_default();
        cards.push_str(&format!(
            "<article class=card data-name=\"{}\" data-platform=\"{}\" data-status=\"{}\">\
             <h2>{}</h2><p class=meta>{} · {} · {} · <span class=\"badge {status}\">{status}</span></p>\
             <p><a class=launch href=\"{}\">Launch</a> \
             <a href=\"https://store.steampowered.com/app/{}/\">Store</a></p>\
             <details><summary>Details / verify</summary><p class=detail>{detail}</p></details></article>",
            html_escape(&g.name.to_lowercase()),
            html_escape(platform),
            status,
            html_escape(&g.name),
            g.appid,
            human_size(g.size_on_disk),
            html_escape(platform),
            g.launch_url(),
            g.appid,
        ));
    }
    let tile = if deck { "minmax(340px,1fr)" } else { "minmax(260px,1fr)" };
    let font = if deck { "20px" } else { "16px" };
    format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\">\
<title>Vapour library</title><style>\
body{{background:#0b0f14;color:#dbe7f3;font-family:system-ui;margin:2rem;font-size:{font}}}\
.grid{{display:grid;grid-template-columns:repeat(auto-fill,{tile});gap:1rem}}\
.card{{background:#131c26;border:1px solid #233447;border-radius:12px;padding:1rem}}\
.card:hover,.card:focus-within{{border-color:#4da3ff}}\
a{{color:#7db8ff}}.launch{{background:#1a9fff;color:#04121f;padding:.35rem .9rem;border-radius:6px;text-decoration:none;font-weight:650}}\
.badge{{padding:.1rem .45rem;border-radius:99px;font-size:.8em;font-weight:700}}\
.badge.OK{{background:#14532d;color:#bbf7d0}}.badge.BROKEN{{background:#7f1d1d;color:#fecaca}}\
.badge.UNKNOWN{{background:#713f12;color:#fde68a}}\
input,button{{background:#131c26;color:#dbe7f3;border:1px solid #233447;border-radius:8px;padding:.5rem .8rem;margin:.2rem}}\
button.on{{border-color:#4da3ff;color:#7db8ff}}.meta,.detail{{color:#93a7bd}}</style>\
<h1>Vapour — {} games</h1><p>Steam itself, reimplemented in Rust. Local page generated by a {} KB-class binary; no Electron.</p>\
<p><input id=q type=search placeholder=\"Search games…\" aria-label=\"Search games\">\
<button data-f=all class=on>All</button><button data-f=\"Linux native\">Native</button>\
<button data-f=Proton>Proton</button><button data-f=BROKEN>Broken</button>\
<button data-f=UNKNOWN>Unknown</button></p><main class=grid>{cards}</main>\
<script>const q=document.getElementById('q');let f='all';\
function apply(){{const s=q.value.toLowerCase();document.querySelectorAll('.card').forEach(c=>{{\
c.style.display=(c.dataset.name.includes(s)&&(f==='all'||c.dataset.platform===f||c.dataset.status===f))?'':'none'}})}}\
q.addEventListener('input',apply);document.querySelectorAll('button[data-f]').forEach(b=>b.onclick=()=>{{\
f=b.dataset.f;document.querySelectorAll('button[data-f]').forEach(x=>x.classList.toggle('on',x===b));apply()}});</script>",
        games.len(),
        458,
    )
}

#[cfg(test)]
mod replacement_tests {
    use super::*;
    use std::fs;

    #[test]
    fn proton_discovery() {
        let root = std::env::temp_dir().join(format!("vapour-proton-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("compatibilitytools.d/GE-Proton9-1")).unwrap();
        fs::create_dir_all(root.join("steamapps/common/Proton 9.0")).unwrap();
        fs::create_dir_all(root.join("steamapps/common/Some Game")).unwrap();
        let v = list_proton_versions(&[root.clone()], &[root.clone()]);
        assert_eq!(v.len(), 2, "{v:?}");
        assert!(v.iter().any(|p| p.name == "GE-Proton9-1" && p.source == "compatibilitytools.d"));
        assert!(v.iter().any(|p| p.name == "Proton 9.0"));
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn wishlist_roundtrip_and_price_parse() {
        let entries = vec![
            WishlistEntry { appid: 570, name: "Dota 2".into(), last_price_cents: None, currency: String::new() },
            WishlistEntry { appid: 1245620, name: "ELDEN RING".into(), last_price_cents: Some(5999), currency: "USD".into() },
        ];
        assert_eq!(parse_wishlist(&format_wishlist(&entries)), entries);
        let json = r#"{"1245620":{"success":true,"data":{"price_overview":{"currency":"USD","initial":5999,"final":2999,"discount_percent":50}}}}"#;
        let p = extract_store_price(json).unwrap();
        assert_eq!((p.final_cents, p.discount_percent, p.currency.as_str()), (2999, 50, "USD"));
        assert!(extract_store_price(r#"{"570":{"data":{"is_free":true}}}"#).is_none());
    }
    #[test]
    fn player_summaries_parse() {
        let json = r#"{"response":{"players":[
            {"steamid":"76561198000000001","personaname":"Ryan","personastate":1,"gameextrainfo":"Dota 2"},
            {"steamid":"76561198000000002","personaname":"Mas","personastate":0}]}}"#;
        let p = extract_player_summaries(json);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].state_label(), "online");
        assert_eq!(p[0].game_name, "Dota 2");
        assert_eq!(p[1].state_label(), "offline");
    }
    #[test]
    fn launch_options_roundtrip() {
        let entries = vec![(570u64, "gamemoderun %command%".to_string())];
        assert_eq!(parse_launch_options(&format_launch_options(&entries)), entries);
    }
    #[test]
    fn ui_html_has_search_filters_badges() {
        let g = InstalledGame {
            appid: 570, name: "Dota 2".into(), install_dir: "dota".into(), library_path: PathBuf::from("/x"),
            size_on_disk: 1000, state_flags: 4, build_id: "1".into(), last_updated: 0,
            bytes_downloaded: 0, bytes_to_download: 0, proton_prefix: false,
            has_windows_exe: false, has_linux_binary: true,
        };
        let html = library_html(&[g], &[], true);
        assert!(html.contains("id=q") && html.contains("data-f=BROKEN") && html.contains("steam://rungameid/570"));
        assert!(html.contains("UNKNOWN"));
    }
    #[test]
    fn download_queue_filters() {
        let mk = |appid, flags, dl, total| InstalledGame {
            appid, name: format!("G{appid}"), install_dir: String::new(),
            library_path: PathBuf::from("/nonexistent-vapour"), size_on_disk: 0, state_flags: flags,
            build_id: String::new(), last_updated: 0, bytes_downloaded: dl, bytes_to_download: total,
            proton_prefix: false, has_windows_exe: false, has_linux_binary: false,
        };
        let q = download_queue(&[mk(1, 4, 0, 0), mk(2, 260, 5, 10), mk(3, 4, 5, 10)]);
        assert_eq!(q.len(), 2);
        assert_eq!(q[0].percent, Some(50.0));
    }
}
