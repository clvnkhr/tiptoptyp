use std::{
    borrow::Cow,
    ops::Range,
    path::Path,
    sync::{Arc, LazyLock},
};

use eframe::egui::{
    Color32, Stroke, TextFormat,
    text::{LayoutJob, LayoutSection},
};
use syntect::{
    easy::HighlightLines,
    highlighting::{Color as SyntectColor, FontStyle, HighlightState, Style, Theme, ThemeSet},
    parsing::{ParseState, SyntaxReference, SyntaxSet},
    util::LinesWithEndings,
};

use crate::theme::{self, METRICS};

/// Syntax highlighting for non-Typst text files, backed by Syntect's bundled
/// Sublime grammars. Typst keeps using its own incremental parser.
pub struct GenericSyntaxHighlighter {
    syntaxes: &'static LazyLock<Arc<SyntaxSet>>,
    themes: &'static LazyLock<Arc<ThemeSet>>,
    custom_theme: Option<Theme>,
    cached_source: String,
    cached_extension: Option<String>,
    cached_syntax: String,
    cached_lines: Vec<Arc<CachedLine>>,
    cached_dark_mode: bool,
    cached_tex_errors: Option<(Color32, crate::comment_controls::Settings)>,
    cached_job: Arc<LayoutJob>,
    has_cache: bool,
    tagged_payloads: std::cell::RefCell<std::collections::VecDeque<TaggedPayload>>,
    decoration_options: crate::editor_decoration::Options,
    decorations: crate::editor_decoration::Decorations,
    rainbow: crate::rainbow::RainbowBrackets,
    theme_revision: u64,
    cached_theme_revision: u64,
    #[cfg(test)]
    parsed_lines_last: usize,
}

struct TaggedPayload {
    token: String,
    dark: bool,
    layout: LayoutJob,
}

impl TaggedPayload {
    fn bytes(&self) -> usize {
        self.layout.text.capacity()
            + self.layout.sections.capacity() * std::mem::size_of::<LayoutSection>()
    }
}

struct CachedLine {
    text: String,
    job: LayoutJob,
    start: (HighlightState, ParseState),
    end: (HighlightState, ParseState),
}

impl Default for GenericSyntaxHighlighter {
    fn default() -> Self {
        // Hover rendering can construct a highlighter every frame. Decode the
        // bundled grammar/theme databases only once, shared across windows.
        // Keep lazy references here: Typst and an empty window need neither.
        static SYNTAXES: LazyLock<Arc<SyntaxSet>> =
            LazyLock::new(|| Arc::new(SyntaxSet::load_defaults_newlines()));
        static THEMES: LazyLock<Arc<ThemeSet>> =
            LazyLock::new(|| Arc::new(ThemeSet::load_defaults()));
        Self::with_databases(&SYNTAXES, &THEMES)
    }
}

impl GenericSyntaxHighlighter {
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    pub(crate) fn inspected_syntax(&self) -> Option<&str> {
        self.has_cache.then_some(self.cached_syntax.as_str())
    }
    fn with_databases(
        syntaxes: &'static LazyLock<Arc<SyntaxSet>>,
        themes: &'static LazyLock<Arc<ThemeSet>>,
    ) -> Self {
        Self {
            syntaxes,
            themes,
            custom_theme: None,
            cached_source: String::new(),
            cached_extension: None,
            cached_syntax: String::new(),
            cached_lines: Vec::new(),
            cached_dark_mode: true,
            cached_tex_errors: None,
            cached_job: Arc::default(),
            has_cache: false,
            tagged_payloads: Default::default(),
            decoration_options: Default::default(),
            decorations: Default::default(),
            rainbow: Default::default(),
            theme_revision: 0,
            cached_theme_revision: 0,
            #[cfg(test)]
            parsed_lines_last: 0,
        }
    }
}

impl GenericSyntaxHighlighter {
    pub(crate) fn clear_source_cache(&mut self) {
        self.cached_source = String::new();
        self.cached_extension = None;
        self.cached_syntax = String::new();
        self.cached_lines = Vec::new();
        self.cached_job = Arc::default();
        *self.tagged_payloads.get_mut() = Default::default();
        self.decorations = Default::default();
        self.has_cache = false;
    }

    pub(crate) fn set_decorations(
        &mut self,
        local_uses: bool,
        rules: &[crate::editor_decoration::HighlightRule],
        accent: Color32,
    ) {
        if self.decoration_options.set(local_uses, rules, accent) {
            self.has_cache = false;
        }
    }
    pub(crate) fn set_rainbow_brackets(&mut self, settings: crate::rainbow::RainbowBrackets) {
        if self.rainbow != settings {
            self.rainbow = settings;
            self.has_cache = false;
        }
    }

    pub fn set_custom_theme(&mut self, theme: Option<Theme>) {
        self.custom_theme = theme;
        self.has_cache = false;
        self.theme_revision = self.theme_revision.wrapping_add(1);
        self.tagged_payloads.get_mut().clear();
    }

    pub(crate) fn theme_revision(&self) -> u64 {
        self.theme_revision
    }

    pub fn highlight(&mut self, source: &str, path: Option<&Path>, dark_mode: bool) -> LayoutJob {
        self.source_job(source, path, dark_mode, None, None)
            .as_ref()
            .clone()
    }

    pub(crate) fn source_job(
        &mut self,
        source: &str,
        path: Option<&Path>,
        dark_mode: bool,
        tex_errors: Option<(Color32, &crate::comment_controls::Settings)>,
        prepared: Option<(&str, &crate::delimiters::TexDelimiterIndex)>,
    ) -> Arc<LayoutJob> {
        let extension = path
            .and_then(Path::extension)
            .and_then(|extension| extension.to_str());
        let same_errors = self
            .cached_tex_errors
            .as_ref()
            .map(|(color, markers)| (*color, markers))
            == tex_errors;
        if self.has_cache
            && same_errors
            && self.cached_source == source
            && extensions_match(self.cached_extension.as_deref(), extension)
            && self.cached_dark_mode == dark_mode
        {
            return self.cached_job.clone();
        }
        if !same_errors {
            self.cached_tex_errors = tex_errors.map(|(color, markers)| (color, markers.clone()));
        }

        let normalized_extension = extension.map(str::to_ascii_lowercase);
        let syntaxes = Arc::clone(self.syntaxes);
        let syntax = normalized_extension
            .as_deref()
            .and_then(|extension| syntaxes.find_syntax_by_extension(extension))
            .or_else(|| {
                path.filter(|path| crate::document::is_tex_path(path))
                    .and_then(|_| syntaxes.find_syntax_by_extension("tex"))
            })
            .or_else(|| {
                source
                    .lines()
                    .next()
                    .and_then(|line| syntaxes.find_syntax_by_first_line(line))
            })
            .unwrap_or_else(|| syntaxes.find_syntax_plain_text());
        let mut job = self.highlight_incrementally(source, syntax, dark_mode, extension);
        let tex = matches!(syntax.name.as_str(), "TeX" | "LaTeX");
        // TextEdit can lay out an in-progress edit before publishing its new
        // revision. Share the editor index only for byte-identical buffers.
        let fallback;
        let delimiters = if let Some((text, index)) = prepared
            && text == source
        {
            Some(index)
        } else if tex_errors.is_some() || (tex && self.rainbow.enabled) {
            fallback = crate::delimiters::TexDelimiterIndex::new(source);
            Some(&fallback)
        } else {
            None
        };
        if extension.is_some_and(|ext| ext.eq_ignore_ascii_case("json")) {
            crate::rainbow::apply_json(&mut job, self.rainbow, dark_mode);
        } else if let Some(index) = delimiters {
            crate::rainbow::apply_tex(&mut job, index, self.rainbow, dark_mode);
        }

        self.decoration_options
            .decorate_generic(&mut self.decorations, &mut job, tex);
        // Apply errors after syntax and custom colors. Find and selection
        // still own their backgrounds.
        if let (Some((color, markers)), Some(index)) = (tex_errors, delimiters) {
            let ranges = visible_tex_errors(source, index.unmatched(), markers);
            crate::rainbow::color_spans(&mut job, &ranges, |range| range, |_| color);
        }
        self.cached_source.clear();
        self.cached_source.push_str(source);
        self.cached_extension = normalized_extension;
        self.cached_dark_mode = dark_mode;
        self.cached_theme_revision = self.theme_revision;
        self.cached_job = Arc::new(job);
        self.has_cache = true;
        self.cached_job.clone()
    }

    fn highlight_incrementally(
        &mut self,
        source: &str,
        syntax: &SyntaxReference,
        dark_mode: bool,
        extension: Option<&str>,
    ) -> LayoutJob {
        let lines = LinesWithEndings::from(source).collect::<Vec<_>>();
        // Decorations/rainbow only change the final layout overlay, not the
        // Syntect state. Theme changes still invalidate every cached color.
        let reuse = self.cached_theme_revision == self.theme_revision
            && self.cached_dark_mode == dark_mode
            && extensions_match(self.cached_extension.as_deref(), extension)
            && self.cached_syntax == syntax.name;
        let old = &self.cached_lines;
        let prefix = if reuse {
            old.iter()
                .zip(&lines)
                .take_while(|(cached, line)| cached.text == **line)
                .count()
        } else {
            0
        };
        let mut suffix = 0;
        if reuse {
            while suffix < old.len() - prefix
                && suffix < lines.len() - prefix
                && old[old.len() - suffix - 1].text == lines[lines.len() - suffix - 1]
            {
                suffix += 1;
            }
        }
        let old_suffix = old.len() - suffix;
        let new_suffix = lines.len() - suffix;
        let theme = self.selected_theme(dark_mode);
        let mut state = if prefix == 0 {
            HighlightLines::new(syntax, theme).state()
        } else {
            old[prefix - 1].end.clone()
        };
        let mut cached = Vec::with_capacity(lines.len());
        cached.extend(old[..prefix].iter().cloned());
        #[cfg(test)]
        let mut parsed_lines = 0;
        for (index, line) in lines.iter().enumerate().skip(prefix) {
            if index >= new_suffix {
                let corresponding = old_suffix + index - new_suffix;
                if state == old[corresponding].start {
                    cached.extend(old[corresponding..].iter().cloned());
                    break;
                }
            }
            let mut highlighter =
                HighlightLines::from_state(theme, state.0.clone(), state.1.clone());
            let mut job = LayoutJob::default();
            match highlighter.highlight_line(line, self.syntaxes) {
                Ok(regions) => {
                    for (style, text) in regions {
                        job.append(text, 0.0, syntect_format(style, theme));
                    }
                }
                Err(_) => job.append(line, 0.0, plain_format(dark_mode)),
            }
            let end = highlighter.state();
            cached.push(Arc::new(CachedLine {
                text: (*line).to_owned(),
                job,
                start: state,
                end: end.clone(),
            }));
            state = end;
            #[cfg(test)]
            {
                parsed_lines += 1;
            }
        }
        let mut job = LayoutJob::default();
        job.text.reserve(source.len());
        for line in &cached {
            let offset = job.text.len();
            job.text.push_str(&line.job.text);
            job.sections
                .extend(line.job.sections.iter().map(|section| LayoutSection {
                    leading_space: section.leading_space,
                    byte_range: section.byte_range.start + offset..section.byte_range.end + offset,
                    format: section.format.clone(),
                }));
        }
        job.wrap.break_anywhere = false;
        debug_assert_eq!(job.text, source);
        self.cached_syntax.clone_from(&syntax.name);
        self.cached_lines = cached;
        #[cfg(test)]
        {
            self.parsed_lines_last = parsed_lines;
        }
        job
    }

    /// Highlight a fenced-code payload using a GitHub-style language token
    /// such as `rs`, `tex`, or `python`. Syntect provides this lookup expressly
    /// for language-tagged code blocks.
    pub(crate) fn highlight_token(
        &self,
        source: &str,
        token: &str,
        dark_mode: bool,
    ) -> Option<LayoutJob> {
        let syntax = self.syntaxes.find_syntax_by_token(token.trim())?;
        Some(self.highlight_with_syntax(source, syntax, dark_mode))
    }

    /// Raw fences retain the same payload when the surrounding document changes.
    /// Keep the syntax result per window and theme with a bounded memory budget.
    pub(crate) fn with_tagged_payload(
        &self,
        source: &str,
        token: &str,
        dark: bool,
        render: impl FnOnce(&LayoutJob),
    ) -> bool {
        const MAX_CACHE: usize = 8 * 1024 * 1024;
        let token = token.trim();
        let mut payloads = self.tagged_payloads.borrow_mut();
        if let Some(at) = payloads.iter().position(|entry| {
            entry.token == token && entry.dark == dark && entry.layout.text == source
        }) {
            let entry = payloads.remove(at).expect("cached raw block");
            render(&entry.layout);
            payloads.push_front(entry);
            return true;
        }
        let Some(layout) = self.highlight_token(source, token, dark) else {
            return false;
        };
        render(&layout);
        let entry = TaggedPayload {
            token: token.to_owned(),
            dark,
            layout,
        };
        let size = entry.bytes();
        if size <= MAX_CACHE {
            let mut cached: usize = payloads.iter().map(TaggedPayload::bytes).sum();
            while cached + size > MAX_CACHE || payloads.len() >= 16 {
                cached -= payloads
                    .pop_back()
                    .expect("raw block cache has an entry")
                    .bytes();
            }
            payloads.push_front(entry);
        }
        true
    }

    fn selected_theme(&self, dark_mode: bool) -> &Theme {
        self.custom_theme
            .as_ref()
            .unwrap_or_else(|| &self.themes.themes[theme::generic_syntax_theme_name(dark_mode)])
    }

    fn highlight_with_syntax(
        &self,
        source: &str,
        syntax: &SyntaxReference,
        dark_mode: bool,
    ) -> LayoutJob {
        let selected_theme = self.selected_theme(dark_mode);
        let mut highlighter = HighlightLines::new(syntax, selected_theme);
        let mut job = LayoutJob::default();

        for line in LinesWithEndings::from(source) {
            match highlighter.highlight_line(line, self.syntaxes) {
                Ok(regions) => {
                    for (style, text) in regions {
                        job.append(text, 0.0, syntect_format(style, selected_theme));
                    }
                }
                Err(_) => job.append(line, 0.0, plain_format(dark_mode)),
            }
        }
        job.wrap.break_anywhere = false;
        debug_assert_eq!(job.text, source);
        job
    }
}

// A live TextEdit buffer can be newer than the document's diagnostic
// mask. Resolve against these exact bytes only on a layout cache miss.
fn visible_tex_errors<'a>(
    source: &str,
    unmatched: &'a [Range<usize>],
    markers: &crate::comment_controls::Settings,
) -> Cow<'a, [Range<usize>]> {
    if unmatched.is_empty() || !source.contains('%') {
        return Cow::Borrowed(unmatched);
    }
    let suppression = crate::comment_controls::Regions::parse(
        source,
        crate::document::DocumentKind::Tex,
        markers,
        crate::comment_controls::Feature::Diagnostics,
    );
    if suppression.is_empty() {
        return Cow::Borrowed(unmatched);
    }
    let mut line = 1;
    let mut previous = 0;
    let mut visible = Vec::new();
    for range in unmatched {
        line += source[previous..range.start]
            .bytes()
            .filter(|&b| b == b'\n')
            .count();
        previous = range.start;
        if !suppression.intersects_lines(line, line) {
            visible.push(range.clone());
        }
    }
    Cow::Owned(visible)
}

fn extensions_match(cached: Option<&str>, current: Option<&str>) -> bool {
    match (cached, current) {
        (None, None) => true,
        (Some(cached), Some(current)) => cached.eq_ignore_ascii_case(current),
        _ => false,
    }
}

fn syntect_format(style: Style, theme: &Theme) -> TextFormat {
    let color = syntect_color(style.foreground);
    // Syntect resolves the theme's global editor background into every style.
    // Keep that global color transparent here so cursor-line and diagnostic
    // tints painted behind glyphs remain visible; a differing scope-specific
    // background is retained.
    let background = if theme.settings.background == Some(style.background) {
        Color32::TRANSPARENT
    } else {
        syntect_color(style.background)
    };
    TextFormat {
        font_id: theme::editor_font_with_weight(if style.font_style.contains(FontStyle::BOLD) {
            theme::FONT_WEIGHT_BOLD
        } else {
            theme::FONT_WEIGHT_NORMAL
        }),
        color,
        background,
        italics: style.font_style.contains(FontStyle::ITALIC),
        underline: if style.font_style.contains(FontStyle::UNDERLINE) {
            Stroke::new(METRICS.syntax.link_underline_width, color)
        } else {
            Stroke::NONE
        },
        ..Default::default()
    }
}

fn syntect_color(color: SyntectColor) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a)
}

fn plain_format(dark_mode: bool) -> TextFormat {
    TextFormat {
        font_id: theme::editor_font(),
        color: theme::default_syntax_palette(dark_mode).plain,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn construction_defers_databases_and_custom_themes_do_not_load_defaults() {
        static SYNTAXES: LazyLock<Arc<SyntaxSet>> =
            LazyLock::new(|| Arc::new(SyntaxSet::load_defaults_newlines()));
        static THEMES: LazyLock<Arc<ThemeSet>> =
            LazyLock::new(|| panic!("custom theme must not decode defaults"));
        let mut first = GenericSyntaxHighlighter::with_databases(&SYNTAXES, &THEMES);
        let second = GenericSyntaxHighlighter::with_databases(&SYNTAXES, &THEMES);
        assert!(LazyLock::get(&SYNTAXES).is_none());
        assert!(LazyLock::get(&THEMES).is_none());
        first.set_custom_theme(Some(Theme::default()));
        assert_eq!(
            first
                .highlight("let x = 1;", Some(Path::new("x.rs")), true)
                .text,
            "let x = 1;"
        );
        assert!(LazyLock::get(&SYNTAXES).is_some());
        assert!(LazyLock::get(&THEMES).is_none());
        assert!(Arc::ptr_eq(first.syntaxes, second.syntaxes));
    }

    #[test]
    #[ignore = "opt-in optimized TeX edit highlighting probe"]
    fn tex_edit_cost_probe() {
        use std::time::Instant;
        let mut highlighter = GenericSyntaxHighlighter::default();
        let mut source = (0..5_000)
            .map(|n| format!("\\section{{Section {n}}} Here is a paragraph with \\emph{{highlighted text}} and $x_n^2$.\n"))
            .collect::<String>();
        let path = Path::new("paper.tex");
        highlighter.highlight(&source, Some(path), false);
        let marker = source.find("Section 2500").unwrap();
        let started = Instant::now();
        for n in 0..25 {
            source.replace_range(marker..marker + 1, if n % 2 == 0 { "s" } else { "S" });
            let job = highlighter.highlight(&source, Some(path), false);
            assert_eq!(job.text, source);
        }
        println!(
            "fixture_bytes={} edits=25 total_ms={:.3} per_edit_ms={:.3}",
            source.len(),
            started.elapsed().as_secs_f64() * 1_000.0,
            started.elapsed().as_secs_f64() * 1_000.0 / 25.0
        );
    }

    #[test]
    fn local_uses_apply_only_to_tex_while_literal_rules_remain_language_independent() {
        let source = "\\newcommand{\\foo}{x}\\foo % TODO:";
        let mut highlighter = GenericSyntaxHighlighter::default();
        let accent = Color32::from_rgb(1, 2, 3);
        highlighter.set_decorations(true, &crate::editor_decoration::default_rules(), accent);
        let usage = source.rfind("\\foo").unwrap();
        let declaration = source.find("\\foo").unwrap();
        let format = |job: &LayoutJob, offset| {
            job.sections
                .iter()
                .find(|section| {
                    section.byte_range.start.0 <= offset && offset < section.byte_range.end.0
                })
                .unwrap()
                .format
                .clone()
        };
        let tex = highlighter.highlight(source, Some(Path::new("source.TEX")), false);
        assert_eq!(format(&tex, usage).color, accent);
        assert_ne!(format(&tex, declaration).color, accent);
        for extension in ["txt", "json", "rs", "tex"] {
            let job = highlighter.highlight(
                source,
                Some(Path::new(&format!("source.{extension}"))),
                false,
            );
            assert_eq!(job.text, source);
            assert_eq!(format(&job, source.find("TODO:").unwrap()).color, accent);
            if extension == "tex" {
                assert_eq!(format(&job, usage).color, accent);
            } else {
                assert_ne!(format(&job, usage).color, accent);
            }
        }
    }

    #[test]
    fn tex_rainbow_obeys_palettes_theme_and_toggle_without_reparsing_syntax() {
        use crate::rainbow::{BracketFamily, BracketPalette, RainbowBrackets};
        let source = "\\textbf{α (x [y])} % {ignored}\n\\verb|[raw]|";
        let path = Some(Path::new("source.TEX"));
        let mut highlighter = GenericSyntaxHighlighter::default();
        let mut settings = RainbowBrackets {
            enabled: false,
            ..Default::default()
        };
        highlighter.set_rainbow_brackets(settings);
        let plain = highlighter.highlight(source, path, false);
        let lines = highlighter.cached_lines.clone();
        settings.enabled = true;
        highlighter.set_rainbow_brackets(settings);
        let colored = highlighter.highlight(source, path, false);
        assert_eq!(colored.text, source);
        assert_eq!(
            highlighter.parsed_lines_last, 0,
            "palette overlays must reuse syntax"
        );
        assert!(
            lines
                .iter()
                .zip(&highlighter.cached_lines)
                .all(|(old, new)| Arc::ptr_eq(old, new))
        );
        let color = |job: &LayoutJob, byte: usize| {
            job.sections
                .iter()
                .find(|section| {
                    section.byte_range.start.0 <= byte && byte < section.byte_range.end.0
                })
                .unwrap()
                .format
                .color
        };
        for (symbol, family) in [
            ('(', BracketFamily::Round),
            ('[', BracketFamily::Square),
            ('{', BracketFamily::Curly),
        ] {
            assert_eq!(
                color(&colored, source.find(symbol).unwrap()),
                settings.palettes[family as usize].colors(false)[0]
            );
        }
        for marker in ["{ignored}", "[raw]"] {
            let at = source.find(marker).unwrap();
            assert_eq!(color(&plain, at), color(&colored, at));
        }
        assert_eq!(highlighter.highlight(source, path, false), colored);
        settings.palettes[BracketFamily::Curly as usize] = BracketPalette::Orchid;
        highlighter.set_rainbow_brackets(settings);
        let recolored = highlighter.highlight(source, path, false);
        assert_eq!(highlighter.parsed_lines_last, 0);
        assert_eq!(
            color(&recolored, source.find('{').unwrap()),
            BracketPalette::Orchid.colors(false)[0]
        );
        let dark = highlighter.highlight(source, path, true);
        assert_eq!(
            color(&dark, source.find('{').unwrap()),
            BracketPalette::Orchid.colors(true)[0]
        );
        assert!(
            highlighter.parsed_lines_last > 0,
            "theme changes must refresh Syntect colors"
        );
        settings.enabled = false;
        highlighter.set_rainbow_brackets(settings);
        assert_eq!(highlighter.highlight(source, path, true).text, source);
        assert_eq!(highlighter.parsed_lines_last, 0);
        let non_tex = highlighter.highlight(source, Some(Path::new("source.txt")), false);
        assert_ne!(
            color(&non_tex, source.find('{').unwrap()),
            settings.palettes[BracketFamily::Curly as usize].colors(false)[0]
        );
    }

    #[test]
    fn class_style_and_alternate_tex_extensions_get_tex_syntax_and_rainbow() {
        let source = "\\newcommand{\\name}{(value)}";
        let mut highlighter = GenericSyntaxHighlighter::default();
        let expected = highlighter.highlight(source, Some(Path::new("main.tex")), false);
        let color = |job: &LayoutJob, byte: usize| {
            job.sections
                .iter()
                .find(|section| {
                    section.byte_range.start.0 <= byte && byte < section.byte_range.end.0
                })
                .unwrap()
                .format
                .color
        };
        for extension in crate::document::TEX_SOURCE_EXTENSIONS {
            let path = format!("main.{}", extension.to_ascii_uppercase());
            let actual = highlighter.highlight(source, Some(Path::new(&path)), false);
            assert!(
                matches!(highlighter.cached_syntax.as_str(), "TeX" | "LaTeX"),
                "{extension}"
            );
            assert_eq!(actual.text, source);
            for (byte, _) in source.match_indices(['{', '}', '(', ')']) {
                assert_eq!(color(&actual, byte), color(&expected, byte), "{extension}");
            }
        }
    }

    #[test]
    #[ignore = "opt-in optimized TeX rainbow baseline/after component probe"]
    fn tex_bracket_cost_probe() {
        use std::time::Instant;
        for enabled in [false, true] {
            let mut highlighter = GenericSyntaxHighlighter::default();
            highlighter.set_rainbow_brackets(crate::rainbow::RainbowBrackets {
                enabled,
                ..Default::default()
            });
            let mut source = (0..5_000).map(|n| format!("\\section{{Section {n}}} Here is \\emph{{(highlighted [text])}} and $x_n^2$.\n")).collect::<String>();
            let path = Some(Path::new("paper.tex"));
            highlighter.highlight(&source, path, false);
            let marker = source.find("Section 2500").unwrap();
            let started = Instant::now();
            for n in 0..25 {
                source.replace_range(marker..marker + 1, if n % 2 == 0 { "s" } else { "S" });
                assert_eq!(highlighter.highlight(&source, path, false).text, source);
            }
            println!(
                "rainbow={enabled} fixture_lines=5000 fixture_bytes={} edits=25 palette=default dark=false total_ms={:.3} per_edit_ms={:.3}",
                source.len(),
                started.elapsed().as_secs_f64() * 1000.0,
                started.elapsed().as_secs_f64() * 1000.0 / 25.0
            );
        }
    }

    #[test]
    fn extension_case_changes_preserve_highlighting() {
        let mut highlighter = GenericSyntaxHighlighter::default();
        let source = "fn main() { let value = 42; }";
        let lower = highlighter.highlight(source, Some(Path::new("main.rs")), true);
        let upper = highlighter.highlight(source, Some(Path::new("main.RS")), true);
        assert_eq!(lower, upper);
        let unknown = highlighter.highlight(source, Some(Path::new("main.unknown")), true);
        assert_ne!(lower.sections, unknown.sections);
        let no_extension = highlighter.highlight(source, Some(Path::new("main")), true);
        assert_eq!(unknown, no_extension);
    }

    #[test]
    fn highlighted_text_preserves_editor_byte_mapping() {
        let mut highlighter = GenericSyntaxHighlighter::default();
        for (path, source) in [
            ("main.rs", "fn main() { println!(\"hello\"); }\n"),
            ("data.json", "{\"answer\": 42}\n"),
            ("README", "plain UTF-8 — 🙂\n"),
        ] {
            let job = highlighter.highlight(source, Some(Path::new(path)), true);
            assert_eq!(job.text, source);
        }
    }

    #[test]
    fn tex_edits_reparse_only_until_the_syntax_state_rejoins() {
        let source = (0..1_000)
            .map(|n| format!("\\section{{Heading {n}}}\nText with \\emph{{color}} and $x^2$.\n"))
            .collect::<String>();
        let path = Some(Path::new("main.tex"));
        let mut cached = GenericSyntaxHighlighter::default();
        cached.highlight(&source, path, false);
        for needle in ["Heading 1", "Heading 500", "Heading 999"] {
            let mut edited = source.clone();
            let at = edited.find(needle).unwrap();
            edited.replace_range(at..at + 1, "h");
            let result = cached.highlight(&edited, path, false);
            let mut fresh = GenericSyntaxHighlighter::default();
            let expected = fresh.highlight(&edited, path, false);
            assert_eq!(result, expected, "wrong colors after editing {needle}");
            assert!(
                cached.parsed_lines_last <= 2,
                "unaffected TeX lines were reparsed"
            );
            cached.highlight(&source, path, false);
        }
    }

    #[test]
    fn multiline_tex_state_reparses_until_a_safe_boundary() {
        let source = "before\n\\begin{verbatim}\nold\n\\end{verbatim}\nafter\n";
        let path = Some(Path::new("main.tex"));
        let mut cached = GenericSyntaxHighlighter::default();
        cached.highlight(source, path, true);
        let edited = source.replace("\\end{verbatim}", "\\end{other}");
        let result = cached.highlight(&edited, path, true);
        let mut fresh = GenericSyntaxHighlighter::default();
        assert_eq!(result, fresh.highlight(&edited, path, true));
        assert!(cached.parsed_lines_last >= 2);
    }

    #[test]
    fn cache_is_invalidated_by_extension_and_theme() {
        let mut highlighter = GenericSyntaxHighlighter::default();
        let source = "let value = 1;\n";
        let rust = highlighter.highlight(source, Some(Path::new("main.rs")), true);
        let text = highlighter.highlight(source, Some(Path::new("notes.txt")), true);
        let light = highlighter.highlight(source, Some(Path::new("notes.txt")), false);
        assert_eq!(rust.text, source);
        assert_eq!(text.text, source);
        assert_eq!(light.text, source);
        assert_ne!(
            text.sections[0].format.color,
            light.sections[0].format.color
        );
    }

    #[test]
    fn generic_formats_use_shared_theme_and_font_roles() {
        let mut highlighter = GenericSyntaxHighlighter::default();
        let source = "let value = 1;\n";

        for dark_mode in [false, true] {
            assert!(
                highlighter
                    .themes
                    .themes
                    .contains_key(theme::generic_syntax_theme_name(dark_mode))
            );
            let job = highlighter.highlight(source, Some(Path::new("main.rs")), dark_mode);
            assert!(
                job.sections
                    .iter()
                    .all(|section| section.format.font_id == theme::editor_font()
                        || section.format.font_id
                            == theme::editor_font_with_weight(theme::FONT_WEIGHT_BOLD))
            );
            assert_eq!(plain_format(dark_mode).font_id, theme::editor_font());
        }
    }

    #[test]
    fn syntect_formats_preserve_scope_background_and_decorations() {
        let editor_background = SyntectColor {
            r: 10,
            g: 20,
            b: 30,
            a: 255,
        };
        let scope_background = SyntectColor {
            r: 40,
            g: 50,
            b: 60,
            a: 180,
        };
        let foreground = SyntectColor {
            r: 210,
            g: 220,
            b: 230,
            a: 255,
        };
        let mut custom_theme = Theme::default();
        custom_theme.settings.background = Some(editor_background);
        let format = syntect_format(
            Style {
                foreground,
                background: scope_background,
                font_style: FontStyle::BOLD | FontStyle::ITALIC | FontStyle::UNDERLINE,
            },
            &custom_theme,
        );

        assert_eq!(format.color, syntect_color(foreground));
        assert_eq!(format.background, syntect_color(scope_background));
        assert_eq!(
            format.font_id,
            theme::editor_font_with_weight(theme::FONT_WEIGHT_BOLD)
        );
        assert!(format.italics);
        assert_ne!(format.underline, Stroke::NONE);

        let inherited_background = syntect_format(
            Style {
                foreground,
                background: editor_background,
                font_style: FontStyle::empty(),
            },
            &custom_theme,
        );
        assert_eq!(inherited_background.background, Color32::TRANSPARENT);
    }

    #[test]
    fn language_tokens_resolve_fenced_code_grammars() {
        let highlighter = GenericSyntaxHighlighter::default();
        let tex = highlighter
            .highlight_token("\\textbf{hello}\n", "tex", true)
            .expect("the bundled syntax set should recognize tex");
        assert_eq!(tex.text, "\\textbf{hello}\n");
        assert!(
            highlighter
                .highlight_token("text", "not-a-language", true)
                .is_none()
        );
    }

    #[test]
    fn a_custom_sublime_theme_replaces_the_bundled_syntax_theme() {
        let mut highlighter = GenericSyntaxHighlighter::default();
        let mut custom = Theme::default();
        custom.settings.foreground = Some(syntect::highlighting::Color {
            r: 12,
            g: 34,
            b: 56,
            a: 255,
        });
        highlighter.set_custom_theme(Some(custom));
        let job = highlighter.highlight("plain text\n", Some(Path::new("notes.txt")), false);
        assert_eq!(job.sections[0].format.color, Color32::from_rgb(12, 34, 56));
    }
}
