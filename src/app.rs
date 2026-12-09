use crate::diff::{self, Difference, DifferenceKind};
use crate::document::{self, JsonDocument};
use crate::language::Language;
use crate::stats::{self, Aggregate, ArrayInfo, JsonStats};
use eframe::egui::{self, Color32, RichText};
use serde_json::Value;
use std::path::{Path, PathBuf};

const SHORTCUT_MODIFIER: &str = if cfg!(target_os = "macos") {
    "Command"
} else {
    "Ctrl"
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Viewer,
    Diff,
    Stats,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum DiffFilter {
    #[default]
    All,
    Added,
    Removed,
    Changed,
}

#[derive(Default)]
struct DocumentPane {
    input: String,
    document: Option<JsonDocument>,
    error: Option<String>,
    search: String,
    case_sensitive: bool,
    matches: Vec<String>,
    current_match: usize,
}

impl DocumentPane {
    fn set_document(&mut self, document: JsonDocument) {
        self.input = document.source.clone();
        self.document = Some(document);
        self.error = None;
        self.refresh_search();
    }

    fn parse_input(&mut self, name: &str, language: Language) {
        if self.input.trim().is_empty() {
            self.error = Some(
                language
                    .text("JSONを貼り付けてください。", "Paste some JSON first.")
                    .to_owned(),
            );
            return;
        }
        match document::parse_text(name, self.input.clone(), language) {
            Ok(document) => self.set_document(document),
            Err(error) => self.error = Some(error),
        }
    }

    fn clear(&mut self) {
        *self = Self::default();
    }

    fn refresh_search(&mut self) {
        self.matches.clear();
        if let Some(document) = &self.document
            && !self.search.is_empty()
        {
            collect_matches(
                &document.value,
                "$",
                None,
                &self.search,
                self.case_sensitive,
                &mut self.matches,
            );
        }
        self.current_match = self.current_match.min(self.matches.len().saturating_sub(1));
    }
}

pub struct NJsonApp {
    language: Language,
    tab: Tab,
    viewer: DocumentPane,
    diff_left: DocumentPane,
    diff_right: DocumentPane,
    differences: Vec<Difference>,
    current_difference: usize,
    diff_filter: DiffFilter,
    diff_results_visible: bool,
    viewer_paste_visible: bool,
    viewer_source_visible: bool,
    diff_left_paste_visible: bool,
    diff_right_paste_visible: bool,
    effective_dark: bool,
    selected_array: usize,
    selected_field: usize,
    status: Option<String>,
}

impl NJsonApp {
    pub fn new(cc: &eframe::CreationContext<'_>, language: Language) -> Self {
        install_japanese_font(&cc.egui_ctx);
        let mut app = Self {
            language,
            tab: Tab::Viewer,
            viewer: DocumentPane::default(),
            diff_left: DocumentPane::default(),
            diff_right: DocumentPane::default(),
            differences: Vec::new(),
            current_difference: 0,
            diff_filter: DiffFilter::All,
            diff_results_visible: false,
            viewer_paste_visible: false,
            viewer_source_visible: false,
            diff_left_paste_visible: false,
            diff_right_paste_visible: false,
            effective_dark: cc.egui_ctx.system_theme() != Some(egui::Theme::Light),
            selected_array: 0,
            selected_field: 0,
            status: None,
        };
        app.apply_system_theme(&cc.egui_ctx);
        app
    }

    fn apply_system_theme(&mut self, ctx: &egui::Context) {
        let dark = ctx.system_theme() != Some(egui::Theme::Light);
        ctx.set_visuals(if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        });
        self.effective_dark = dark;
    }

    fn open_into_viewer(&mut self, path: &Path) {
        let language = self.language;
        match document::load_file(path, language) {
            Ok(document) => {
                self.viewer.set_document(document);
                self.viewer_paste_visible = false;
                self.viewer_source_visible = false;
                self.selected_array = 0;
                self.selected_field = 0;
                self.status = Some(
                    language
                        .text("ファイルを読み込みました。", "File loaded.")
                        .to_owned(),
                );
            }
            Err(error) => self.viewer.error = Some(error),
        }
    }

    fn open_into_diff(&mut self, path: &Path, left: bool) {
        match document::load_file(path, self.language) {
            Ok(document) => {
                if left {
                    self.diff_left.set_document(document);
                    self.diff_left_paste_visible = false;
                } else {
                    self.diff_right.set_document(document);
                    self.diff_right_paste_visible = false;
                }
                self.start_diff_if_ready();
            }
            Err(error) => {
                if left {
                    self.diff_left.error = Some(error);
                } else {
                    self.diff_right.error = Some(error);
                }
            }
        }
    }

    fn pick_file(&mut self, target: Tab, left: bool) {
        let language = self.language;
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("JSON", &["json", "jsonc"])
            .add_filter(language.text("すべてのファイル", "All files"), &["*"])
            .pick_file()
        {
            if target == Tab::Diff {
                self.open_into_diff(&path, left);
            } else {
                self.open_into_viewer(&path);
            }
        }
    }

    fn refresh_diff(&mut self) {
        self.differences = match (
            self.diff_left.document.as_ref(),
            self.diff_right.document.as_ref(),
        ) {
            (Some(left), Some(right)) => diff::compare(&left.value, &right.value),
            _ => Vec::new(),
        };
        self.current_difference = 0;
    }

    fn start_diff_if_ready(&mut self) {
        if self.diff_left.document.is_some() && self.diff_right.document.is_some() {
            self.refresh_diff();
            self.diff_filter = DiffFilter::All;
            self.diff_results_visible = true;
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let language = self.language;
        let paths: Vec<PathBuf> = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_owned())
                .collect()
        });
        if paths.is_empty() {
            return;
        }
        match self.tab {
            Tab::Diff => {
                if paths.len() >= 2 {
                    self.open_into_diff(&paths[0], true);
                    self.open_into_diff(&paths[1], false);
                } else if self.diff_left.document.is_some() && self.diff_right.document.is_none() {
                    self.open_into_diff(&paths[0], false);
                } else if self.diff_left.document.is_some() && self.diff_right.document.is_some() {
                    let use_left = ctx
                        .input(|input| input.pointer.hover_pos())
                        .is_none_or(|position| position.x < ctx.content_rect().center().x);
                    self.open_into_diff(&paths[0], use_left);
                } else {
                    self.open_into_diff(&paths[0], true);
                    self.status = Some(
                        language
                            .text(
                                "左側へ読み込みました。右側にもファイルをドロップしてください。",
                                "File loaded on the left. Drop another file on the right.",
                            )
                            .to_owned(),
                    );
                }
            }
            _ => self.open_into_viewer(&paths[0]),
        }
    }

    fn handle_viewer_shortcuts(&mut self, ctx: &egui::Context) {
        let language = self.language;
        if self.tab != Tab::Viewer {
            return;
        }

        if ctx.input(|input| input.modifiers.command && input.key_pressed(egui::Key::O)) {
            self.pick_file(Tab::Viewer, true);
            return;
        }

        if self.viewer.document.is_none() && !self.viewer_paste_visible {
            let pasted = ctx.input(|input| {
                input.events.iter().rev().find_map(|event| match event {
                    egui::Event::Paste(text) => Some(text.clone()),
                    _ => None,
                })
            });
            if let Some(text) = pasted {
                self.viewer.input = text;
                self.viewer
                    .parse_input(language.text("貼り付けたJSON", "Pasted JSON"), language);
                if self.viewer.document.is_some() {
                    self.selected_array = 0;
                    self.selected_field = 0;
                    self.status = Some(
                        language
                            .text(
                                "クリップボードのJSONを読み込みました。",
                                "JSON loaded from the clipboard.",
                            )
                            .to_owned(),
                    );
                } else {
                    self.viewer_paste_visible = true;
                }
            }
        }
    }

    fn handle_diff_shortcuts(&mut self, ctx: &egui::Context) {
        let language = self.language;
        if self.tab != Tab::Diff || self.diff_results_visible {
            return;
        }
        let use_left = if self.diff_left.document.is_none() {
            true
        } else if self.diff_right.document.is_none() {
            false
        } else {
            ctx.input(|input| input.pointer.hover_pos())
                .is_none_or(|position| position.x < ctx.content_rect().center().x)
        };

        if ctx.input(|input| input.modifiers.command && input.key_pressed(egui::Key::O)) {
            self.pick_file(Tab::Diff, use_left);
            return;
        }

        if self.diff_left_paste_visible || self.diff_right_paste_visible {
            return;
        }
        let pasted = ctx.input(|input| {
            input.events.iter().rev().find_map(|event| match event {
                egui::Event::Paste(text) => Some(text.clone()),
                _ => None,
            })
        });
        if let Some(text) = pasted {
            let pane = if use_left {
                &mut self.diff_left
            } else {
                &mut self.diff_right
            };
            pane.input = text;
            pane.parse_input(diff_side_title(language, use_left), language);
            if pane.error.is_none() {
                if use_left {
                    self.diff_left_paste_visible = false;
                } else {
                    self.diff_right_paste_visible = false;
                }
                self.start_diff_if_ready();
            } else if use_left {
                self.diff_left_paste_visible = true;
            } else {
                self.diff_right_paste_visible = true;
            }
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let language = self.language;
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), 48.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.add_space(8.0);
                ui.spacing_mut().item_spacing.x = 8.0;
                for (tab, label) in [
                    (Tab::Viewer, language.text("JSON表示", "JSON Viewer")),
                    (Tab::Diff, language.text("差分比較", "Compare")),
                    (Tab::Stats, language.text("集計・統計", "Statistics")),
                ] {
                    if header_tab_button(ui, self.tab == tab, label).clicked() {
                        self.tab = tab;
                    }
                }
            },
        );
        ui.separator();
    }

    fn viewer_ui(&mut self, root: &mut egui::Ui) {
        let language = self.language;
        egui::CentralPanel::default().show(root, |ui| {
            if self.viewer.document.is_none() {
                if self.viewer_paste_visible {
                    ui.group(|ui| {
                        ui.heading(language.text("貼り付けたJSONを確認", "Review pasted JSON"));
                        ui.label(language.text(
                            "JSONを修正してから再解析できます。",
                            "Edit the JSON and parse it again.",
                        ));
                        json_text_editor(
                            ui,
                            &mut self.viewer.input,
                            "viewer_paste_scroll",
                            300.0,
                            12,
                            language.text("ここにJSONを貼り付けてください", "Paste JSON here"),
                        );
                        ui.horizontal(|ui| {
                            if ui
                                .button(language.text("再解析して表示", "Parse and show"))
                                .clicked()
                            {
                                self.viewer.parse_input(
                                    language.text("貼り付けたJSON", "Pasted JSON"),
                                    language,
                                );
                                if self.viewer.document.is_some() {
                                    self.viewer_paste_visible = false;
                                    self.selected_array = 0;
                                    self.selected_field = 0;
                                }
                            }
                            if ui.button(language.text("キャンセル", "Cancel")).clicked() {
                                self.viewer.clear();
                                self.viewer_paste_visible = false;
                            }
                        });
                    });
                    show_messages(ui, &self.viewer);
                } else {
                    show_messages(ui, &self.viewer);
                    let response = json_drop_zone(ui, language);
                    if response.clicked() {
                        self.pick_file(Tab::Viewer, true);
                    }
                }
                return;
            }

            let document_name = self.viewer.document.as_ref().unwrap().name.clone();
            let summary = type_summary(&self.viewer.document.as_ref().unwrap().value, language);
            let mut open_another = false;
            ui.horizontal_wrapped(|ui| {
                ui.strong(document_name);
                ui.label(summary);
                ui.separator();
                if ui
                    .button(language.text("入力内容を編集", "Edit source"))
                    .clicked()
                {
                    self.viewer_source_visible = !self.viewer_source_visible;
                }
                if ui
                    .button(language.text("別のJSONを開く", "Open another JSON"))
                    .clicked()
                {
                    open_another = true;
                }
            });
            if open_another {
                self.viewer.clear();
                self.viewer_source_visible = false;
                self.viewer_paste_visible = false;
                return;
            }
            show_messages(ui, &self.viewer);

            if self.viewer_source_visible {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.strong(language.text(
                            "入力内容（編集可能・元ファイルは上書きしません）",
                            "Source text (edits stay in the app)",
                        ));
                        if ui.button(language.text("閉じる", "Close")).clicked() {
                            self.viewer_source_visible = false;
                        }
                    });
                    json_text_editor(
                        ui,
                        &mut self.viewer.input,
                        "viewer_source_scroll",
                        260.0,
                        12,
                        language.text("JSONテキスト", "JSON text"),
                    );
                    if ui
                        .button(language.text("編集内容を再解析して表示", "Parse and show edits"))
                        .clicked()
                    {
                        let name = self
                            .viewer
                            .document
                            .as_ref()
                            .map(|document| document.name.clone())
                            .unwrap_or_else(|| {
                                language.text("編集したJSON", "Edited JSON").to_owned()
                            });
                        self.viewer.parse_input(&name, language);
                        if self.viewer.error.is_none() {
                            self.viewer_source_visible = false;
                            self.selected_array = 0;
                            self.selected_field = 0;
                        }
                    }
                });
            }

            self.search_bar(ui);
            ui.separator();
            let document = self.viewer.document.as_ref().unwrap();
            let current = self.viewer.matches.get(self.viewer.current_match).cloned();
            egui::ScrollArea::both()
                .id_salt("json_tree_scroll")
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .show(ui, |ui| {
                    show_json_tree(
                        ui,
                        "root",
                        "$",
                        &document.value,
                        TreeSearch {
                            query: &self.viewer.search,
                            case_sensitive: self.viewer.case_sensitive,
                            current: current.as_deref(),
                        },
                        language,
                    );
                });
        });
    }

    fn search_bar(&mut self, ui: &mut egui::Ui) {
        let language = self.language;
        let old_search = self.viewer.search.clone();
        let old_case = self.viewer.case_sensitive;
        ui.horizontal_wrapped(|ui| {
            ui.label(language.text("検索:", "Search:"));
            ui.add(
                egui::TextEdit::singleline(&mut self.viewer.search)
                    .desired_width(260.0)
                    .hint_text(language.text("キー名または値", "Key or value")),
            );
            ui.checkbox(
                &mut self.viewer.case_sensitive,
                language.text("大文字・小文字を区別", "Match case"),
            );
            if !self.viewer.matches.is_empty() {
                if ui.button(language.text("◀ 前", "◀ Prev")).clicked() {
                    self.viewer.current_match = if self.viewer.current_match == 0 {
                        self.viewer.matches.len() - 1
                    } else {
                        self.viewer.current_match - 1
                    };
                }
                if ui.button(language.text("次 ▶", "Next ▶")).clicked() {
                    self.viewer.current_match =
                        (self.viewer.current_match + 1) % self.viewer.matches.len();
                }
                ui.label(format!(
                    "{}/{}  {}",
                    self.viewer.current_match + 1,
                    self.viewer.matches.len(),
                    self.viewer.matches[self.viewer.current_match]
                ));
            } else if !self.viewer.search.is_empty() {
                ui.label(language.text("一致なし", "No matches"));
            }
        });
        if old_search != self.viewer.search || old_case != self.viewer.case_sensitive {
            self.viewer.refresh_search();
        }
    }

    fn diff_ui(&mut self, root: &mut egui::Ui) {
        let language = self.language;
        let ctx = root.ctx().clone();
        egui::CentralPanel::default().show(root, |ui| {
            if !self.diff_results_visible {
                ui.heading(language.text("比較する2つのJSONを選択", "Choose two JSON inputs to compare"));
                ui.label(match language {
                    Language::Japanese => format!(
                        "各エリアをクリック、ファイルをドロップ、または{SHORTCUT_MODIFIER}+Vで入力します。左右が揃うと自動比較します。"
                    ),
                    Language::English => format!(
                        "Click either area, drop a file, or paste with {SHORTCUT_MODIFIER}+V. Comparison starts when both inputs are ready."
                    ),
                });
                ui.add_space(10.0);
                let mut open_left = false;
                let mut open_right = false;
                let mut parsed_left = false;
                let mut parsed_right = false;
                ui.columns(2, |columns| {
                    (open_left, parsed_left) = diff_source_card(
                        &mut columns[0],
                        true,
                        &mut self.diff_left,
                        &mut self.diff_left_paste_visible,
                        language,
                    );
                    (open_right, parsed_right) = diff_source_card(
                        &mut columns[1],
                        false,
                        &mut self.diff_right,
                        &mut self.diff_right_paste_visible,
                        language,
                    );
                });
                if open_left {
                    self.pick_file(Tab::Diff, true);
                }
                if open_right {
                    self.pick_file(Tab::Diff, false);
                }
                if parsed_left || parsed_right {
                    self.start_diff_if_ready();
                }
                return;
            }

            let left_name = self
                .diff_left
                .document
                .as_ref()
                .map(|document| document.name.as_str())
                .unwrap_or(language.text("左側", "Left"));
            let right_name = self
                .diff_right
                .document
                .as_ref()
                .map(|document| document.name.as_str())
                .unwrap_or(language.text("右側", "Right"));
            ui.horizontal_wrapped(|ui| {
                ui.heading(language.text("差分結果", "Comparison results"));
                ui.label(format!("{left_name}  →  {right_name}"));
                if ui.button(language.text("比較対象を変更", "Change inputs")).clicked() {
                    self.diff_results_visible = false;
                }
                if ui.button(language.text("概要をコピー", "Copy summary")).clicked() {
                    ctx.copy_text(diff_summary_text(&self.differences, language));
                }
            });

            let summary = diff::summarize(&self.differences);
            ui.horizontal_wrapped(|ui| {
                let total = self.differences.len();
                ui.strong(match language {
                    Language::Japanese => format!("差分合計 {total}件"),
                    Language::English => format!("Total differences: {total}"),
                });
                ui.separator();
                for (kind, count) in [
                    (DifferenceKind::Added, summary.added),
                    (DifferenceKind::Removed, summary.removed),
                    (DifferenceKind::Changed, summary.changed),
                ] {
                    let (label, color) = difference_style(kind, language);
                    ui.label(RichText::new(format!("{label} {count}")).color(color));
                }
                ui.separator();
                ui.label(language.text("表示:", "Show:"));
                ui.selectable_value(&mut self.diff_filter, DiffFilter::All, language.text("すべて", "All"));
                ui.selectable_value(&mut self.diff_filter, DiffFilter::Added, language.text("追加", "Added"));
                ui.selectable_value(&mut self.diff_filter, DiffFilter::Removed, language.text("削除", "Removed"));
                ui.selectable_value(&mut self.diff_filter, DiffFilter::Changed, language.text("変更", "Changed"));
            });
            ui.separator();

            let visible: Vec<usize> = self
                .differences
                .iter()
                .enumerate()
                .filter(|(_, difference)| match self.diff_filter {
                    DiffFilter::All => true,
                    DiffFilter::Added => difference.kind == DifferenceKind::Added,
                    DiffFilter::Removed => difference.kind == DifferenceKind::Removed,
                    DiffFilter::Changed => difference.kind == DifferenceKind::Changed,
                })
                .map(|(index, _)| index)
                .collect();
            if visible.is_empty() {
                ui.centered_and_justified(|ui| {
                    if self.differences.is_empty() {
                        let sources_equal = self
                            .diff_left
                            .document
                            .as_ref()
                            .zip(self.diff_right.document.as_ref())
                            .is_some_and(|(left, right)| left.source == right.source);
                        ui.vertical_centered(|ui| {
                            ui.heading(language.text("JSONデータとしては同一です", "The JSON values are identical"));
                            if sources_equal {
                                ui.label(language.text("入力テキストも同一です。", "The source text also matches."));
                            } else {
                                ui.label(
                                    language.text("空白、改行、プロパティ順など、JSON値に影響しない記述だけが異なります。", "Only details such as whitespace or property order differ."),
                                );
                            }
                        });
                    } else {
                        ui.label(language.text("この条件に該当する差分はありません。", "No differences match this filter."));
                    }
                });
                return;
            }
            if !visible.contains(&self.current_difference) {
                self.current_difference = visible[0];
            }
            let position = visible
                .iter()
                .position(|index| *index == self.current_difference)
                .unwrap_or(0);
            ui.horizontal(|ui| {
                if ui.button(language.text("◀ 前の差分", "◀ Previous change")).clicked() {
                    self.current_difference =
                        visible[(position + visible.len() - 1) % visible.len()];
                }
                if ui.button(language.text("次の差分 ▶", "Next change ▶")).clicked() {
                    self.current_difference = visible[(position + 1) % visible.len()];
                }
                ui.label(format!("{}/{}", position + 1, visible.len()));
            });

            egui::ScrollArea::both()
                .id_salt("diff_results_scroll")
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .show(ui, |ui| {
                    egui::Grid::new("diff_grid")
                        .num_columns(4)
                        .striped(true)
                        .min_col_width(150.0)
                        .show(ui, |ui| {
                            ui.strong(language.text("種別", "Type"));
                            ui.strong(language.text("JSONパス", "JSON path"));
                            ui.strong(diff_side_title(language, true));
                            ui.strong(diff_side_title(language, false));
                            ui.end_row();
                            for index in visible {
                                let item = &self.differences[index];
                                let (label, color) = difference_style(item.kind, language);
                                let selected = index == self.current_difference;
                                if ui
                                    .selectable_label(selected, RichText::new(label).color(color))
                                    .clicked()
                                {
                                    self.current_difference = index;
                                }
                                let response = ui.selectable_label(selected, &item.path);
                                response.context_menu(|ui| {
                                    if ui.button(language.text("JSONパスをコピー", "Copy JSON path")).clicked() {
                                        ui.ctx().copy_text(item.path.clone());
                                        ui.close();
                                    }
                                });
                                ui.label(diff::short_value(item.left.as_ref()));
                                ui.label(diff::short_value(item.right.as_ref()));
                                ui.end_row();
                            }
                        });
                });
        });
    }

    fn stats_ui(&mut self, root: &mut egui::Ui) {
        let language = self.language;
        egui::CentralPanel::default().show(root, |ui| {
            let Some(document) = self.viewer.document.as_ref() else {
                ui.centered_and_justified(|ui| {
                    ui.label(language.text(
                        "先に「JSON表示」タブでJSONを読み込んでください。",
                        "Load JSON in the JSON Viewer tab first.",
                    ));
                });
                return;
            };
            ui.heading(format!(
                "{} — {}",
                language.text("集計・統計", "Statistics"),
                document.name
            ));
            let data_stats = stats::calculate_stats(&document.value);
            stats_summary(ui, &data_stats, language);
            ui.separator();

            let arrays = stats::find_arrays(&document.value);
            ui.heading(language.text("配列の集計", "Array aggregation"));
            if arrays.is_empty() {
                ui.label(language.text("配列がありません。", "No arrays found."));
            } else {
                self.selected_array = self.selected_array.min(arrays.len() - 1);
                egui::ComboBox::from_label(language.text("配列", "Array"))
                    .selected_text(array_label(&arrays[self.selected_array], language))
                    .show_ui(ui, |ui| {
                        for (index, array) in arrays.iter().enumerate() {
                            if ui
                                .selectable_value(
                                    &mut self.selected_array,
                                    index,
                                    array_label(array, language),
                                )
                                .changed()
                            {
                                self.selected_field = 0;
                            }
                        }
                    });
                let array = &arrays[self.selected_array];
                if array.numeric_fields.is_empty() {
                    ui.label(language.text(
                        "この配列の直下に数値項目を持つオブジェクトはありません。",
                        "This array contains no objects with numeric fields.",
                    ));
                } else {
                    self.selected_field = self.selected_field.min(array.numeric_fields.len() - 1);
                    egui::ComboBox::from_label(language.text("数値項目", "Numeric field"))
                        .selected_text(&array.numeric_fields[self.selected_field])
                        .show_ui(ui, |ui| {
                            for (index, field) in array.numeric_fields.iter().enumerate() {
                                ui.selectable_value(&mut self.selected_field, index, field);
                            }
                        });
                    if let Some(value) = stats::value_at_path(&document.value, &array.path) {
                        let aggregate = stats::aggregate_array_field(
                            value,
                            &array.numeric_fields[self.selected_field],
                        );
                        aggregate_summary(ui, &aggregate, language);
                    }
                }
            }

            ui.separator();
            ui.heading(language.text("キーの出現件数", "Key frequencies"));
            egui::ScrollArea::vertical()
                .max_height(260.0)
                .show(ui, |ui| {
                    egui::Grid::new("key_counts").striped(true).show(ui, |ui| {
                        ui.strong(language.text("キー", "Key"));
                        ui.strong(language.text("件数", "Count"));
                        ui.end_row();
                        for (key, count) in &data_stats.keys {
                            ui.label(key);
                            ui.label(count.to_string());
                            ui.end_row();
                        }
                    });
                });
        });
    }
}

impl eframe::App for NJsonApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let system_dark = ctx.system_theme() != Some(egui::Theme::Light);
        if system_dark != self.effective_dark {
            self.apply_system_theme(&ctx);
        }
        self.handle_dropped_files(&ctx);
        self.handle_viewer_shortcuts(&ctx);
        self.handle_diff_shortcuts(&ctx);
        egui::Frame::new()
            .fill(ui.visuals().panel_fill)
            .show(ui, |ui| {
                self.top_bar(ui);
                if let Some(message) = self.status.take() {
                    ui.colored_label(Color32::from_rgb(70, 150, 220), message);
                    ui.separator();
                }
            });
        match self.tab {
            Tab::Viewer => self.viewer_ui(ui),
            Tab::Diff => self.diff_ui(ui),
            Tab::Stats => self.stats_ui(ui),
        }
    }
}

fn diff_source_card(
    ui: &mut egui::Ui,
    left: bool,
    pane: &mut DocumentPane,
    paste_visible: &mut bool,
    language: Language,
) -> (bool, bool) {
    let title = diff_side_title(language, left);
    let mut open_file = false;
    let mut parsed = false;
    ui.group(|ui| {
        if *paste_visible {
            let (heading, hint) = match language {
                Language::Japanese => {
                    (format!("{title}を修正"), format!("{title}のJSONを貼り付け"))
                }
                Language::English if left => (
                    "Fix the left input".to_owned(),
                    "Paste JSON on the left".to_owned(),
                ),
                Language::English => (
                    "Fix the right input".to_owned(),
                    "Paste JSON on the right".to_owned(),
                ),
            };
            ui.heading(heading);
            json_text_editor(
                ui,
                &mut pane.input,
                if left {
                    "diff_left_text"
                } else {
                    "diff_right_text"
                },
                240.0,
                8,
                &hint,
            );
            ui.horizontal(|ui| {
                if ui.button(language.text("再解析", "Parse again")).clicked() {
                    pane.parse_input(title, language);
                    if pane.error.is_none() {
                        *paste_visible = false;
                        parsed = true;
                    }
                }
                if ui.button(language.text("キャンセル", "Cancel")).clicked() {
                    pane.clear();
                    *paste_visible = false;
                }
            });
        } else {
            let response = diff_drop_zone(ui, title, pane.document.as_ref(), language);
            if response.clicked() {
                open_file = true;
            }
            response.context_menu(|ui| {
                if pane.document.is_some()
                    && ui
                        .button(language.text("この側をクリア", "Clear this side"))
                        .clicked()
                {
                    pane.clear();
                    ui.close();
                }
            });
        }
        show_messages(ui, pane);
    });
    (open_file, parsed)
}

fn diff_side_title(language: Language, left: bool) -> &'static str {
    if left {
        language.text("比較元（左）", "Original (left)")
    } else {
        language.text("比較先（右）", "Modified (right)")
    }
}

fn diff_drop_zone(
    ui: &mut egui::Ui,
    title: &str,
    document: Option<&JsonDocument>,
    language: Language,
) -> egui::Response {
    let size = egui::vec2(ui.available_width(), 250.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let visuals = ui.visuals();
    let background = if response.hovered() {
        visuals.widgets.hovered.bg_fill
    } else {
        visuals.faint_bg_color
    };
    let stroke = if document.is_some() {
        egui::Stroke::new(1.5, added_color())
    } else {
        egui::Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color)
    };
    let panel = rect.shrink(6.0);
    ui.painter().rect_filled(panel, 8.0, background);
    ui.painter()
        .rect_stroke(panel, 8.0, stroke, egui::StrokeKind::Inside);
    let center = panel.center();
    ui.painter().text(
        center + egui::vec2(0.0, -55.0),
        egui::Align2::CENTER_CENTER,
        title,
        egui::FontId::proportional(20.0),
        visuals.strong_text_color(),
    );
    if let Some(document) = document {
        ui.painter().text(
            center + egui::vec2(0.0, -8.0),
            egui::Align2::CENTER_CENTER,
            &document.name,
            egui::FontId::proportional(16.0),
            added_color(),
        );
        ui.painter().text(
            center + egui::vec2(0.0, 22.0),
            egui::Align2::CENTER_CENTER,
            type_summary(&document.value, language),
            egui::FontId::proportional(14.0),
            visuals.text_color(),
        );
        ui.painter().text(
            center + egui::vec2(0.0, 62.0),
            egui::Align2::CENTER_CENTER,
            match language {
                Language::Japanese => {
                    format!("クリック・ドロップ・{SHORTCUT_MODIFIER}+Vで置き換え")
                }
                Language::English => {
                    format!("Click, drop, or use {SHORTCUT_MODIFIER}+V to replace")
                }
            },
            egui::FontId::proportional(13.0),
            visuals.weak_text_color(),
        );
    } else {
        ui.painter().text(
            center + egui::vec2(0.0, 0.0),
            egui::Align2::CENTER_CENTER,
            language.text("クリックまたはファイルをドロップ", "Click or drop a file"),
            egui::FontId::proportional(15.0),
            visuals.text_color(),
        );
        ui.painter().text(
            center + egui::vec2(0.0, 34.0),
            egui::Align2::CENTER_CENTER,
            paste_hint(language),
            egui::FontId::proportional(14.0),
            visuals.weak_text_color(),
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn header_tab_button(ui: &mut egui::Ui, selected: bool, label: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(100.0, 36.0), egui::Sense::click());
    let visuals = ui.visuals();
    let (fill, text_color) = if selected {
        (visuals.selection.bg_fill, visuals.selection.stroke.color)
    } else if response.hovered() {
        (
            visuals.widgets.hovered.bg_fill,
            visuals.widgets.hovered.fg_stroke.color,
        )
    } else {
        (Color32::TRANSPARENT, visuals.text_color())
    };
    ui.painter().rect_filled(rect, 6.0, fill);
    ui.painter().text(
        rect.center() + egui::vec2(0.0, 3.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(15.0),
        text_color,
    );
    response
}

fn json_drop_zone(ui: &mut egui::Ui, language: Language) -> egui::Response {
    let size = ui.available_size().max(egui::vec2(480.0, 320.0));
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = ui.ctx().input(|input| !input.raw.hovered_files.is_empty());
    let visuals = ui.visuals();
    let background = if hovered || response.hovered() {
        visuals.widgets.hovered.bg_fill
    } else {
        visuals.faint_bg_color
    };
    let stroke = if hovered {
        egui::Stroke::new(2.0, visuals.selection.stroke.color)
    } else {
        egui::Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color)
    };
    let panel = rect.shrink(18.0);
    ui.painter().rect_filled(panel, 10.0, background);
    ui.painter()
        .rect_stroke(panel, 10.0, stroke, egui::StrokeKind::Inside);

    let center = panel.center();
    ui.painter().text(
        center + egui::vec2(0.0, -42.0),
        egui::Align2::CENTER_CENTER,
        if hovered {
            language.text("ここにドロップして開く", "Drop to open")
        } else {
            language.text("JSONをここへ", "Drop JSON here")
        },
        egui::FontId::proportional(26.0),
        visuals.strong_text_color(),
    );
    ui.painter().text(
        center + egui::vec2(0.0, 4.0),
        egui::Align2::CENTER_CENTER,
        language.text(
            "ファイルをドロップ、またはクリックして選択",
            "Drop a file or click to choose one",
        ),
        egui::FontId::proportional(16.0),
        visuals.text_color(),
    );
    ui.painter().text(
        center + egui::vec2(0.0, 34.0),
        egui::Align2::CENTER_CENTER,
        paste_hint(language),
        egui::FontId::proportional(15.0),
        visuals.weak_text_color(),
    );
    ui.painter().text(
        center + egui::vec2(0.0, 64.0),
        egui::Align2::CENTER_CENTER,
        match language {
            Language::Japanese => format!("{SHORTCUT_MODIFIER}+Oでファイルを開く"),
            Language::English => format!("{SHORTCUT_MODIFIER}+O to open a file"),
        },
        egui::FontId::proportional(13.0),
        visuals.weak_text_color(),
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn paste_hint(language: Language) -> String {
    match language {
        Language::Japanese => format!("{SHORTCUT_MODIFIER}+VでJSONを貼り付け"),
        Language::English => format!("{SHORTCUT_MODIFIER}+V to paste JSON"),
    }
}

fn json_text_editor(
    ui: &mut egui::Ui,
    text: &mut String,
    id: &'static str,
    max_height: f32,
    minimum_rows: usize,
    hint: &str,
) {
    let line_count = text.bytes().filter(|byte| *byte == b'\n').count() + 1;
    let number_width = line_count.to_string().len();
    let line_numbers = make_line_numbers(line_count, number_width);

    egui::ScrollArea::both()
        .id_salt(id)
        .max_height(max_height)
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                let gutter_width = 18.0 + number_width as f32 * 8.0;
                let content_height = ui.text_style_height(&egui::TextStyle::Monospace)
                    * line_count.max(minimum_rows) as f32
                    + 8.0;
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    ui.add_sized(
                        [gutter_width, content_height],
                        egui::Label::new(
                            RichText::new(line_numbers)
                                .text_style(egui::TextStyle::Monospace)
                                .color(Color32::GRAY),
                        )
                        .halign(egui::Align::RIGHT)
                        .selectable(false),
                    );
                });
                ui.separator();
                ui.add(
                    egui::TextEdit::multiline(text)
                        .font(egui::TextStyle::Monospace)
                        .desired_rows(line_count.max(minimum_rows))
                        .desired_width(ui.available_width().max(500.0))
                        .hint_text(hint),
                );
            });
        });
}

fn make_line_numbers(line_count: usize, number_width: usize) -> String {
    let mut output = String::with_capacity(line_count * (number_width + 1));
    for line in 1..=line_count {
        if line > 1 {
            output.push('\n');
        }
        output.push_str(&format!("{line:>number_width$}"));
    }
    output
}

fn show_messages(ui: &mut egui::Ui, pane: &DocumentPane) {
    if let Some(error) = &pane.error {
        ui.colored_label(Color32::from_rgb(220, 70, 70), error);
    }
    if let Some(warning) = pane
        .document
        .as_ref()
        .and_then(|document| document.warning.as_ref())
    {
        ui.colored_label(Color32::from_rgb(220, 150, 30), warning);
    }
}

#[derive(Clone, Copy)]
struct TreeSearch<'a> {
    query: &'a str,
    case_sensitive: bool,
    current: Option<&'a str>,
}

fn show_json_tree(
    ui: &mut egui::Ui,
    label: &str,
    path: &str,
    value: &Value,
    search: TreeSearch<'_>,
    language: Language,
) {
    let is_match = node_matches(label, value, search.query, search.case_sensitive);
    let is_current = search.current == Some(path);
    let text = tree_label(label, value, language);
    let text = if is_current {
        RichText::new(text)
            .strong()
            .background_color(Color32::from_rgb(180, 120, 20))
    } else if is_match {
        RichText::new(text).color(Color32::from_rgb(240, 180, 40))
    } else {
        RichText::new(text).color(value_color(value))
    };
    let force_open = search
        .current
        .filter(|current| path_is_ancestor(path, current))
        .map(|_| true);

    match value {
        Value::Object(map) => {
            let response = egui::CollapsingHeader::new(text)
                .id_salt(path)
                .default_open(path == "$")
                .open(force_open)
                .show(ui, |ui| {
                    for (key, child) in map {
                        show_json_tree(
                            ui,
                            key,
                            &stats::join_path(path, key),
                            child,
                            search,
                            language,
                        );
                    }
                });
            tree_context_menu(&response.header_response, path, value, language);
        }
        Value::Array(values) => {
            let response = egui::CollapsingHeader::new(text)
                .id_salt(path)
                .default_open(path == "$" && values.len() <= 20)
                .open(force_open)
                .show(ui, |ui| {
                    for (index, child) in values.iter().enumerate() {
                        let child_path = format!("{path}[{index}]");
                        show_json_tree(
                            ui,
                            &format!("[{index}]"),
                            &child_path,
                            child,
                            search,
                            language,
                        );
                    }
                });
            tree_context_menu(&response.header_response, path, value, language);
        }
        _ => {
            let response = ui.label(text);
            tree_context_menu(&response, path, value, language);
        }
    }
}

fn tree_context_menu(response: &egui::Response, path: &str, value: &Value, language: Language) {
    response.context_menu(|ui| {
        if ui
            .button(language.text("値をコピー", "Copy value"))
            .clicked()
        {
            ui.ctx().copy_text(primitive_text(value));
            ui.close();
        }
        if ui
            .button(language.text("ノードをJSONとしてコピー", "Copy node as JSON"))
            .clicked()
        {
            ui.ctx().copy_text(
                serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string()),
            );
            ui.close();
        }
        if ui
            .button(language.text("JSONパスをコピー", "Copy JSON path"))
            .clicked()
        {
            ui.ctx().copy_text(path.to_owned());
            ui.close();
        }
    });
}

fn tree_label(label: &str, value: &Value, language: Language) -> String {
    match value {
        Value::Object(map) => {
            let count = map.len();
            let count = match language {
                Language::Japanese => format!("{count}項目"),
                Language::English => property_count(count),
            };
            format!("{label}  {{…}}  ({count})")
        }
        Value::Array(values) => format!("{label}  […]  ({})", item_count(values.len(), language)),
        Value::String(value) => format!("{label}: \"{}\"  string", shorten(value, 160)),
        Value::Number(value) => format!("{label}: {value}  number"),
        Value::Bool(value) => format!("{label}: {value}  boolean"),
        Value::Null => format!("{label}: null"),
    }
}

fn primitive_text(value: &Value) -> String {
    match value {
        Value::String(value) => value.clone(),
        _ => value.to_string(),
    }
}

fn value_color(value: &Value) -> Color32 {
    match value {
        Value::String(_) => Color32::from_rgb(70, 165, 95),
        Value::Number(_) => Color32::from_rgb(70, 145, 225),
        Value::Bool(_) => Color32::from_rgb(165, 105, 215),
        Value::Null => Color32::GRAY,
        Value::Object(_) | Value::Array(_) => Color32::PLACEHOLDER,
    }
}

fn path_is_ancestor(candidate: &str, current: &str) -> bool {
    if candidate == current || candidate == "$" {
        return true;
    }
    current
        .strip_prefix(candidate)
        .and_then(|suffix| suffix.chars().next())
        .is_some_and(|next| next == '.' || next == '[')
}

fn type_summary(value: &Value, language: Language) -> String {
    match value {
        Value::Object(map) => match language {
            Language::Japanese => format!("オブジェクト・{}プロパティ", map.len()),
            Language::English => format!("Object · {}", property_count(map.len())),
        },
        Value::Array(values) => format!(
            "{}{}",
            language.text("配列・", "Array · "),
            item_count(values.len(), language)
        ),
        Value::String(_) => language.text("文字列", "String").to_owned(),
        Value::Number(_) => language.text("数値", "Number").to_owned(),
        Value::Bool(_) => language.text("真偽値", "Boolean").to_owned(),
        Value::Null => "null".to_owned(),
    }
}

fn property_count(count: usize) -> String {
    let noun = if count == 1 { "property" } else { "properties" };
    format!("{count} {noun}")
}

fn item_count(count: usize, language: Language) -> String {
    match language {
        Language::Japanese => format!("{count}件"),
        Language::English if count == 1 => "1 item".to_owned(),
        Language::English => format!("{count} items"),
    }
}

fn collect_matches(
    value: &Value,
    path: &str,
    label: Option<&str>,
    query: &str,
    case_sensitive: bool,
    output: &mut Vec<String>,
) {
    if node_matches(label.unwrap_or("root"), value, query, case_sensitive) {
        output.push(path.to_owned());
    }
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                collect_matches(
                    child,
                    &stats::join_path(path, key),
                    Some(key),
                    query,
                    case_sensitive,
                    output,
                );
            }
        }
        Value::Array(values) => {
            for (index, child) in values.iter().enumerate() {
                collect_matches(
                    child,
                    &format!("{path}[{index}]"),
                    None,
                    query,
                    case_sensitive,
                    output,
                );
            }
        }
        _ => {}
    }
}

fn node_matches(label: &str, value: &Value, query: &str, case_sensitive: bool) -> bool {
    if query.is_empty() {
        return false;
    }
    let haystack = format!("{label} {}", primitive_text(value));
    if case_sensitive {
        haystack.contains(query)
    } else {
        haystack.to_lowercase().contains(&query.to_lowercase())
    }
}

fn stats_summary(ui: &mut egui::Ui, stats: &JsonStats, language: Language) {
    egui::Grid::new("stats_summary")
        .num_columns(4)
        .striped(true)
        .show(ui, |ui| {
            stat_cell(ui, language.text("オブジェクト", "Objects"), stats.objects);
            stat_cell(ui, language.text("配列", "Arrays"), stats.arrays);
            ui.end_row();
            stat_cell(
                ui,
                language.text("プロパティ", "Properties"),
                stats.properties,
            );
            stat_cell(ui, language.text("文字列", "Strings"), stats.strings);
            ui.end_row();
            stat_cell(ui, language.text("数値", "Numbers"), stats.numbers);
            stat_cell(ui, language.text("真偽値", "Booleans"), stats.booleans);
            ui.end_row();
            stat_cell(ui, "null", stats.nulls);
            stat_cell(
                ui,
                language.text("異なるキー", "Distinct keys"),
                stats.keys.len(),
            );
            ui.end_row();
        });
}

fn stat_cell(ui: &mut egui::Ui, label: &str, value: usize) {
    ui.label(label);
    ui.strong(value.to_string());
}

fn aggregate_summary(ui: &mut egui::Ui, aggregate: &Aggregate, language: Language) {
    ui.add_space(8.0);
    egui::Grid::new("aggregate_summary")
        .num_columns(2)
        .striped(true)
        .show(ui, |ui| {
            ui.label(language.text("有効件数", "Valid values"));
            ui.strong(aggregate.valid_count.to_string());
            ui.end_row();
            ui.label(language.text("除外件数", "Excluded values"));
            ui.label(aggregate.excluded_count.to_string());
            ui.end_row();
            ui.label(language.text("合計", "Sum"));
            ui.strong(format_number(aggregate.sum));
            ui.end_row();
            ui.label(language.text("平均", "Average"));
            ui.strong(format_optional_number(aggregate.average));
            ui.end_row();
            ui.label(language.text("最小", "Minimum"));
            ui.strong(format_optional_number(aggregate.minimum));
            ui.end_row();
            ui.label(language.text("最大", "Maximum"));
            ui.strong(format_optional_number(aggregate.maximum));
            ui.end_row();
        });
}

fn array_label(array: &ArrayInfo, language: Language) -> String {
    let count = item_count(array.length, language);
    match language {
        Language::Japanese => format!("{}（{count}）", array.path),
        Language::English => format!("{} ({count})", array.path),
    }
}

fn format_number(number: f64) -> String {
    if number.fract() == 0.0 {
        format!("{number:.0}")
    } else {
        format!("{number:.6}").trim_end_matches('0').to_owned()
    }
}

fn format_optional_number(number: Option<f64>) -> String {
    number.map(format_number).unwrap_or_else(|| "—".to_owned())
}

fn diff_summary_text(differences: &[Difference], language: Language) -> String {
    let summary = diff::summarize(differences);
    let mut text = match language {
        Language::Japanese => format!(
            "nJSON-Viewer 差分概要\n追加: {} / 削除: {} / 変更: {}\n",
            summary.added, summary.removed, summary.changed
        ),
        Language::English => format!(
            "nJSON-Viewer comparison summary\nAdded: {} / Removed: {} / Changed: {}\n",
            summary.added, summary.removed, summary.changed
        ),
    };
    for difference in differences {
        let (kind, _) = difference_style(difference.kind, language);
        text.push_str(&format!(
            "[{kind}] {} | {} -> {}\n",
            difference.path,
            diff::short_value(difference.left.as_ref()),
            diff::short_value(difference.right.as_ref())
        ));
    }
    text
}

fn difference_style(kind: DifferenceKind, language: Language) -> (&'static str, Color32) {
    match kind {
        DifferenceKind::Added => (language.text("追加", "Added"), added_color()),
        DifferenceKind::Removed => (language.text("削除", "Removed"), removed_color()),
        DifferenceKind::Changed => (language.text("変更", "Changed"), changed_color()),
    }
}

fn shorten(value: &str, length: usize) -> String {
    if value.chars().count() > length {
        format!("{}…", value.chars().take(length).collect::<String>())
    } else {
        value.to_owned()
    }
}

fn added_color() -> Color32 {
    Color32::from_rgb(55, 175, 95)
}

fn removed_color() -> Color32 {
    Color32::from_rgb(225, 75, 75)
}

fn changed_color() -> Color32 {
    Color32::from_rgb(225, 155, 35)
}

fn install_japanese_font(ctx: &egui::Context) {
    let candidates = [
        r"C:\Windows\Fonts\YuGothM.ttc",
        r"C:\Windows\Fonts\meiryo.ttc",
        "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
        "/System/Library/Fonts/ヒラギノ丸ゴ ProN W4.ttc",
    ];
    let Some(bytes) = candidates.iter().find_map(|path| std::fs::read(path).ok()) else {
        return;
    };
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "system_japanese".to_owned(),
        egui::FontData::from_owned(bytes).into(),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, "system_japanese".to_owned());
    }
    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::make_line_numbers;

    #[test]
    fn line_number_gutter_includes_every_line() {
        assert_eq!(make_line_numbers(3, 1), "1\n2\n3");
        assert_eq!(make_line_numbers(12, 2).lines().last(), Some("12"));
    }
}
