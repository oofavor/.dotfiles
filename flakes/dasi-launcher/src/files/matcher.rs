use super::FileEntry;
use memchr::memmem::Finder;
use nucleo_matcher::{
    Config, Matcher, Utf32Str,
    pattern::{AtomKind, CaseMatching, Normalization, Pattern},
};
use std::{borrow::Cow, ops::Range};

const MAX_FILE_RESULTS: usize = 80;

// A compact, sequential scan of folded names and paths avoids chasing all the
// display strings. Only the final 80 results need to read the full FileEntry.
struct Key {
    path: Range<usize>,
    name: Range<usize>,
    name_mask: u64,
    dir_mask: u64,
    depth: u16,
}

// Collisions only admit extra candidates. Never use this as a positive match.
fn bit(b: u8) -> u64 {
    // Keep digits, letters and common path punctuation in distinct buckets.
    let shift = match b {
        b'a'..=b'z' => b - b'a',
        b'0'..=b'9' => 26 + b - b'0',
        b'.' => 36,
        b'/' => 37,
        b'-' => 38,
        b'_' => 39,
        _ => 40 + b % 24,
    };
    1u64 << shift
}
fn mask(text: &str) -> u64 {
    text.bytes().fold(0, |bits, b| bits | bit(b))
}

struct Scorer {
    matcher: Matcher,
    scratch: Vec<char>,
}

impl Scorer {
    fn fuzzy(&mut self, pattern: &Pattern, text: &str) -> Option<u32> {
        pattern.score(Utf32Str::new(text, &mut self.scratch), &mut self.matcher)
    }
}

struct Query<'a> {
    text: &'a str,
    finder: Finder<'a>,
    first: u64,
    pattern: Pattern,
    // Only single literal ASCII terms can use the byte filter and narrowing.
    literal: bool,
    mask: u64,
    length: u32,
}

impl<'a> Query<'a> {
    fn new(text: &'a str) -> Self {
        let literal = !text.is_empty()
            && text.is_ascii()
            && !text.bytes().any(|b| b.is_ascii_whitespace() || b == b'\\');
        Self {
            text,
            finder: Finder::new(text),
            first: if literal { bit(text.as_bytes()[0]) } else { 0 },
            pattern: Pattern::new(
                text,
                CaseMatching::Respect,
                Normalization::Never,
                AtomKind::Fuzzy,
            ),
            literal,
            mask: if literal { mask(text) } else { 0 },
            length: text.chars().count().max(1) as u32,
        }
    }

    // Lower tiers always win. Depth and path length only break ties within a tier.
    fn score(&self, key: &Key, folded: &str, scorer: &mut Scorer) -> Option<(u8, u32)> {
        let q = self.text;
        let penalty = |quality: u32| u32::MAX - quality.saturating_mul(16) / self.length;
        if key.name_mask & self.mask == self.mask {
            let name = &folded[key.name.clone()];
            if let Some(rest) = name.strip_prefix(q) {
                let tier = if rest.is_empty() {
                    0
                } else if rest.starts_with('.') && !rest[1..].contains('.') {
                    1
                } else {
                    2
                };
                return Some((tier, 0));
            }
            // Equal-length single terms can only match exactly, already checked.
            if !self.literal || q.len() < name.len() {
                if let Some(pos) = self.finder.find(name.as_bytes()) {
                    let boundary = name[..pos]
                        .chars()
                        .next_back()
                        .is_none_or(|c| !c.is_alphanumeric());
                    return Some((if boundary { 3 } else { 4 }, pos as u32));
                }
                if (!self.literal || subsequence(q.as_bytes(), name.as_bytes()))
                    && let Some(score) = scorer.fuzzy(&self.pattern, name)
                {
                    return Some((5, penalty(score)));
                }
            }
        }
        // If a literal subsequence isn't in the name, its first character must
        // occur before the name. The whole path still gets scored for split hits.
        if self.literal && key.dir_mask & self.first == 0 {
            return None;
        }
        let path = &folded[key.path.clone()];
        if self.finder.find(path.as_bytes()).is_some() {
            return Some((6, 0));
        }
        if self.literal && !subsequence(q.as_bytes(), path.as_bytes()) {
            return None;
        }
        scorer
            .fuzzy(&self.pattern, path)
            .map(|score| (7, penalty(score)))
    }
}

fn subsequence(needle: &[u8], hay: &[u8]) -> bool {
    if needle.len() > hay.len() {
        return false;
    }
    let mut i = 0;
    for &b in hay {
        if b == needle[i] {
            i += 1;
            if i == needle.len() {
                return true;
            }
        }
    }
    false
}

// (match tier, within-tier cost, depth, path length), source row
// Keep the full set of matching row IDs separately from the top-k ranking.
type Ranked = ((u8, u32, u16, usize), usize);

// The candidate cache and its entries have one lifetime. A replacement scan
// creates a new matcher, even when it happens to contain the same row count.
pub struct FileMatcher<'a> {
    entries: Cow<'a, [FileEntry]>,
    folded: String,
    keys: Vec<Key>,
    scorer: Scorer,
    previous: String,
    candidates: Vec<usize>,
    next: Vec<usize>,
    ranked: Vec<Ranked>,
}

impl<'a> FileMatcher<'a> {
    pub fn new(entries: impl Into<Cow<'a, [FileEntry]>>) -> Self {
        let entries = entries.into();
        let mut folded = String::with_capacity(entries.iter().map(|e| e.rel_path.len()).sum());
        let mut keys = Vec::with_capacity(entries.len());
        for entry in entries.iter() {
            let start = folded.len();
            push_lower(&mut folded, &entry.rel_path);
            let path = start..folded.len();
            let name = if entry.name.is_ascii() && entry.rel_path.ends_with(&entry.name) {
                path.end - entry.name.len()..path.end
            } else {
                let offset = folded.len();
                push_lower(&mut folded, &entry.name);
                offset..folded.len()
            };
            let parent_end = if name.end == path.end {
                name.start
            } else {
                path.end
            };
            keys.push(Key {
                dir_mask: mask(&folded[start..parent_end]),
                name_mask: mask(&folded[name.clone()]),
                path,
                name,
                depth: entry.depth,
            });
        }
        Self {
            entries,
            keys,
            folded,
            scorer: Scorer {
                matcher: Matcher::new(Config::DEFAULT.match_paths()),
                scratch: Vec::new(),
            },
            previous: String::new(),
            candidates: vec![],
            next: vec![],
            ranked: vec![],
        }
    }

    pub fn match_until(
        &mut self,
        q: &str,
        recent_dirs: &[String],
        mut superseded: impl FnMut() -> bool,
    ) -> Option<Vec<FileEntry>> {
        let query = Query::new(q);
        let narrow = query.literal
            && !self.previous.is_empty()
            && q.len() > self.previous.len()
            && q.starts_with(&self.previous);
        let count = if narrow {
            self.candidates.len()
        } else {
            self.keys.len()
        };
        self.next.clear();
        self.ranked.clear();
        for offset in 0..count {
            if offset % 256 == 0 && superseded() {
                return None;
            }
            let i = if narrow {
                self.candidates[offset]
            } else {
                offset
            };
            let key = &self.keys[i];
            if (key.dir_mask | key.name_mask) & query.mask != query.mask {
                continue;
            }
            let (tier, penalty, depth) = if q.is_empty() {
                let entry = &self.entries[i];
                let recent = recent_dirs.iter().position(|p| p == &entry.abs_path);
                let normal = u32::from(key.depth) * 8 + u32::from(entry.is_dir) * 3 + 20;
                (0, recent.map_or(normal, |n| n as u32 * 2), 0)
            } else {
                let Some((tier, penalty)) = query.score(key, &self.folded, &mut self.scorer) else {
                    continue;
                };
                if query.literal {
                    self.next.push(i);
                }
                (tier, penalty, key.depth)
            };
            self.ranked
                .push(((tier, penalty, depth, key.path.len()), i));
        }
        if superseded() {
            return None;
        }
        // Never narrow from the displayed top 80 or a cancelled partial pass.
        self.previous.clear();
        if query.literal {
            self.previous.push_str(q);
        }
        std::mem::swap(&mut self.candidates, &mut self.next);
        let cmp = |a: &Ranked, b: &Ranked| {
            a.0.cmp(&b.0).then_with(|| {
                self.folded[self.keys[a.1].path.clone()]
                    .cmp(&self.folded[self.keys[b.1].path.clone()])
                    .then_with(|| self.entries[a.1].abs_path.cmp(&self.entries[b.1].abs_path))
            })
        };
        if self.ranked.len() > MAX_FILE_RESULTS {
            self.ranked.select_nth_unstable_by(MAX_FILE_RESULTS, cmp);
            self.ranked.truncate(MAX_FILE_RESULTS);
        }
        self.ranked.sort_unstable_by(cmp);
        Some(
            self.ranked
                .iter()
                .map(|&(_, i)| self.entries[i].clone())
                .collect(),
        )
    }
}

fn push_lower(buf: &mut String, text: &str) {
    if text.is_ascii() {
        let start = buf.len();
        buf.push_str(text);
        buf[start..].make_ascii_lowercase();
    } else {
        buf.push_str(&text.to_lowercase());
    }
}

pub fn match_files(entries: &[FileEntry], q: &str, recent_dirs: &[String]) -> Vec<FileEntry> {
    FileMatcher::new(entries)
        .match_until(q, recent_dirs, || false)
        .expect("non-cancellable search")
}

#[cfg(test)]
fn rank(
    entries: &[FileEntry],
    q: &str,
    recent_dirs: &[String],
    mut superseded: impl FnMut() -> bool,
    mut score_entry: impl FnMut(&FileEntry) -> Option<f64>,
) -> Option<Vec<FileEntry>> {
    let mut scored: Vec<(f64, &FileEntry)> =
        Vec::with_capacity(if q.is_empty() { entries.len() } else { 256 });
    for (i, entry) in entries.iter().enumerate() {
        if i % 256 == 0 && superseded() {
            return None;
        }
        let score = if q.is_empty() {
            let depth_pen = entry.depth as f64 * 4.0;
            let dir_bias = if entry.is_dir { 1.5 } else { 0.0 };
            let recent = recent_dirs.iter().position(|p| *p == entry.abs_path);
            Some(recent.map_or(depth_pen + dir_bias, |i| i as f64 - 10.))
        } else {
            score_entry(entry).map(|s| {
                let name_bonus = if entry.name_lower == q {
                    -1000.
                } else if entry.name_lower.contains(q) {
                    -8.0
                } else {
                    0.0
                };
                let depth_pen = entry.depth as f64 * 0.6;
                s + name_bonus + depth_pen
            })
        };
        if let Some(sc) = score {
            scored.push((sc, entry));
        }
    }
    let cmp = |a: &(f64, &FileEntry), b: &(f64, &FileEntry)| {
        a.0.total_cmp(&b.0)
            .then_with(|| a.1.rel_path.len().cmp(&b.1.rel_path.len()))
            .then_with(|| a.1.abs_path.cmp(&b.1.abs_path))
    };
    if superseded() {
        return None;
    }
    if scored.len() > MAX_FILE_RESULTS {
        scored.select_nth_unstable_by(MAX_FILE_RESULTS, cmp);
        scored.truncate(MAX_FILE_RESULTS);
    }
    scored.sort_by(cmp);

    Some(scored.into_iter().map(|(_, entry)| entry.clone()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str) -> FileEntry {
        let (parent, name) = path.rsplit_once('/').unwrap();
        FileEntry::new(
            name.into(),
            path.into(),
            parent.into(),
            path.into(),
            false,
            true,
            "txt".into(),
        )
    }

    #[test]
    fn filters_preserve_split_and_reordered_terms() {
        let files = [
            file("/src/main.rs"),
            file("/project/Отчёт 2026.txt"),
            file("/foo/bar.md"),
        ];
        for (q, name) in [
            ("srcmain", "main.rs"),
            ("rs src", "main.rs"),
            ("отчёт project", "Отчёт 2026.txt"),
            ("foo/bar", "bar.md"),
            ("fbr", "bar.md"),
        ] {
            let rows = match_files(&files, q, &[]);
            assert_eq!(rows.first().map(|x| x.name.as_str()), Some(name), "{q}");
        }
    }

    #[test]
    fn filename_relevance_beats_location_and_shallow_noise() {
        let entries = [
            file("/a/myhandler.rs"),
            file("/a/handler/notes.txt"),
            file("/a/b/c/d/e/f/g/h/i/j/k/l/m/n/o/p/handler.rs"),
            file("/a/task_handler.rs"),
            file("/a/handler-utils.rs"),
            file("/a/handler"),
        ];
        let names: Vec<_> = match_files(&entries, "handler", &[])
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert_eq!(
            names,
            [
                "handler",
                "handler.rs",
                "handler-utils.rs",
                "task_handler.rs",
                "myhandler.rs",
                "notes.txt"
            ]
        );
    }

    #[test]
    fn every_edit_agrees_with_a_fresh_search_even_beyond_the_visible_limit() {
        let mut entries: Vec<_> = (0..400)
            .map(|i| file(&format!("/code/module_{i:03}.rs")))
            .collect();
        entries.push(file("/docs/Отчёт 2026.txt"));
        let mut matcher = FileMatcher::new(entries.as_slice());
        for query in [
            "mod",
            "module_",
            "module_3",
            "module_399",
            "module_",
            "mdl",
            "mdl3",
            "nothing",
            "nothing!",
            "",
            "отч",
            "отчёт 2026",
            "docs 2026",
            "code/module_2",
        ] {
            let incremental = matcher.match_until(query, &[], || false).unwrap();
            assert_eq!(incremental, match_files(&entries, query, &[]), "{query}");
            if query == "module_399" {
                assert_eq!(incremental[0].name, "module_399.rs");
            }
        }
        assert!(matcher.match_until("module", &[], || true).is_none());
        assert_eq!(
            matcher.match_until("module_399", &[], || false).unwrap()[0].name,
            "module_399.rs"
        );
    }
    #[test]
    fn exact_prefix_fuzzy_and_path_matches_are_ordered() {
        let entries = [
            file("/demo/other"),
            file("/tmp/deep-model"),
            file("/tmp/demo.txt"),
            file("/tmp/Demo"),
        ];
        let names: Vec<_> = match_files(&entries, "demo", &[])
            .into_iter()
            .map(|f| f.name)
            .collect();
        assert_eq!(names, ["Demo", "demo.txt", "deep-model", "other"]);
        assert_eq!(match_files(&entries, "demo other", &[])[0].name, "other");
    }

    #[test]
    fn symbols_are_literal_and_unicode_uses_the_same_buffer_repeatedly() {
        let entries = [
            file("/tmp/f!oo^bar$.txt"),
            file("/tmp/foo.txt"),
            file("/tmp/Отчёт.txt"),
        ];
        let mut matcher = FileMatcher::new(entries.as_slice());
        for (q, name) in [
            ("!oo", "f!oo^bar$.txt"),
            ("отч", "Отчёт.txt"),
            ("^bar$", "f!oo^bar$.txt"),
            ("чёт", "Отчёт.txt"),
        ] {
            let found = matcher.match_until(q, &[], || false).unwrap();
            assert_eq!(found.len(), 1, "{q}");
            assert_eq!(found[0].name, name);
        }
    }

    #[test]
    fn empty_query_prefers_recent_directories_then_shallow_paths() {
        let mut entries = [file("/a"), file("/deep/a/b"), file("/deep/c/d")];
        entries[2].is_dir = true;
        let found = match_files(&entries, "", &["/deep/c/d".into()]);
        assert_eq!(found[0].abs_path, "/deep/c/d");
        assert_eq!(found[1].abs_path, "/a");
    }

    #[test]
    #[ignore = "manual latency comparison; no filesystem or host data"]
    fn compare_file_matchers() {
        use crate::fuzzy::PreparedQuery;
        use std::{hint::black_box, time::Instant};

        for n in [2_000, 100_000] {
            let entries: Vec<_> = (0..n)
                .map(|i| {
                    file(&format!(
                        "~/code/pkg_{}/src/module_{i:05}_handler.rs",
                        i % 64
                    ))
                })
                .collect();
            let mut native = FileMatcher::new(entries.as_slice());
            for q in [
                "module",
                "handler",
                "mdl042",
                "pkg_12/src",
                "notfound",
                "module_00042_handler.rs",
            ] {
                let mut samples = [Vec::new(), Vec::new()];
                for round in 0..22 {
                    for slot in [round % 2, 1 - round % 2] {
                        let start = Instant::now();
                        let rows = if slot == 0 {
                            let old = PreparedQuery::new(q);
                            rank(
                                &entries,
                                q,
                                &[],
                                || false,
                                |e| old.score_lower(&[&e.name_lower, &e.rel_path_lower]),
                            )
                        } else {
                            native.match_until(q, &[], || false)
                        };
                        black_box(rows.unwrap());
                        if round >= 2 {
                            samples[slot].push(start.elapsed());
                        }
                    }
                }
                for (label, times) in ["legacy", "hybrid"].into_iter().zip(&mut samples) {
                    times.sort_unstable();
                    println!(
                        "{n} paths {q:?} {label}: p50={:?} p95={:?}",
                        times[9], times[18]
                    );
                }
            }
            // Alternate complete typing traces, not just repeated identical queries.
            let mut independent = FileMatcher::new(entries.as_slice());
            let prefixes = ["mdl0", "mdl04", "mdl042", "mdl042h", "mdl042hr"];
            let mut samples = [Vec::new(), Vec::new()];
            for round in 0..12 {
                let mut results = [Vec::new(), Vec::new()];
                for slot in [round % 2, 1 - round % 2] {
                    let search = if slot == 0 {
                        &mut independent
                    } else {
                        &mut native
                    };
                    let start = Instant::now();
                    for q in prefixes {
                        if slot == 0 {
                            search.previous.clear();
                        }
                        results[slot].push(search.match_until(q, &[], || false).unwrap());
                    }
                    if round >= 2 {
                        samples[slot].push(start.elapsed());
                    }
                }
                assert_eq!(results[0], results[1]);
            }
            for (label, times) in ["full", "incremental"].into_iter().zip(&mut samples) {
                times.sort_unstable();
                println!("{n} paths five keystrokes {label}: median {:?}", times[4]);
            }
        }
    }
}
