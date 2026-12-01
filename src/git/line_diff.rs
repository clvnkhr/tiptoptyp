//! Shared source alignment and unified hunks for the editor and repository.
use super::repository::diff::{Hunk, parse_hunks};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pair {
    pub(crate) old: Option<usize>,
    pub(crate) new: Option<usize>,
    pub(crate) changed: bool,
}
// Myers with prefix/suffix trimming and a bounded trace. Very different large
// files fall back to a valid coarse replacement rather than quadratic memory.
fn matches(
    a: &[&str],
    b: &[&str],
    equivalent: impl Fn(&str, &str) -> bool + Copy,
) -> Vec<(usize, usize)> {
    if a.is_empty() || b.is_empty() {
        return vec![];
    }
    let max = a.len() + b.len();
    let offset = max as isize + 1;
    let mut v = vec![0isize; 2 * max + 3];
    let mut trace = Vec::new();
    for d in 0..=max.min(512) {
        if (trace.len() + 1) * v.len() > 4_000_000 {
            break;
        }
        trace.push(v.clone());
        for k in (-(d as isize)..=d as isize).step_by(2) {
            let i = (offset + k) as usize;
            let mut x = if k == -(d as isize) || (k != d as isize && v[i - 1] < v[i + 1]) {
                v[i + 1]
            } else {
                v[i - 1] + 1
            };
            let mut y = x - k;
            while x < a.len() as isize
                && y < b.len() as isize
                && equivalent(a[x as usize], b[y as usize])
            {
                x += 1;
                y += 1;
            }
            v[i] = x;
            if x == a.len() as isize && y == b.len() as isize {
                let mut equal = Vec::new();
                for depth in (0..=d).rev() {
                    let prior = &trace[depth];
                    let k = x - y;
                    let i = (offset + k) as usize;
                    let prev_k = if k == -(depth as isize)
                        || (k != depth as isize && prior[i - 1] < prior[i + 1])
                    {
                        k + 1
                    } else {
                        k - 1
                    };
                    let prev_x = prior[(offset + prev_k) as usize];
                    let prev_y = prev_x - prev_k;
                    while x > prev_x && y > prev_y {
                        x -= 1;
                        y -= 1;
                        equal.push((x as usize, y as usize));
                    }
                    x = prev_x;
                    y = prev_y;
                }
                equal.reverse();
                return equal;
            }
        }
    }
    vec![]
}
pub(crate) fn align_lines(before: &str, current: &str) -> Vec<Pair> {
    let a: Vec<_> = before.split_inclusive('\n').collect();
    let b: Vec<_> = current.split_inclusive('\n').collect();
    align_line_slices(&a, &b, |a, b| a == b)
}

/// Reuse the same bounded alignment with caller-selected equality while
/// retaining indices into the original raw lines. Git keeps terminators
/// significant; cursor mapping can retain anchors whose terminators changed.
pub(crate) fn align_line_slices(
    a: &[&str],
    b: &[&str],
    equivalent: impl Fn(&str, &str) -> bool + Copy,
) -> Vec<Pair> {
    let prefix = a
        .iter()
        .zip(b)
        .take_while(|(a, b)| equivalent(a, b))
        .count();
    let suffix = a[prefix..]
        .iter()
        .rev()
        .zip(b[prefix..].iter().rev())
        .take_while(|(a, b)| equivalent(a, b))
        .count();
    let equal = (0..prefix)
        .map(|i| (i, i))
        .chain(
            matches(
                &a[prefix..a.len() - suffix],
                &b[prefix..b.len() - suffix],
                equivalent,
            )
            .into_iter()
            .map(|(i, j)| (i + prefix, j + prefix)),
        )
        .chain((0..suffix).map(|i| (a.len() - suffix + i, b.len() - suffix + i)))
        .chain(std::iter::once((a.len(), b.len())));
    let mut rows = Vec::new();
    let (mut old, mut new) = (0, 0);
    for (i, j) in equal {
        for n in 0..(i - old).max(j - new) {
            rows.push(Pair {
                old: (old + n < i).then_some(old + n),
                new: (new + n < j).then_some(new + n),
                changed: true,
            });
        }
        if i < a.len() {
            rows.push(Pair {
                old: Some(i),
                new: Some(j),
                changed: false,
            });
        }
        old = i + 1;
        new = j + 1;
    }
    rows
}
pub(in crate::git) fn make_hunks(
    before: &str,
    current: &str,
    pairs: &[Pair],
    context: usize,
) -> Vec<Hunk> {
    let old: Vec<_> = before.split_inclusive('\n').collect();
    let new: Vec<_> = current.split_inclusive('\n').collect();
    let mut ranges: Vec<Range<usize>> = vec![];
    for (i, _) in pairs.iter().enumerate().filter(|(_, pair)| pair.changed) {
        let range = i.saturating_sub(context)..i.saturating_add(context + 1).min(pairs.len());
        if let Some(last) = ranges.last_mut().filter(|last| last.end >= range.start) {
            last.end = range.end;
        } else {
            ranges.push(range);
        }
    }
    let mut text = String::new();
    let (mut through, mut a, mut b) = (0, 0, 0);
    for range in ranges {
        // Ranges are ordered and disjoint: advance each line offset once,
        // instead of rescanning the entire prefix for every separated hunk.
        for pair in &pairs[through..range.start] {
            a += usize::from(pair.old.is_some());
            b += usize::from(pair.new.is_some());
        }
        let ac = pairs[range.clone()]
            .iter()
            .filter(|p| p.old.is_some())
            .count();
        let bc = pairs[range.clone()]
            .iter()
            .filter(|p| p.new.is_some())
            .count();
        text.push_str(&format!(
            "@@ -{},{} +{},{} @@\n",
            a + usize::from(ac != 0),
            ac,
            b + usize::from(bc != 0),
            bc
        ));
        let add = |text: &mut String, prefix: char, line: &str| {
            text.push(prefix);
            text.push_str(line);
            if !line.ends_with('\n') {
                text.push_str("\n\\ No newline at end of file\n");
            }
        };
        let mut at = range.start;
        while at < range.end {
            if !pairs[at].changed {
                add(&mut text, ' ', old[pairs[at].old.unwrap()]);
                at += 1;
                continue;
            }
            let start = at;
            while at < range.end && pairs[at].changed {
                at += 1;
            }
            for row in &pairs[start..at] {
                if let Some(i) = row.old {
                    add(&mut text, '-', old[i]);
                }
            }
            for row in &pairs[start..at] {
                if let Some(i) = row.new {
                    add(&mut text, '+', new[i]);
                }
            }
        }
        through = range.end;
        a += ac;
        b += bc;
    }
    parse_hunks(&text).expect("generated valid unified ranges")
}
