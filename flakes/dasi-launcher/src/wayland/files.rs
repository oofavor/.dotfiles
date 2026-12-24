//! One matcher, at most one refresh, and only the newest waiting query.
use crate::files::{FileEntry, FileIndex, FileMatcher};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub(super) struct Query {
    pub epoch: u64,
    pub text: String,
    pub recent: Vec<String>,
}

#[derive(Default)]
struct Pending {
    query: Option<Query>,
    replacement: Option<FileIndex>,
    warm: bool,
    refresh: bool,
}

impl Pending {
    fn ready(&self) -> bool {
        self.warm || self.query.is_some() || self.replacement.is_some()
    }
}

#[derive(Default)]
pub(super) struct Inbox {
    work: Mutex<Pending>,
    wake: Condvar,
}

impl Inbox {
    pub fn warm(&self) {
        self.work.lock().unwrap().warm = true;
        self.wake.notify_one();
    }

    pub fn submit(&self, query: Query, refresh: bool) {
        let mut pending = self.work.lock().unwrap();
        pending.refresh |= refresh;
        pending.query = Some(query);
        self.wake.notify_one();
    }

    fn take(&self) -> Pending {
        let guard = self.work.lock().unwrap();
        let mut guard = self.wake.wait_while(guard, |work| !work.ready()).unwrap();
        std::mem::take(&mut *guard)
    }

    pub fn run(
        self: Arc<Self>,
        scan: impl Fn() -> FileIndex + Send + Sync + 'static,
        max_age: Duration,
        mut publish: impl FnMut(u64, Vec<FileEntry>, Option<&'static str>, bool) -> bool,
    ) {
        let scan = Arc::new(scan);
        // No filesystem work until the first query or a privacy-safe idle warmup.
        let mut matcher = FileMatcher::new(Vec::new());
        let mut warning = None;
        let mut loaded: Option<Instant> = None;
        let mut replay: Option<Query> = None;
        loop {
            let next = self.take();
            if next.warm && next.query.is_none() && next.replacement.is_none() {
                if loaded.is_none() {
                    let index = scan();
                    warning = index.warning;
                    matcher = FileMatcher::new(index.entries);
                    loaded = Some(Instant::now());
                }
                continue;
            }
            // A new query always takes priority over replaying the previous one.
            let Some(request) = next.query.or_else(|| replay.take()) else {
                continue;
            };
            let mut refreshing = replay.is_some();
            if let Some(replacement) = next.replacement {
                warning = replacement.warning;
                matcher = FileMatcher::new(replacement.entries);
                loaded = Some(Instant::now());
                refreshing = false;
            } else if loaded.is_none() {
                let index = scan();
                warning = index.warning;
                matcher = FileMatcher::new(index.entries);
                loaded = Some(Instant::now());
            } else if !refreshing && (next.refresh || loaded.is_some_and(|t| t.elapsed() >= max_age)) {
                let inbox = self.clone();
                let scan = scan.clone();
                // A failed spawn leaves the cached index usable. Retry on the next query.
                refreshing = thread::Builder::new()
                    .name("dasi-rescan".into())
                    .spawn(move || {
                        let replacement = scan();
                        inbox.work.lock().unwrap().replacement = Some(replacement);
                        inbox.wake.notify_one();
                    })
                    .is_ok();
            }
            let superseded = || {
                let work = self.work.lock().unwrap();
                work.query.is_some() || work.replacement.is_some()
            };
            let entries = matcher.match_until(&request.text, &request.recent, superseded);
            let epoch = request.epoch;
            replay = refreshing.then_some(request);
            if let Some(entries) = entries
                && !superseded()
                && !publish(epoch, entries, warning, refreshing)
            {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;

    #[test]
    fn blocked_refresh_serves_cached_queries_then_replays_only_the_latest() {
        let inbox = Arc::new(Inbox::default());
        let worker = inbox.clone();
        let (release, wait) = mpsc::channel();
        let wait = Mutex::new(wait);
        let (send, results) = mpsc::channel();
        let calls = Arc::new(AtomicUsize::new(0));
        let scans = calls.clone();
        let task = thread::spawn(move || {
            worker.run(
                move || {
                    let n = scans.fetch_add(1, Ordering::SeqCst);
                    if n > 0 {
                        wait.lock()
                            .unwrap()
                            .recv_timeout(Duration::from_secs(5))
                            .unwrap();
                    }
                    FileIndex {
                        entries: vec![],
                        warning: if n == 0 { Some("old") } else { None },
                    }
                },
                Duration::ZERO,
                |epoch, _, warning, refreshing| {
                    send.send((epoch, warning, refreshing)).unwrap();
                    epoch != 3 || refreshing
                },
            )
        });
        let receive = || results.recv_timeout(Duration::from_secs(3)).unwrap();
        for epoch in 1..=3 {
            inbox.submit(Query {
                epoch,
                text: epoch.to_string(),
                recent: vec![],
            }, false);
            assert_eq!(receive(), (epoch, Some("old"), epoch > 1));
        }
        release.send(()).unwrap();
        assert_eq!(receive(), (3, None, false));
        task.join().unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }
}
