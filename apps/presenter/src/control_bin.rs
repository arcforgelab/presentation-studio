//! Desktop macro and overlay bins. The source collection and the active output
//! are independent; editing a name, a colour or a binding never cues the item.
use super::{show_panel::*, toolbar::menu, *};
use egui::{Align2, FontId, Rect as Area, Ui, vec2};
use presenter_automation::{Catalog, Macro};
use std::collections::HashSet;

/// A quick press and release can arrive in one frame. At that point
/// PointerState::press_origin is already cleared, and the pointer may have
/// moved again. Use the last actual press to route subsequent shortcuts.
pub(super) fn last_press(ctx: &egui::Context) -> Option<egui::Pos2> {
    ctx.input(|input| {
        input.events.iter().rev().find_map(|event| match event {
            egui::Event::PointerButton {
                pos, pressed: true, ..
            } => Some(*pos),
            _ => None,
        })
    })
}

#[derive(Default)]
pub(crate) struct Bin {
    pub filter: String,
    collection_name: Option<Rename>,
    collections_open: bool,
    scroll_to_group: bool,
    pub(super) name: Option<Rename>,
    pub(super) selected: String,
    macro_copy: Option<(Macro, ControlAppearance)>,
    prop_copy: Option<(Slide, ControlAppearance)>,
    pub inspect: Option<(String, usize)>,
    pub(crate) focus_macro: Option<String>,
    zoom: f32,
    pub focused: bool,
    pub(super) copy_message: Option<MessagePreset>,
    pub(super) collapsed: bool,
    pub(super) details_collapsed: bool,
    pub(super) command: Option<Edit>,
}

impl Bin {
    pub(super) fn menu_open(&self) -> bool {
        self.collections_open || self.inspect.is_some()
    }

    pub(super) fn close_menus(&mut self) {
        self.inspect = None;
        self.collection_name = None;
        self.collections_open = false;
    }
}

// A combo box or a context menu takes egui's single memory-backed popup slot.
// Keep the containing panel alive while its child uses that slot. A click on a
// child belongs to the child alone, even if it lies outside the parent rect.
fn nested_panel<R>(
    popup: egui::Popup<'_>,
    ctx: &egui::Context,
    open: &mut bool,
    content: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let child = egui::Popup::is_any_open(ctx);
    let shown = *open;
    let behavior = if child {
        egui::PopupCloseBehavior::IgnoreClicks
    } else {
        egui::PopupCloseBehavior::CloseOnClickOutside
    };
    let response = popup.open(shown).close_behavior(behavior).show(content);
    if !(child && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
        *open = response
            .as_ref()
            .is_some_and(|r| !r.response.should_close());
    }
    response.map(|r| r.inner)
}

#[derive(Clone, Copy)]
pub(super) enum Edit {
    Copy,
    Cut,
    Paste,
    Delete,
    Duplicate,
    Name,
}
pub(super) struct Rename {
    pub id: String,
    pub value: String,
    pub focus: bool,
}
impl Rename {
    pub(super) fn new(id: &str, name: &str) -> Self {
        Self {
            id: id.into(),
            value: name.into(),
            focus: true,
        }
    }
}
pub(super) fn inline(ui: &mut Ui, r: Area, state: &mut Option<Rename>) -> Option<String> {
    let edit = state.as_mut()?;
    let response = ui.place(
        r,
        egui::TextEdit::singleline(&mut edit.value)
            .id(ui.id().with(("rename", &edit.id)))
            .char_limit(120)
            .font(FontId::proportional(12.))
            .margin(egui::Margin::symmetric(2, 1))
            .min_size(r.size())
            .desired_width(r.width()),
    );
    if edit.focus {
        super::creation::select_name(ui.ctx(), &response, &edit.value);
        response.scroll_to_me(None);
        edit.focus = false;
    } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        *state = None;
    } else if response.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        let value = edit.value.trim().to_owned();
        *state = None;
        return (!value.is_empty()).then_some(value);
    }
    None
}

pub(super) fn shortcuts(ctx: &egui::Context) -> Option<Edit> {
    ctx.input_mut(|i| {
        use egui::{Key as K, Modifiers as M};
        [
            (K::D, M::COMMAND, Edit::Duplicate),
            (K::Delete, M::NONE, Edit::Delete),
            (K::X, M::COMMAND, Edit::Cut),
            (K::C, M::COMMAND, Edit::Copy),
            (K::V, M::COMMAND, Edit::Paste),
            (K::F2, M::NONE, Edit::Name),
        ]
        .into_iter()
        .find(|(key, m, _)| i.consume_key(*m, *key))
        .map(|(_, _, c)| c)
    })
}

pub(super) fn operations(ui: &mut Ui, ru: bool, can_paste: bool, rename: bool) -> Option<Edit> {
    let mut edit = None;
    for (cmd, en, russian, shortcut) in [
        (Edit::Cut, "Cut", "Вырезать", "Ctrl+X"),
        (Edit::Copy, "Copy", "Копировать", "Ctrl+C"),
        (Edit::Paste, "Paste", "Вставить", "Ctrl+V"),
        (Edit::Duplicate, "Duplicate", "Дублировать", "Ctrl+D"),
        (Edit::Name, "Rename", "Переименовать", ""),
        (Edit::Delete, "Delete", "Удалить", "Delete"),
    ] {
        if matches!(cmd, Edit::Name) && !rename {
            continue;
        }
        if matches!(cmd, Edit::Delete) {
            ui.separator();
        }
        let label = if ru { russian } else { en };
        if ui
            .add_enabled(
                !matches!(cmd, Edit::Paste) || can_paste,
                egui::Button::new(label)
                    .shortcut_text(shortcut)
                    .frame(false),
            )
            .clicked()
        {
            edit = Some(cmd);
            ui.close();
        }
    }
    edit
}

pub(super) fn filter(ui: &mut Ui, r: Area, text: &mut String, ru: bool) {
    let id = ui.id().with("filter-entry");
    ui.painter().rect(
        r,
        0.,
        SURFACE,
        Stroke::new(
            1.,
            Color32::from_gray(if ui.memory(|m| m.has_focus(id)) {
                166
            } else {
                95
            }),
        ),
        egui::StrokeKind::Inside,
    );
    Icon::Filter.paint(ui, r.left_center() + vec2(10., 0.), 14., MUTED);
    ui.place(
        Area::from_min_max(r.min + vec2(19., 1.), r.max - vec2(18., 1.)),
        egui::TextEdit::singleline(text)
            .id(id)
            .char_limit(160)
            .frame(egui::Frame::NONE)
            .font(FontId::proportional(12.))
            .hint_text(if ru { "Фильтр" } else { "Filter" }),
    );
    if !text.is_empty()
        && button(
            ui,
            r.right_center() - vec2(9., 0.),
            Icon::Clear,
            "reset-filter",
            if ru {
                "Сбросить фильтр"
            } else {
                "Clear filter"
            },
        )
        .clicked()
    {
        text.clear();
    }
}

fn group_list(
    ui: &mut Ui,
    state: &mut Bin,
    collections: &mut ControlCollections,
    macro_bin: bool,
    ru: bool,
) -> Vec<String> {
    let tr = |e, r| if ru { r } else { e };
    let mut orphaned = Vec::new();
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    ui.set_width(164.);
    let (head, _) = ui.allocate_exact_size(vec2(164., 24.), Sense::hover());
    ui.painter().text(
        head.left_center() + vec2(9., 0.),
        Align2::LEFT_CENTER,
        if macro_bin {
            tr("Macro Collections", "Коллекции макросов")
        } else {
            tr("Overlay Collections", "Коллекции оверлеев")
        },
        brand::font(11.8, true),
        Color32::from_gray(223),
    );
    let new = button(
        ui,
        head.right_center() - vec2(10., 0.),
        Icon::Plus,
        "add-collection",
        tr("New Collection", "Новая коллекция"),
    );
    if new.clicked() && collections.groups.len() < 128 {
        let id = collections.create(tr("New Collection", "Новая коллекция"), None);
        state.collection_name = Some(Rename::new(&id, &collections.active().name));
        state.filter.clear();
    }
    ui.painter().hline(
        head.x_range(),
        head.bottom(),
        Stroke::new(1., Color32::from_gray(83)),
    );
    ui.add_space(4.);
    let mut action = None;
    let count = collections.groups.len();
    let mut switch = None;
    let sel = collections.selected.clone();
    // Popup layout starts at its last size. Reserve the new row immediately
    // so adding a copy doesn't leave its selected row below the visible clip.
    let list_height = (count as f32 * 28.).min(294.);
    ui.set_min_height(28. + list_height);
    egui::ScrollArea::vertical()
        .min_scrolled_height(list_height)
        .max_height(list_height)
        .id_salt("collection-scroll")
        .show(ui, |ui| {
            for group in &mut collections.groups {
                let (r, hit) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 28.), Sense::click());
                if sel == group.id && state.scroll_to_group {
                    hit.scroll_to_me(None);
                    state.scroll_to_group = false;
                }
                if hit.hovered() || sel == group.id {
                    ui.painter().rect_filled(
                        r.shrink(1.),
                        1.,
                        if sel == group.id {
                            Color32::from_rgb(20, 73, 132)
                        } else {
                            Color32::from_gray(70)
                        },
                    );
                }
                if state
                    .collection_name
                    .as_ref()
                    .is_some_and(|edit| edit.id == group.id)
                {
                    if let Some(name) = inline(ui, r.shrink(3.), &mut state.collection_name) {
                        group.name = name;
                    }
                } else {
                    ui.painter()
                        .with_clip_rect(r.intersect(ui.clip_rect()))
                        .text(
                            r.left_center() + vec2(6., 0.),
                            Align2::LEFT_CENTER,
                            &group.name,
                            FontId::proportional(12.),
                            Color32::from_gray(232),
                        );
                    if hit.clicked() {
                        switch = Some(group.id.clone());
                        ui.close();
                    }
                    if hit.double_clicked() {
                        action = Some((group.id.clone(), Edit::Name));
                    }
                    egui::Popup::context_menu(&hit)
                        .frame(menu::menu_frame_for(true))
                        .show(|ui| {
                            menu::desktop_menu_style(ui);
                            ui.set_width(195.);
                            for (cmd, en, rus, key, enabled) in [
                                (Edit::Name, "Rename", "Переименовать", "", true),
                                (
                                    Edit::Duplicate,
                                    "Duplicate",
                                    "Дублировать",
                                    "Ctrl+D",
                                    count < 128,
                                ),
                                (Edit::Delete, "Delete", "Удалить", "Delete", count > 1),
                            ] {
                                if ui
                                    .add_enabled(
                                        enabled,
                                        egui::Button::new(tr(en, rus))
                                            .shortcut_text(key)
                                            .frame(false),
                                    )
                                    .clicked()
                                {
                                    action = Some((group.id.clone(), cmd));
                                    ui.close();
                                }
                            }
                        });
                }
            }
        });
    if let Some(id) = switch {
        collections.selected = id;
        state.selected.clear();
        state.filter.clear();
        state.name = None;
        state.inspect = None;
    }
    if action.is_none()
        && !ui.ctx().egui_wants_keyboard_input()
        && let Some(cmd) = shortcuts(ui.ctx())
    {
        action = Some((collections.selected.clone(), cmd));
    }
    if let Some((id, cmd)) = action
        && let Some(group) = collections.groups.iter().find(|g| g.id == id).cloned()
    {
        match cmd {
            Edit::Name => state.collection_name = Some(Rename::new(&id, &group.name)),
            Edit::Duplicate if count < 128 => {
                collections.create(&group.name, Some(&id));
                state.scroll_to_group = true;
                state.selected.clear();
                state.filter.clear();
            }
            Edit::Delete if count > 1 => {
                orphaned = collections.remove_group(&id);
                state.selected.clear();
                state.filter.clear();
            }
            _ => {}
        }
    }
    orphaned
}

struct Areas {
    body: Area,
    add: bool,
    edit: bool,
    orphaned: Vec<String>,
    grid: bool,
}
fn areas(
    ui: &mut Ui,
    state: &mut Bin,
    collections: &mut ControlCollections,
    macros: bool,
    ru: bool,
) -> Areas {
    let tr = |e, r| if ru { r } else { e };
    let bounds = ui.available_rect_before_wrap();
    if let Some(p) = last_press(ui.ctx()) {
        state.focused = bounds.contains(p);
    }
    ui.painter().rect_filled(bounds, 0., SURFACE);
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let (head, _) = ui.allocate_exact_size(vec2(bounds.width(), 41.), Sense::hover());
    ui.painter().hline(
        head.x_range(),
        head.bottom() - 0.5,
        Stroke::new(1., Color32::from_gray(100)),
    );
    let label = collections.active().name.clone();
    let font = brand::font(12., true);
    let text_width = ui
        .painter()
        .layout_no_wrap(label.clone(), font.clone(), MUTED)
        .size()
        .x;
    let r = Area::from_min_size(
        head.min,
        vec2((text_width + 34.).min(head.width() - 105.), head.height()),
    );
    let select = ui.interact(r, ui.id().with(("collections", macros)), Sense::click());
    if select.clicked() {
        state.collections_open = !state.collections_open;
        state.scroll_to_group = state.collections_open;
        state.inspect = None;
        state.collection_name = None;
    }
    let pop = egui::Popup::from_response(&select)
        .width(180.)
        .gap(4.)
        .frame(
            egui::Frame::new()
                .fill(Color32::from_gray(37))
                .inner_margin(8)
                .corner_radius(4.)
                .shadow(ui.visuals().popup_shadow),
        );
    let strong = select.hovered() || state.collections_open;
    ui.painter()
        .with_clip_rect(Area::from_min_max(r.min, r.max - vec2(19., 0.)).intersect(ui.clip_rect()))
        .text(
            r.left_center() + vec2(11., 0.),
            Align2::LEFT_CENTER,
            label,
            font,
            Color32::from_gray(if strong { 237 } else { 174 }),
        );
    selector_arrows(ui, r.right_center() - vec2(9., 0.));
    let mut open = state.collections_open;
    let orphaned = nested_panel(pop, ui.ctx(), &mut open, |ui| {
        let anchor = ui.min_rect().left_top() + vec2(77., -8.);
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                anchor - vec2(9., 0.),
                anchor - vec2(0., 10.),
                anchor + vec2(9., 0.),
            ],
            Color32::from_gray(37),
            Stroke::NONE,
        ));
        group_list(ui, state, collections, macros, ru)
    })
    .unwrap_or_default();
    state.collections_open = open;
    if !open {
        state.collection_name = None;
    }
    let empty_bin = collections.active().items.is_empty();
    let mut add = false;
    let mut edit = false;
    let mut grid = collections.grid.unwrap_or(!macros);
    let body = Area::from_min_max(
        head.left_bottom(),
        bounds.max - vec2(0., if empty_bin { 0. } else { 27. }),
    );
    let tip = if macros {
        tr("Add Macro", "Добавить макрос")
    } else {
        tr("Add Overlay", "Добавить оверлей")
    };
    if empty_bin {
        add = empty(ui, body, tip).clicked();
    } else {
        let glyph = button(
            ui,
            head.right_center() - vec2(15., 0.),
            Icon::Plus,
            "new",
            tip,
        );
        if glyph.clicked() {
            add = true;
        }
        if !macros {
            edit = button(
                ui,
                head.right_center() - vec2(42., 0.),
                Icon::Edit,
                "edit",
                tr("Edit", "Правка"),
            )
            .clicked();
            let center = head.right_center() - vec2(83., 0.);
            let one = button(
                ui,
                center,
                Icon::Props,
                "single",
                tr("Single overlay mode", "Режим одного оверлея"),
            );
            if one.clicked() {
                collections.single = !collections.single;
            }
            if collections.single {
                Icon::Props.paint(ui, center, 18., BLUE);
            }
            ui.painter().vline(
                head.right() - 62.,
                head.y_range().shrink(8.),
                Stroke::new(1., Color32::from_gray(91)),
            );
        }
        let footer = Area::from_min_max(body.left_bottom(), bounds.max);
        let y = footer.center().y;
        let x = footer.right() - if macros { 0. } else { 89. };
        if !macros {
            let transition = Area::from_min_size(footer.min + vec2(6., 1.), vec2(76., 23.));
            let response = ui.interact(transition, ui.id().with("transition"), Sense::click());
            Icon::Next.paint(ui, transition.left_center() + vec2(11., 0.), 17., MUTED);
            let text = if collections.fade_ms == 0 {
                tr("Cut 0s", "Стык 0s").to_owned()
            } else {
                format!(
                    "{} {}s",
                    tr("Fade", "Плавно"),
                    collections.fade_ms as f32 / 1000.
                )
            };
            ui.painter().text(
                transition.left_center() + vec2(22., 0.),
                Align2::LEFT_CENTER,
                text,
                FontId::proportional(10.5),
                Color32::from_gray(224),
            );
            egui::Popup::menu(&response).show(|ui| {
                fade_picker(ui, &mut collections.fade_ms, ru);
            });
            let slider =
                Area::from_center_size(egui::pos2(footer.right() - 46., y), vec2(84., 19.));
            ui.place(
                slider,
                egui::Slider::new(&mut state.zoom, 0.5..=2.0)
                    .show_value(false)
                    .handle_shape(egui::style::HandleShape::Circle),
            );
        }
        for (to_grid, icon, offset, name) in [
            (true, Icon::Grid, 35., tr("Grid", "Сетка")),
            (false, Icon::Table, 13., tr("Table", "Таблица")),
        ] {
            let center = egui::pos2(x - offset, y);
            if button(
                ui,
                center,
                icon,
                if to_grid { "grid" } else { "list" },
                name,
            )
            .clicked()
            {
                grid = to_grid;
                collections.grid = Some(grid);
            }
            if to_grid == grid {
                icon.paint(ui, center, 15., BLUE);
            }
        }
        let line = if macros {
            Area::from_center_size(
                footer.center(),
                vec2(200_f32.min(footer.width() - 113.), 21.),
            )
        } else {
            Area::from_min_max(
                egui::pos2(footer.left() + 85., y - 10.),
                egui::pos2(x - 62., y + 11.),
            )
        };
        filter(ui, line, &mut state.filter, ru);
    }
    Areas {
        body,
        add,
        edit,
        grid,
        orphaned,
    }
}
fn fade_picker(ui: &mut Ui, duration: &mut u32, ru: bool) {
    ui.set_width(185.);
    ui.horizontal(|ui| {
        if ui
            .selectable_label(*duration == 0, if ru { "Стык" } else { "Cut" })
            .clicked()
        {
            *duration = 0;
            ui.close();
        }
        if ui
            .selectable_label(*duration > 0, if ru { "Плавно" } else { "Fade" })
            .clicked()
        {
            *duration = 350;
        }
    });
    ui.add(egui::Slider::new(duration, 0..=60000).suffix(if ru { " мс" } else { " ms" }));
}
fn links(
    ui: &mut Ui,
    collections: &ControlCollections,
    id: &str,
    ru: bool,
) -> Option<(String, bool)> {
    let mut dest = None;
    for do_move in [false, true] {
        let caption = match (do_move, ru) {
            (true, true) => "Переместить в",
            (true, false) => "Move to",
            (false, true) => "Добавить в",
            _ => "Add to",
        };
        ui.menu_button(caption, |ui| {
            ui.set_min_width(159.);
            for g in &collections.groups {
                let linked = g.items.iter().any(|s| s == id);
                if ui
                    .add_enabled(
                        g.id != collections.selected && (do_move || !linked),
                        egui::Button::new(&g.name).selected(linked),
                    )
                    .clicked()
                {
                    dest = Some((g.id.clone(), do_move));
                    ui.close();
                }
            }
        });
    }
    ui.separator();
    dest
}
fn for_items(
    ui: &mut Ui,
    areas: &Areas,
    count: usize,
    macro_bin: bool,
    zoom: f32,
    mut f: impl FnMut(&mut Ui, usize, Area),
) {
    let rect = areas.body;
    let mut list = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt(("items", macro_bin)),
    );
    list.set_clip_rect(ui.clip_rect().intersect(rect));
    egui::ScrollArea::vertical()
        .max_height(rect.height())
        .auto_shrink([false, false])
        .show(&mut list, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let width = ui.available_width();
            let size = if areas.grid {
                if macro_bin {
                    vec2(70., 90.)
                } else {
                    vec2(82. * zoom, 46. * zoom + 21.)
                }
            } else {
                vec2(width - 10., if macro_bin { 59. } else { 72. * zoom + 3. })
            };
            let pad = if areas.grid {
                vec2(15., 13.)
            } else {
                vec2(5., 5.)
            };
            let cols = if areas.grid {
                ((width - pad.x) / (size.x + 10.)).floor().max(1.) as usize
            } else {
                1
            };
            let step = size.y + if areas.grid { 15. } else { 0. };
            let (outer, _) = ui.allocate_exact_size(
                vec2(width, pad.y + step * count.div_ceil(cols) as f32),
                Sense::hover(),
            );
            for i in 0..count {
                let r = Area::from_min_size(
                    outer.min
                        + pad
                        + vec2((i % cols) as f32 * (size.x + 10.), (i / cols) as f32 * step),
                    size,
                );
                if ui.is_rect_visible(r) {
                    f(ui, i, r);
                }
            }
        });
}

fn select(ui: &mut Ui, area: Area, response: &egui::Response, selected: bool, live: bool) {
    let color = if selected {
        SELECTED
    } else {
        Color32::from_gray(88)
    };
    if selected || response.hovered() || response.context_menu_opened() {
        ui.painter().rect_filled(area, 1., color);
    }
    if live || response.context_menu_opened() {
        ui.painter().rect_stroke(
            area,
            1.,
            Stroke::new(2., if live { ORANGE } else { Color32::WHITE }),
            egui::StrokeKind::Inside,
        );
    }
}

fn macro_icon(ui: &Ui, r: Area, look: &ControlAppearance) {
    let [a, b, c] = look.color.unwrap_or([31, 14, 69]);
    ui.painter().rect(
        r,
        5.,
        Color32::from_rgb(a, b, c),
        Stroke::new(1., Color32::from_gray(102)),
        egui::StrokeKind::Inside,
    );
    let icon = macro_icon_type(look.icon);
    if look.icon == 0 {
        let inside = r.shrink(r.width() * 0.235);
        ui.painter().rect(
            inside,
            3.,
            Color32::TRANSPARENT,
            Stroke::new(2., Color32::WHITE),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            "M",
            brand::font(r.width() * 0.35, true),
            Color32::WHITE,
        );
    } else {
        icon.paint(ui, r.center(), r.width() * 0.61, Color32::WHITE);
    }
}
fn macro_icon_type(index: u8) -> Icon {
    [
        Icon::Macro,
        Icon::Timer,
        Icon::Message,
        Icon::Audio,
        Icon::Play,
        Icon::Stage,
        Icon::Props,
        Icon::Clear,
        Icon::Live,
        Icon::Star,
        Icon::Heart,
        Icon::Lightning,
    ][index as usize % 12]
}

fn command_icon(c: &Command) -> Icon {
    match c {
        Command::SetTimer { .. } | Command::ControlTimer { .. } | Command::RemoveTimer { .. } => {
            Icon::Timer
        }
        Command::SetOverlay { .. } | Command::ToggleProp { .. } => Icon::Props,
        Command::PresentMessage { .. } | Command::SetMessage { .. } => Icon::Message,
        Command::SetStageMessage { .. }
        | Command::SetStageLayouts { .. }
        | Command::SetStageOnly { .. } => Icon::Stage,
        Command::Clear { .. } | Command::ClearAudio | Command::ClearGroup { .. } => Icon::Clear,
        Command::ApplyLook { .. } => Icon::LookDefault,
        Command::Take { .. } => Icon::Slide,
        Command::SetMedia { media: Some(a) } if a.kind == MediaKind::Audio => Icon::Audio,
        _ => Icon::Media,
    }
}

#[derive(Default)]
struct MenuResult {
    edit: Option<Edit>,
    link: Option<(String, bool)>,
    push: Vec<Command>,
    actions: bool,
    changes: Option<ControlAppearance>,
    change_action: Option<(usize, Option<Command>)>,
    remove_action: Option<usize>,
}

impl App {
    fn macro_menu(
        &self,
        ui: &mut Ui,
        conn: &client::Connection,
        catalog: &Catalog,
        id: &str,
        can_paste: bool,
    ) -> MenuResult {
        menu::desktop_menu_style(ui);
        ui.set_width(288.);
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let mut out = MenuResult {
            link: links(ui, &catalog.collections, id, ru),
            ..Default::default()
        };
        if ui.button(tr("Rename", "Переименовать")).clicked() {
            out.edit = Some(Edit::Name);
            ui.close();
        }
        let original = catalog
            .collections
            .attributes
            .get(id)
            .cloned()
            .unwrap_or_default();
        let mut look = original.clone();
        ui.horizontal(|ui| {
            ui.label(tr("Change color", "Изменить цвет"));
            let [r, g, b] = look.color.unwrap_or([31, 14, 69]);
            let mut rgba = [r, g, b, 255];
            super::settings::controls::swatch_picker(ui, &mut rgba);
            if rgba[..3] != [r, g, b] {
                look.color = Some([rgba[0], rgba[1], rgba[2]]);
            }
        });
        ui.menu_button(tr("Change icon", "Сменить значок"), |ui| {
            for row in 0..3 {
                ui.horizontal(|ui| {
                    for col in 0..4 {
                        let idx = row * 4 + col;
                        let (r, b) = ui.allocate_exact_size(Vec2::splat(34.), Sense::click());
                        let mut demo = look.clone();
                        demo.icon = idx;
                        macro_icon(ui, r.shrink(1.), &demo);
                        if b.clicked() {
                            look.icon = idx;
                            ui.close();
                        }
                    }
                });
            }
        });
        if ui
            .selectable_label(look.startup, tr("Run at startup", "Запускать в начале"))
            .clicked()
        {
            look.startup = !look.startup;
            ui.close();
        }
        if look != original {
            out.changes = Some(look);
        }
        ui.separator();
        ui.menu_button(tr("Add action", "Добавить действие"), |ui| {
            menu::desktop_menu_style(ui);
            ui.set_min_width(225.);
            ui.menu_button(tr("Clear", "Убрать"), |ui| {
                if ui.button(tr("Clear Group", "Очистить группу")).clicked() {
                    out.push.push(self.ui_state.selected_group().command());
                    ui.close();
                }
                if ui.button(tr("Audio", "Аудио")).clicked() {
                    out.push.push(Command::ClearAudio);
                    ui.close();
                }
                for (l, e, r) in [
                    (Layer::Media, "Media", "Мультимедиа"),
                    (Layer::VideoInput, "Video Input", "Видеовход"),
                    (Layer::Props, "Overlays", "Оверлеи"),
                    (Layer::Messages, "Messages", "Сообщения"),
                    (Layer::Announcements, "Announcements", "Оповещения"),
                    (Layer::Slide, "Slide", "Слайд"),
                ] {
                    if ui.button(tr(e, r)).clicked() {
                        out.push.push(Command::Clear { layer: Some(l) });
                        ui.close();
                    }
                }
            });
            ui.menu_button(
                tr("Audience Look", "Вид зрительного зала"),
                |ui| {
                    for look in self.look_presets() {
                        if ui.button(&look.name).clicked() {
                            out.push.push(Command::ApplyLook { look });
                            ui.close();
                        }
                    }
                },
            );
            ui.menu_button(tr("Stage", "Сцена"), |ui| {
                for layout in &self.workspace.stage_layouts {
                    if ui.button(&layout.name).clicked() {
                        let assignments = self
                            .workspace
                            .outputs
                            .iter()
                            .filter(|o| o.role == ScreenRole::Stage)
                            .map(|o| (o.id.clone(), layout.id.clone()))
                            .collect();
                        out.push.push(Command::SetStageLayouts {
                            layouts: self.workspace.stage_layouts.clone(),
                            assignments,
                        });
                        ui.close();
                    }
                }
                if self.workspace.stage_layouts.is_empty() {
                    ui.weak(tr("No layouts", "Нет макетов"));
                }
            });
            ui.menu_button(
                tr("Slide destination", "Назначение слайда"),
                |ui| {
                    for doc in &self.workspace.presentations {
                        if matches!(doc.category.as_str(), "Props" | "Theme" | "Mask" | "CCLI") {
                            continue;
                        }
                        ui.menu_button(&doc.name, |ui| {
                            for (i, slide) in doc.slides.iter().enumerate() {
                                if ui.button(format!("{}  {}", i + 1, slide.name)).clicked() {
                                    out.push.push(doc.cue(slide, doc.slides.get(i + 1)));
                                    ui.close();
                                }
                            }
                        });
                    }
                },
            );
            ui.menu_button(tr("Timer", "Таймер"), |ui| {
                for timer in &conn.state.timers {
                    if ui.button(&timer.name).clicked() {
                        out.push.push(timer.command(TimerAction::StartConfigured));
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button(tr("Open Timers…", "Открыть таймеры…")).clicked() {
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(egui::Id::new("macro-open-timers"), true);
                    });
                    ui.close();
                }
            });
            ui.menu_button(tr("Overlay", "Оверлей"), |ui| {
                let mut any = false;
                for doc in self
                    .workspace
                    .presentations
                    .iter()
                    .filter(|p| p.category == "Props")
                {
                    for slide in &doc.slides {
                        any = true;
                        if ui.button(&slide.name).clicked() {
                            out.push.push(Self::prop_command(
                                &self.workspace.settings.prop_collections,
                                slide,
                            ));
                            ui.close();
                        }
                    }
                }
                if !any {
                    ui.weak(tr("No overlays", "Нет оверлеев"));
                }
            });
            ui.menu_button(tr("Message", "Сообщение"), |ui| {
                for preset in &self.workspace.settings.message_presets {
                    if ui.button(&preset.name).clicked() {
                        out.push.push(preset.command(&self.workspace));
                        ui.close();
                    }
                }
                for msg in &self.workspace.settings.messages {
                    if ui.button(msg).clicked() {
                        out.push.push(Command::SetMessage { text: msg.clone() });
                        ui.close();
                    }
                }
                if self.workspace.settings.message_presets.is_empty()
                    && self.workspace.settings.messages.is_empty()
                {
                    ui.weak(tr("No messages", "Нет сообщений"));
                }
            });
            for (audio, caption) in [
                (false, tr("Media Playlist", "Мультимедийный плейлист")),
                (true, tr("Audio Playlist", "Звуковой плейлист")),
            ] {
                ui.menu_button(caption, |ui| {
                    for group in self.workspace.media_collections.iter().filter(|c| {
                        (c.kind == MediaCollectionKind::Audio) == audio && !c.asset_ids.is_empty()
                    }) {
                        ui.menu_button(&group.name, |ui| {
                            for id in &group.asset_ids {
                                if let Some(asset) =
                                    self.workspace.media.iter().find(|m| m.id == *id)
                                    && ui.button(&asset.name).clicked()
                                {
                                    out.push.push(Command::SetMedia {
                                        media: Some(asset.clone()),
                                    });
                                    ui.close();
                                }
                            }
                        });
                    }
                });
            }
            for title in [
                tr("Communication", "Коммуникация"),
                tr("Audio Input", "Аудиовход"),
                tr("Video Input", "Видеовход"),
            ] {
                ui.add_enabled(false, egui::Button::new(title))
                    .on_disabled_hover_text(tr("No active device", "Нет активного устройства"));
            }
            ui.menu_button(tr("Macro", "Макрос"), |ui| {
                for m in catalog.macros.iter().filter(|m| m.id != id) {
                    if ui
                        .button(&m.name)
                        .on_hover_text(tr("Copy actions", "Скопировать действия"))
                        .clicked()
                    {
                        out.push.extend(m.commands.clone());
                        ui.close();
                    }
                }
            });
            ui.add_enabled(false, egui::Button::new(tr("Capture", "Захват")))
                .on_disabled_hover_text(tr("Use Capture Settings", "Откройте настройки захвата"));
            ui.separator();
            if ui.button(tr("Action Palette", "Панель действий")).clicked() {
                out.actions = true;
                ui.close();
            }
        });
        ui.menu_button(
            tr("Add media action", "Добавить действие с мультимедиа"),
            |ui| {
                if self.workspace.media.is_empty() {
                    ui.weak(tr("No media", "Нет медиа"));
                }
                egui::ScrollArea::vertical()
                    .max_height(305.)
                    .show(ui, |ui| {
                        for m in &self.workspace.media {
                            if ui.button(&m.name).clicked() {
                                out.push.push(Command::SetMedia {
                                    media: Some(m.clone()),
                                });
                                ui.close();
                            }
                        }
                    });
            },
        );
        if let Some(item) = catalog.macros.iter().find(|m| m.id == id) {
            // Keep the standard edit commands reachable even for a macro
            // containing all 256 permitted actions.
            let actions = |ui: &mut Ui, out: &mut MenuResult| {
                for (index, cmd) in item.commands.iter().enumerate() {
                    let active = match cmd {
                        Command::SetTimer { timer } | Command::ControlTimer { timer, .. } => {
                            Some(timer)
                        }
                        _ => None,
                    };
                    let label = active
                        .map(|timer| {
                            conn.state
                                .timers
                                .iter()
                                .find(|v| v.id == timer.id)
                                .unwrap_or(timer)
                                .name
                                .clone()
                        })
                        .unwrap_or_else(|| crate::tools::automation::command_title(cmd, ru));
                    let edit = format!("{} {label}", tr("Edit Action:", "Редактировать действие:"));
                    let remove = format!("{} {label}", tr("Remove Action:", "Удалить действие:"));
                    ui.separator();
                    ui.push_id(("command", index), |ui| {
                        if let Some(active) = active {
                            ui.menu_button(&edit, |ui| {
                                menu::desktop_menu_style(ui);
                                ui.set_min_width(240.);
                                for target in &conn.state.timers {
                                    if ui
                                        .selectable_label(active.id == target.id, &target.name)
                                        .clicked()
                                    {
                                        let mut updated = cmd.clone();
                                        // Selecting the current timer opens the stored configuration.
                                        // Changing target copies the new timer's configuration.
                                        if active.id != target.id
                                            && let Command::SetTimer { timer }
                                            | Command::ControlTimer { timer, .. } = &mut updated
                                        {
                                            timer.clone_from(target);
                                            if matches!(cmd, Command::ControlTimer { .. }) {
                                                timer.reset();
                                            } else {
                                                timer.running = active.running;
                                            }
                                        }
                                        out.change_action = Some((
                                            index,
                                            (active.id != target.id).then_some(updated),
                                        ));
                                        ui.close();
                                    }
                                }
                                ui.separator();
                                if ui.button(&remove).clicked() {
                                    out.remove_action = Some(index);
                                    ui.close();
                                }
                                ui.separator();
                                if ui.button(tr("Open Timers…", "Открыть таймеры…")).clicked()
                                {
                                    ui.ctx().data_mut(|d| {
                                        d.insert_temp(egui::Id::new("macro-open-timers"), true)
                                    });
                                    ui.close();
                                }
                            });
                        } else if ui.button(&edit).clicked() {
                            out.change_action = Some((index, None));
                            ui.close();
                        }
                        if ui.button(&remove).clicked() {
                            out.remove_action = Some(index);
                            ui.close();
                        }
                    });
                }
            };
            if item.commands.len() > 4 {
                egui::ScrollArea::vertical()
                    .id_salt(("macro-actions", id))
                    .max_height((ui.ctx().content_rect().height() - 370.).clamp(68., 260.))
                    .show(ui, |ui| actions(ui, &mut out));
            } else {
                actions(ui, &mut out);
            }
        }
        ui.separator();
        if let Some(cmd) = operations(ui, ru, can_paste, false) {
            out.edit = Some(cmd);
        }
        out
    }
}

fn remove_macro(catalog: &mut Catalog, id: &str) {
    catalog.macros.retain(|m| m.id != id);
    catalog.collections.forget(id);
    catalog.schedules.retain(|s| s.macro_id != id);
}

fn apply_edit(bin: &mut Bin, catalog: &mut Catalog, id: &str, edit: Edit, ru: bool) {
    if matches!(edit, Edit::Paste) && bin.macro_copy.is_none() {
        return;
    }
    let Some(item) = catalog
        .macros
        .iter()
        .find(|m| m.id == id)
        .cloned()
        .or_else(|| bin.macro_copy.as_ref().map(|(m, _)| m.clone()))
    else {
        return;
    };
    let mut look = catalog
        .collections
        .attributes
        .get(id)
        .cloned()
        .unwrap_or_default();
    match edit {
        Edit::Name => bin.name = Some(Rename::new(id, &item.name)),
        Edit::Delete | Edit::Cut | Edit::Copy => {
            if !matches!(edit, Edit::Delete) {
                bin.macro_copy = Some((item, look));
            }
            if !matches!(edit, Edit::Copy) {
                if catalog.collections.unlink(id) {
                    remove_macro(catalog, id);
                }
                bin.selected.clear();
                bin.inspect = None;
            }
        }
        Edit::Paste | Edit::Duplicate => {
            let (mut copy, style) = if matches!(edit, Edit::Paste) {
                bin.macro_copy.clone().unwrap()
            } else {
                (item, look)
            };
            look = style;
            // Copies must not inherit an automatic startup action.
            look.startup = false;
            copy.id = new_id();
            if matches!(edit, Edit::Duplicate) {
                copy.name.push_str(if ru { " — копия" } else { " copy" });
            }
            catalog.collections.attributes.insert(copy.id.clone(), look);
            catalog.collections.active_mut().items.push(copy.id.clone());
            bin.selected = copy.id.clone();
            bin.filter.clear();
            catalog.macros.push(copy);
        }
    }
}
impl App {
    pub(super) fn macro_panel(&mut self, ui: &mut Ui, conn: &client::Connection) {
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let mut bin = std::mem::take(&mut self.ui_state.macro_bin);
        let editable = conn.can_edit_automation();
        let mut catalog = match serde_json::from_value::<Catalog>(conn.automation.clone()) {
            Ok(catalog) => catalog,
            Err(_) if !conn.automation_ready => {
                ui.weak(tr(
                    "Waiting for the show…",
                    "Ожидание подключения к показу…",
                ));
                self.ui_state.macro_bin = bin;
                return;
            }
            Err(_) => {
                ui.weak(tr(
                    "Could not load the macro catalog.",
                    "Не удалось загрузить макросы.",
                ));
                bin.close_menus();
                self.ui_state.macro_bin = bin;
                return;
            }
        };
        catalog
            .collections
            .reconcile(catalog.macros.iter().map(|m| m.id.as_str()));
        let before = catalog.collections.clone();
        let mut changed = false;
        let sections = areas(ui, &mut bin, &mut catalog.collections, true, ru);
        for id in sections.orphaned.clone() {
            remove_macro(&mut catalog, &id);
            changed = true;
        }
        if sections.add && editable {
            let m = Macro {
                id: new_id(),
                name: tr("Macro", "Макрос").to_owned(),
                commands: vec![],
            };
            bin.name = Some(Rename::new(&m.id, &m.name));
            bin.selected = m.id.clone();
            bin.filter.clear();
            catalog.collections.active_mut().items.push(m.id.clone());
            catalog.macros.push(m);
            changed = true;
        }
        let filter = bin.filter.to_lowercase();
        let list = catalog
            .collections
            .active()
            .items
            .iter()
            .filter_map(|id| {
                catalog
                    .macros
                    .iter()
                    .position(|m| m.id == *id && m.name.to_lowercase().contains(&filter))
            })
            .collect::<Vec<_>>();
        let mut menu = None;
        let mut trigger = None;
        let mut inspector = None;
        let mut delete_action = None;
        let mut dropped = None;
        let mut focus_row = None;
        for_items(ui, &sections, list.len(), true, 1., |ui, i, r| {
            let m = &catalog.macros[list[i]];
            let id = m.id.clone();
            if bin.inspect.as_ref().is_some_and(|(key, _)| key == &id) || id == bin.selected {
                focus_row = Some(r);
            }
            let response = ui.interact(r, ui.id().with(("macro", &id)), Sense::click_and_drag());
            let renaming = bin.name.as_ref().is_some_and(|n| n.id == id);
            let selected = bin.selected == id;
            let look = catalog
                .collections
                .attributes
                .get(&id)
                .cloned()
                .unwrap_or_default();
            if response.clicked() || response.secondary_clicked() {
                bin.selected = id.clone();
                focus_row = Some(r);
            }
            if !renaming && response.clicked() && conn.can_control_automation() {
                trigger = Some(id.clone());
            }
            if response.dragged() {
                response.dnd_set_drag_payload(views::DropAction::Direct(SlideAction::Macro {
                    id: id.clone(),
                }));
            }
            if let Some(kind) = response.dnd_release_payload::<views::DropAction>() {
                dropped = Some((id.clone(), (*kind).clone()));
            }
            egui::Popup::context_menu(&response)
                .frame(menu::menu_frame_for(true))
                .show(|ui| {
                    menu = Some((
                        id.clone(),
                        self.macro_menu(ui, conn, &catalog, &id, bin.macro_copy.is_some()),
                    ));
                });
            if selected || response.hovered() || response.context_menu_opened() {
                ui.painter().rect_filled(r, 1., Color32::from_gray(88));
            }
            if response.context_menu_opened() {
                ui.painter().rect_stroke(
                    r,
                    1.,
                    Stroke::new(2., Color32::WHITE),
                    egui::StrokeKind::Inside,
                );
            }
            let (icon, title) = if sections.grid {
                (
                    Area::from_center_size(r.center_top() + vec2(0., 35.), Vec2::splat(64.)),
                    Area::from_min_size(r.left_top() + vec2(0., 67.), vec2(r.width(), 21.)),
                )
            } else {
                (
                    Area::from_center_size(r.left_center() + vec2(26., 0.), Vec2::splat(41.)),
                    Area::from_min_size(
                        r.min + vec2(57., 8.),
                        vec2((r.width() - 84.).min(269.), 20.),
                    ),
                )
            };
            macro_icon(ui, icon, &look);
            if !renaming {
                ui.painter()
                    .with_clip_rect(title.intersect(ui.clip_rect()))
                    .text(
                        if sections.grid {
                            title.center()
                        } else {
                            title.left_center()
                        },
                        if sections.grid {
                            Align2::CENTER_CENTER
                        } else {
                            Align2::LEFT_CENTER
                        },
                        &m.name,
                        FontId::proportional(12.),
                        Color32::from_gray(236),
                    );
            }
            if !sections.grid {
                ui.painter().hline(
                    r.x_range(),
                    r.bottom() - 0.5,
                    Stroke::new(1., Color32::from_gray(103)),
                );
                if look.startup {
                    Icon::Lightning.paint(ui, r.right_top() + vec2(-13., 16.), 15., ORANGE);
                }
                for (n, c) in m.commands.iter().enumerate() {
                    let center = r.min + vec2(67. + n as f32 * 23., 41.);
                    if center.x > r.right() - 14. {
                        break;
                    }
                    let b = ui
                        .interact(
                            Area::from_center_size(center, Vec2::splat(21.)),
                            ui.id().with(("macro-action", &id, n)),
                            Sense::click(),
                        )
                        .on_hover_text(crate::tools::automation::command_title(c, ru));
                    if b.hovered() {
                        ui.painter().rect_filled(b.rect, 2., Color32::from_gray(89));
                    }
                    command_icon(c).paint(ui, center, 16., Color32::WHITE);
                    if b.clicked() {
                        inspector = Some((id.clone(), n));
                    }
                    egui::Popup::context_menu(&b)
                        .frame(menu::menu_frame_for(true))
                        .show(|ui| {
                            menu = Some((
                                id.clone(),
                                self.macro_menu(ui, conn, &catalog, &id, bin.macro_copy.is_some()),
                            ));
                        });
                }
            }
            if renaming && let Some(name) = inline(ui, title, &mut bin.name) {
                catalog.macros[list[i]].name = name;
                changed = true;
            }
        });
        if let Some((id, result)) = menu {
            if let Some(cmd) = result.edit {
                apply_edit(&mut bin, &mut catalog, &id, cmd, ru);
                changed = true;
            }
            if let Some((to, moving)) = result.link {
                catalog.collections.link(&id, &to, moving);
            }
            if let Some(look) = result.changes {
                catalog.collections.attributes.insert(id.clone(), look);
            }
            if result.actions {
                self.ui_state.views.actions = true;
            }
            if let Some((n, update)) = result.change_action
                && let Some(cmd) = catalog
                    .macros
                    .iter_mut()
                    .find(|m| m.id == id)
                    .and_then(|m| m.commands.get_mut(n))
            {
                if let Some(next) = update {
                    *cmd = next;
                    changed = true;
                }
                inspector = Some((id.clone(), n));
            }
            if let Some(n) = result.remove_action {
                delete_action = Some((id.clone(), n));
            }
            if !result.push.is_empty()
                && let Some(m) = catalog.macros.iter_mut().find(|m| m.id == id)
            {
                let pos = m.commands.len();
                if matches!(result.push.first(), Some(Command::ControlTimer { .. })) {
                    inspector = Some((id.clone(), pos));
                }
                m.commands.extend(result.push);
                changed = true;
            }
        }
        if let Some((id, n)) = delete_action
            && let Some(m) = catalog.macros.iter_mut().find(|m| m.id == id)
            && n < m.commands.len()
        {
            m.commands.remove(n);
            changed = true;
            bin.inspect = None;
        }
        if let Some((id, kind)) = dropped
            && let Some(m) = catalog.macros.iter_mut().find(|m| m.id == id)
        {
            if let views::DropAction::Direct(a) = kind
                && let Some(c) = self.macro_drop(a)
            {
                m.commands.push(c);
                changed = true;
            } else {
                bin.focus_macro = Some(id);
                self.show_automation = true;
            }
        }
        if let Some((id, pos)) = inspector {
            bin.collections_open = false;
            bin.inspect = Some((id, pos));
        }
        if let Some((id, n)) = bin.inspect.take() {
            let cmd = catalog
                .macros
                .iter_mut()
                .find(|m| m.id == id)
                .and_then(|m| m.commands.get_mut(n));
            match cmd {
                Some(cmd @ (Command::ControlTimer { .. } | Command::SetTimer { .. })) => {
                    let anchor = Area::from_min_size(
                        focus_row
                            .map(|r| r.left_center() - vec2(17., 1.))
                            .unwrap_or(sections.body.left_top() + vec2(-9., 27.)),
                        Vec2::splat(2.),
                    );
                    let popup = egui::Popup::new(
                        ui.id().with(("macro-inspector", &id, n)),
                        ui.ctx().clone(),
                        anchor,
                        ui.layer_id(),
                    )
                    .align(egui::RectAlign::LEFT)
                    .width(280.)
                    .frame(
                        egui::Frame::new()
                            .fill(Color32::from_gray(67))
                            .inner_margin(egui::Margin {
                                left: 15,
                                right: 15,
                                top: 19,
                                bottom: 14,
                            })
                            .shadow(ui.visuals().popup_shadow),
                    );
                    let mut open = true;
                    nested_panel(popup, ui.ctx(), &mut open, |ui| {
                        let at = egui::pos2(ui.min_rect().left() + 265., anchor.center().y);
                        if at.x <= anchor.left() + 1. {
                            ui.painter().with_clip_rect(ui.ctx().content_rect()).add(
                                egui::Shape::convex_polygon(
                                    vec![
                                        at - vec2(0., 12.),
                                        at + vec2(12., 0.),
                                        at + vec2(0., 12.),
                                    ],
                                    Color32::from_gray(67),
                                    Stroke::NONE,
                                ),
                            );
                        }
                        changed |= timer_action(ui, cmd, &conn.state.timers, ru);
                    });
                    if open {
                        bin.inspect = Some((id, n));
                    }
                }
                Some(_) => {
                    bin.focus_macro = Some(id);
                    self.show_automation = true;
                }
                None if conn.catalog_busy => bin.inspect = Some((id, n)),
                None => {}
            }
        }
        if let Some(edit) = bin.command.take() {
            let id = bin.selected.clone();
            apply_edit(&mut bin, &mut catalog, &id, edit, ru);
            changed = true;
        }
        if ui
            .data_mut(|d| d.remove_temp::<bool>(egui::Id::new("macro-open-timers")))
            .unwrap_or_default()
        {
            self.ui_state.show_control = ShowControl::Timers;
        }
        if let Some(id) = trigger
            && !changed
            && safe_id(&id)
        {
            self.client
                .post(&format!("/automation/macros/{id}/trigger"));
        }
        if changed || before != catalog.collections {
            if editable {
                match catalog.validate() {
                    Ok(()) => self.client.put_json(
                        "/automation/edit",
                        serde_json::json!({"before":conn.automation,"after":catalog}),
                    ),
                    Err(e) => self.notify(e.to_string(), true),
                }
            } else if !conn.catalog_busy {
                self.notify(
                    tr(
                        "Connect to the show and stop the timeline before editing.",
                        "Для правки подключитесь к показу и остановите таймлайн.",
                    )
                    .into(),
                    true,
                );
            }
        }
        self.ui_state.macro_bin = bin;
    }
    fn macro_drop(&self, a: SlideAction) -> Option<Command> {
        match a {
            SlideAction::Clear { layer } => Some(Command::Clear { layer }),
            SlideAction::ClearAudio => Some(Command::ClearAudio),
            SlideAction::Group { layers, audio } => Some(Command::ClearGroup { layers, audio }),
            SlideAction::Message { text } => Some(Command::SetMessage { text }),
            SlideAction::Timer { id } => self
                .client
                .snapshot()
                .state
                .timers
                .iter()
                .find(|t| t.id == id)
                .map(|t| t.command(TimerAction::StartConfigured)),
            SlideAction::Overlay { id } => self
                .workspace
                .look_slide(&id, "Props")
                .map(|slide| Self::prop_command(&self.workspace.settings.prop_collections, slide)),
            SlideAction::Media { id } => {
                self.workspace
                    .media
                    .iter()
                    .find(|a| a.id == id)
                    .map(|asset| Command::SetMedia {
                        media: Some(asset.clone()),
                    })
            }
            SlideAction::Look { id } => self
                .workspace
                .settings
                .looks
                .iter()
                .find(|look| look.id == id)
                .cloned()
                .map(|look| Command::ApplyLook { look }),
            _ => None,
        }
    }
}
fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn timer_action(ui: &mut Ui, cmd: &mut Command, timers: &[ShowTimer], ru: bool) -> bool {
    let tr = |e, r| if ru { r } else { e };
    let (mut timer, mut action) = match cmd {
        Command::ControlTimer { timer, action } => (timer.clone(), *action),
        Command::SetTimer { timer } => (
            timer.clone(),
            if timer.running {
                TimerAction::StartConfigured
            } else {
                TimerAction::ResetConfigured
            },
        ),
        _ => return false,
    };
    let old = (timer.clone(), action);
    ui.set_width(250.);
    desktop_timers::style(ui);
    ui.spacing_mut().item_spacing = vec2(5., 9.);
    let mut config = matches!(
        action,
        TimerAction::StartConfigured | TimerAction::PauseConfigured | TimerAction::ResetConfigured
    );
    let mut mode = match action {
        TimerAction::Pause | TimerAction::PauseConfigured => 1,
        TimerAction::Reset | TimerAction::ResetConfigured => 2,
        _ => 0,
    };
    let origin = ui.cursor().min;
    let field = |y| Area::from_min_size(origin + vec2(0., y), vec2(250., 22.));
    let picker = ui.interact(field(0.), ui.id().with("timer"), Sense::click());
    let name = timers
        .iter()
        .find(|t| t.id == timer.id)
        .unwrap_or(&timer)
        .name
        .clone();
    ui.painter().rect_filled(
        picker.rect,
        0.,
        Color32::from_gray(if picker.hovered() { 123 } else { 108 }),
    );
    ui.painter()
        .with_clip_rect(picker.rect.shrink2(vec2(16., 0.)))
        .text(
            picker.rect.left_center() + vec2(16., 0.),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(12.),
            Color32::WHITE,
        );
    let p = picker.rect.right_center() - vec2(11., 0.);
    ui.painter().add(egui::Shape::convex_polygon(
        vec![p - vec2(5., 2.), p + vec2(5., -2.), p + vec2(0., 3.)],
        Color32::LIGHT_GRAY,
        Stroke::NONE,
    ));
    toolbar::popovers::dropdown(&picker, 245.).show(|ui| {
        menu::desktop_menu_style(ui);
        ui.set_width(235.);
        egui::ScrollArea::vertical()
            .max_height(310.)
            .show(ui, |ui| {
                for t in timers {
                    if toolbar::popovers::row(ui, &t.name, "", timer.id == t.id, true).clicked() {
                        if t.id != timer.id {
                            timer = t.clone();
                            timer.reset();
                        }
                        ui.close();
                    }
                }
            });
        ui.separator();
        if toolbar::popovers::row(ui, tr("Open Timers…", "Открыть таймеры…"), "", false, true)
            .clicked()
        {
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::new("macro-open-timers"), true));
            ui.close();
        }
        menu::desktop_menu_divider(ui);
    });
    mode = desktop_timers::combo(
        ui,
        field(32.),
        "macro-action",
        &[
            tr("Start", "Запустить"),
            tr("Stop", "Остановить"),
            tr("Reset", "Сбросить"),
        ],
        mode,
        false,
    );
    let mut toggles = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(field(61.))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    toggles.checkbox(&mut config, tr("Set configuration", "Задать конфигурацию"));
    if config {
        let r = Area::from_min_size(origin + vec2(0., 85.), vec2(250., 90.));
        ui.painter().rect_stroke(
            r,
            0.,
            Stroke::new(1., Color32::from_gray(99)),
            egui::StrokeKind::Inside,
        );
        desktop_timers::configuration(ui, r.shrink2(vec2(5., 0.)), &mut timer, ru, true);
    }
    ui.allocate_space(vec2(250., if config { 175. } else { 81. }));
    action = match (mode, config) {
        (0, true) => TimerAction::StartConfigured,
        (0, false) if old.1 == TimerAction::Restart => TimerAction::Restart,
        (0, false) => TimerAction::Start,
        (1, true) => TimerAction::PauseConfigured,
        (1, false) => TimerAction::Pause,
        (_, true) => TimerAction::ResetConfigured,
        _ => TimerAction::Reset,
    };
    if old != (timer.clone(), action) {
        timer.reset();
        *cmd = timer.command(action);
        true
    } else {
        false
    }
}

pub(super) fn timeout_menu(ui: &mut Ui, current: &mut Option<u32>, ru: bool) {
    for n in [5, 10, 15, 20, 30, 45, 60] {
        let label = if ru {
            format!("Через {n} сек.")
        } else {
            format!("After {n} s")
        };
        if ui.selectable_label(*current == Some(n), label).clicked() {
            *current = Some(n);
            ui.close();
        }
    }
}

fn delete_prop(ws: &mut Workspace, id: &str) {
    let mut removed = HashSet::new();
    for p in ws
        .presentations
        .iter_mut()
        .filter(|p| p.category == "Props")
    {
        let had = p.slides.len();
        p.slides.retain(|s| s.id != id);
        if had != 0 && p.slides.is_empty() {
            removed.insert(p.id.clone());
        }
    }
    ws.presentations.retain(|p| !removed.contains(&p.id));
    for lib in &mut ws.libraries {
        lib.presentation_ids.retain(|s| !removed.contains(s));
    }
    for playlist in &mut ws.playlists {
        playlist.retain_presentations(|s| !removed.contains(s));
    }
    ws.settings.cues.remove(id);
    for actions in ws.settings.cues.values_mut() {
        actions.retain(|a| !matches!(a,SlideAction::Overlay{id:target} if target==id));
    }
}
fn insert_prop(ws: &mut Workspace, slide: Slide) {
    ws.presentations.push(Presentation {
        id: new_id(),
        name: slide.name.clone(),
        category: "Props".into(),
        announcement: false,
        slides: vec![slide],
        arrangements: vec![],
        source_path: None,
        copyright: Default::default(),
        selected_arrangement: None,
    });
}

impl App {
    pub(super) fn control_shortcut(&mut self, ctx: &egui::Context) -> bool {
        let bin = match self.ui_state.show_control {
            ShowControl::Audio => return self.audio_shortcuts(ctx),
            ShowControl::Macros => &mut self.ui_state.macro_bin,
            ShowControl::Props => &mut self.ui_state.props_bin,
            ShowControl::Messages => &mut self.ui_state.message_bin,
            _ => return false,
        };
        if bin.focused
            && bin.name.is_none()
            && bin.collection_name.is_none()
            && let Some(cmd) = shortcuts(ctx)
        {
            bin.command = Some(cmd);
            true
        } else {
            false
        }
    }

    pub(crate) fn prop_command(lib: &ControlCollections, slide: &Slide) -> Command {
        let style = lib.attributes.get(&slide.id);
        Command::ToggleProp {
            slide: slide.clone(),
            single: lib.single,
            seconds: style.and_then(|s| s.clear_seconds),
            fade_ms: style.and_then(|s| s.fade_ms).unwrap_or(lib.fade_ms),
        }
    }

    pub(super) fn props_panel(&mut self, ui: &mut Ui, conn: &client::Connection) {
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let mut bin = std::mem::take(&mut self.ui_state.props_bin);
        if bin.zoom == 0. {
            bin.zoom = 1.;
        }
        let mut collections = self.workspace.settings.prop_collections.clone();
        collections.reconcile(
            self.workspace
                .presentations
                .iter()
                .filter(|p| p.category == "Props")
                .flat_map(|p| &p.slides)
                .map(|s| s.id.as_str()),
        );
        let before = collections.clone();
        let sections = areas(ui, &mut bin, &mut collections, false, ru);
        let mut remove = sections.orphaned.clone();
        let mut add = None;
        let mut to_edit = None;
        let mut rename = None;
        let mut click = None;
        let mut edit = bin.command.take();
        let mut link = None;
        if sections.add {
            let mut slide = Slide::text(tr("Overlay", "Оверлей"), "", "");
            slide.background = [0; 4];
            slide.objects.clear();
            bin.name = Some(Rename::new(&slide.id, &slide.name));
            bin.selected = slide.id.clone();
            collections.active_mut().items.push(slide.id.clone());
            bin.filter.clear();
            add = Some(slide);
        }
        let query = bin.filter.trim().to_lowercase();
        let items = collections
            .active()
            .items
            .iter()
            .filter_map(|id| self.workspace.look_slide(id, "Props"))
            .filter(|s| s.name.to_lowercase().contains(&query))
            .collect::<Vec<_>>();
        if sections.edit {
            to_edit = items
                .iter()
                .find(|s| s.id == bin.selected)
                .or_else(|| items.first())
                .map(|s| s.id.clone());
        }
        for_items(ui, &sections, items.len(), false, bin.zoom, |ui, i, r| {
            let slide = items[i];
            let id = &slide.id;
            let hit = ui.interact(r, ui.id().with(("prop", id)), Sense::click_and_drag());
            let renaming = bin.name.as_ref().is_some_and(|n| &n.id == id);
            let live = conn
                .state
                .overlays
                .get(&Layer::Props)
                .is_some_and(|slides| slides.iter().any(|s| &s.id == id));
            if hit.clicked() || hit.secondary_clicked() {
                bin.selected = id.clone();
            }
            if hit.clicked() && !renaming && conn.connected {
                click = Some(Self::prop_command(
                    &self.workspace.settings.prop_collections,
                    slide,
                ));
            }
            if hit.dragged() {
                hit.dnd_set_drag_payload(views::DropAction::Direct(SlideAction::Overlay {
                    id: id.clone(),
                }));
            }
            egui::Popup::context_menu(&hit)
                .frame(menu::menu_frame_for(true))
                .show(|ui| {
                    menu::desktop_menu_style(ui);
                    ui.set_min_width(198.);
                    if let Some(dest) = links(ui, &collections, id, ru) {
                        link = Some((id.clone(), dest));
                    }
                    if ui.button(tr("Edit…", "Правка…")).clicked() {
                        to_edit = Some(id.clone());
                        ui.close();
                    }
                    let mut attr = collections.attributes.get(id).cloned().unwrap_or_default();
                    let old = attr.clone();
                    ui.menu_button(tr("Transitions…", "Переходы…"), |ui| {
                        let mut fade = attr.fade_ms.unwrap_or(collections.fade_ms);
                        if ui.button(tr("Use default", "Как в коллекции")).clicked() {
                            attr.fade_ms = None;
                            ui.close();
                        }
                        let old = fade;
                        fade_picker(ui, &mut fade, ru);
                        if old != fade {
                            attr.fade_ms = Some(fade);
                        }
                    });
                    ui.menu_button(tr("Auto Clear", "Автоочистка"), |ui| {
                        if ui
                            .selectable_label(attr.clear_seconds.is_none(), tr("Never", "Никогда"))
                            .clicked()
                        {
                            attr.clear_seconds = None;
                            ui.close();
                        }
                        timeout_menu(ui, &mut attr.clear_seconds, ru);
                        ui.separator();
                        ui.menu_button(
                            tr("Custom…", "Пользовательское…"),
                            |ui| {
                                let mut secs = attr.clear_seconds.unwrap_or(5);
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut secs)
                                            .range(1..=86400)
                                            .suffix(tr(" s", " с")),
                                    )
                                    .changed()
                                {
                                    attr.clear_seconds = Some(secs);
                                }
                            },
                        );
                    });
                    if old != attr {
                        collections.attributes.insert(id.clone(), attr);
                    }
                    ui.separator();
                    if let Some(cmd) = operations(ui, ru, bin.prop_copy.is_some(), true) {
                        edit = Some(cmd);
                        bin.selected = id.clone();
                    }
                });
            select(ui, r, &hit, bin.selected == *id, live);
            let (preview, title) = if sections.grid {
                let area = Area::from_min_size(
                    r.min + vec2(3., 3.),
                    vec2(r.width() - 6., r.height() - 22.),
                );
                (area, Area::from_min_max(area.left_bottom(), r.max))
            } else {
                let area = Area::from_min_size(
                    r.min + vec2(15., 6.),
                    vec2((r.height() - 12.) * 16. / 9., r.height() - 12.),
                );
                (
                    area,
                    Area::from_min_max(
                        area.right_center() + vec2(8., -10.),
                        r.right_center() + vec2(-10., 10.),
                    ),
                )
            };
            checkerboard(ui, preview);
            self.renderer
                .paint_slide(ui, preview, slide, &RenderOptions::default());
            ui.painter().rect_stroke(
                preview,
                4.,
                Stroke::new(1., Color32::from_gray(121)),
                egui::StrokeKind::Outside,
            );
            if renaming {
                if let Some(value) = inline(ui, title, &mut bin.name) {
                    rename = Some((id.clone(), value));
                }
            } else {
                ui.painter()
                    .with_clip_rect(title.intersect(ui.clip_rect()))
                    .text(
                        if sections.grid {
                            title.center()
                        } else {
                            title.left_center()
                        },
                        if sections.grid {
                            Align2::CENTER_CENTER
                        } else {
                            Align2::LEFT_CENTER
                        },
                        &slide.name,
                        FontId::proportional(12.),
                        Color32::WHITE,
                    );
            }
        });
        if let Some((id, (dest, moving))) = link {
            collections.link(&id, &dest, moving);
        }
        if let Some(edit) = edit {
            let id = &bin.selected;
            let item = self.workspace.look_slide(id, "Props").cloned();
            let look = collections.attributes.get(id).cloned().unwrap_or_default();
            match edit {
                Edit::Name => {
                    if let Some(s) = item {
                        bin.name = Some(Rename::new(id, &s.name));
                    }
                }
                Edit::Delete | Edit::Cut | Edit::Copy => {
                    if let Some(s) = item {
                        if !matches!(edit, Edit::Delete) {
                            bin.prop_copy = Some((s, look));
                        }
                        if !matches!(edit, Edit::Copy) && collections.unlink(id) {
                            remove.push(id.clone());
                        }
                    }
                }
                Edit::Paste | Edit::Duplicate => {
                    let source = if matches!(edit, Edit::Paste) {
                        bin.prop_copy.clone()
                    } else {
                        item.map(|s| (s, look))
                    };
                    if let Some((mut s, look)) = source {
                        s.id = new_id();
                        for o in &mut s.objects {
                            o.renew_id();
                        }
                        s.name.push_str(tr(" copy", " — копия"));
                        collections.attributes.insert(s.id.clone(), look);
                        collections.active_mut().items.push(s.id.clone());
                        bin.selected = s.id.clone();
                        bin.filter.clear();
                        add = Some(s);
                    }
                }
            }
        }
        if let Some(id) = to_edit
            && let Some((doc, slide)) = self
                .workspace
                .presentations
                .iter()
                .enumerate()
                .find_map(|(j, p)| p.slides.iter().position(|s| s.id == id).map(|i| (j, i)))
        {
            self.remember_main_document();
            self.select_document(doc);
            self.selected_slide = slide;
            self.mode = Mode::Edit;
        }
        if let Some(command) = click {
            self.client.command(command);
        }
        if add.is_some() || !remove.is_empty() || rename.is_some() || before != collections {
            self.checkpoint();
            if let Some(slide) = add {
                insert_prop(&mut self.workspace, slide);
            }
            let selected = self.selected().map(|p| p.id.clone());
            for id in remove {
                collections.forget(&id);
                delete_prop(&mut self.workspace, &id);
            }
            if let Some(id) = selected {
                self.selected_presentation = self
                    .workspace
                    .presentations
                    .iter()
                    .position(|p| p.id == id)
                    .unwrap_or_default();
                self.selected_slide = self.selected_slide.min(
                    self.selected()
                        .map(|p| p.slides.len().saturating_sub(1))
                        .unwrap_or_default(),
                );
            }
            if let Some((id, name)) = rename
                && let Some(p) = self
                    .workspace
                    .presentations
                    .iter_mut()
                    .find(|d| d.category == "Props" && d.slides.iter().any(|s| s.id == id))
            {
                if p.slides.len() == 1 {
                    p.name = name.clone();
                }
                if let Some(slide) = p.slides.iter_mut().find(|s| s.id == id) {
                    slide.name = name;
                }
            }
            self.workspace.settings.prop_collections = collections;
        }
        self.ui_state.props_bin = bin;
    }
}
