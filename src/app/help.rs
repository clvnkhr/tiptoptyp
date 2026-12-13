//! Help stays in the Settings viewport and reflects effective shortcut bindings.
use super::settings_controls::documentation_link;
use crate::{
    settings::AppSettings,
    shortcuts::{ShortcutAction as A, ShortcutBindings},
};
use eframe::egui::{self, RichText};

mod tool_options;

pub(super) fn show(
    ui: &mut egui::Ui,
    settings: &AppSettings,
    search: &mut String,
    focus_search: bool,
) {
    let bindings = ShortcutBindings::current(&settings.shortcut_overrides);
    let search_field = ui.add(
        egui::TextEdit::singleline(search)
            .id_salt("help-search")
            .hint_text("Search help")
            .desired_width(f32::INFINITY),
    );
    search_field
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Search help"));
    if focus_search {
        search_field.request_focus();
    }
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    crate::desktop_test::observe("settings.help.search", &search_field);
    let normalized = search.to_lowercase();
    let query = Topics {
        terms: normalized.split_whitespace().collect(),
        matched: std::cell::Cell::new(false),
    };
    let mut scroll = egui::ScrollArea::vertical().id_salt("settings-help-scroll");
    if search_field.changed() {
        scroll = scroll.vertical_scroll_offset(0.0);
    }
    let scroll = scroll.show(ui, |ui| {
        if query.terms.is_empty() {
            ui.label("Use Commands in the title bar to find actions and settings.");
        }
        if query.matches("Tool options", "reference compiler typst tinymist tectonic texlab badness tex-fmt command arguments environment flags presets") {
            tool_options::show(ui, settings, !query.terms.is_empty());
        }
        topic(ui, &query, "Workspaces and documents", "recent files open folder project root paths Markdown .md preamble renderer preview source tabs template new", |ui| {
            ui.label("File → Change Workspace Root opens an existing folder or creates a workspace. The eye on a tab selects the preview document.");
            ui.label("Open a Markdown file to preview it as a PDF. Change its Typst preamble under Settings → Tools → Markdown preamble.");
        });
        topic(ui, &query, "TeX labels and refactoring", r"\ref \eqref \label references numbers numbering inlay hints inline hover equation showonlyrefs extract newcommand arrow math convert Quick Fix", |ui| {
            ui.label("Compile to assign reference numbers. Settings → Tools → TeX reference and label numbers switches between inline numbers and hover cards.");
            ui.label("TeX tools also controls citation summaries, label usage counts and resolved file paths. Click a label's usage count to open its references in Explorer.");
            ui.label("Use Edit → TeX Quick Fix for applicable fixes, or right-click a formula, command, or selection to convert or refactor it. The review diff shows the edits before you apply them.");
            ui.label("File has the document-wide actions for generating labels, commenting out unused labels and unnumbering unused equations.");
        });
        topic(ui, &query, "Undo and versions", "undo history tree branches rollback revision backup copy file recover restore diff", |ui| {
            ui.label("View → Undo History opens the edit tree. Hover a node for its timestamp. Select a node to restore its text and caret, or use Edit → Redo Alternate Branch.");
            ui.label("Right-click an Undo History node and choose Compare versions, or use Compare Undo Versions in the command palette. Choose either checkpoint in the diff.");
            ui.label("File → Revert To opens saved versions for review.");
        });
        topic(ui, &query, "Overleaf", "online offline account login sync refresh reconnect workspaces conflict collaborator presence share remote", |ui| {
            ui.label("File → Connect to Overleaf opens the connection window. Retained workspaces remember their project, pages, preview and browser login. Work offline saves downloaded text files locally. Reconnect refreshes files and merges separate edits; Review changes handles overlapping edits. Save publishes the reconciled draft after syncing is ready. Online auto-save waits for Overleaf's acknowledgement. Each workspace can use a different account; Safari's login is separate.");
            ui.label("Collaborator badges: click once to seek their cursor, twice to follow, or three times to stop. A double border marks the followed collaborator. Following moves the source view without changing your selection; editing, navigating or scrolling the source, Escape, or a lost connection stops it. The preview keeps its selected document.");
        });
        topic(ui, &query, "Git backups", "version control stage commit push pull revert GitHub repository branch remote origin backup diff SSH", |ui| {
            ui.label("Expand Git in Explorer; View → Git controls its visibility. Set up Git lets you choose the commit author, initial branch and an optional origin URL. Create repository saves those settings locally. Configure Git edits an existing repository's author and origin.");
            ui.label("Choose GitHub in setup to sign in through your browser and create a repository, private by default. Copy the one-time code and Open GitHub, then review the confirmed account and choose Create on GitHub. This creates an empty remote; Commit and Push remain separate actions. Retry connection recovers an interrupted creation without creating another repository.");
            ui.label("For Overleaf, wait for Syncing files to finish, then save your local edits. Stage all, review the staged files, enter a commit message and Commit. Push sends commits to origin and sets up tracking on the first push. This works with saved offline edits too; Git uses its configured credentials or SSH keys.");
            ui.label("Project source and downloaded assets are included; .tiptoptyp session data and caches stay local. Overleaf handles file updates and conflict review in linked workspaces, so Git Pull and Revert are disabled there. Fetch, commits and pushes remain available.");
        });
        topic(ui, &query, "TeX tools & citations", "latex compiler engine tools packages TeXdoc root magic comments BibTeX BibLaTeX Biber bibliography citation DOI arXiv .bib", |ui| {
            ui.label("TeX headers support % !TeX root = ../main.tex, program = xelatex, encoding = UTF-8, spellcheck = en-GB (or none), and % !BIB program = biber. The root file controls its compiler; unsaved open TeX files are included in builds. These choices do not change Settings. Root paths stay inside the workspace; scripts and arbitrary command options are not run. Use texroot, texprogram, texencoding, texspellcheck or texbibprogram in a TeX header, or type % !TeX and open completions. Add TeX magic comments in the snippet editor adds missing presets without resetting your edits.");
            ui.label("Search TeXdoc in the command palette or choose File → TeXdoc · Package Documentation. Enter a package or class such as amsmath to open its installed manual in a tab. Online manual opens the official TeXdoc copy when local documentation is unavailable.");
            ui.label("Settings → Tools → TeX tools keeps the compiler, build driver, Build bibliography toggle and Clear Biber cache together. System pdfLaTeX, XeLaTeX and LuaLaTeX use finite latexmk builds by default; latexmk chooses BibTeX or Biber from the document. Direct engine runs basic TeX passes without bibliography automation. Tectonic manages its own BibTeX passes. Install missing tools through your TeX distribution, then refresh tools.");
            ui.label("File → Import Citation, also in the command palette, accepts a DOI or arXiv identifier/URL. Choose a .bib file, look up the entry, review its citation key and BibTeX, then Import. Existing DOI/arXiv entries are reused; conflicting keys and bibliographies changed since review are rejected. Insert citation at selection adds a TeX or Typst citation in one undo step. Your document still controls bibliography placement and style.");
        });
        topic(ui, &query, "Editor shortcuts", "keybindings hotkeys command palette find replace undo redo format line wrapping toggle comment", |ui| {
            shortcut_table(ui, "help-main-shortcuts", &bindings, &[A::CommandPalette, A::KeyboardShortcuts, A::Open, A::Save, A::Find, A::FindReplace, A::Undo, A::Redo, A::Compile, A::Format, A::ToggleComment, A::ToggleLineWrap]);
        });
        topic(ui, &query, "Preview shortcuts", "live preview Tinymist PDFium compile export zoom fit width pdf SyncTeX forward inverse search comfy outline pop out detach", |ui| {
            ui.label("Typst with Tinymist: the engine gear refreshes the live preview. PDF (Compile PDF shortcut) compiles and saves a file beside the previewed source. Its green check confirms a save in this window, yellow means the PDF needs updating, and red means creation failed.");
            ui.label("In PDFium, the compiler button saves the PDF beside the source. Export PDF lets you choose another destination. Automatic preview updates keep the saved PDF unchanged.");
            shortcut_table(ui, "help-preview-shortcuts", &bindings, &[A::PreviewPreviousPage, A::PreviewNextPage, A::PreviewFitWidth, A::PreviewZoomIn, A::PreviewZoomOut, A::PreviewZoomReset, A::SyncPreview, A::ComfyPreview]);
            ui.monospace("t   Switch Tinymist preview appearance (preview focused)\nEscape   Return focus to source");
            ui.label("Tinymist also accepts Cmd/Ctrl with + / − / 0 for zoom while focused. Both Tinymist and PDFium have floating preview controls for Find, Outline and Back/Forward after internal links. Source → preview gesture in Settings → Preview chooses the same click gesture for Typst navigation and TeX SyncTeX navigation.");
            ui.label("Typst defaults to Tinymist partial (experimental), keeping nearby pages ready and filling distant pages as you navigate. Select Tinymist (Typst only) for the complete renderer. This choice changes only the live viewer, not saved PDFs.");
            ui.label("On macOS, Smooth Tinymist zoom keeps a higher-resolution viewport image over the preview while it redraws. Toggle it in Settings → Preview; it works with both Tinymist viewers.");
        });
        topic(ui, &query, "Leave part of your code untouched", "comment controls off on fmt diag ignore skip disabled formatter diagnostics ttt Badness tex-fmt Typstyle Harper lint spell dictionary grammar", |ui| {
            ui.label(RichText::new("Pause formatting and diagnostics in a region").strong());
            ui.monospace("%ttt:off\nTeX kept as written, with diagnostics hidden\n%ttt:on\n\n//ttt:off\nTypst kept as written, with diagnostics hidden\n//ttt:on");
            ui.label("Use standalone comment lines: ttt:off pauses formatting and diagnostics together, and ttt:on resumes them. Whitespace is ignored. fmt:off/on controls formatting alone; diag:off/on controls diagnostics alone. An unmatched off continues to the end of the file. Settings → Comment controls customizes all three pairs; enter the text after % or //. Formatting preserves the marker lines and protected source exactly. Configured control comments are metadata; diagnostics on the marker lines are hidden as well. Located findings from every provider are hidden in Problems and the editor, while checks, compilation, build status and raw logs remain active. Findings without a source location stay visible.");
            ui.label("The tool-specific directives below apply only to the named tool. Select your TeX formatter in Settings → Tools → TeX tools. Formatter comments do not stop compilation.");
            ui.label(RichText::new("Typst formatter (Typstyle through Tinymist)").strong());
            ui.monospace("// @typstyle off\n#let carefully_aligned = (a: 1, b: 2)");
            ui.label("Protects the next syntax node, such as a definition. It is not an off/on region toggle.");
            documentation_link(ui, "Typstyle escape hatch", "https://typstyle-rs.github.io/typstyle/escape-hatch.html");
            ui.label(RichText::new("Badness: formatting only").strong());
            ui.monospace("% badness-format off\n% your hand-aligned code\n% badness-format on");
            ui.label("Use % badness-format skip before one construct, or skip-file for the entire file. Without -format, % badness off/on disables formatting and linting together.");
            documentation_link(ui, "Badness formatting directives", "https://badness.dev/guide/formatting.html");
            ui.label(RichText::new("Badness: suppress one lint").strong());
            ui.monospace("% badness-lint skip redundant-script-braces\n$x^{2}$");
            ui.label("For document-wide preferences use Badness ignored diagnostic codes in Settings. TexLab has its own list; suppressing a provider's code does not affect other providers.");
            documentation_link(ui, "Badness lint rules and suppressions", "https://badness.dev/reference/linter-rules.html");
            ui.label(RichText::new("tex-fmt").strong());
            ui.monospace("% tex-fmt: off\n% your hand-aligned code\n% tex-fmt: on\nOne preserved line % tex-fmt: skip");
            documentation_link(ui, "tex-fmt directives", "https://github.com/WGUNDERWOOD/tex-fmt#disabling-the-formatter");
            ui.label("The ttt: off/on regions above also hide Harper and TexLab findings. Harper excludes math and technical arguments; its document-wide switch is in Settings → Grammar & spelling. Tool-specific capabilities depend on your installed version.");
            ui.label("Harper checks wait briefly after typing, then reuse unchanged paragraphs. They still parse the whole source to track code and math boundaries, so sentences can continue across display equations. Old diagnostics remain visible until a fresh result arrives. Apostrophes stay part of possessives; name evidence from author lists and mathematical attributions applies throughout the document without turning off grammar checks.");
            ui.label("Capitalized-name filtering still checks the first word of each sentence. Add known names or specialist words to Grammar & spelling → Personal dictionary, or use Add word beside an LTeX+ or Harper spelling problem. Fix applies an unambiguous correction; Fix… opens its alternatives. Fix all fixable handles the filtered list for the active file in one undoable edit, leaving ambiguous, overlapping and stale suggestions for review.");
            ui.label("Grammar & spelling → Harper configuration → Harper rule configuration shows the editable academic defaults. Style, sentence-length, comma-convention and abbreviation-expansion advice stays off; spelling, repeated words, a/an and agreement checks stay on. Apply validates each rule name and value; Reset restores the defaults without changing the document.");
        });
        topic(ui, &query, "Snippets", "autocomplete completion templates abbreviations frac math placeholder linked fields editor", |ui| {
            ui.label("Type a prefix such as frac inside an equation, choose the document-symbol suggestion, and press Enter. Suggestions appear with other completions; they never replace text automatically.");
            shortcut_table(ui, "help-snippet-shortcuts", &bindings, &[A::Complete]);
            ui.monospace("Tab / Shift+Tab   Next / previous editable field\nEscape            Finish linked editing\nUndo / Redo       Restore all linked copies together");
            ui.label("Try mk for inline math, dm for display math, frac / sqrt / sum / int / pmat / cases inside equations, and env / sec in text. Typst also has fig / table. TeX and Typst get their own syntax; auto-miTeX dollar math uses TeX snippets. Some block templates appear only at the start of a line; indentation is allowed. Ordinary comments and raw/verbatim text are excluded; TeX magic snippets are available in the initial comment header.");
            ui.label("Settings → Snippets lists every suggested and custom template, with search, filters and per-row enable, Edit and Delete actions. Edit opens that entry in its own resizable source window. Edit snippets opens the full editor for adding or restoring entries. Uncheck Enabled to disable a snippet temporarily. Duplicate copies an entry; Remove deletes it. Save snippets or Cmd/Ctrl+S applies changes; Revert changes restores the saved collection. Cmd/Ctrl+F searches this window; Cmd/Ctrl+W closes only the snippet editor and keeps its unsaved draft for reopening. Restore suggestions resets the suggested library while keeping your own entries. An enabled, eligible custom snippet overrides a suggestion with the same prefix.");
            ui.label("Write ordinary Typst or TeX. Both languages use the same placeholders, which are removed before insertion:");
            ui.monospace("{{1:x}}   Field 1 starts with x\n{{1}}     Repeat field 1\n{{2:y}}   Next field\n{{0}}     Final cursor position");
            ui.label("Fields are visited in numerical order. Repeating a number links its text. Backslashes, dollars and document commands remain literal. Set Opening delimiter and Closing delimiter per snippet if {{ and }} clash with your source. Rewrite markers converts existing fields; Keep source changes the delimiters without rewriting text.");
            ui.label("The TeX env template keeps its begin/end names in sync:");
            ui.monospace("\\begin{{{1:equation}}}\n  {{2:x = y}}\n\\end{{{1}}}\n{{0}}");
            ui.label("Multiline insertion keeps your line's indentation. Recognized TeX dependencies are imported automatically; Undo removes insertion and imports together. Keep fields flat: use separate numbered fields rather than nesting them. Custom templates do not execute Lua, regex triggers, transformations or choice menus.");
            ui.horizontal_wrapped(|ui| {
                documentation_link(ui, "TeX LuaSnip examples", "https://github.com/iurimateus/luasnip-latex-snippets.nvim");
                documentation_link(ui, "Typst LuaSnip examples", "https://github.com/pseudofractal/typst-notes.nvim/blob/main/snippets/typst.lua");
            });
        });
        topic(ui, &query, "TeX autofixing", "auto fix bulk patch diagnostics quick fix manual autosave TexLab Badness LTeX grammar", |ui| {
            ui.label("Settings → Autofixing chooses the TeX rules and LTeX+ corrections applied by Edit → Autofix Document. Its default shortcut is Cmd/Ctrl+Alt+Shift+F. The manual-save and autosave options default off. Liquid fix suggestions open a diff for review.");
        });
        topic(ui, &query, "Liquid fix suggestions", "model download repair local AI diagnostic error fix settings macOS", |ui| {
            ui.label("Right-click an error line or a diagnostic in Problems → Suggest fix. Liquid LFM3 1.7B runs locally and opens a diff for Accept or Cancel. The first use downloads the optional model (about 1.1 GB) and its runtime; Settings → Autofixing → Liquid fix suggestions also has Download fix model. Fix suggestions require macOS 13.3 or later. Both Liquid models share Model folder and CPU threads, available in Autofixing and Grammar & spelling.");
        });
        topic(ui, &query, "Liquid selection grammar", "model grammar check selection download private offline corrections spell proofreading", |ui| {
            ui.label("Select prose in a Typst or TeX document, then right-click → Check selection with Liquid. It runs locally on demand and shows the whole selection before and after, with changes highlighted in your Git diff style. Apply changes the selected prose in one undo step; commands, math and the rest of the document are protected. Editing the document invalidates the review, so check the selection again.");
            ui.label("Liquid runs locally through native ONNX Runtime, without Python. It supports Intel Macs on macOS 12 or later and Apple Silicon Macs on macOS 14 or later. The first check downloads its optional model and the runtime for this Mac; choose an optional model folder and CPU thread count under Grammar & spelling. Nothing loads at app startup, and checking text after setup is offline. Long selections are split automatically at sentence boundaries where possible, or into the largest chunks that fit the model. Suggestions appear while later chunks are checked; Apply becomes available only after the complete selection is validated. Selections can contain up to 1 MiB of text.");
            ui.label("Grammar & spelling → Liquid selection grammar controls what reaches the model. Protected math, code and links can use a placeholder (x by default), or split the surrounding prose into separate checks. Recognized formatting bodies can be included or skipped. Commands themselves never reach the model. Expand Liquid input in the review to inspect the exact fragments, including before the optional model is prepared.");
            ui.monospace(r"Typst: The #emph[result] $a=b$ hold. → The result x hold.
TeX:   The \emph{result} \(a=b\) hold. → The result x hold.");
            ui.label("TeX prose inside supported math-text commands such as \\text{...} is also checked. Typst equations are protected as a whole. Skipped formatting becomes protected content too. Placeholder changes and corrections across protected boundaries are rejected; splitting may remove useful sentence context.");
            documentation_link(ui, "Liquid model and licence", "https://huggingface.co/LiquidAI/LFM2.5-Encoder-350M-Spellchecker");
        });
        topic(ui, &query, "LTeX+ spelling and grammar", "ltex language tool dictionary spelling grammar British English Oxford configuration spelling corrections diagnostic Java launcher", |ui| {
            ui.label("Grammar & spelling → LTeX+ enables the bundled local LanguageTool checker for TeX and Typst. Its matching Java runtime is included. Setup also offers a custom launcher and Redownload LTeX+; Liquid has Download Liquid to download or repair its optional files. These recovery tasks run in the background and can be cancelled. Harper stays independent. Grammar checking stays on your Mac by default.");
            ui.label("The editor schedules live checks after a short typing pause. Keep checkFrequency set to manual: the editor owns scheduling to prevent stale results. Change language, dictionary, disabledRules and latex commands/environments in LTeX+ configuration, then Apply. Activity reports startup failures; Restart LTeX+ retries. Use Fix or Fix… beside a Problems result to apply a suggestion. After an edit, old results remain visible but cannot change source until refreshed.");
            ui.label("LTeX+ starts with editable mathematical vocabulary and source-format/style exclusions in its configuration JSON. Typst checks exclude code, configuration strings and equations. Capitalized mathematical compounds are exempt from spelling reports. Suggest Oxford spelling variants defaults off in Setup. Follow document language uses the document language policy; turn it off to use the JSON language explicitly. UK English is the fallback. Both checkers remain optional, and enabling both can produce overlapping suggestions.");
            documentation_link(ui, "LTeX+ configuration reference", "https://ltex-plus.github.io/ltex-plus/settings.html");
        });
        topic(ui, &query, "Tables and mathematical grids", "edit table spreadsheet array matrix cases aligned equations Typst LaTeX", |ui| {
            ui.label("Edit → Edit Table opens tables and mathematical grids, including TeX arrays, matrices, cases and aligned formulas, and Typst mat, vec and cases. Use Tab and Shift+Tab to move between cells. Computed cells show locked compiler samples. TeX edits add missing package imports automatically, and Undo restores both imports and inserted code.");
        });
        topic(ui, &query, "Compare TeX documents", "latexdiff latex diff compare two older newer documents generate compile", |ui| {
            ui.label("File → Create LaTeX Diff compares two TeX files. Choose the older and newer files and an output path. Create opens the generated source in a tab and compiles a PDF using your TeX compiler and preview settings. Defaults are under Settings → Tools → TeX tools.");
        });
        topic(ui, &query, "Symbols and Explorer", "draw handwriting Greek lookup package dependency file label reference contents Find explorer symbol", |ui| {
            ui.label("Search Commands for Show document outline, Show included files, Show document labels, or Draw a symbol. Focus an Explorer subpanel and use Find to search its contents. Drawing a TeX symbol adds its required package imports.");
        });
        topic(ui, &query, "Editor and window tips", "source sync reveal effects bracket pair colour themes translucent appearance activity layout font autocomplete editor custom highlights background opacity CJK terminal", |ui| {
            for tip in [
                "Right-click code and choose Reveal in Preview; right-click the preview and choose Reveal in Source. Typst uses Tinymist; TeX needs its compiled SyncTeX map.",
                "Appearance → Effects lets you choose separate source and preview jump cues: Rings, Pulse or Spotlight, with duration and size. Either cue can be turned off. Editor → Editor effects lets each action use its own particle style or Off, plus independent Shake, Flash and Glow. Choose Explosion, Shotgun, Flamethrower, Railgun or Plasma and a shared particle density. The master switch turns all editor effects off.",
                "Select text, then type an opening bracket, quote or $ to surround it. Undo reverses it in one step.",
                "Layout in the title bar groups Code, Split, Preview, Explorer and the bottom panel. Their keyboard shortcuts still work, and toggling a panel keeps its chosen size. Turn off Appearance → Compact layout controls to restore the separate title-bar buttons.",
                "For literal Chinese and Japanese punctuation such as 。 and ！, leave Convert CJK punctuation to ASCII when typing off in Settings → Writing. This option changes committed keyboard input; pasted text is always preserved.",
                "Use the Activity panel to see which services are stale, working or failing; hover an indicator for detail.",
                "Open Terminal from View. Use Find while its input is focused to search terminal scrollback.",
                "Autocomplete symbols identify language-server, snippet and built-in suggestions. Font names appear in their own font. See Snippets above for editable templates and linked fields.",
                "Indentation guides, highlighting uses of local definitions and literal text highlights are under Editor. Their styling never changes saved source.",
                "Appearance includes a translucent background on macOS. Blur radius and Background opacity each have independent directions and Start/End values. The chosen edge uses End, the opposite edge uses Start; either value can be higher. Opacity 100% is opaque and 0% is fully transparent. Uniform uses Start everywhere. Fullscreen disables both effects. PDF page colors stay unchanged.",
                "Settings search covers every category. Choose a result to switch pages and highlight its control. Categories keep their scroll positions and drafts; narrow windows use a selector beside search. The {} title-bar button edits validated JSON, applied only after Save.",
            ] { ui.label(format!("• {tip}")); }
        });
        if !query.matched.get() {
            ui.weak("No matching help topics");
        }
    });
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    crate::desktop_test::observe_scroll(
        "settings.help",
        ui.ctx(),
        scroll.inner_rect,
        scroll.content_size.y,
        scroll.state.offset.y,
        false,
    );
    #[cfg(not(all(feature = "desktop-ui-tests", target_os = "macos")))]
    let _ = scroll;
}

struct Topics<'a> {
    terms: Vec<&'a str>,
    matched: std::cell::Cell<bool>,
}

impl Topics<'_> {
    fn matches(&self, title: &str, keywords: &str) -> bool {
        let found = self.terms.is_empty() || {
            let title = title.to_lowercase();
            let keywords = keywords.to_lowercase();
            self.terms
                .iter()
                .all(|term| title.contains(term) || keywords.contains(term))
        };
        if found {
            self.matched.set(true);
        }
        found
    }
}

fn topic(
    ui: &mut egui::Ui,
    query: &Topics<'_>,
    title: &'static str,
    keywords: &'static str,
    body: impl FnOnce(&mut egui::Ui),
) {
    if query.matches(title, keywords) {
        let searching = !query.terms.is_empty();
        let header = egui::CollapsingHeader::new(title)
            .id_salt(("help-topic", title, searching))
            .default_open(searching)
            .show(ui, body)
            .header_response;
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe(&format!("settings.help.topic.{title}"), &header);
        #[cfg(not(all(feature = "desktop-ui-tests", target_os = "macos")))]
        let _ = header;
    }
}

fn shortcut_table(ui: &mut egui::Ui, id: &str, bindings: &ShortcutBindings, actions: &[A]) {
    egui::Grid::new(id).striped(true).show(ui, |ui| {
        for &action in actions {
            ui.monospace(bindings.display(action).unwrap_or_else(|| "Unbound".into()));
            ui.label(action.label());
            ui.end_row();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable as _};

    #[test]
    fn help_search_opens_matching_topics_and_keeps_browse_state() {
        let settings = AppSettings::default();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(700.0, 800.0))
            .build_ui_state(
                move |ui, search: &mut String| show(ui, &settings, search, false),
                String::new(),
            );
        let heading = "TeX labels and refactoring";
        let answer = "Compile to assign reference numbers. Settings → Tools → TeX reference and label numbers switches between inline numbers and hover cards.";
        harness.run();
        harness.get_by_label(heading);
        assert!(harness.query_by_label(answer).is_none());

        *harness.state_mut() = "LABEL numbers".into();
        harness.run();
        harness.get_by_label(heading);
        harness.get_by_label(answer);
        assert!(harness.query_by_label("Git backups").is_none());

        *harness.state_mut() = "no-such-help-topic".into();
        harness.run();
        harness.get_by_label("No matching help topics");

        harness.state_mut().clear();
        harness.run();
        harness.get_by_label(heading);
        assert!(harness.query_by_label(answer).is_none());
    }
}
