//! Perbandingan lokal tanpa membuka proyek atau memanggil Git.
use super::{Gitok, diff};
use crate::components::{button, hint};
use crate::i18n::review as review_text;
use crate::i18n::{changes as messages, controls};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    PathPromptOptions, Render, StatefulInteractiveElement as _, Styled as _, Task, Window,
    component::{
        WindowExt as _,
        diff::{Diff, DiffFile, DiffInlineUnit, DiffMode, DiffState},
        h_flex, v_flex,
    },
    div,
    prelude::FluentBuilder as _,
};
use similar::TextDiff;
use std::{
    fs,
    io::Read as _,
    path::{Path, PathBuf},
    time::Duration,
};

const MAX_MIB: usize = 2;
const MAX_BYTES: u64 = MAX_MIB as u64 * 1024 * 1024;
const MAX_LINES: usize = 50_000;

fn read_text(path: &Path) -> Result<String, String> {
    let failed = |e: std::io::Error| messages::read_error(path, e);
    if !fs::metadata(path).map_err(failed)?.is_file() {
        return Err(messages::regular_file(path));
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(failed)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    if bytes.len() as u64 > MAX_BYTES
        || bytes.iter().filter(|b| **b == b'\n').count() + usize::from(!bytes.ends_with(b"\n"))
            > MAX_LINES
    {
        return Err(messages::exceeds_limit(path, MAX_MIB, MAX_LINES));
    }
    let text = String::from_utf8(bytes)
        .ok()
        .filter(|s| !s.contains('\0'))
        .ok_or_else(|| messages::invalid_text(path))?;
    Ok(text)
}

fn compare(left: &Path, right: &Path) -> Result<Vec<DiffFile>, String> {
    let a = read_text(left)?;
    let b = read_text(right)?;
    compare_text(&a, &b, left, right)
}

pub(super) fn compare_text(
    a: &str,
    b: &str,
    left: &Path,
    right: &Path,
) -> Result<Vec<DiffFile>, String> {
    if a.is_empty() && b.is_empty() {
        return Ok(vec![]);
    }
    // Nama asli hanya untuk label. Karakter khusus tidak boleh menjadi header patch.
    let ext = right
        .extension()
        .or_else(|| left.extension())
        .and_then(|e| e.to_str())
        .filter(|e| e.len() <= 16 && e.bytes().all(|b| b.is_ascii_alphanumeric()))
        .unwrap_or("txt");
    let name = format!("local.{ext}");
    let mut patch = format!("diff --git a/{name} b/{name}\n--- a/{name}\n+++ b/{name}\n");
    if a == b {
        let count = a.lines().count();
        patch.push_str(&format!("@@ -1,{count} +1,{count} @@\n"));
        for line in a.split_inclusive('\n') {
            patch.push(' ');
            patch.push_str(line);
        }
        if !a.ends_with('\n') {
            patch.push_str("\n\\ No newline at end of file\n");
        }
    } else {
        let diff = TextDiff::configure()
            .timeout(Duration::from_secs(2))
            .diff_lines(a, b);
        patch.push_str(&diff.unified_diff().context_radius(MAX_LINES).to_string());
    }
    DiffFile::parse(&patch).map_err(messages::comparison_error)
}

pub(super) struct LocalFiles {
    owner: gpui_kit::WeakEntity<Gitok>,
    paths: [Option<PathBuf>; 2],
    pub(super) view: Entity<DiffState>,
    pub(super) loading: Option<Task<()>>,
    pub(super) message: String,
}

impl Gitok {
    pub(super) fn compare_files(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<LocalFiles>> {
        if self.operations.is_closing() || window.has_active_dialog(cx) {
            return None;
        }
        let view = cx.new(|cx| {
            DiffState::new([], cx)
                .with_mode(DiffMode::Split)
                .with_inline_unit(Some(DiffInlineUnit::Word))
                .with_inline_max_line_length(diff::WORD_LIMIT)
                .with_min_collapsed_lines(MAX_LINES + 1)
        });
        let owner = cx.weak_entity();
        let files = cx.new(|_| LocalFiles {
            owner,
            paths: [None, None],
            view,
            loading: None,
            message: review_text::COMPARE_FILES_HINT.into(),
        });
        let content = files.clone();
        window.open_dialog(cx, move |d, w, _| {
            d.title(controls::COMPARE_FILES)
                .centered()
                .width(w.viewport_size().width * 0.94)
                .child(content.clone())
        });
        Some(files)
    }
}

impl LocalFiles {
    fn pick(&self, index: usize, cx: &mut Context<Self>) {
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                [
                    review_text::CHOOSE_LEFT_FILE,
                    review_text::CHOOSE_RIGHT_FILE,
                ][index]
                    .into(),
            ),
        });
        cx.spawn(async move |this, cx| {
            let result = picker.await;
            let _ = this.update(cx, |v, cx| match result {
                Ok(Ok(Some(mut paths))) => {
                    if let Some(path) = paths.pop() {
                        v.select(index, path, cx)
                    }
                }
                Ok(Err(e)) => {
                    v.message = e.to_string();
                    cx.notify();
                }
                _ => {}
            });
        })
        .detach();
    }

    pub(super) fn select(&mut self, index: usize, path: PathBuf, cx: &mut Context<Self>) {
        self.paths[index] = Some(path);
        self.refresh(cx);
    }

    pub(super) fn swap(&mut self, cx: &mut Context<Self>) {
        self.paths.swap(0, 1);
        self.refresh(cx);
    }

    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.loading = None;
        self.view.update(cx, |state, cx| state.set_files([], cx));
        cx.notify();
        let [Some(left), Some(right)] = self.paths.clone() else {
            return;
        };
        self.message = review_text::COMPARING_FILES.into();
        self.loading = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { compare(&left, &right) })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.loading = None;
                match result {
                    Ok(files) => {
                        v.message = match files.first() {
                            None => review_text::BOTH_FILES_ARE_EMPTY.into(),
                            Some(f) if !f.has_changes() => {
                                review_text::THE_FILES_ARE_IDENTICAL.into()
                            }
                            Some(f) => messages::totals(f.additions(), f.deletions()),
                        };
                        v.view.update(cx, |state, cx| state.set_files(files, cx));
                    }
                    Err(error) => v.message = error,
                }
                cx.notify();
            });
        }));
    }
}

impl Render for LocalFiles {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paths = [
            review_text::CHOOSE_LEFT_MENU,
            review_text::CHOOSE_RIGHT_MENU,
        ]
        .into_iter()
        .enumerate()
        .map(|(i, label)| {
            let path = self.paths[i].as_deref();
            let name = path
                .map(|path| {
                    let other = self.paths[1 - i].as_deref();
                    for parent in path.ancestors().skip(1) {
                        if let Ok(suffix) = path.strip_prefix(parent)
                            && !other.is_some_and(|p| p.ends_with(suffix))
                        {
                            return suffix.display().to_string();
                        }
                    }
                    path.display().to_string()
                })
                .unwrap_or_else(|| review_text::NO_FILE_SELECTED.into());
            let full = path
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| label.into());
            v_flex()
                .gap_1()
                .min_w_0()
                .flex_1()
                .child(
                    button(("pick-local", i), label, true, cx)
                        .on_click(cx.listener(move |v, _, _, cx| v.pick(i, cx))),
                )
                .child(hint(
                    div().id(("local-name", i)).truncate().child(name),
                    &full,
                ))
        });
        let ready = self.paths.iter().all(Option::is_some);
        let files = self.view.read(cx).files();
        let scheme = self
            .owner
            .read_with(cx, |app, _| app.settings.diff_theme())
            .unwrap_or_default();
        let changed = files.iter().any(DiffFile::has_changes);
        v_flex()
            .gap_2()
            .text_sm()
            .child(h_flex().gap_2().children(paths))
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(div().flex_1().child(self.message.clone()))
                    .child(super::diff_theme::picker(self.owner.clone(), scheme, cx))
                    .when(ready, |bar| {
                        bar.child(button("swap-files", controls::SWAP, true, cx).on_click(
                            cx.listener(|v, _, _, cx| {
                                v.swap(cx);
                            }),
                        ))
                        .child(
                            button("reload-files", controls::RELOAD, true, cx)
                                .on_click(cx.listener(|v, _, _, cx| v.refresh(cx))),
                        )
                    })
                    .when(changed, |bar| {
                        bar.children(diff::change_controls(&self.view, cx))
                    }),
            )
            .when(!files.is_empty(), |body| {
                body.child(
                    div().h(w.viewport_size().height * 0.60).w_full().child(
                        super::diff_theme::surface(
                            Diff::new(&self.view)
                                .header_visible(false)
                                .sticky_header(false)
                                .soft_wrap(true)
                                .syntax_highlight(true)
                                .size_full(),
                            scheme,
                            cx,
                        ),
                    ),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(a: &str, b: &str) -> Vec<DiffFile> {
        let dir = tempfile::tempdir().unwrap();
        let left = dir.path().join("before name.txt");
        let right = dir.path().join("after name.txt");
        fs::write(&left, a).unwrap();
        fs::write(&right, b).unwrap();
        compare(&left, &right).unwrap()
    }

    #[test]
    fn standalone_diff_keeps_context_and_reports_each_side() {
        let files = pair("same\nold\nlast\n", "same\nnew\nextra\nlast\n");
        assert_eq!(files.len(), 1);
        let f = &files[0];
        assert_eq!((f.deletions(), f.additions()), (1, 2));
        assert!(f.source_lines().any(|(_, s)| s.as_ref() == "last"));
        assert_eq!(pair("", "new")[0].additions(), 1);
        assert_eq!(pair("old", "")[0].deletions(), 1);
        assert!(pair("a", "a\n")[0].has_changes());
    }

    #[test]
    fn language_detection_uses_the_extension_without_parsing_the_path_as_a_header() {
        let dir = tempfile::tempdir().unwrap();
        let left = dir.path().join("old.rs");
        let right = dir.path().join("new name.rs");
        fs::write(&left, "fn before() {}").unwrap();
        fs::write(&right, "fn after() {}").unwrap();
        let files = compare(&left, &right).unwrap();
        assert_eq!(files[0].language().as_ref(), "rust");
    }

    #[test]
    fn unchanged_files_show_both_sides() {
        assert!(pair("", "").is_empty());
        for text in ["same", "same\n", "a\r\nb\r\n", "共同\n🦀\n"] {
            let files = pair(text, text);
            assert!(!files[0].has_changes());
            assert!(files[0].source_lines().count() >= text.lines().count());
        }
    }

    #[test]
    fn patch_counts_stay_unformatted_when_display_counts_use_commas() {
        let text = "same\n".repeat(1234);
        let files = pair(&text, &text);
        assert_eq!(files[0].source_lines().count(), 1234);
        assert!(!files[0].has_changes());
    }

    #[test]
    fn line_limit_includes_the_last_unterminated_line() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("東京.txt");
        let text = "x\n".repeat(MAX_LINES);
        fs::write(&file, &text).unwrap();
        assert_eq!(read_text(&file).unwrap(), text);
        fs::write(&file, text + "x").unwrap();
        assert_eq!(
            read_text(&file).unwrap_err(),
            format!(
                "{} exceeds the limit of 2 MiB or 50,000 lines.",
                file.display()
            )
        );
    }

    #[test]
    fn invalid_files_are_not_shown_as_empty() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test");
        assert!(read_text(dir.path()).is_err());
        assert!(read_text(&file).is_err());
        for data in [
            vec![0],
            vec![255],
            vec![b'\n'; MAX_LINES + 1],
            vec![b'a'; MAX_BYTES as usize + 1],
        ] {
            fs::write(&file, data).unwrap();
            assert!(read_text(&file).is_err());
        }
    }
}
