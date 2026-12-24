use super::FileEntry;
use crate::sources::is_text_file;
use ignore::{WalkBuilder, overrides::OverrideBuilder};
use std::{
    collections::HashSet,
    env, fs,
    path::{Path, PathBuf},
};

fn build_file_entry(abs: &str, home: &str, is_dir: bool) -> Option<FileEntry> {
    let clean = abs.trim_end_matches('/');
    if clean.is_empty() {
        return None;
    }
    let path = Path::new(clean);
    let name = path.file_name()?.to_string_lossy().to_string();
    let rel_path = if !home.is_empty() && path.starts_with(home) {
        format!("~{}", &clean[home.len()..])
    } else {
        clean.to_string()
    };
    let parent_rel = path
        .parent()
        .map(|p| {
            let ps = p.to_string_lossy();
            if !home.is_empty() && p.starts_with(home) {
                let tail = &ps[home.len()..];
                if tail.is_empty() {
                    "~".to_string()
                } else {
                    format!("~{tail}")
                }
            } else {
                ps.to_string()
            }
        })
        .unwrap_or_default();
    let ext = if is_dir {
        String::new()
    } else {
        path.extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string()
    };
    let is_text = !is_dir && is_text_file(&name, &ext);
    Some(FileEntry::new(
        name,
        rel_path,
        parent_rel,
        clean.to_string(),
        is_dir,
        is_text,
        ext,
    ))
}

// Paths only. Contents are loaded separately for the selected preview.
#[derive(Default)]
pub struct FileIndex {
    pub entries: Vec<FileEntry>,
    pub warning: Option<&'static str>,
}

// Directory-only globs prune the walk before it descends. Avoid ambiguous
// names like bin, lib, env and packages: they often contain real source.
const FILE_EXCLUDES: &[&str] = &[
    // VCS, editor caches, generic build output.
    ".git/",
    ".hg/",
    ".svn/",
    ".cache/",
    ".idea/",
    "build/",
    "dist/",
    "target/",
    "cmake-build-*/",
    "CMakeFiles/",
    "_build/",
    "bazel-out/",
    "bazel-bin/",
    // JavaScript, web frameworks and generated test artifacts.
    "node_modules/",
    "bower_components/",
    ".pnpm-store/",
    ".yarn/cache/",
    ".next/",
    ".nuxt/",
    ".svelte-kit/",
    ".angular/",
    ".turbo/",
    ".parcel-cache/",
    ".vite/",
    "coverage/",
    "playwright-report/",
    "storybook-static/",
    // Language dependency stores, virtual environments and toolchains.
    "**/go/pkg/mod/",
    "**/go/pkg/sumdb/",
    "vendor/",
    ".cargo/registry/",
    ".rustup/",
    ".venv/",
    "venv/",
    "__pycache__/",
    "site-packages/",
    "*.egg-info/",
    ".tox/",
    ".pytest_cache/",
    ".mypy_cache/",
    ".ruff_cache/",
    "miniconda3/",
    "anaconda3/",
    ".gradle/",
    ".m2/repository/",
    ".dart_tool/",
    ".pub-cache/",
    ".terraform/",
    "Pods/",
    "DerivedData/",
    "**/Android/Sdk/",
    "**/obj/Debug/",
    "**/obj/Release/",
];

pub fn probe_files(roots: &[String], excludes: &[String]) -> FileIndex {
    let home = env::var("HOME").unwrap_or_default();
    let mut index = FileIndex::default();
    let mut seen = HashSet::new();
    let mut roots = roots.to_vec();
    if roots.is_empty() && !home.is_empty() {
        roots.push(home.clone());
        let dot = format!("{home}/.dotfiles");
        if Path::new(&dot).is_dir() {
            roots.push(dot);
        }
    }
    if roots.is_empty() {
        index.warning = Some("Set an absolute file root in Home Manager.");
    }
    for root in roots {
        let path = Path::new(&root);
        if !path.is_absolute() || fs::read_dir(path).is_err() {
            index.warning = Some("Cannot read a file root. Check fileRoots and permissions.");
            continue;
        }
        // A bad user pattern must not silently expose files it was meant to hide.
        let mut rules = OverrideBuilder::new(path);
        for pattern in FILE_EXCLUDES
            .iter()
            .copied()
            .chain(excludes.iter().map(String::as_str))
        {
            if rules.add(&format!("!{pattern}")).is_err() {
                return FileIndex {
                    entries: Vec::new(),
                    warning: Some("Invalid fileExcludes pattern."),
                };
            }
        }
        let Ok(overrides) = rules.build() else {
            return FileIndex {
                entries: Vec::new(),
                warning: Some("Cannot compile fileExcludes patterns."),
            };
        };
        let mut walk = WalkBuilder::new(path);
        walk.follow_links(false)
            .hidden(true)
            .overrides(overrides)
            .add_custom_ignore_filename(".fdignore");
        // Preserve the per-user ignore list used by the former fd backend.
        let global = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(&home).join(".config"))
            .join("fd/ignore");
        if global.is_file() && walk.add_ignore(global).is_some() {
            index.warning = Some("Incomplete index. Check your fd ignore file.");
        }
        for result in walk.build() {
            let Ok(item) = result else {
                index.warning = Some("Incomplete index. Check permissions and fileExcludes.");
                continue;
            };
            if item.error().is_some() {
                index.warning = Some("Incomplete index. Check ignore patterns.");
            }
            if item.depth() == 0 {
                continue;
            }
            let Some(kind) = item.file_type() else {
                continue;
            };
            if !(kind.is_dir() || kind.is_file()) {
                continue;
            }
            let Some(raw) = item.path().to_str() else {
                continue;
            };
            if seen.insert(raw.to_owned())
                && let Some(entry) = build_file_entry(raw, &home, kind.is_dir())
            {
                index.entries.push(entry);
            }
        }
    }
    index
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::{FileMatcher, match_files};
    #[test]
    fn files_survive_depth_and_count_limits_without_leaking_exclusions() {
        let root = env::temp_dir().join(format!("dasi-index-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let deep = root.join("a/b/c/d/e/f/g");
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("Invoice 2026.txt"), b"").unwrap();
        for name in [
            "target",
            "project/node_modules",
            "private",
            ".cache",
            ".git",
            "go/pkg/mod/github.com/example",
            "app/vendor",
            "app/venv/lib",
            "app/__pycache__",
            "app/dist",
            "app/cmake-build-debug",
            "Android/Sdk/platforms",
            "app/obj/Debug",
        ] {
            let dir = root.join(name);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("secret.txt"), b"").unwrap();
        }
        for name in [
            "go/src/demo/main.go",
            "app/src/bin/demo.rs",
            "app/vendor.lock",
            "app/src/build",
        ] {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"").unwrap();
        }
        for i in 0..3010 {
            fs::write(root.join(format!("invoice-{i}.txt")), b"").unwrap();
        }
        let roots = vec![root.display().to_string(), deep.display().to_string()];
        let index = probe_files(&roots, &["private".into()]);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(index.warning, None);
        assert_eq!(index.entries.iter().filter(|e| !e.is_dir).count(), 3015);
        assert!(!index.entries.iter().any(|e| e.name == "secret.txt"));
        assert_eq!(
            match_files(&index.entries, "invoice 2026.txt", &[])[0].name,
            "Invoice 2026.txt"
        );
        assert_eq!(match_files(&index.entries, "invoice", &[]).len(), 80);
        let mut polls = 0;
        assert!(
            FileMatcher::new(index.entries.as_slice())
                .match_until("invoice", &[], || {
                    polls += 1;
                    polls == 2
                })
                .is_none()
        );
        assert_eq!(polls, 2);
        assert!(probe_files(&roots, &[]).warning.is_some());
    }

    #[test]
    #[ignore = "manual native traversal benchmark: reads default search roots"]
    fn measure_default_file_index() {
        let mut times = Vec::new();
        for round in 0..11 {
            let start = std::time::Instant::now();
            let index = probe_files(&[], &[]);
            let count = index.entries.len();
            let matcher = FileMatcher::new(index.entries);
            std::hint::black_box(&matcher);
            let elapsed = start.elapsed();
            assert_eq!(index.warning, None);
            if round == 0 {
                println!("{count} paths, initial scan and keys {elapsed:?}");
            } else {
                times.push(elapsed);
            }
        }
        times.sort_unstable();
        println!("warm scans: median {:?}, max {:?}", times[4], times[9]);
    }

    #[test]
    fn ignores_hidden_files_repo_rules_and_links() {
        let root = env::temp_dir().join(format!("dasi-walk-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join(".git")).unwrap();
        for (rule, file) in [
            (".gitignore", "repo.tmp"),
            (".ignore", "ignored.tmp"),
            (".fdignore", "old.tmp"),
        ] {
            fs::write(root.join(rule), file).unwrap();
            fs::write(root.join(file), b"").unwrap();
        }
        fs::write(root.join(".hidden"), b"").unwrap();
        fs::write(root.join("visible.txt"), b"").unwrap();
        std::os::unix::fs::symlink(&root, root.join("loop")).unwrap();
        let roots = [root.display().to_string()];
        let files = probe_files(&roots, &[]);
        let invalid = probe_files(&roots, &["[".into()]);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(files.entries.len(), 1);
        assert_eq!(files.entries[0].name, "visible.txt");
        assert!(invalid.entries.is_empty() && invalid.warning.is_some());
    }
}
