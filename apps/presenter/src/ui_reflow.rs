//! The left side edits source text, the right side shows the composed slides.
//! A split changes only the document, never the live snapshot or the media cue.
use super::*;
use egui::{Align, Align2, FontId, Id, Layout, Ui, vec2};
use presenter_render::{char_selection_to_byte_range, replace_rich_text_range, update_rich_text};

const GROUP_WIDTH: f32 = 21.;
const CAPTION_HEIGHT: f32 = 18.;
const CARD_GAP: f32 = 11.;
const SELECTED: Color32 = Color32::from_rgb(0, 123, 246);

#[derive(Default)]
pub(crate) struct ReflowState {
    document: String,
    cursor: Option<Cursor>,
    focus: Option<usize>,
    scroll: Option<usize>,
    split: f32,
    text_zoom: f32,
    tile: f32,
}
#[derive(Clone)]
struct Cursor {
    slide: String,
    object: String,
    at: usize,
}

impl ReflowState {
    // A menu command, undo or a library click can change the slide underneath
    // an unfocused field. Never apply a retained caret to a different slide.
    fn target(&self, p: &Presentation, index: usize) -> Option<usize> {
        let cursor = self.cursor.as_ref()?;
        let slide = p.slides.get(index)?;
        if self.document != p.id || cursor.slide != slide.id {
            return None;
        }
        slide.objects.iter().position(|o| {
            o.id == cursor.object
                && !o.appearance.locked
                && matches!(o.content, ObjectContent::Text { .. })
        })
    }

    fn clear_cursor(&mut self) {
        self.cursor = None;
        self.focus = None;
    }
}

fn split_text(
    value: &presenter_core::RichText,
    at: usize,
) -> Option<(presenter_core::RichText, presenter_core::RichText)> {
    let boundary = char_selection_to_byte_range(&value.text, at..at).start;
    // Replace one adjacent line break, keeping intentional empty lines. A
    // Windows CRLF is a single grapheme, even with the caret between CR and LF.
    let (before, after) = value.text.split_at(boundary);
    let mut left = boundary;
    let mut right = boundary;
    for newline in ["\r\n", "\n", "\r"] {
        if before.ends_with(newline) {
            left -= newline.len();
            break;
        }
        if after.starts_with(newline) {
            right += newline.len();
            break;
        }
    }
    let mut a = value.clone();
    let mut b = value.clone();
    replace_rich_text_range(&mut a, left..value.text.len(), "").ok()?;
    replace_rich_text_range(&mut b, 0..right, "").ok()?;
    Some((a, b))
}
fn text_field(
    ui: &mut Ui,
    id: Id,
    value: &mut String,
    align: TextAlign,
    zoom: f32,
    locked: bool,
) -> egui::text_edit::TextEditOutput {
    ui.horizontal(|ui| {
        ui.add_space(GROUP_WIDTH);
        let w = (ui.available_width() - 2.).max(1.);
        egui::Frame::new()
            .fill(Color32::from_gray(if locked { 166 } else { 215 }))
            .show(ui, |ui| {
                ui.set_width(w);
                ui.set_min_height(23.);
                ui.visuals_mut().selection.bg_fill = Color32::from_rgb(134, 180, 238);
                egui::TextEdit::multiline(value)
                    .id(id)
                    .desired_width(w)
                    .desired_rows(1)
                    .frame(egui::Frame::NONE)
                    .text_color(Color32::from_gray(44))
                    .font(FontId::proportional(zoom))
                    .margin(egui::Margin::symmetric(2, 1))
                    .horizontal_align(match align {
                        TextAlign::Left | TextAlign::Justify => Align::Min,
                        TextAlign::Right => Align::Max,
                        TextAlign::Center => Align::Center,
                    })
                    .interactive(!locked)
                    .show(ui)
            })
            .inner
    })
    .inner
}

fn group_title(ui: &Ui, rect: egui::Rect, name: &str) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let mut job = egui::text::LayoutJob::simple_singleline(
        name.to_owned(),
        brand::font(11., true),
        Color32::from_gray(236),
    );
    job.wrap.max_rows = 1;
    job.wrap.max_width = (rect.height() - 6.).max(1.);
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    let pos = rect.min + vec2((rect.width() - galley.size().y) * 0.5, galley.size().x + 3.);
    let mut paint = egui::epaint::TextShape::new(pos, galley, Color32::WHITE);
    paint.angle = -std::f32::consts::FRAC_PI_2;
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .add(paint);
}

fn caption_color(settings: &StudioSettings, s: &Slide) -> Color32 {
    if let Some(swatch) = settings
        .labels
        .iter()
        .find(|l| l.name == s.name && l.color[3] != 0)
        .or_else(|| settings.group(&s.group))
        .filter(|g| g.color[3] != 0)
    {
        let [r, g, b, _] = swatch.color;
        Color32::from_rgb(r, g, b)
    } else if s.group.is_empty() {
        Color32::from_gray(95)
    } else {
        group_color(&s.group)
    }
}

impl App {
    fn reflow_split(&mut self, view: &mut ReflowState) {
        let Some(cursor) = &view.cursor else {
            return;
        };
        let si = self.selected_slide;
        let Some(oi) = self.selected().and_then(|p| view.target(p, si)) else {
            view.clear_cursor();
            return;
        };
        let slide = self.slide().unwrap();
        let ObjectContent::Text { text } = &slide.objects[oi].content else {
            return;
        };
        let Some((prefix, suffix)) = split_text(text, cursor.at) else {
            return;
        };
        let mut first = slide.clone();
        let mut second = slide.clone();
        second.id = new_id();
        second.behavior.hot_key = None;
        second.behavior.advance_ms = None;
        second.behavior.loop_to_first = false;
        second.notes.clear();
        second.media = None;
        second.name.clear();
        // Retain the exact geometry and formatting of every text box. Content
        // before and after the split is assigned to just one of the two slides.
        for (i, o) in second.objects.iter_mut().enumerate() {
            o.renew_id();
            if let ObjectContent::Text { text } = &mut o.content
                && !o.appearance.locked
            {
                if i < oi {
                    text.text.clear();
                    text.spans.clear();
                } else if i > oi
                    && let ObjectContent::Text { text } = &mut first.objects[i].content
                {
                    text.text.clear();
                    text.spans.clear();
                }
            }
        }
        first.objects[oi].content = ObjectContent::Text { text: prefix };
        second.objects[oi].content = ObjectContent::Text { text: suffix };
        let anchor = Cursor {
            slide: second.id.clone(),
            object: second.objects[oi].id.clone(),
            at: 0,
        };
        self.checkpoint();
        let pi = self.selected_presentation;
        let p = &mut self.workspace.presentations[pi];
        p.slides[si] = first;
        p.slides.insert(si + 1, second);
        self.reflow_select(si + 1);
        self.selected_object = Some(oi);
        view.cursor = Some(anchor);
        view.focus = Some(si + 1);
        view.scroll = Some(si + 1);
    }
    fn reflow_select(&mut self, idx: usize) {
        let Some(p) = self.workspace.presentations.get(self.selected_presentation) else {
            return;
        };
        if let Some(s) = p.slides.get(idx) {
            self.ui_state.slide_selection.set(p, &[idx]);
            self.selected_slide = idx;
            self.selected_object = None;
            self.features.playback_selection = None;
            self.ui_state.grid_reveal_slide = Some(s.id.clone());
        }
    }
    pub(crate) fn reflow_workspace(&mut self, root: &mut Ui) {
        let Some(p) = self.workspace.presentations.get(self.selected_presentation) else {
            return;
        };
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        let mut view = std::mem::take(&mut self.ui_state.reflow);
        if view.document != p.id
            || view.cursor.is_some() && view.target(p, self.selected_slide).is_none()
        {
            if let Some(c) = &view.cursor {
                let id = Id::new(("flow-text", &view.document, &c.slide, &c.object));
                root.ctx().memory_mut(|m| m.surrender_focus(id));
            }
            view.document = p.id.clone();
            view.scroll = Some(self.selected_slide);
            view.clear_cursor();
        }
        if view.split == 0. {
            view.split = 0.5;
            view.text_zoom = 12.5;
            view.tile = 210.;
        }
        let color = Color32::from_gray(30);
        let line = Color32::from_gray(122);
        let mut request_split = false;
        let mut edit = None;
        let mut select = None;
        let mut command = None;
        let bounds = root.max_rect();
        let center = bounds.left() + view.split * bounds.width();
        let header = egui::Rect::from_min_size(bounds.min, vec2(bounds.width(), 36.));
        let footer = egui::Rect::from_min_max(bounds.left_bottom() - vec2(0., 27.), bounds.max);
        root.painter().rect_filled(bounds, 0., color);
        let left =
            egui::Rect::from_min_max(header.left_bottom(), egui::pos2(center - 1., footer.top()));
        let right =
            egui::Rect::from_min_max(egui::pos2(center + 1., left.top()), footer.right_top());
        let divider = egui::Rect::from_center_size(left.right_center(), vec2(7., left.height()));
        let splitter = root
            .interact(divider, root.id().with("reflow-split"), Sense::drag())
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        if splitter.dragged() {
            view.split = (view.split + splitter.drag_delta().x / bounds.width()).clamp(0.27, 0.73);
        }
        root.painter().text(
            header.left_center() + vec2(6., 0.),
            Align2::LEFT_CENTER,
            tr("Reflow Editor", "Редактор разбивки"),
            brand::font(17., true),
            Color32::from_gray(236),
        );
        let close =
            egui::Rect::from_center_size(header.right_center() - vec2(18., 0.), Vec2::splat(23.));
        let close_button = root
            .interact(close, root.id().with("close-reflow"), Sense::click())
            .on_hover_text(tr("Close", "Закрыть"));
        let ink = if close_button.hovered() || close_button.has_focus() {
            Color32::WHITE
        } else {
            MUTED
        };
        root.painter()
            .circle_stroke(close.center(), 8., Stroke::new(1.4, ink));
        for d in [vec2(3., 3.), vec2(3., -3.)] {
            root.painter().line_segment(
                [close.center() - d, close.center() + d],
                Stroke::new(1.4, ink),
            );
        }
        let return_to_show = close_button.clicked();
        for segment in [
            [header.left_bottom(), header.right_bottom()],
            [left.right_top(), left.right_bottom()],
            [footer.left_top(), footer.right_top()],
        ] {
            root.painter().line_segment(segment, Stroke::new(1., line));
        }
        let mut reveal_right = None;
        let mut reveal_left = None;
        root.scope_builder(
            egui::UiBuilder::new()
                .max_rect(left)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(left));
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                egui::ScrollArea::vertical()
                    .id_salt(("flow-lines", &p.id))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut group_start = ui.next_widget_position();
                        for (i, s) in p.slides.iter().enumerate() {
                            let width = ui.available_width();
                            let (strip, _) =
                                ui.allocate_exact_size(vec2(width, 23.), Sense::hover());
                            ui.painter().text(
                                strip.left_center() + vec2(GROUP_WIDTH + 7., 1.),
                                Align2::LEFT_CENTER,
                                format!("{}.", i + 1),
                                FontId::proportional(12.),
                                if s.behavior.disabled {
                                    MUTED
                                } else {
                                    Color32::from_gray(220)
                                },
                            );
                            let arrow = egui::Rect::from_center_size(
                                strip.right_center() - vec2(17., 0.),
                                vec2(28., 22.),
                            );
                            let title = egui::Rect::from_min_max(
                                strip.min + vec2(GROUP_WIDTH, 0.),
                                arrow.left_bottom(),
                            );
                            let row = ui.interact(
                                title,
                                ui.id().with(("reflow-header", &s.id)),
                                Sense::click(),
                            );
                            let r = ui
                                .interact(
                                    arrow,
                                    ui.id().with(("reflow-arrow", &s.id)),
                                    Sense::click(),
                                )
                                .on_hover_text(tr("Slide actions", "Действия со слайдом"));
                            if r.hovered() {
                                ui.painter().rect_filled(arrow, 0., LINE);
                            }
                            Icon::ChevronDown.paint(ui, arrow.center(), 13., MUTED);
                            toolbar::popovers::dropdown(&r, 336.).show(|ui| {
                                if let Some(action) =
                                    self.cue_menu_body(ui, s, p.slides.len(), false)
                                {
                                    command = Some((i, action));
                                }
                            });
                            if r.clicked() || row.clicked() {
                                select = Some(i);
                                reveal_right = Some(i);
                                if i != self.selected_slide {
                                    view.clear_cursor();
                                }
                            }
                            let mut fields = 0;
                            for o in &s.objects {
                                let ObjectContent::Text { text } = &o.content else {
                                    continue;
                                };
                                let id = Id::new(("flow-text", &p.id, &s.id, &o.id));
                                let mut value = text.text.clone();
                                if view.focus == Some(i)
                                    && view.cursor.as_ref().is_some_and(|c| c.object == o.id)
                                {
                                    let mut state = egui::TextEdit::load_state(ui.ctx(), id)
                                        .unwrap_or_default();
                                    state.cursor.set_char_range(Some(
                                        egui::text::CCursorRange::one(egui::text::CCursor::new(0)),
                                    ));
                                    state.store(ui.ctx(), id);
                                    ui.memory_mut(|m| m.request_focus(id));
                                    view.focus = None;
                                }
                                let out = text_field(
                                    ui,
                                    id,
                                    &mut value,
                                    text.align,
                                    view.text_zoom,
                                    o.appearance.locked,
                                );
                                if !o.appearance.locked
                                    && (out.response.has_focus() || out.response.clicked())
                                {
                                    if let Some(range) = out.cursor_range {
                                        view.cursor = Some(Cursor {
                                            slide: s.id.clone(),
                                            object: o.id.clone(),
                                            at: range.primary.index.into(),
                                        });
                                    }
                                    if out.response.clicked()
                                        || out.response.gained_focus()
                                        || out.response.changed()
                                    {
                                        select = Some(i);
                                        reveal_right = Some(i);
                                    }
                                }
                                if out.response.changed() {
                                    edit = Some((i, o.id.clone(), value));
                                }
                                fields += 1;
                            }
                            if fields == 0 {
                                ui.add_space(23.);
                            }
                            if p.slides.get(i + 1).is_none_or(|next| next.group != s.group) {
                                let name = if s.group.is_empty() {
                                    tr("Group", "Группа")
                                } else {
                                    &s.group
                                };
                                let end = ui.next_widget_position();
                                let rect = egui::Rect::from_min_max(
                                    group_start,
                                    end + vec2(GROUP_WIDTH, 0.),
                                );
                                group_title(ui, rect, name);
                                ui.interact(
                                    rect,
                                    ui.id().with(("flow-group", &s.id)),
                                    Sense::hover(),
                                )
                                .on_hover_text(name);
                                group_start = end;
                            }
                            if view.scroll == Some(i) {
                                ui.scroll_to_rect(strip, Some(Align::Center));
                            }
                        }
                    });
            },
        );
        root.scope_builder(
            egui::UiBuilder::new()
                .max_rect(right)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(right));
                ui.spacing_mut().item_spacing = Vec2::splat(CARD_GAP);
                egui::ScrollArea::vertical()
                    .id_salt(("flow-preview", &p.id))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let available = (ui.available_width() - 16.).max(1.);
                        let w = view.tile.min(available);
                        let cols =
                            ((available + CARD_GAP) / (w + CARD_GAP)).floor().max(1.) as usize;
                        ui.add_space(8.);
                        for (ri, row) in p.slides.chunks(cols).enumerate() {
                            ui.horizontal_top(|ui| {
                                ui.add_space(8.);
                                for (column, s) in row.iter().enumerate() {
                                    let i = ri * cols + column;
                                    let h = (w * s.height / s.width)
                                        .clamp(1., (right.height() - 34.).max(1.));
                                    let (card, hit) = ui.allocate_exact_size(
                                        vec2(w, h + CAPTION_HEIGHT),
                                        Sense::click(),
                                    );
                                    let body = egui::Rect::from_min_size(card.min, vec2(w, h));
                                    checkerboard(ui, body);
                                    paint_media_thumbnail(
                                        &mut self.renderer,
                                        &mut self.posters,
                                        ui,
                                        body,
                                        s,
                                    );
                                    let cap =
                                        egui::Rect::from_min_max(body.left_bottom(), card.max);
                                    let color = caption_color(&self.workspace.settings, s);
                                    ui.painter().rect_filled(cap, 0., color);
                                    let label = if !s.name.is_empty() {
                                        &s.name
                                    } else if i > 0 && p.slides[i - 1].group == s.group {
                                        ""
                                    } else if s.group.is_empty() {
                                        tr("Group", "Группа")
                                    } else {
                                        &s.group
                                    };
                                    ui.painter()
                                        .with_clip_rect(cap.intersect(ui.clip_rect()))
                                        .text(
                                            cap.left_center() + vec2(4., 0.),
                                            Align2::LEFT_CENTER,
                                            format!("{}  {label}", i + 1),
                                            FontId::proportional(12.),
                                            if color.intensity() > 0.65 {
                                                Color32::BLACK
                                            } else {
                                                Color32::WHITE
                                            },
                                        );
                                    if select.unwrap_or(self.selected_slide) == i || hit.hovered() {
                                        ui.painter().rect_stroke(
                                            card,
                                            0.,
                                            Stroke::new(
                                                if select.unwrap_or(self.selected_slide) == i {
                                                    5.
                                                } else {
                                                    1.
                                                },
                                                SELECTED,
                                            ),
                                            egui::StrokeKind::Outside,
                                        );
                                    }
                                    cue_badges(ui, s, body);
                                    if hit.clicked() {
                                        select = Some(i);
                                        reveal_left = Some(i);
                                        view.clear_cursor();
                                    }
                                    if (view.scroll == Some(i) || reveal_right == Some(i))
                                        && !ui.clip_rect().contains_rect(card.expand(5.))
                                    {
                                        ui.scroll_to_rect(card.expand(5.), Some(Align::Center));
                                    }
                                }
                            });
                        }
                        ui.add_space(8.);
                    });
            },
        );
        view.scroll = reveal_left;
        root.scope_builder(
            egui::UiBuilder::new()
                .max_rect(footer)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing = vec2(3., 0.);
                ui.add_space(6.);
                grid::zoom_control(
                    ui,
                    &mut view.text_zoom,
                    10.0..=31.,
                    tr("Text size", "Размер текста"),
                );
                let title = tr("Insert slide break", "Вставить перенос на другой слайд");
                let compact = footer.width() < 436.;
                let btn =
                    egui::Button::new(RichText::new(if compact { "↵" } else { title }).size(11.5))
                        .min_size(vec2(if compact { 24. } else { 203. }, 22.))
                        .corner_radius(0.);
                let can_split = view
                    .target(p, select.unwrap_or(self.selected_slide))
                    .is_some();
                request_split = ui
                    .add_enabled(can_split, btn)
                    .on_hover_text(title)
                    .on_disabled_hover_text(tr(
                        "Place the cursor in editable text",
                        "Установите курсор в редактируемый текст",
                    ))
                    .clicked();
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(8.);
                    grid::zoom_control(
                        ui,
                        &mut view.tile,
                        113.0..=380.,
                        tr("Thumbnail size", "Размер миниатюр"),
                    );
                });
            },
        );
        if let Some(i) = select {
            let target = view.target(p, i);
            self.reflow_select(i);
            self.selected_object = target;
        }
        if let Some((i, oid, value)) = edit {
            self.checkpoint();
            if let Some(o) = self.workspace.presentations[self.selected_presentation].slides[i]
                .objects
                .iter_mut()
                .find(|o| o.id == oid)
                && let ObjectContent::Text { text } = &mut o.content
            {
                update_rich_text(text, &value);
            }
        }
        if let Some((i, action)) = command {
            self.reflow_select(i);
            if let Some(p) = self.selected() {
                self.selected_object = view.target(p, i).or_else(|| {
                    p.slides[i].objects.iter().position(|o| {
                        !o.appearance.locked && matches!(o.content, ObjectContent::Text { .. })
                    })
                });
            }
            if matches!(
                action,
                cues::CueAction::Command(toolbar::menu::Action::PasteStyle)
            ) && self.selected_object.is_none()
            {
                self.notify(
                    tr(
                        "No editable text on this slide",
                        "На слайде нет доступного для изменения текста",
                    )
                    .into(),
                    true,
                );
            } else {
                self.cue_action(root.ctx(), action);
            }
            if self
                .slide()
                .is_none_or(|s| view.cursor.as_ref().is_none_or(|c| c.slide != s.id))
            {
                view.clear_cursor();
                view.scroll = Some(self.selected_slide);
            }
        }
        if request_split {
            self.reflow_split(&mut view);
        }
        if return_to_show {
            self.switch_main_mode(root.ctx(), Mode::Show);
        }
        self.ui_state.reflow = view;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_handles_russian_newlines_and_preserves_span_boundaries() {
        let value = presenter_core::RichText {
            text: "Свет\r\nМир".into(),
            spans: vec![TextSpan {
                start: 0,
                end: 16,
                color: Some([90; 4]),
                bold: Some(true),
                font_size: None,
                italic: None,
            }],
            ..Default::default()
        };
        let (a, b) = split_text(&value, 5).unwrap();
        assert_eq!(a.text, "Свет");
        assert_eq!(b.text, "Мир");
        assert_eq!(a.spans[0].end, a.text.len());
        assert_eq!(b.spans[0].start, 0);
    }
    #[test]
    fn breaks_keep_extra_lines_spaces_and_whole_graphemes() {
        for (source, at, left, right) in [
            ("А\r\n\r\nБ", 3, "А", "\r\nБ"),
            ("А\n\nБ", 2, "А", "\nБ"),
            ("  А   Б ", 4, "  А ", "  Б "),
            ("Ае\u{301}Б", 2, "А", "е\u{301}Б"),
            ("👩‍💻мир", 1, "", "👩‍💻мир"),
        ] {
            let text = presenter_core::RichText {
                text: source.into(),
                ..Default::default()
            };
            let (a, b) = split_text(&text, at).unwrap();
            assert_eq!((a.text.as_str(), b.text.as_str()), (left, right));
        }
    }

    fn frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) -> egui::FullOutput {
        // Width of the central pane with both side panels visible at 1920x1080.
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(1342., 650.),
                )),
                events,
                ..Default::default()
            },
            |ui| app.reflow_workspace(ui),
        );
        out.textures_delta.clear();
        out
    }

    fn click(app: &mut App, ctx: &egui::Context, pos: egui::Pos2) {
        for pressed in [true, false] {
            frame(
                app,
                ctx,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        pressed,
                        button: egui::PointerButton::Primary,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
    }

    fn label(output: &egui::FullOutput, value: &str) -> egui::Pos2 {
        output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.text == value => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing label {value}"))
    }

    #[test]
    fn clicking_a_different_row_menu_drops_the_old_caret_and_only_disables_that_slide() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, temp.path().to_path_buf(), 0, true, None, false, false);
        app.ui_state.desktop_layout = true;
        app.mode = Mode::Reflow;
        app.workspace.language = "ru".into();
        app.select_document(0);
        app.workspace.presentations[0].slides = vec![
            Slide::text("First", "One", "Verse"),
            Slide::text("Second", "Two", "Verse"),
            Slide::text("Third", "Three", "Chorus"),
        ];
        let out = frame(&mut app, &ctx, vec![]);
        let first = label(&out, "1  First");
        let last = label(&out, "3  Third");
        assert_eq!(first.y, last.y);
        assert!(last.x > first.x + 420.);
        click(&mut app, &ctx, label(&out, "One"));
        assert!(app.ui_state.reflow.cursor.is_some());
        let arrow = egui::pos2(653., label(&out, "2.").y);
        click(&mut app, &ctx, arrow);
        assert_eq!(app.selected_slide, 1);
        assert!(app.ui_state.reflow.cursor.is_none());
        let menu = frame(&mut app, &ctx, vec![]);
        click(&mut app, &ctx, label(&menu, "Отключить"));
        let slides = &app.selected().unwrap().slides;
        assert!(!slides[0].behavior.disabled);
        assert!(slides[1].behavior.disabled);
        assert!(!slides[2].behavior.disabled);
        assert!(app.client.snapshot().state.current.is_none());
        app.undo();
        assert!(!app.slide().unwrap().behavior.disabled);
    }

    #[test]
    fn split_button_positions_caret_in_suffix_and_thumbnail_click_does_not_take() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, temp.path().to_path_buf(), 0, true, None, false, false);
        app.ui_state.desktop_layout = true;
        app.mode = Mode::Reflow;
        app.workspace.language = "ru".into();
        app.select_document(0);
        app.workspace.presentations[0].slides = vec![Slide::text("First", "One\nTwo", "Verse")];
        let out = frame(&mut app, &ctx, vec![]);
        let field = label(&out, "One\nTwo");
        click(&mut app, &ctx, field + vec2(80., -7.));
        let out = frame(&mut app, &ctx, vec![]);
        click(
            &mut app,
            &ctx,
            label(&out, "Вставить перенос на другой слайд"),
        );
        assert_eq!(app.selected_slide, 1);
        let out = frame(&mut app, &ctx, vec![]);
        assert_eq!(app.slide().unwrap().plain_text(), "Two");
        frame(&mut app, &ctx, vec![egui::Event::Text("!".into())]);
        assert_eq!(app.slide().unwrap().plain_text(), "!Two");
        click(&mut app, &ctx, label(&out, "1  First"));
        assert_eq!(app.selected_slide, 0);
        assert_eq!(app.slide().unwrap().plain_text(), "One");
        assert!(app.ui_state.reflow.cursor.is_none());
        assert!(app.client.snapshot().state.current.is_none());
    }

    #[test]
    fn break_creates_a_fresh_typed_slide_and_undo_restores_selection() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, temp.path().to_path_buf(), 0, true, None, false, false);
        app.ui_state.desktop_layout = true;
        app.select_document(0);
        let mut slide = Slide::text("First", "One\nTwo", "Verse");
        slide.behavior.hot_key = Some('Q');
        slide.behavior.advance_ms = Some(5000);
        slide.behavior.loop_to_first = true;
        slide.notes = "Only once".into();
        let mut view = ReflowState {
            document: app.selected().unwrap().id.clone(),
            cursor: Some(Cursor {
                slide: slide.id.clone(),
                object: slide.objects[0].id.clone(),
                at: 4,
            }),
            ..Default::default()
        };
        app.workspace.presentations[0].slides = vec![slide.clone()];
        app.reflow_split(&mut view);
        let p = app.selected().unwrap();
        assert_eq!(
            [p.slides[0].plain_text(), p.slides[1].plain_text()],
            ["One", "Two"]
        );
        assert_eq!(app.selected_slide, 1);
        assert_eq!(p.slides[0].behavior, slide.behavior);
        assert_eq!(p.slides[0].notes, slide.notes);
        assert!(p.slides[1].notes.is_empty());
        assert_eq!(p.slides[1].behavior, SlideBehavior::default());
        assert_eq!(p.slides[0].objects[0].rect, p.slides[1].objects[0].rect);
        assert_ne!(p.slides[0].objects[0].id, p.slides[1].objects[0].id);
        assert!(app.client.snapshot().state.current.is_none());
        app.undo();
        assert_eq!(app.selected_slide, 0);
        assert_eq!(app.slide(), Some(&slide));
    }
}
