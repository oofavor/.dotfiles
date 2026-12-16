/// Multi-tier fuzzy scorer:
/// exact (0) -> prefix (4) -> word-start (10) -> acronym (16) -> multi-word (22) -> compact subsequence (32+gaps).
/// Returns `None` if there is no match.
pub fn fuzzy_score(query_lower: &str, texts: &[&str]) -> Option<f64> {
    PreparedQuery::new(query_lower).score_raw(texts)
}

pub struct PreparedQuery<'a> {
    query: &'a str,
    words: Vec<&'a str>,
    q_chars: Vec<char>,
    single_word: bool,
    is_ascii: bool,
}

#[inline]
fn is_word_sep(c: char) -> bool {
    c.is_whitespace() || matches!(c, '-' | '_' | '.' | '/' | '·' | ':')
}

#[inline]
fn is_ascii_word_sep(b: u8) -> bool {
    b.is_ascii_whitespace() || matches!(b, b'-' | b'_' | b'.' | b'/' | b':')
}

// A single edit of a whole declared word, never an approximate substring.
// Short words are too ambiguous for substitutions (wifi/wife, mute/mule).
fn intent_typo(typed: &str, word: &str) -> bool {
    if typed.len() < 4 || word.len() < 4 || typed.len().abs_diff(word.len()) > 1
        || !typed.bytes().all(|b| b.is_ascii_alphabetic())
        || !word.bytes().all(|b| b.is_ascii_alphabetic())
    {
        return false;
    }
    let common = typed.bytes().zip(word.bytes()).take_while(|(a, b)| a == b).count();
    let a = &typed.as_bytes()[common..];
    let b = &word.as_bytes()[common..];
    if a.len() >= 2 && b.len() >= 2 && a[0] == b[1] && a[1] == b[0] && a[2..] == b[2..] {
        return true;
    }
    if word.len() == 4 && common > 0 && a.len() == b.len() + 1 {
        return a[0] == typed.as_bytes()[common - 1] && &a[1..] == b;
    }
    if common < 2 || word.len() < 5 {
        return false;
    }
    match a.len().cmp(&b.len()) {
        std::cmp::Ordering::Less => a == &b[1..],
        std::cmp::Ordering::Greater => &a[1..] == b,
        std::cmp::Ordering::Equal => !a.is_empty() && a[1..] == b[1..],
    }
}

impl<'a> PreparedQuery<'a> {
    pub fn new(query_lower: &'a str) -> Self {
        let words: Vec<&'a str> = query_lower.split_whitespace().collect();
        let single_word = words.len() == 1;
        let is_ascii = query_lower.is_ascii();
        let q_chars = if single_word && !is_ascii {
            query_lower.chars().collect()
        } else {
            Vec::new()
        };
        Self {
            query: query_lower,
            words,
            q_chars,
            single_word,
            is_ascii,
        }
    }

    #[inline]
    pub fn raw(&self) -> &'a str {
        self.query
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.query.is_empty() || self.words.is_empty()
    }

    /// Match one short, declared intent. Consume exact words first, leaving
    /// at most one unfinished or misspelled word. No cross-phrase matches.
    pub(crate) fn intent_phrase(&self, phrase: &str, allow_typo: bool) -> Option<i32> {
        let n = self.words.len();
        if !(1..=4).contains(&n) || phrase.split_ascii_whitespace().count() != n {
            return None;
        }
        let mut used = [false; 4];
        let mut unmatched = None;
        for word in phrase.split_ascii_whitespace() {
            if let Some(i) = (0..n).find(|&i| !used[i] && self.words[i] == word) {
                used[i] = true;
            } else if unmatched.replace(word).is_some() {
                return None;
            }
        }
        let Some(word) = unmatched else { return Some(-12) };
        let typed = self.words[(0..n).find(|&i| !used[i])?];
        if typed.len() >= (if n == 1 { 3 } else { 2 }) && word.starts_with(typed) {
            return Some(if n == 1 { 3 } else { -4 });
        }
        (allow_typo && intent_typo(typed, word)).then_some(6)
    }

    /// Score already-lowercased candidate fields with zero heap allocations.
    pub fn score_lower(&self, texts_lower: &[&str]) -> Option<f64> {
        if self.is_empty() {
            return Some(0.0);
        }
        let mut best = f64::INFINITY;
        for (t_idx, &hay) in texts_lower.iter().enumerate() {
            if hay.is_empty() {
                continue;
            }
            let offset = (t_idx as f64) * 12.0;
            if offset >= best {
                break;
            }
            if let Some(s) = self.score_field_lower(hay, t_idx, offset, best) {
                best = best.min(s);
            }
        }
        if best.is_finite() { Some(best) } else { None }
    }

    /// Score mixed-case candidate fields (lowercases lazily and stops early once `offset >= best`).
    pub fn score_raw(&self, texts: &[&str]) -> Option<f64> {
        if self.is_empty() {
            return Some(0.0);
        }
        let mut best = f64::INFINITY;
        let mut scratch = String::new();
        for (t_idx, &raw) in texts.iter().enumerate() {
            if raw.is_empty() {
                continue;
            }
            let offset = (t_idx as f64) * 12.0;
            if offset >= best {
                break;
            }
            let hay: &str = if raw.bytes().all(|b| !b.is_ascii_uppercase() && b < 0x80) {
                raw
            } else {
                scratch.clear();
                if raw.is_ascii() {
                    scratch.push_str(raw);
                    scratch.make_ascii_lowercase();
                } else {
                    for c in raw.chars() {
                        for lc in c.to_lowercase() {
                            scratch.push(lc);
                        }
                    }
                }
                &scratch
            };
            if let Some(s) = self.score_field_lower(hay, t_idx, offset, best) {
                best = best.min(s);
            }
        }
        if best.is_finite() { Some(best) } else { None }
    }

    #[inline]
    fn score_field_lower(&self, hay: &str, t_idx: usize, offset: f64, best: f64) -> Option<f64> {
        if hay == self.query {
            return Some(offset);
        }
        if 4.0 + offset >= best {
            return None;
        }
        if hay.starts_with(self.query) {
            return Some(4.0 + offset);
        }

        if self.single_word {
            if self.is_ascii && hay.is_ascii() {
                let hb = hay.as_bytes();
                let qb = self.query.as_bytes();
                if 10.0 + offset < best {
                    let mut at_start = true;
                    for (i, &b) in hb.iter().enumerate() {
                        if is_ascii_word_sep(b) {
                            at_start = true;
                        } else if at_start {
                            at_start = false;
                            if hb[i..].starts_with(qb) {
                                return Some(10.0 + offset);
                            }
                        }
                    }
                }
                if qb.len() >= 2 && 16.0 + offset < best {
                    let mut qi = 0usize;
                    let mut at_start = true;
                    for &b in hb {
                        if is_ascii_word_sep(b) {
                            at_start = true;
                        } else if at_start {
                            at_start = false;
                            if b == qb[qi] {
                                qi += 1;
                                if qi == qb.len() {
                                    return Some(16.0 + offset);
                                }
                            }
                        }
                    }
                }
                if 22.0 + offset < best && hay.contains(self.query) {
                    return Some(22.0 + offset);
                }
                if t_idx == 0 && qb.len() >= 2 && hb.len() >= qb.len() && best > 30.0 {
                    let mut qi = 0usize;
                    let mut first_idx: Option<usize> = None;
                    let mut prev: Option<usize> = None;
                    let mut gaps = 0usize;
                    let max_gaps = (qb.len() * 3).max(6);
                    for (hi, &b) in hb.iter().enumerate() {
                        if b == qb[qi] {
                            if first_idx.is_none() {
                                first_idx = Some(hi);
                            }
                            if let Some(p) = prev
                                && hi > p + 1
                            {
                                gaps += hi - p - 1;
                                if gaps > max_gaps {
                                    break;
                                }
                            }
                            prev = Some(hi);
                            qi += 1;
                            if qi == qb.len() {
                                let bonus = if first_idx == Some(0) { -2.0 } else { 0.0 };
                                return Some(32.0 + (gaps.min(18) as f64) + bonus);
                            }
                        }
                    }
                }
                return None;
            }

            if 10.0 + offset < best
                && hay
                    .split(is_word_sep)
                    .any(|w| !w.is_empty() && w.starts_with(self.query))
            {
                return Some(10.0 + offset);
            }

            let q_len = if self.is_ascii {
                self.query.len()
            } else {
                self.q_chars.len()
            };
            if q_len >= 2 && 16.0 + offset < best {
                let mut wi = 0usize;
                for w in hay.split(is_word_sep).filter(|w| !w.is_empty()) {
                    let target = if self.is_ascii {
                        self.query.as_bytes()[wi] as char
                    } else {
                        self.q_chars[wi]
                    };
                    if w.chars().next() == Some(target) {
                        wi += 1;
                        if wi == q_len {
                            return Some(16.0 + offset);
                        }
                    }
                }
            }

            if 22.0 + offset < best && hay.contains(self.query) {
                return Some(22.0 + offset);
            }

            if t_idx == 0 && q_len >= 2 && best > 30.0 {
                let mut qi = 0usize;
                let mut first_idx: Option<usize> = None;
                let mut prev: Option<usize> = None;
                let mut gaps = 0usize;
                let max_gaps = (q_len * 3).max(6);
                for (hi, ch) in hay.chars().enumerate() {
                    let target = if self.is_ascii {
                        self.query.as_bytes()[qi] as char
                    } else {
                        self.q_chars[qi]
                    };
                    if ch == target {
                        if first_idx.is_none() {
                            first_idx = Some(hi);
                        }
                        if let Some(p) = prev
                            && hi > p + 1
                        {
                            gaps += hi - p - 1;
                            if gaps > max_gaps {
                                break;
                            }
                        }
                        prev = Some(hi);
                        qi += 1;
                        if qi == q_len {
                            let bonus = if first_idx == Some(0) { -2.0 } else { 0.0 };
                            return Some(32.0 + (gaps.min(18) as f64) + bonus);
                        }
                    }
                }
            }
            return None;
        }

        if 22.0 + offset < best && self.words.iter().all(|w| hay.contains(w)) {
            return Some(22.0 + offset);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoring_tiers_match_expectations() {
        assert_eq!(fuzzy_score("", &["Firefox"]), Some(0.0));
        assert_eq!(fuzzy_score("firefox", &["Firefox"]), Some(0.0));
        assert_eq!(fuzzy_score("fire", &["Firefox"]), Some(4.0));
        assert_eq!(fuzzy_score("fox", &["Mozilla-Fox"]), Some(10.0));
        assert_eq!(fuzzy_score("mf", &["Mozilla Firefox"]), Some(16.0));
        assert_eq!(fuzzy_score("moz fox", &["Mozilla Firefox"]), Some(22.0));
        assert_eq!(fuzzy_score("ffx", &["firefox"]), Some(32.0 + 4.0 - 2.0));
        assert_eq!(fuzzy_score("fire", &["Other", "Firefox"]), Some(16.0));
        assert_eq!(fuzzy_score("zzz", &["Firefox"]), None);
        // Unicode Cyrillic & separators
        assert_eq!(fuzzy_score("прив", &["Привет Мир"]), Some(4.0));
        assert_eq!(fuzzy_score("мир", &["Привет · Мир"]), Some(10.0));
    }
}
