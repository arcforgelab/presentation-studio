//! Range-aware text transactions and an optional egui inspector widget.
//! The field edits characters while the slide canvas continues to use Parley.
use presenter_core::{Color, RichText, TextSpan};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextStylePatch {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub color: Option<Color>,
    pub font_size: Option<f32>,
}
impl TextStylePatch {
    fn is_empty(&self) -> bool {
        self.bold.is_none()
            && self.italic.is_none()
            && self.color.is_none()
            && self.font_size.is_none()
    }
    fn span(&self, range: Range<usize>) -> TextSpan {
        TextSpan {
            start: range.start,
            end: range.end,
            color: self.color,
            font_size: self.font_size,
            bold: self.bold,
            italic: self.italic,
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum RichTextEditError {
    #[error("The text range is outside the document or splits a UTF-8 character")]
    InvalidRange,
    #[error("Font size must be finite and between 0.1 and 4096")]
    InvalidFontSize,
}

/// Converts egui's character indices into document byte indices, expanding a selection
/// to complete extended grapheme clusters (including combining marks and ZWJ emoji).
/// Out-of-date cursor positions are clamped to the end of the current text.
pub fn char_selection_to_byte_range(text: &str, chars: Range<usize>) -> Range<usize> {
    let start = char_byte(text, chars.start.min(chars.end));
    let end = char_byte(text, chars.start.max(chars.end));
    grapheme_range(text, start..end).unwrap_or(0..0)
}

/// Applies only the supplied properties. Other style ranges remain intact.
/// Byte endpoints must be UTF-8 boundaries; selections expand to whole graphemes.
/// An empty document updates its default typing style. An empty selection in a
/// nonempty document is unchanged; callers can explicitly pass `0..text.len()`.
pub fn apply_rich_text_style(
    text: &mut RichText,
    range: Range<usize>,
    patch: &TextStylePatch,
) -> Result<bool, RichTextEditError> {
    if let Some(size) = patch.font_size
        && (!size.is_finite() || !(0.1..=4096.0).contains(&size))
    {
        return Err(RichTextEditError::InvalidFontSize);
    }
    let range = grapheme_range(&text.text, range)?;
    if patch.is_empty() {
        return Ok(false);
    }
    let before = text.clone();
    if text.text.is_empty() {
        if let Some(bold) = patch.bold {
            text.bold = bold;
        }
        if let Some(italic) = patch.italic {
            text.italic = italic;
        }
        if let Some(color) = patch.color {
            text.color = color;
        }
        if let Some(size) = patch.font_size {
            text.font_size = size;
        }
    } else if !range.is_empty() {
        // Last matching range wins in the renderer; append an explicit property override.
        if let Some(last) = text
            .spans
            .last_mut()
            .filter(|span| span.start == range.start && span.end == range.end)
        {
            if patch.bold.is_some() {
                last.bold = patch.bold;
            }
            if patch.italic.is_some() {
                last.italic = patch.italic;
            }
            if patch.color.is_some() {
                last.color = patch.color;
            }
            if patch.font_size.is_some() {
                last.font_size = patch.font_size;
            }
        } else {
            text.spans.push(patch.span(range));
        }
    }
    Ok(*text != before)
}

/// Replaces a byte range without discarding formatting on surviving text.
/// The replacement inherits the effective style at the first replaced grapheme;
/// a caret insertion inherits the preceding grapheme, or the first at position 0.
/// The operation validates endpoints before making any change.
pub fn replace_rich_text_range(
    text: &mut RichText,
    range: Range<usize>,
    replacement: &str,
) -> Result<bool, RichTextEditError> {
    let range = grapheme_range(&text.text, range)?;
    if &text.text[range.clone()] == replacement {
        return Ok(false);
    }
    let old_len = text.text.len();
    if text.spans.iter().any(|span| {
        span.start > span.end
            || span.end > old_len
            || !text.text.is_char_boundary(span.start)
            || !text.text.is_char_boundary(span.end)
    }) {
        // A malformed imported range must be reported, never silently discarded by an edit.
        return Err(RichTextEditError::InvalidRange);
    }
    let anchor = if range.is_empty() && range.start > 0 {
        text.text[..range.start]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(index, _)| index)
    } else {
        range.start.min(old_len.saturating_sub(1))
    };
    let inherited = effective_style(text, anchor);
    let mut spans = Vec::with_capacity(text.spans.len() * 2 + 1);
    for span in &text.spans {
        if span.start >= span.end
            || span.end > old_len
            || !text.text.is_char_boundary(span.start)
            || !text.text.is_char_boundary(span.end)
        {
            continue;
        }
        if span.start < range.start {
            let end = span.end.min(range.start);
            if span.start < end {
                let mut left = span.clone();
                left.end = end;
                spans.push(left);
            }
        }
        if span.end > range.end {
            let start = span.start.max(range.end);
            if start < span.end {
                let mut right = span.clone();
                right.start = start - range.end + range.start + replacement.len();
                right.end = span.end - range.end + range.start + replacement.len();
                spans.push(right);
            }
        }
    }
    text.text.replace_range(range.clone(), replacement);
    let inherited_patch = TextStylePatch {
        bold: (inherited.bold != text.bold).then_some(inherited.bold),
        italic: (inherited.italic != text.italic).then_some(inherited.italic),
        color: (inherited.color != text.color).then_some(inherited.color),
        font_size: (inherited.font_size != text.font_size).then_some(inherited.font_size),
    };
    if !replacement.is_empty() && !inherited_patch.is_empty() {
        spans.push(inherited_patch.span(range.start..range.start + replacement.len()));
    }
    text.spans = spans;
    Ok(true)
}

/// Accepts a text field's replacement string as one grapheme-aware transaction.
/// This also handles IME compositions that change an existing grapheme.
pub fn update_rich_text(text: &mut RichText, new_text: &str) -> bool {
    if text.text == new_text {
        return false;
    }
    let old: Vec<_> = text.text.grapheme_indices(true).collect();
    let new: Vec<_> = new_text.grapheme_indices(true).collect();
    let prefix = old
        .iter()
        .zip(&new)
        .take_while(|((_, a), (_, b))| a == b)
        .count();
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|((_, a), (_, b))| a == b)
        .count();
    let old_start = old.get(prefix).map_or(text.text.len(), |(index, _)| *index);
    let old_end = old
        .get(old.len() - suffix)
        .map_or(text.text.len(), |(index, _)| *index);
    let new_start = new.get(prefix).map_or(new_text.len(), |(index, _)| *index);
    let new_end = new
        .get(new.len() - suffix)
        .map_or(new_text.len(), |(index, _)| *index);
    replace_rich_text_range(text, old_start..old_end, &new_text[new_start..new_end])
        .unwrap_or(false)
}

/// Undo snapshots include all range formatting and defaults, rather than only text.
#[derive(Debug, Clone)]
pub struct RichTextHistory {
    snapshots: Vec<RichText>,
    position: usize,
}
impl RichTextHistory {
    pub fn new(text: &RichText) -> Self {
        Self {
            snapshots: vec![text.clone()],
            position: 0,
        }
    }
    pub fn can_undo(&self) -> bool {
        self.position > 0
    }
    pub fn can_redo(&self) -> bool {
        self.position + 1 < self.snapshots.len()
    }
    pub fn record(&mut self, text: &RichText) {
        if self.snapshots[self.position] == *text {
            return;
        }
        self.snapshots.truncate(self.position + 1);
        self.snapshots.push(text.clone());
        self.position += 1;
        if self.snapshots.len() > 100 {
            self.snapshots.remove(0);
            self.position -= 1;
        }
    }
    pub fn undo(&mut self, text: &mut RichText) -> bool {
        if !self.can_undo() {
            return false;
        }
        self.position -= 1;
        *text = self.snapshots[self.position].clone();
        true
    }
    pub fn redo(&mut self, text: &mut RichText) -> bool {
        if !self.can_redo() {
            return false;
        }
        self.position += 1;
        *text = self.snapshots[self.position].clone();
        true
    }
}

#[derive(Clone)]
struct EditorState {
    history: RichTextHistory,
    selection: Range<usize>,
}

/// English-default version of the range-aware inspector. Give each text object a stable id.
pub fn edit_rich_text(ui: &mut egui::Ui, id: egui::Id, text: &mut RichText) -> bool {
    edit_rich_text_with_language(ui, id, text, "en")
}

/// Optional Russian/English inspector. A selection formats only that range; a
/// collapsed cursor formats all text, as indicated by the toolbar's scope label.
/// Undo/redo shortcuts are consumed only while this field has keyboard focus.
pub fn edit_rich_text_with_language(
    ui: &mut egui::Ui,
    id: egui::Id,
    text: &mut RichText,
    language: &str,
) -> bool {
    let russian = language == "ru";
    let tr = |english: &'static str, russian_text: &'static str| {
        if russian { russian_text } else { english }
    };
    let state_id = id.with("rich-editor");
    let text_id = id.with("field");
    let mut state = ui
        .data_mut(|data| data.get_temp::<EditorState>(state_id))
        .unwrap_or_else(|| EditorState {
            history: RichTextHistory::new(text),
            selection: 0..0,
        });
    // External changes (including the application's document undo) become explicit checkpoints.
    state.history.record(text);
    if let Some(edit_state) = egui::TextEdit::load_state(ui.ctx(), text_id)
        && let Some(cursor) = edit_state.cursor.char_range()
    {
        let range = cursor.as_sorted_char_range();
        state.selection = char_selection_to_byte_range(&text.text, range.start.0..range.end.0);
    }
    let before = text.clone();
    let mut history_action = false;
    let mut toggle_bold = false;
    let mut toggle_italic = false;
    if ui.memory(|memory| memory.has_focus(text_id)) {
        let (redo, undo, bold, italic) = ui.input_mut(|input| {
            let redo = input.consume_shortcut(&egui::KeyboardShortcut::new(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::Z,
            )) || input.consume_shortcut(&egui::KeyboardShortcut::new(
                egui::Modifiers::COMMAND,
                egui::Key::Y,
            ));
            let undo = !redo
                && input.consume_shortcut(&egui::KeyboardShortcut::new(
                    egui::Modifiers::COMMAND,
                    egui::Key::Z,
                ));
            let bold = input.consume_shortcut(&egui::KeyboardShortcut::new(
                egui::Modifiers::COMMAND,
                egui::Key::B,
            ));
            let italic = input.consume_shortcut(&egui::KeyboardShortcut::new(
                egui::Modifiers::COMMAND,
                egui::Key::I,
            ));
            (redo, undo, bold, italic)
        });
        toggle_bold = bold;
        toggle_italic = italic;
        if redo {
            history_action = state.history.redo(text);
        } else if undo {
            history_action = state.history.undo(text);
        }
    }
    let selection = clamped_selection(&text.text, state.selection.clone());
    let scope = if selection.is_empty() {
        0..text.text.len()
    } else {
        selection.clone()
    };
    let style = effective_style(text, scope.start);
    let mut patch = TextStylePatch::default();
    if toggle_bold {
        patch.bold = Some(!style.bold);
    }
    if toggle_italic {
        patch.italic = Some(!style.italic);
    }
    ui.push_id(id, |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(state.history.can_undo(), egui::Button::new("↶"))
                .on_hover_text(tr(
                    "Undo text and formatting",
                    "Отменить текст и оформление",
                ))
                .clicked()
            {
                history_action = state.history.undo(text);
            }
            if ui
                .add_enabled(state.history.can_redo(), egui::Button::new("↷"))
                .on_hover_text(tr(
                    "Redo text and formatting",
                    "Повторить текст и оформление",
                ))
                .clicked()
            {
                history_action = state.history.redo(text);
            }
            ui.separator();
            if ui
                .selectable_label(style.bold, egui::RichText::new("B").strong())
                .on_hover_text(tr("Bold", "Полужирный"))
                .clicked()
            {
                patch.bold = Some(!style.bold);
            }
            if ui
                .selectable_label(style.italic, egui::RichText::new("I").italics())
                .on_hover_text(tr("Italic", "Курсив"))
                .clicked()
            {
                patch.italic = Some(!style.italic);
            }
            if ui
                .selectable_label(
                    text.capitalization == presenter_core::TextCapitalization::AllCaps,
                    "AA",
                )
                .on_hover_text(tr(
                    "Display this text box in all caps; keep the original text",
                    "Показать этот блок прописными буквами, сохранив исходный текст",
                ))
                .clicked()
            {
                text.capitalization =
                    if text.capitalization == presenter_core::TextCapitalization::AllCaps {
                        presenter_core::TextCapitalization::None
                    } else {
                        presenter_core::TextCapitalization::AllCaps
                    };
            }
            let mut size = style.font_size;
            if ui
                .add(
                    egui::DragValue::new(&mut size)
                        .range(0.1..=4096.0)
                        .speed(0.25)
                        .suffix(" pt"),
                )
                .on_hover_text(tr("Font size for the selection", "Размер шрифта выделения"))
                .changed()
            {
                patch.font_size = Some(size);
            }
            let mut color = style.color;
            if ui
                .color_edit_button_srgba_unmultiplied(&mut color)
                .on_hover_text(tr(
                    "Text color for the selection",
                    "Цвет выделенного текста",
                ))
                .changed()
            {
                patch.color = Some(color);
            }
            ui.label(tr("Fit", "Подгонка"));
            // ComboBox builds its button in a child Ui; reserving its width
            // first lets the wrapping toolbar move the whole control to a new
            // row instead of expanding a narrow inspector's remaining width.
            ui.allocate_ui_with_layout(
                egui::vec2(126.0, ui.spacing().interact_size.y),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::ComboBox::from_id_salt("text-fit-policy")
                        .width(126.0)
                        .truncate()
                        .selected_text(match text.fit {
                            presenter_core::TextFit::None => tr("None", "Нет"),
                            presenter_core::TextFit::Down => tr("Shrink", "Уменьшать"),
                            presenter_core::TextFit::Up => tr("Grow", "Увеличивать"),
                            presenter_core::TextFit::UpDown => tr("Shrink / grow", "По размеру"),
                        })
                        .show_ui(ui, |ui| {
                            for (fit, en, ru) in [
                                (presenter_core::TextFit::None, "None", "Нет"),
                                (presenter_core::TextFit::Down, "Shrink", "Уменьшать"),
                                (presenter_core::TextFit::Up, "Grow", "Увеличивать"),
                                (
                                    presenter_core::TextFit::UpDown,
                                    "Shrink / grow",
                                    "По размеру",
                                ),
                            ] {
                                ui.selectable_value(&mut text.fit, fit, tr(en, ru));
                            }
                        })
                        .response
                        .on_hover_text(tr(
                            "Fit font sizes to the text box",
                            "Подгонять шрифт под размер текстового блока",
                        ));
                },
            );
            ui.allocate_ui_with_layout(
                egui::vec2(100.0, ui.spacing().interact_size.y),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::ComboBox::from_id_salt("text-vertical-alignment")
                        .width(100.0)
                        .truncate()
                        .selected_text(match text.vertical_align {
                            presenter_core::TextVerticalAlign::Top => tr("Top", "Сверху"),
                            presenter_core::TextVerticalAlign::Middle => tr("Middle", "По центру"),
                            presenter_core::TextVerticalAlign::Bottom => tr("Bottom", "Снизу"),
                        })
                        .show_ui(ui, |ui| {
                            for (alignment, en, ru) in [
                                (presenter_core::TextVerticalAlign::Top, "Top", "Сверху"),
                                (
                                    presenter_core::TextVerticalAlign::Middle,
                                    "Middle",
                                    "По центру",
                                ),
                                (presenter_core::TextVerticalAlign::Bottom, "Bottom", "Снизу"),
                            ] {
                                ui.selectable_value(
                                    &mut text.vertical_align,
                                    alignment,
                                    tr(en, ru),
                                );
                            }
                        })
                        .response
                        .on_hover_text(tr(
                            "Vertical alignment in this text box",
                            "Вертикальное выравнивание в этом текстовом блоке",
                        ));
                },
            );
            ui.menu_button(tr("Insets", "Отступы"), |ui| {
                egui::Grid::new("text-insets-values")
                    .num_columns(2)
                    .show(ui, |ui| {
                        for (label, inset) in [
                            (tr("Top", "Сверху"), &mut text.insets.top),
                            (tr("Right", "Справа"), &mut text.insets.right),
                            (tr("Bottom", "Снизу"), &mut text.insets.bottom),
                            (tr("Left", "Слева"), &mut text.insets.left),
                        ] {
                            ui.label(label);
                            ui.add(
                                egui::DragValue::new(inset)
                                    .range(0.0..=32768.0)
                                    .speed(0.5)
                                    .suffix(" pt"),
                            );
                            ui.end_row();
                        }
                    });
                if ui.button(tr("Reset", "Сбросить")).clicked() {
                    text.insets = Default::default();
                }
            })
            .response
            .on_hover_text(tr(
                "Space between the text and its box edges",
                "Расстояние между текстом и краями блока",
            ));
            ui.small(if selection.is_empty() {
                tr("All text", "Весь текст")
            } else {
                tr("Selection", "Выделение")
            });
        })
    });
    if !history_action && !patch.is_empty() {
        let _ = apply_rich_text_style(text, scope, &patch);
    }
    if history_action {
        state.selection = clamped_selection(&text.text, state.selection.clone());
        let mut edit_state = egui::TextEdit::load_state(ui.ctx(), text_id).unwrap_or_default();
        edit_state.clear_undoer();
        let start = text.text[..state.selection.start].chars().count();
        let end = text.text[..state.selection.end].chars().count();
        edit_state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(start),
                egui::text::CCursor::new(end),
            )));
        edit_state.store(ui.ctx(), text_id);
    }
    let mut edited = text.text.clone();
    let output = egui::TextEdit::multiline(&mut edited)
        .id(text_id)
        .desired_width(f32::INFINITY)
        .desired_rows(3)
        .show(ui);
    if output.response.changed() {
        update_rich_text(text, &edited);
    }
    if let Some(cursor) = output.cursor_range {
        let range = cursor.as_sorted_char_range();
        state.selection = char_selection_to_byte_range(&text.text, range.start.0..range.end.0);
    }
    // The native string-only undoer is cleared after each frame: the shortcut path above
    // owns complete RichText snapshots, including formatting and IME transactions.
    let mut edit_state = output.state;
    edit_state.clear_undoer();
    edit_state.store(ui.ctx(), text_id);
    state.history.record(text);
    ui.data_mut(|data| data.insert_temp(state_id, state));
    *text != before
}

#[derive(Clone, Copy)]
struct EffectiveStyle {
    bold: bool,
    italic: bool,
    color: Color,
    font_size: f32,
}
fn effective_style(text: &RichText, index: usize) -> EffectiveStyle {
    let mut style = EffectiveStyle {
        bold: text.bold,
        italic: text.italic,
        color: text.color,
        font_size: text.font_size,
    };
    for span in &text.spans {
        if span.start <= index && index < span.end {
            if let Some(bold) = span.bold {
                style.bold = bold;
            }
            if let Some(italic) = span.italic {
                style.italic = italic;
            }
            if let Some(color) = span.color {
                style.color = color;
            }
            if let Some(size) = span.font_size {
                style.font_size = size;
            }
        }
    }
    style
}
fn char_byte(text: &str, index: usize) -> usize {
    text.char_indices()
        .nth(index)
        .map_or(text.len(), |(byte, _)| byte)
}
fn clamped_selection(text: &str, range: Range<usize>) -> Range<usize> {
    let mut start = range.start.min(text.len());
    let mut end = range.end.min(text.len());
    while !text.is_char_boundary(start) {
        start -= 1;
    }
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    grapheme_range(text, start.min(end)..start.max(end)).unwrap_or(0..0)
}
fn grapheme_range(text: &str, range: Range<usize>) -> Result<Range<usize>, RichTextEditError> {
    if range.start > range.end
        || range.end > text.len()
        || !text.is_char_boundary(range.start)
        || !text.is_char_boundary(range.end)
    {
        return Err(RichTextEditError::InvalidRange);
    }
    let mut start = 0;
    let mut end = text.len();
    for (index, _) in text.grapheme_indices(true) {
        if index <= range.start {
            start = index;
        }
        if index >= range.end {
            end = index;
            break;
        }
    }
    if range.start == text.len() {
        start = text.len();
    }
    if range.is_empty() {
        return Ok(start..start);
    }
    Ok(start..end)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(text: &str) -> RichText {
        RichText {
            text: text.into(),
            ..Default::default()
        }
    }
    fn red() -> TextStylePatch {
        TextStylePatch {
            color: Some([255, 0, 0, 255]),
            ..Default::default()
        }
    }
    fn bold() -> TextStylePatch {
        TextStylePatch {
            bold: Some(true),
            ..Default::default()
        }
    }

    #[test]
    fn selected_cyrillic_range_does_not_change_whole_object_style() {
        let mut text = sample("Привет, мир");
        let selected = char_selection_to_byte_range(&text.text, 1..4);
        assert_eq!(selected, 2..8);
        apply_rich_text_style(&mut text, selected, &bold()).unwrap();
        assert!(!text.bold);
        assert!(!effective_style(&text, 0).bold);
        assert!(effective_style(&text, 2).bold);
        assert!(!effective_style(&text, 8).bold);
    }

    #[test]
    fn selection_never_splits_combining_marks_flags_or_family_emoji() {
        assert_eq!(char_selection_to_byte_range("A\u{301}B", 1..2), 0..3);
        let family = "👩‍👩‍👧‍👦";
        assert_eq!(
            char_selection_to_byte_range(&format!("{family}!"), 2..3),
            0..family.len()
        );
        assert_eq!(char_selection_to_byte_range("🇷🇺!", 1..2), 0..8);
        assert_eq!(char_selection_to_byte_range("A\u{301}B", 1..1), 0..0);
    }

    #[test]
    fn insertion_shifts_surviving_cyrillic_style_ranges() {
        let mut text = sample("one Привет end");
        apply_rich_text_style(&mut text, 4..16, &red()).unwrap();
        assert!(update_rich_text(&mut text, "XX one Привет end"));
        assert_eq!(text.text, "XX one Привет end");
        assert_eq!(effective_style(&text, 7).color, [255, 0, 0, 255]);
        assert_eq!(effective_style(&text, 0).color, text.color);
        assert!(
            text.spans
                .iter()
                .all(|span| text.text.is_char_boundary(span.start)
                    && text.text.is_char_boundary(span.end))
        );
    }

    #[test]
    fn replacement_inherits_effective_style_and_preserves_overlapping_ranges() {
        let mut text = sample("ABCD");
        apply_rich_text_style(&mut text, 0..4, &red()).unwrap();
        apply_rich_text_style(&mut text, 1..3, &bold()).unwrap();
        replace_rich_text_range(&mut text, 1..3, "ёж").unwrap();
        assert_eq!(text.text, "AёжD");
        assert!(effective_style(&text, 1).bold);
        assert_eq!(effective_style(&text, 1).color, [255, 0, 0, 255]);
        assert!(!effective_style(&text, 5).bold);
        assert_eq!(effective_style(&text, 5).color, [255, 0, 0, 255]);
    }

    #[test]
    fn invalid_utf8_endpoint_and_invalid_size_are_atomic_errors() {
        let mut text = sample("мир");
        let before = text.clone();
        assert_eq!(
            replace_rich_text_range(&mut text, 1..2, "x"),
            Err(RichTextEditError::InvalidRange)
        );
        assert_eq!(
            apply_rich_text_style(
                &mut text,
                0..6,
                &TextStylePatch {
                    font_size: Some(f32::NAN),
                    ..Default::default()
                }
            ),
            Err(RichTextEditError::InvalidFontSize)
        );
        assert_eq!(text, before);
        text.spans.push(TextSpan {
            start: 1,
            end: 2,
            color: Some([255, 0, 0, 255]),
            font_size: None,
            bold: None,
            italic: None,
        });
        let malformed = text.clone();
        assert_eq!(
            replace_rich_text_range(&mut text, 0..0, "new"),
            Err(RichTextEditError::InvalidRange)
        );
        assert_eq!(text, malformed);
    }

    #[test]
    fn undo_redo_restore_graphemes_and_all_formatting_together() {
        let mut text = sample("A\u{301} 👩‍👩‍👧‍👦 мир");
        let initial = text.clone();
        let mut history = RichTextHistory::new(&text);
        apply_rich_text_style(&mut text, 0..3, &red()).unwrap();
        let formatted = text.clone();
        history.record(&text);
        assert!(update_rich_text(&mut text, "A\u{301} семья мир"));
        let edited = text.clone();
        history.record(&text);
        assert!(history.undo(&mut text));
        assert_eq!(text, formatted);
        assert!(history.undo(&mut text));
        assert_eq!(text, initial);
        assert!(history.redo(&mut text));
        assert_eq!(text, formatted);
        assert!(history.redo(&mut text));
        assert_eq!(text, edited);
        assert!(history.undo(&mut text));
        update_rich_text(&mut text, "other");
        history.record(&text);
        assert!(!history.redo(&mut text));
    }

    #[test]
    fn combining_character_input_keeps_the_base_grapheme_style() {
        let mut text = sample("AB");
        apply_rich_text_style(&mut text, 0..1, &red()).unwrap();
        update_rich_text(&mut text, "A\u{301}B");
        assert_eq!(text.text, "A\u{301}B");
        assert_eq!(effective_style(&text, 0).color, [255, 0, 0, 255]);
        assert_eq!(effective_style(&text, 1).color, [255, 0, 0, 255]);
        assert_eq!(effective_style(&text, 3).color, text.color);
    }

    #[test]
    fn repeated_range_changes_merge_without_discarding_other_properties() {
        let mut text = sample("word");
        apply_rich_text_style(&mut text, 0..4, &bold()).unwrap();
        for size in 24..60 {
            apply_rich_text_style(
                &mut text,
                0..4,
                &TextStylePatch {
                    font_size: Some(size as f32),
                    ..Default::default()
                },
            )
            .unwrap();
        }
        assert_eq!(text.spans.len(), 1);
        assert!(effective_style(&text, 0).bold);
        assert_eq!(effective_style(&text, 0).font_size, 59.0);
    }

    #[test]
    fn rich_inspector_wraps_controls_without_rewriting_text_at_250_points() {
        for language in ["en", "ru"] {
            let context = egui::Context::default();
            let mut text = RichText {
                text: "Длинный исходный текст / Original text".into(),
                font_size: 4096.0,
                fit: presenter_core::TextFit::UpDown,
                ..Default::default()
            };
            let before = text.clone();
            let mut right = 0.0;
            let mut actual_right = 0.0;
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(250.0, 900.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    right = ui.available_rect_before_wrap().right();
                    edit_rich_text_with_language(ui, egui::Id::new("narrow"), &mut text, language);
                    actual_right = ui.min_rect().right();
                },
            );
            output.textures_delta.clear();
            assert!(
                actual_right <= right + 1.0,
                "{language}: {actual_right} > {right}"
            );
            assert_eq!(text, before);
        }
    }

    #[test]
    fn widget_formats_selection_and_undoes_the_complete_transaction() {
        let mut text = sample("Привет");
        let initial = text.clone();
        let context = egui::Context::default();
        let id = egui::Id::new("text-object");
        let text_id = id.with("field");
        let mut first = context.run_ui(egui::RawInput::default(), |ui| {
            edit_rich_text(ui, id, &mut text);
        });
        first.textures_delta.clear();
        let mut state = egui::TextEdit::load_state(&context, text_id).unwrap();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(1),
                egui::text::CCursor::new(3),
            )));
        state.store(&context, text_id);
        context.memory_mut(|memory| memory.request_focus(text_id));
        let press = |key, text: &mut RichText| {
            let input = egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::COMMAND,
                }],
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                edit_rich_text(ui, id, text);
            });
            output.textures_delta.clear();
        };
        press(egui::Key::B, &mut text);
        assert!(!text.bold);
        assert_eq!(text.spans[0].start, 2);
        assert_eq!(text.spans[0].end, 6);
        press(egui::Key::Z, &mut text);
        assert_eq!(text, initial);
    }
}
