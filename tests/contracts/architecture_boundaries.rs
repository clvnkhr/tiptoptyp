use proc_macro2::{TokenStream, TokenTree};
use std::{collections::HashSet, fs, path::Path};
use syn::{
    Expr, UseTree,
    visit::{self, Visit},
};

#[derive(Default)]
struct Dependencies {
    symbols: HashSet<String>,
    teardown: usize,
    preview_calls: HashSet<String>,
    in_preview: bool,
}

fn test_only(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("test")
            || (a.path().is_ident("cfg")
                && a.parse_args::<syn::Path>()
                    .is_ok_and(|p| p.is_ident("test")))
    })
}

fn field(expr: &Expr, name: &str) -> bool {
    matches!(expr, Expr::Field(f) if matches!(&f.member, syn::Member::Named(id) if id == name))
}

impl Dependencies {
    fn parse(source: &str) -> Self {
        let mut deps = Self::default();
        deps.visit_file(&syn::parse_file(source).expect("valid Rust"));
        deps
    }

    fn import(&mut self, prefix: &str, tree: &UseTree) {
        match tree {
            UseTree::Group(g) => {
                for item in &g.items {
                    self.import(prefix, item)
                }
            }
            UseTree::Path(p) => {
                self.symbols.insert(format!("{prefix}{}", p.ident));
                self.import(&format!("{prefix}{}::", p.ident), &p.tree);
            }
            UseTree::Glob(_) => {
                self.symbols.insert(format!("{prefix}*"));
            }
            UseTree::Name(n) => {
                self.symbols.insert(format!("{prefix}{}", n.ident));
            }
            UseTree::Rename(r) => {
                self.symbols.insert(format!("{prefix}{}", r.ident));
            }
        }
    }

    // Macro arguments need not be Rust expressions. Preserve token boundaries,
    // including nested groups, without interpreting strings as code.
    fn macro_body(&mut self, tokens: TokenStream) {
        let mut path = String::new();
        for token in tokens {
            match token {
                TokenTree::Ident(id) => {
                    self.visit_ident(&id);
                    if path.ends_with("::") {
                        self.symbols.insert(format!("{path}{id}"));
                    }
                    path = id.to_string();
                }
                TokenTree::Punct(mark) if mark.as_char() == ':' => path.push(':'),
                TokenTree::Group(g) => {
                    self.macro_body(g.stream());
                    path.clear();
                }
                _ => path.clear(),
            }
        }
    }

    fn forbid(&self, file: &str, forbidden: &[&str]) {
        for &name in forbidden {
            assert!(
                !self.symbols.contains(name),
                "{file} crosses the {name} boundary"
            );
        }
    }
}

macro_rules! visit_production {
    ($($method:ident: $ty:ident),* $(,)?) => {$(
        fn $method(&mut self, node: &'ast syn::$ty) {
            if !test_only(&node.attrs) { visit::$method(self,node); }
        }
    )*};
}

impl<'ast> Visit<'ast> for Dependencies {
    visit_production! {
        visit_item_mod: ItemMod, visit_item_impl: ItemImpl, visit_item_fn: ItemFn,
        visit_item_enum: ItemEnum, visit_item_const: ItemConst,
        visit_item_static: ItemStatic, visit_item_trait: ItemTrait, visit_item_type: ItemType,
        visit_item_macro: ItemMacro, visit_item_union: ItemUnion, visit_item_foreign_mod: ItemForeignMod,
        visit_field: Field, visit_expr_block: ExprBlock, visit_local: Local,
    }

    fn visit_visibility(&mut self, _: &'ast syn::Visibility) {}

    fn visit_attribute(&mut self, _: &'ast syn::Attribute) {}

    fn visit_ident(&mut self, name: &'ast syn::Ident) {
        self.symbols
            .insert(name.to_string().trim_start_matches("r#").to_owned());
    }

    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        if !test_only(&item.attrs) {
            self.import("", &item.tree);
            visit::visit_item_use(self, item);
        }
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        let mut prefix = String::new();
        for segment in &path.segments {
            prefix.push_str(&segment.ident.to_string());
            self.symbols.insert(prefix.clone());
            prefix.push_str("::");
        }
        visit::visit_path(self, path);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        self.visit_path(&mac.path);
        self.macro_body(mac.tokens.clone());
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        if !test_only(&node.attrs) {
            let old = std::mem::replace(
                &mut self.in_preview,
                matches!(
                    node.sig.ident.to_string().as_str(),
                    "show_preview" | "show_document_preview"
                ),
            );
            visit::visit_impl_item_fn(self, node);
            self.in_preview = old;
        }
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        if let Expr::Path(function) = &*call.func
            && let Some(name) = function.path.segments.last()
        {
            self.symbols.insert(format!("{}()", name.ident));
        }
        visit::visit_expr_call(self, call);
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        self.symbols.insert(format!("{}()", call.method));
        if self.in_preview {
            self.preview_calls.insert(call.method.to_string());
        }
        if let Expr::Field(receiver) = &*call.receiver
            && let syn::Member::Named(id) = &receiver.member
        {
            self.symbols.insert(format!("{id}.{}()", call.method));
        }
        visit::visit_expr_method_call(self, call);
    }

    fn visit_expr_field(&mut self, expr: &'ast syn::ExprField) {
        if let Expr::Field(parent) = &*expr.base
            && let syn::Member::Named(parent) = &parent.member
            && let syn::Member::Named(name) = &expr.member
        {
            self.symbols.insert(format!("{parent}.{name}"));
        }
        if field(&expr.base, "document") {
            self.symbols.insert("document.*".into());
        }
        visit::visit_expr_field(self, expr);
    }

    fn visit_expr_assign(&mut self, assignment: &'ast syn::ExprAssign) {
        if field(&assignment.left, "webview")
            && matches!(&*assignment.right,Expr::Path(p) if p.path.is_ident("None"))
        {
            self.teardown += 1;
        }
        visit::visit_expr_assign(self, assignment);
    }

    fn visit_item_struct(&mut self, item: &'ast syn::ItemStruct) {
        if !test_only(&item.attrs) {
            if item.ident == "Tabs" {
                for field in &item.fields {
                    if let Some(id) = &field.ident
                        && matches!(
                            id.to_string().as_str(),
                            "records" | "active" | "preview" | "order"
                        )
                    {
                        assert!(
                            matches!(field.vis, syn::Visibility::Inherited),
                            "Tabs::{id} must only change through tab transitions"
                        );
                    }
                }
            }
            self.symbols.insert(format!("struct {}", item.ident));
            visit::visit_item_struct(self, item);
        }
    }

    fn visit_type_path(&mut self, ty: &'ast syn::TypePath) {
        if let Some(segment) = ty.path.segments.last()
            && let syn::PathArguments::AngleBracketed(args) = &segment.arguments
        {
            for arg in &args.args {
                if let syn::GenericArgument::Type(syn::Type::Path(inner)) = arg
                    && let Some(name) = inner.path.segments.last()
                {
                    self.symbols
                        .insert(format!("{}<{}>", segment.ident, name.ident));
                }
            }
        }
        visit::visit_type_path(self, ty);
    }

    fn visit_lit_str(&mut self, s: &'ast syn::LitStr) {
        let value = s.value();
        if value == "tiptoptyp-git" || value.starts_with("--diagnostic-format") {
            self.symbols
                .insert(value.split('=').next().unwrap().to_owned());
        }
    }
}

fn sources(root: &Path, visit: &mut impl FnMut(&Path)) {
    for item in fs::read_dir(root).unwrap() {
        let entry = item.unwrap();
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            sources(&path, visit);
        } else if path.extension().is_some_and(|s| s == "rs") {
            visit(&path);
        }
    }
}

#[test]
fn grouped_imports_macro_arguments_and_optional_code_are_checked_but_trivia_and_tests_are_not() {
    let deps = Dependencies::parse(
        r##"
        use std::{fs as disk, process::{Command as Tool}};
        #[cfg(test)] use super::*;
        struct Cache { #[cfg(test)] counter: usize, enabled: bool }
        #[cfg(test)] mod fixture {fn read(){fake();}}
        impl Cache {
            #[cfg(test)] fn setup(&self) {test_only();}
            #[cfg(target_os="windows")] fn run(&self) { println!("{}", std::env::var("key")); }
        }
        #[cfg(any(test, feature="probe"))] fn after() {std :: thread::spawn(|| {});}
        // ignored_comment()
        /// fake_doc
        fn runtime() { let _=r#"other::fake_string()"#; }
    "##,
    );
    deps.forbid(
        "fixture",
        &[
            "super::*",
            "counter",
            "fake",
            "test_only",
            "ignored_comment",
            "fake_doc",
            "fake_string",
        ],
    );
    for name in [
        "std::fs",
        "std::process",
        "std::process::Command",
        "std::env",
        "enabled",
        "std::thread",
        "runtime",
    ] {
        assert!(deps.symbols.contains(name), "{name}");
    }
}

#[test]
fn core_is_platform_independent() {
    let manifest: toml::Value = toml::from_str(include_str!("../../core/Cargo.toml")).unwrap();
    let dependencies = manifest["dependencies"].as_table().unwrap();
    assert_eq!(dependencies.keys().collect::<Vec<_>>(), ["serde"]);
    assert!(manifest.get("target").is_none());
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("core/src"),
        &mut |p| {
            Dependencies::parse(&fs::read_to_string(p).unwrap()).forbid(
                p.to_str().unwrap(),
                &[
                    "fs",
                    "process",
                    "thread",
                    "env",
                    "eframe",
                    "wry",
                    "rfd",
                    "Instant::now",
                    "SystemTime::now",
                    "Command::new",
                    "include_bytes",
                ],
            );
        },
    );
}

#[test]
fn application_ownership_boundaries() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut visited = HashSet::new();
    sources(&root, &mut |path| {
        let relative = path
            .strip_prefix(&root)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/");
        let file = relative.as_str();
        let deps = Dependencies::parse(&fs::read_to_string(path).unwrap());
        let forbid = |symbols: &[&str]| deps.forbid(file, symbols);
        if file != "viewport_fonts.rs" {
            forbid(&["show_viewport_immediate"]);
        }
        if !matches!(file, "theme.rs" | "viewport_fonts.rs" | "font_preview.rs") {
            forbid(&["set_fonts"]);
        }
        if matches!(
            file,
            "app.rs"
                | "app/native_views.rs"
                | "app/settings_view.rs"
                | "app/editor_view.rs"
                | "app/tooltips.rs"
                | "window_logo.rs"
                | "windowing.rs"
        ) {
            forbid(&["ViewportCommand::Focus"]);
        }
        if matches!(
            file,
            "app.rs" | "app/workspace_view.rs" | "app/native_views.rs"
        ) {
            assert_eq!(
                deps.teardown,
                usize::from(file == "app/native_views.rs"),
                "{file}: preview teardown"
            );
        }
        if matches!(file, "app.rs" | "app/workspace_view.rs") {
            forbid(&[
                "connection.initialized()",
                "connection.connect()",
                "recovery.recovered()",
                "preview.was_visible",
            ]);
        }
        if file.starts_with("compiler/") {
            forbid(&[
                "egui",
                "eframe",
                "PreviewController",
                "crate::app",
                "crate::tinymist",
            ]);
        }
        if matches!(file, "compiler.rs" | "app/build.rs") {
            forbid(&[
                "parse_typst_short_output",
                "classify_watch_line",
                "PrivateSourceMirror",
                "Command::new",
                "--diagnostic-format",
            ]);
        }
        if file == "git/repository.rs" || file.starts_with("git/repository/") {
            forbid(&[
                "egui",
                "eframe",
                "crate::app",
                "crate::git::editor",
                "super::editor",
                "GitPanel",
                "GitEditorState",
            ]);
        }
        if matches!(
            file,
            "app/explorer_view.rs"
                | "app/package_browser.rs"
                | "app/popup_layout.rs"
                | "app/find_bar.rs"
                | "app/shortcut_editor.rs"
        ) {
            forbid(&[
                "super::*",
                "EditorApp",
                "std::fs",
                "std::process",
                "std::thread",
                "LatestJob",
                "ExclusiveJob",
                "request_repaint",
                "Command::new",
            ]);
        }
        if matches!(
            file,
            "app/settings_panel.rs"
                | "app/settings_controls.rs"
                | "app/icons.rs"
                | "app/tooltips.rs"
                | "app/completion_popup.rs"
        ) {
            forbid(&[
                "super::*",
                "EditorApp",
                "resolve_tool",
                "restart_tinymist",
                "document.*",
            ]);
        }
        match file {
            "app.rs" => {
                forbid(&[
                    "focus_explorer_search",
                    "git_explorer_reveal",
                    "LatestJob<ProjectIndex>",
                    "analyze_project()",
                    "WORKSPACE_REFRESH_INTERVAL",
                    "EXTERNAL_FILE_CHECK_INTERVAL",
                    "struct SceneDocument",
                    "snapshot_font_file",
                    "apply_snapshot_scene",
                    "git_child_window_visible",
                    "tiptoptyp-git",
                ]);
                assert!(deps.preview_calls.contains("preview_status_snapshot"));
                for method in [
                    "interactive_active",
                    "interactive_transitioning",
                    "should_attempt_interactive",
                ] {
                    assert!(
                        !deps.preview_calls.contains(method),
                        "show_preview recomputes {method}"
                    );
                }
            }
            "app/native_views.rs" => forbid(&["show_git_window"]),
            "app/explorer_view.rs" => forbid(&[
                "WorkspaceTree",
                "GitPanel",
                "request_workspace_scan",
                "refresh_workspace",
                "apply_view_output",
                "open_package_manager()",
                "navigate_file_location",
                "request_document_replacement",
            ]),
            "app/settings_panel.rs" | "app/settings_view.rs" => forbid(&["resolve_path_program"]),
            "git.rs" | "git/editor.rs" | "git/editor/actions.rs" => forbid(&[
                "Command::new",
                "run_command",
                "parse_status",
                "parse_hunks",
                "change_index",
                "compare_buffer",
            ]),
            "git/view.rs" | "git/editor/view.rs" => forbid(&[
                "Repository",
                "ExclusiveJob",
                "LatestJob",
                "std::fs",
                "std::process",
                "Command::new",
                "execute()",
                "status()",
                "change_index()",
            ]),
            "screenshot.rs" => forbid(&[
                "LaunchOptions",
                "LaunchMode",
                "parse_launch_options",
                "crate::launch",
            ]),
            "lsp/transport.rs" | "lsp/protocol.rs" => forbid(&[
                "crate",
                "super",
                "eframe",
                "egui",
                "std::process",
                "std::thread",
            ]),
            "capabilities.rs" => forbid(&[
                "eframe",
                "egui",
                "std::fs",
                "std::process",
                "Command::new",
                "std::env",
            ]),
            "compiler.rs" => forbid(&[
                "rasterize_pdf",
                "parse_pdf_links",
                "quick_xml",
                "image::load_from_memory",
                "PdfDocumentCatalog",
                "Vec<PreviewPage>",
                "PdfRasterMode",
            ]),
            "language_support.rs" => forbid(&[
                "egui",
                "std::fs",
                "std::process",
                "resolve_tool",
                "Command::new",
            ]),
            "tinymist_sync.rs" => forbid(&[
                "egui",
                "std::process",
                "std::thread",
                "std::fs",
                "TinymistSidecar",
                "EditorApp",
            ]),
            "preview.rs" => forbid(&["TinymistSidecar", "egui::Context", "request_repaint_after"]),
            "index_jobs.rs" => {
                forbid(&["egui", "ExclusiveJob", "ProcessSupervisor", "Command::new"])
            }
            "workspace_service.rs" => forbid(&["fs::read", "std::fs::read"]),
            "pdf.rs" => forbid(&[
                "crate::compiler",
                "eframe",
                "egui",
                "CompileRequest",
                "CompileArtifact",
            ]),
            "asset.rs" => forbid(&["compiler"]),
            "save_transaction.rs" => forbid(&[
                "std::fs",
                "std::thread",
                "eframe",
                "egui",
                "DocumentKey",
                "struct SaveReceipt",
                "struct SaveRequest",
                "to_owned",
                "to_vec",
            ]),
            "native_window.rs" => forbid(&["keyWindow", "GetActiveWindow", "active_window_handle"]),
            _ => {}
        }
        visited.insert(relative);
    });
    for file in [
        "app.rs",
        "app/native_views.rs",
        "git/repository.rs",
        "compiler.rs",
        "index_jobs.rs",
        "preview.rs",
        "viewport_fonts.rs",
        "workspace_service.rs",
    ] {
        assert!(visited.contains(file), "update ownership checks for {file}");
    }
}
