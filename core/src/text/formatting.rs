//! Preserve source anchors inside coarse formatting replacements.

pub(super) fn map_replacement_offset(
    before: &str,
    after: &str,
    offset: usize,
    before_len: usize,
    after_len: usize,
) -> usize {
    if let Some(mapped) = map_whitespace(before, after, offset, before_len, after_len) {
        return mapped;
    }

    // Some formatters also insert punctuation or reorder entries. Preserve
    // exact outer text, then look for the original line in the replacement.
    let prefix = before
        .chars()
        .zip(after.chars())
        .take_while(|(a, b)| a == b)
        .count();
    if offset < prefix {
        return offset;
    }
    let suffix = before
        .chars()
        .rev()
        .zip(after.chars().rev())
        .take(before_len.min(after_len) - prefix)
        .take_while(|(a, b)| a == b)
        .count();
    if offset >= before_len - suffix {
        return after_len - (before_len - offset);
    }

    let mut start = 0;
    let (row, original) = before
        .split_inclusive('\n')
        .enumerate()
        .find(|(_, line)| {
            let end = start + line.chars().count();
            if offset < end {
                true
            } else {
                start = end;
                false
            }
        })
        .expect("offset lies inside the replacement");
    let column = offset - start;
    let body = original.trim();
    let mut nearest: Option<(usize, usize, &str, usize)> = None;
    let mut same_row = None;
    let mut start = 0;
    for (new_row, line) in after.split_inclusive('\n').enumerate() {
        let length = line.chars().count();
        if new_row == row {
            same_row = Some((start, line, length));
        }
        if !body.is_empty() && line.trim() == body {
            let distance = new_row.abs_diff(row);
            if nearest.is_none_or(|(best, ..)| distance < best) {
                nearest = Some((distance, start, line, length));
            }
        }
        start += length;
    }
    let Some((start, line, length)) = nearest
        .map(|(_, start, line, length)| (start, line, length))
        .or(same_row)
    else {
        return offset.min(after_len);
    };
    let mapped = map_whitespace(original, line, column, original.chars().count(), length)
        .unwrap_or(column.min(line.trim_end_matches(['\r', '\n']).chars().count()));
    start + mapped
}

/// Compare significant scalars in order. The boundary between a matching
/// pair of significant scalars keeps its distance to the nearer edge of the
/// whitespace run, clamped to that half of the replacement so a shrinking
/// run cannot invert a selection. This works through line wraps and indentation
/// changes without constructing a diff or allocating tokens.
fn map_whitespace(
    before: &str,
    after: &str,
    offset: usize,
    before_len: usize,
    after_len: usize,
) -> Option<usize> {
    let mut old = significant(before);
    let mut new = significant(after);
    let (mut old_start, mut new_start) = (0, 0);
    let mut mapped = None;
    loop {
        match (old.next(), new.next()) {
            (Some((old_at, a)), Some((new_at, b))) if a == b => {
                if mapped.is_none() && offset <= old_at {
                    mapped = Some(map_gap(offset, old_start, old_at, new_start, new_at));
                }
                old_start = old_at + 1;
                new_start = new_at + 1;
            }
            (None, None) => {
                return Some(mapped.unwrap_or_else(|| {
                    map_gap(offset, old_start, before_len, new_start, after_len)
                }));
            }
            _ => return None,
        }
    }
}

fn significant(text: &str) -> impl Iterator<Item = (usize, char)> {
    text.chars()
        .enumerate()
        .filter(|&(_, ch)| !ch.is_whitespace())
}

fn map_gap(
    offset: usize,
    old_start: usize,
    old_end: usize,
    new_start: usize,
    new_end: usize,
) -> usize {
    let left = offset - old_start;
    let right = old_end - offset;
    let length = new_end - new_start;
    if left < right {
        new_start + left.min(length / 2)
    } else {
        new_end - right.min(length.div_ceil(2))
    }
}
