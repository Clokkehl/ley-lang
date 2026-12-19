//! `difflib.get_close_matches` (n, cutoff 0.6 by default), used for "did you mean" hints. Same scores, same order.

fn matching_blocks(a: &[char], b: &[char]) -> usize {
    // recursive longest-common-block, exactly as SequenceMatcher.get_matching_blocks (no junk)
    fn longest(a: &[char], b: &[char], alo: usize, ahi: usize, blo: usize, bhi: usize) -> (usize, usize, usize) {
        let (mut besti, mut bestj, mut bestsize) = (alo, blo, 0);
        let mut prev = vec![0usize; b.len() + 1];
        for i in alo..ahi {
            let mut cur = vec![0usize; b.len() + 1];
            for j in blo..bhi {
                if a[i] == b[j] {
                    let k = prev[j] + 1;
                    cur[j + 1] = k;
                    if k > bestsize {
                        besti = i + 1 - k;
                        bestj = j + 1 - k;
                        bestsize = k;
                    }
                }
            }
            prev = cur;
        }
        (besti, bestj, bestsize)
    }
    fn go(a: &[char], b: &[char], alo: usize, ahi: usize, blo: usize, bhi: usize) -> usize {
        if alo >= ahi || blo >= bhi {
            return 0;
        }
        let (i, j, k) = longest(a, b, alo, ahi, blo, bhi);
        if k == 0 {
            return 0;
        }
        k + go(a, b, alo, i, blo, j) + go(a, b, i + k, ahi, j + k, bhi)
    }
    go(a, b, 0, a.len(), 0, b.len())
}

pub fn ratio(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let total = a.len() + b.len();
    if total == 0 {
        return 1.0;
    }
    2.0 * matching_blocks(&a, &b) as f64 / total as f64
}

pub fn get_close_matches(word: &str, pool: &[String], n: usize, cutoff: f64) -> Vec<String> {
    let mut scored: Vec<(f64, String)> = Vec::new();
    for x in pool {
        let r = ratio(x, word);
        if r >= cutoff {
            scored.push((r, x.clone()));
        }
    }
    // heapq.nlargest on (score, word): highest score first, ties by the larger word
    scored.sort_by(|p, q| q.0.partial_cmp(&p.0).unwrap().then(q.1.cmp(&p.1)));
    scored.into_iter().take(n).map(|t| t.1).collect()
}
