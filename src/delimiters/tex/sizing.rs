//! Resize one printed math pair. Group braces, optional arguments, math
//! markers and environment tokens are never sizing targets.
use super::{Shape, TexDelimiterIndex, control_end, printed_delimiter, skip_trivia};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Size {
    Plain,
    Automatic,
    Fixed(&'static str),
}

impl Size {
    pub(crate) const ALL: [Self; 6] = [
        Self::Plain,
        Self::Automatic,
        Self::Fixed(r"\big"),
        Self::Fixed(r"\Big"),
        Self::Fixed(r"\bigg"),
        Self::Fixed(r"\Bigg"),
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Plain => "Plain brackets",
            Self::Automatic => r"\left … \right",
            Self::Fixed(command) => command,
        }
    }
    fn command(self, side: Side) -> String {
        match self {
            Self::Plain => String::new(),
            Self::Automatic => match side {
                Side::Left => r"\left",
                Side::Right => r"\right",
                Side::Middle => r"\middle",
            }
            .into(),
            Self::Fixed(command) if side == Side::Middle => format!("{command}m"),
            Self::Fixed(command) => command.into(),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Debug)]
pub(crate) struct Pair {
    // Only replace control words. Whitespace, comments, delimiters, scripts
    // and the expression between them retain their original bytes.
    edits: Vec<(Range<usize>, Side)>,
    original: Option<Size>,
}

fn prefix(source: &str, index: &TexDelimiterIndex, marker: usize) -> Option<Range<usize>> {
    let mut before = source.get(..marker)?.trim_end();
    // A size command can be separated from its delimiter by a comment.
    while !before.is_empty() && index.ignored_at(before.len() - 1) {
        let end = before.len();
        let i = index.ignored_ranges().partition_point(|r| r.start < end);
        let range = index.ignored_ranges().get(i.checked_sub(1)?)?;
        if !source[range.clone()].starts_with('%') {
            return None;
        }
        before = source[..range.start].trim_end();
    }
    let word = before.trim_end_matches(|ch: char| ch.is_ascii_alphabetic() || ch == '@');
    let start = word.len().checked_sub(1)?;
    if !word.ends_with('\\')
        || word
            .as_bytes()
            .iter()
            .rev()
            .take_while(|b| **b == b'\\')
            .count()
            .is_multiple_of(2)
    {
        return None;
    }
    Some(start..before.len())
}

fn parse(command: &str, side: Side) -> Option<Size> {
    if Size::Automatic.command(side) == command {
        return Some(Size::Automatic);
    }
    let suffix = match side {
        Side::Left => 'l',
        Side::Right => 'r',
        Side::Middle => 'm',
    };
    let name = command.strip_suffix(suffix).unwrap_or(command);
    Size::ALL
        .into_iter()
        .find(|s| matches!(s, Size::Fixed(cmd) if *cmd == name))
}

impl Pair {
    pub(crate) fn at(source: &str, caret: usize) -> Option<Self> {
        if !source.is_char_boundary(caret) {
            return None;
        }
        let index = TexDelimiterIndex::new(source);
        if !index.math_at_caret(caret)
            || index.text_groups.iter().any(|group| group.contains(&caret))
        {
            return None;
        }
        let printed = |range: &Range<usize>| {
            printed_delimiter(source, range.start)
                .is_some_and(|(shape, bytes)| shape != Shape::Invisible && bytes == *range)
        };
        let endpoint = index.endpoints.iter().rev().find(|e| {
            e.bytes.start < e.mate.start
                && caret <= e.mate.end
                && (e.bytes.start <= caret
                    || prefix(source, &index, e.bytes.start).is_some_and(|p| {
                        p.start <= caret && parse(&source[p], Side::Left).is_some()
                    }))
                && printed(&e.bytes)
                && printed(&e.mate)
        })?;
        let left = &endpoint.bytes;
        let right = &endpoint.mate;
        if index
            .text_groups
            .iter()
            .any(|group| group.contains(&left.start))
        {
            return None;
        }
        let mut edits = Vec::new();
        let mut sizes = Vec::new();
        for (marker, side) in [(left, Side::Left), (right, Side::Right)] {
            let prior = prefix(source, &index, marker.start);
            let size = prior.as_ref().and_then(|p| parse(&source[p.clone()], side));
            if size.is_none()
                && &source[marker.clone()] == "["
                && (prior.is_some()
                    || source[..marker.start]
                        .trim_end()
                        .ends_with(['}', ']', '\\']))
            {
                return None;
            }
            let command = prior
                .filter(|_| size.is_some())
                .unwrap_or(marker.start..marker.start);
            sizes.push(size.unwrap_or(Size::Plain));
            edits.push((command, side));
        }
        // Alignment tabs and line breaks may split a formula into groups
        // which cannot legally share a left/right pair.
        let mut depth = 0usize;
        let mut at = left.end;
        let end = edits[1].0.start;
        while at < end {
            if index.ignored_at(at) {
                let ranges = index.ignored_ranges();
                at = ranges[ranges.partition_point(|r| r.start <= at) - 1].end;
                continue;
            }
            match source.as_bytes()[at] {
                b'&' => return None,
                b'\\' => {
                    let next = control_end(source, at);
                    let cmd = &source[at..next];
                    match cmd {
                        r"\\" | r"\cr" => return None,
                        r"\left" => depth += 1,
                        r"\right" => depth = depth.checked_sub(1)?,
                        r"\middle" | r"\bigm" | r"\Bigm" | r"\biggm" | r"\Biggm" if depth == 0 => {
                            let (shape, _) = printed_delimiter(source, skip_trivia(source, next))?;
                            if shape == Shape::Invisible {
                                return None;
                            }
                            edits.push((at..next, Side::Middle));
                        }
                        _ => {}
                    }
                    at = next;
                }
                _ => at += 1,
            }
        }
        if depth != 0 {
            return None;
        }
        edits.sort_by_key(|(r, _)| r.start);
        Some(Self {
            edits,
            original: (sizes[0] == sizes[1]).then_some(sizes[0]),
        })
    }

    pub(crate) fn changes(&self, size: Size) -> bool {
        self.original != Some(size)
    }

    pub(crate) fn apply(&self, source: &mut String, caret: usize, size: Size) -> usize {
        let mut byte = source
            .char_indices()
            .nth(caret)
            .map_or(source.len(), |(at, _)| at);
        for (range, side) in self.edits.iter().rev() {
            let command = size.command(*side);
            if byte > range.start {
                byte = byte.max(range.end) - range.len() + command.len();
            }
            source.replace_range(range.clone(), &command);
        }
        source[..byte].chars().count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn converts_only_the_nearest_pair_and_preserves_unicode_and_scripts() {
        for (source, size, expected) in [
            (
                r"$a_{β}+(x)^2$",
                Size::Automatic,
                r"$a_{β}+\left(x\right)^2$",
            ),
            (
                r"$\left[\bigl(x\bigr)\right]$",
                Size::Plain,
                r"$\left[(x)\right]$",
            ),
            (
                r"$\Big\{x\Big\}$",
                Size::Fixed(r"\bigg"),
                r"$\bigg\{x\bigg\}$",
            ),
            (
                r"$\left\langle x\middle|y\right\rangle$",
                Size::Fixed(r"\big"),
                r"$\big\langle x\bigm|y\big\rangle$",
            ),
            ("$\\left% note\n(x\\right)$", Size::Plain, "$% note\n(x)$"),
            (r"$|x\rangle$", Size::Automatic, r"$\left|x\right\rangle$"),
        ] {
            let at = source.find('x').unwrap();
            let pair = Pair::at(source, at).unwrap_or_else(|| panic!("{source}"));
            let mut text = source.to_owned();
            let caret = pair.apply(&mut text, source[..at].chars().count(), size);
            assert_eq!(text, expected);
            assert_eq!(text.chars().nth(caret), Some('x'));
        }
    }
    #[test]
    fn excludes_syntax_delimiters_and_unsafe_groups() {
        for source in [
            r"(x)",
            r"$\sqrt[x]{4}$",
            r"$\text{(x)}$",
            r"$\frac{x}{2}$",
            r"\(x\)",
            r"$\left.x\right|$",
            r"$\verb|(x)|$",
            r"\begin{align}(x &= 1)\end{align}",
            r"$(x]$",
            r"$\left(x$",
        ] {
            assert!(
                Pair::at(source, source.find('x').unwrap()).is_none(),
                "{source}"
            );
        }
    }
}
