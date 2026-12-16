/// Multi-tier fuzzy scorer:
/// exact (0) -> prefix (4) -> word-start (10) -> acronym (16) -> multi-word (22) -> compact subsequence (32+gaps).
/// Returns `None` if there is no match.
pub fn fuzzy_score(query_lower: &str, texts: &[&str]) -> Option<f64> {
    if query_lower.is_empty() {
        return Some(0.0);
    }
    let words: Vec<&str> = query_lower.split_whitespace().collect();
    if words.is_empty() {
        return Some(0.0);
    }
    let single_word = words.len() == 1;
    let q_chars: Vec<char> = query_lower.chars().collect();
    let mut best = f64::INFINITY;

    for (t_idx, raw) in texts.iter().enumerate() {
        if raw.is_empty() {
            continue;
        }
        let hay = raw.to_lowercase();
        let offset = (t_idx as f64) * 12.0;

        if hay == query_lower {
            best = best.min(offset);
            continue;
        }
        if hay.starts_with(query_lower) {
            best = best.min(4.0 + offset);
            continue;
        }

        let hay_words: Vec<&str> = hay
            .split(|c: char| {
                c.is_whitespace() || matches!(c, '-' | '_' | '.' | '/' | '·' | ':')
            })
            .filter(|w| !w.is_empty())
            .collect();

        if single_word && hay_words.iter().any(|w| w.starts_with(query_lower)) {
            best = best.min(10.0 + offset);
            continue;
        }

        if single_word && q_chars.len() >= 2 && hay_words.len() >= q_chars.len() {
            let mut wi = 0usize;
            for w in &hay_words {
                if wi < q_chars.len() && w.chars().next() == Some(q_chars[wi]) {
                    wi += 1;
                }
            }
            if wi == q_chars.len() {
                best = best.min(16.0 + offset);
                continue;
            }
        }

        if words.iter().all(|w| hay.contains(w)) {
            best = best.min(22.0 + offset);
            continue;
        }

        if t_idx == 0 && single_word && q_chars.len() >= 2 {
            let mut qi = 0usize;
            let mut first_idx: Option<usize> = None;
            let mut prev: Option<usize> = None;
            let mut gaps = 0usize;
            for (hi, ch) in hay.chars().enumerate() {
                if qi < q_chars.len() && ch == q_chars[qi] {
                    if first_idx.is_none() {
                        first_idx = Some(hi);
                    }
                    if let Some(p) = prev
                        && hi > p + 1
                    {
                        gaps += hi - p - 1;
                    }
                    prev = Some(hi);
                    qi += 1;
                }
            }
            if qi == q_chars.len() && gaps <= (q_chars.len() * 3).max(6) {
                let bonus = if first_idx == Some(0) { -2.0 } else { 0.0 };
                best = best.min(32.0 + (gaps.min(18) as f64) + bonus);
            }
        }
    }

    if best.is_finite() { Some(best) } else { None }
}
