use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::state::{AsyncRequest, LauncherItem, LauncherState, Mode};

#[derive(Clone, Debug, Deserialize)]
pub struct WebEngine {
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum CustomCommand {
    Legacy(Vec<String>),
    Named {
        id: String, name: String, argv: Vec<String>,
        #[serde(default)] icon: String,
        #[serde(default)] keywords: Vec<String>,
        #[serde(default)] confirm: bool,
    },
}

#[derive(Clone, Debug, Deserialize)]
pub struct Quicklink {
    pub name: String,
    pub destination: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Config {
    #[serde(rename = "globalFiles")]
    global_files: bool,
    snippets: BTreeMap<String, String>,
    #[serde(rename = "compositorKeys")]
    compositor_keys: BTreeMap<String, String>,
    quicklinks: BTreeMap<String, Quicklink>,
    #[serde(rename = "fileExcludes")]
    file_excludes: Vec<String>,
    #[serde(rename = "fileRoots")]
    file_roots: Vec<String>,
    favorites: Vec<String>,
    aliases: HashMap<String, String>,
    commands: BTreeMap<String, CustomCommand>,
    vault: BTreeMap<String, String>,
    #[serde(rename = "webOpenCommand")]
    web_open_command: Vec<String>,
    #[serde(rename = "webEngines")]
    web_engines: Vec<WebEngine>,
    #[serde(rename = "webSearches")]
    web_searches: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    #[serde(skip)]
    pub global_files: bool,
    #[serde(skip)]
    pub snippets: BTreeMap<String, String>,
    #[serde(skip)]
    pub compositor_keys: BTreeMap<String, String>,
    #[serde(skip)]
    pub quicklinks: BTreeMap<String, Quicklink>,
    #[serde(skip)]
    pub file_excludes: Vec<String>,
    #[serde(skip)]
    pub file_roots: Vec<String>,
    pub favorites: Vec<String>,
    configured: Vec<String>,
    pub hidden: HashSet<String>,
    pub aliases: HashMap<String, String>,
    #[serde(skip)]
    pub managed: HashMap<String, String>,
    #[serde(skip)]
    pub commands: BTreeMap<String, CustomCommand>,
    #[serde(skip)]
    pub vault: BTreeMap<String, String>,
    #[serde(skip)]
    pub web_open_command: Vec<String>,
    #[serde(skip)]
    pub web_engines: Vec<WebEngine>,
    #[serde(skip)]
    pub web_searches: BTreeMap<String, String>,
    // Newest first. Only successful selections contribute to search history.
    recent: Vec<(String, String, u64)>,
    reset: HashSet<String>,
    since: u64,
    #[serde(skip)]
    read_only: bool,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Only learned scores are frozen. Explicit pins, aliases and hiding stay live.
#[derive(Default)]
pub(crate) struct Ranking {
    base: HashMap<String, f64>,
    queries: HashMap<String, HashMap<String, f64>>,
}

impl Ranking {
    pub(crate) fn score(&self, id: &str, query: &str) -> Option<f64> {
        let base = *self.base.get(id)?;
        let bonus = self.queries.get(query).and_then(|scores| scores.get(id)).copied().unwrap_or_default();
        Some((base + bonus).ln_1p() * 3.)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.base.is_empty()
    }

    pub(crate) fn reset(&mut self, id: &str) {
        self.base.remove(id);
        for scores in self.queries.values_mut() {
            scores.remove(id);
        }
    }
}

impl Preferences {
    pub fn load(usage: &Path, config: &Path) -> Self {
        let path = usage.with_file_name("preferences.json");
        let mut prefs = match fs::read(&path) {
            Ok(raw) => serde_json::from_slice(&raw).unwrap_or_else(|e| {
                eprintln!("Dasi cannot parse preferences, preserving file: {e}");
                Self {
                    read_only: true,
                    ..Self::default()
                }
            }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(e) => {
                eprintln!("Dasi cannot read preferences: {e}");
                Self {
                    read_only: true,
                    ..Self::default()
                }
            }
        };
        if prefs.since == 0 {
            prefs.since = now();
        }
        if let Ok(raw) = fs::read(config) {
            match serde_json::from_slice::<Config>(&raw) {
                Ok(c) => prefs.configure(c),
                Err(e) => eprintln!("Dasi cannot parse search config: {e}"),
            }
        }
        prefs
    }

    fn configure(&mut self, config: Config) {
        self.global_files = config.global_files;
        self.snippets = config.snippets;
        self.file_roots = config.file_roots;
        self.file_excludes = config.file_excludes;
        self.commands = config.commands;
        self.compositor_keys = config.compositor_keys;
        self.quicklinks = config.quicklinks.into_iter().filter(|(k, v)| {
            !k.is_empty() && !k.contains(char::is_whitespace) && !v.name.trim().is_empty()
                && (v.destination.starts_with("https://") ||
                    (v.destination.starts_with('/') && !v.destination.contains("{query}")))
        }).map(|(k, v)| (k.to_lowercase(), v)).collect();
        self.vault = config.vault;
        self.web_open_command = config.web_open_command;
        self.web_engines = config.web_engines.into_iter()
            .filter(|e| !e.name.trim().is_empty() && e.url.starts_with("https://") && e.url.contains("{query}"))
            .collect();
        self.web_searches = config.web_searches.into_iter()
            .filter(|(_, url)| url.starts_with("https://"))
            .map(|(key, url)| (key.to_lowercase(), url)).collect();
        self.managed = config
            .aliases
            .into_iter()
            .map(|(k, v)| (k.to_lowercase(), v))
            .collect();
        if self.configured != config.favorites {
            let mut pins = config.favorites.clone();
            for id in &self.favorites {
                if !self.configured.contains(id) && !pins.contains(id) {
                    pins.push(id.clone());
                }
            }
            self.configured = config.favorites;
            self.favorites = pins;
        }
    }

    pub fn save(&self, usage: &Path) -> io::Result<()> {
        if self.read_only {
            return Ok(());
        }
        let path = usage.with_file_name("preferences.json");
        fs::create_dir_all(path.parent().unwrap())?;
        let temp = path.with_extension(format!("tmp-{}", std::process::id()));
        let mut f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&temp)?;
        let result = (|| {
            f.write_all(&serde_json::to_vec(self)?)?;
            fs::rename(&temp, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }

    pub fn alias(&self, q: &str) -> Option<&String> {
        self.managed.get(q).or_else(|| self.aliases.get(q))
    }

    pub fn configured_pin(&self, id: &str) -> bool {
        self.configured.iter().any(|key| key == id)
    }

    pub fn shortcut_for(&self, id: &str) -> Option<&str> {
        self.managed.iter().filter(|(_, key)| key.as_str() == id).map(|(k, _)| k.as_str()).min()
            .or_else(|| self.aliases.iter().filter(|(alias, key)| key.as_str() == id && !self.managed.contains_key(*alias))
                .map(|(k, _)| k.as_str()).min())
    }

    pub fn needs_ssh(&self) -> bool {
        self.favorites
            .iter()
            .chain(self.aliases.values())
            .chain(self.managed.values())
            .any(|id| id.starts_with("ssh:") && !self.hidden.contains(id))
    }

    pub fn history(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (id, q, _) in &self.recent {
            if !q.is_empty() && !self.hidden.contains(id) && !out.contains(q) {
                out.push(q.clone());
            }
        }
        out
    }

    pub fn reset(&mut self, id: &str) {
        self.recent.retain(|(key, _, _)| key != id);
        if id.starts_with("app:") {
            self.reset.insert(id.into());
        }
    }

    fn record(&mut self, id: &str, query: &str, time: u64) {
        self.recent.insert(0, (id.into(), query.into(), time));
        self.recent.truncate(128);
    }

    pub(crate) fn ranking(&self, time: u64, usage: &HashMap<String, u32>) -> Ranking {
        let decay = |t| 0.5_f64.powf(time.saturating_sub(t) as f64 / (14. * 86400.));
        let mut ranking = Ranking::default();
        for (app, &count) in usage {
            let id = format!("app:{app}");
            if !self.reset.contains(&id) {
                ranking.base.insert(id, (count as f64).ln_1p().min(3.) * decay(self.since));
            }
        }
        for (id, query, when) in &self.recent {
            let weight = decay(*when);
            *ranking.base.entry(id.clone()).or_default() += weight;
            if !query.is_empty() {
                // An exact query gets ten times the normal history weight.
                let scores = ranking.queries.entry(query.clone()).or_default();
                *scores.entry(id.clone()).or_default() += 9. * weight;
            }
        }
        ranking
    }
}

impl LauncherItem {
    pub fn personal(&self) -> bool {
        matches!(
            self.key.split_once(':'),
            Some(("app" | "cmd" | "project" | "rex" | "ssh" | "mode" | "theme", _))
        )
    }
}

impl LauncherState {
    pub(crate) fn reset_ranking(&mut self, id: &str) {
        self.prefs.reset(id);
        self.ranking.reset(id);
    }

    pub fn save_preferences(&mut self) {
        self.pending_requests
            .push(AsyncRequest::SavePreferences(Box::new(self.prefs.clone())));
    }

    pub(crate) fn selection_record(&self, item: &LauncherItem) -> Option<(String, String)> {
        if self.qs.privacy
            || !item.personal()
            || item.key.starts_with("ssh:")
            || item.key.starts_with("rex:remote:")
        {
            return None;
        }
        let q = self.arg().to_lowercase();
        // Keep only recognizable root searches, never titles, paths or free-form input.
        let query = if self.mode() == Mode::Search
            && !q.is_empty()
            && q.len() <= 32
            && q.chars().all(|c| c.is_alphanumeric() || c == '-')
            && (crate::fuzzy::fuzzy_score(&q, &[&item.name]).is_some()
                || self.prefs.alias(&q) == Some(&item.key))
            && !item.key.starts_with("project:")
        {
            &q
        } else {
            ""
        };
        Some((item.key.clone(), query.to_owned()))
    }

    pub(crate) fn learn_selection(&mut self, (key, query): (String, String)) {
        if self.qs.privacy { return; }
        self.prefs.record(&key, &query, now());
        self.save_preferences();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_and_ranking() {
        let mut p = Preferences::default();
        p.record("app:a", "g", 10);
        p.record("app:a", "g", 11);
        p.record("app:b", "b", 12);
        let score = |p: &Preferences, q, t| p.ranking(t, &HashMap::new()).score("app:a", q).unwrap();
        assert!(score(&p, "g", 12) > score(&p, "b", 12));
        assert!(score(&p, "g", 12) > score(&p, "g", 12 + 14 * 86400));
        assert_eq!(p.history(), ["b", "g"]);
        p.reset("app:a");
        assert!(
            p.ranking(12, &HashMap::from([("a".into(), 100)]))
                .score("app:a", "g").is_none()
        );
        p.hidden.insert("app:b".into());
        assert!(p.history().is_empty());
    }
    #[test]
    fn persistence_is_private_bounded_and_preserves_invalid_files() {
        use std::os::unix::fs::PermissionsExt;
        let dir =
            std::env::temp_dir().join(format!("dasi-prefs-{}-{}", std::process::id(), now()));
        fs::create_dir(&dir).unwrap();
        let usage = dir.join("usage.json");
        let config = dir.join("search.json");
        let file = dir.join("preferences.json");
        let mut p = Preferences::load(&usage, &config);
        p.record("app:a", "first", 1);
        for t in 2..=129 {
            p.record("app:b", "recent", t);
        }
        p.save(&usage).unwrap();
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(Preferences::load(&usage, &config).history(), ["recent"]);
        fs::write(&file, b"{").unwrap();
        Preferences::load(&usage, &config).save(&usage).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"{");
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn managed_favorites_merge_and_preserve_local_order() {
        let mut p = Preferences::default();
        p.favorites.push("project:local".into());
        let config = || Config {
            favorites: vec!["mode:@".into()],
            ..Config::default()
        };
        p.configure(config());
        assert_eq!(p.favorites, ["mode:@", "project:local"]);
        p.favorites.reverse();
        p.configure(config());
        assert_eq!(p.favorites, ["project:local", "mode:@"]);
        p.configure(Config::default());
        assert_eq!(p.favorites, ["project:local"]);
    }
}

#[cfg(test)]
mod command_tests {
    use super::*;
    use crate::state::ItemAction;

    #[test]
    fn commands_and_links_preserve_argument_boundaries() {
        let mut s = LauncherState::fixture();
        let cfg = serde_json::from_str(r#"{
            "commands": {
                "Legacy": ["old"],
                "new": {"id":"stable", "name":"Rename me", "keywords":["zebra"],
                        "argv":["demo", "a b"], "confirm":true}
            },
            "quicklinks": {
                "docs":{"name":"Docs", "destination":"https://example.org/{query}"},
                "work":{"name":"Work", "destination":"/mock/a b"}
            }
        }"#).unwrap();
        s.prefs.configure(cfg);
        s.start("legacy");
        assert!(s.items.iter().any(|i| i.key == "cmd:custom:Legacy"));
        s.start("zebra");
        let row = s.items.iter().find(|i| i.key == "cmd:custom:stable").unwrap();
        assert!(row.confirm);
        assert!(matches!(&row.action, ItemAction::ExecDetached(a) if a.as_slice() == ["demo", "a b"]));
        s.start("docs C++ & café");
        assert!(matches!(&s.items[0].action, ItemAction::ExecDetached(a)
            if a.last().unwrap() == "https://example.org/C%2B%2B%20%26%20caf%C3%A9"));
        s.start("work");
        assert!(matches!(&s.items[0].action, ItemAction::ExecDetached(a) if a.as_slice() == ["xdg-open", "/mock/a b"]));
    }
}
