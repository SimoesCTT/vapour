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
        .args(["-fsSL", "--max-time", "20", "-A", "Vapour/0.1.0 (clean-room Rust Steam client)", url])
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
