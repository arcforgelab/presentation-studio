//! Local Media and Audio bins. Source artwork belongs to imported media; the
//! ProContent browser never treats a screenshot or an offline album as a service.
use super::{BLUE, MediaFilter, icons::Icon, paint_thumbnail};
use crate::*;
use egui::{Align, Align2, Color32, FontId, RichText, Sense, Stroke, Ui, Vec2};
use std::path::{Path, PathBuf};

const SOURCE: Color32 = Color32::from_rgb(69, 69, 69);
const CANVAS: Color32 = Color32::from_rgb(30, 30, 30);
const TOOLBAR: Color32 = Color32::from_rgb(18, 18, 18);
const MUTED: Color32 = Color32::from_rgb(158, 158, 158);
const PURPLE: Color32 = Color32::from_rgb(152, 101, 244);

#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MediaSource {
    #[default]
    ProContent,
    All,
    Collection,
    VideoInputs,
}
#[derive(Clone)]
struct MediaDrag {
    asset: String,
}
#[derive(Clone, Copy)]
enum ImportAction {
    None,
    Media,
    Audio,
}
#[derive(Clone, PartialEq, Eq)]
struct MediaLocation {
    source: MediaSource,
    collection: Option<String>,
    category: String,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct MediaUiState {
    pub source: MediaSource,
    pub selected_collection: Option<String>,
    pub audio_collection: Option<String>,
    pub selected_asset: Option<String>,
    pub zoom: f32,
    pub audio_zoom: f32,
    pub media_list: bool,
    pub audio_shuffle: bool,
    pub audio_search: String,
    pub catalog_category: String,
    expanded_collections: std::collections::HashSet<String>,
    catalog_search: String,
    audio_initialized: bool,
    sources_collapsed: bool,
    catalog_collapsed: bool,
    #[serde(skip)]
    navigation_current: Option<MediaLocation>,
    #[serde(skip)]
    navigation_back: Vec<MediaLocation>,
    #[serde(skip)]
    navigation_forward: Vec<MediaLocation>,
    #[serde(skip)]
    media_region: Option<egui::Rect>,
    #[serde(skip)]
    audio_region: Option<egui::Rect>,
    #[serde(skip)]
    collection_regions: Vec<(egui::Rect, String, bool)>,
    #[serde(skip)]
    collection_dialog: Option<CollectionDialog>,
}
struct CollectionDialog {
    id: Option<String>,
    name: String,
    parent: Option<String>,
    kind: MediaCollectionKind,
}
impl Default for MediaUiState {
    fn default() -> Self {
        Self {
            source: MediaSource::ProContent,
            selected_collection: None,
            audio_collection: None,
            selected_asset: None,
            zoom: 225.,
            audio_zoom: 1.,
            media_list: false,
            audio_shuffle: false,
            audio_search: String::new(),
            catalog_category: "New".into(),
            expanded_collections: std::collections::HashSet::new(),
            catalog_search: String::new(),
            audio_initialized: false,
            sources_collapsed: false,
            catalog_collapsed: false,
            navigation_current: None,
            navigation_back: vec![],
            navigation_forward: vec![],
            media_region: None,
            audio_region: None,
            collection_regions: vec![],
            collection_dialog: None,
        }
    }
}
impl MediaUiState {
    fn location(&self) -> MediaLocation {
        MediaLocation {
            source: self.source,
            collection: self.selected_collection.clone(),
            category: self.catalog_category.clone(),
        }
    }
    fn record_navigation(&mut self) {
        let current = self.location();
        if self.navigation_current.as_ref() == Some(&current) {
            return;
        }
        if let Some(previous) = self.navigation_current.replace(current) {
            self.navigation_back.push(previous);
            if self.navigation_back.len() > 64 {
                self.navigation_back.remove(0);
            }
            self.navigation_forward.clear();
        }
    }
    fn history_step(&mut self, forward: bool) {
        self.record_navigation();
        let target = if forward {
            self.navigation_forward.pop()
        } else {
            self.navigation_back.pop()
        };
        let Some(target) = target else { return };
        let current = self.location();
        if forward {
            self.navigation_back.push(current);
        } else {
            self.navigation_forward.push(current);
        }
        self.source = target.source;
        self.selected_collection = target.collection.clone();
        self.catalog_category = target.category.clone();
        self.navigation_current = Some(target);
    }
    fn prune_navigation(&mut self, collections: &[MediaCollection]) {
        let valid = |location: &MediaLocation| {
            location.source != MediaSource::Collection
                || location.collection.as_ref().is_some_and(|id| {
                    collections
                        .iter()
                        .any(|c| &c.id == id && c.kind == MediaCollectionKind::Media)
                })
        };
        self.navigation_back.retain(valid);
        self.navigation_forward.retain(valid);
        if self.navigation_current.as_ref().is_some_and(|c| !valid(c)) {
            self.navigation_current = None;
        }
    }
}
fn search_style(ui: &mut Ui) {
    ui.visuals_mut().extreme_bg_color = SOURCE;
    let widgets = &mut ui.visuals_mut().widgets;
    for widget in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
    ] {
        widget.bg_fill = SOURCE;
        widget.bg_stroke = Stroke::new(1., Color32::from_gray(115));
        widget.corner_radius = egui::CornerRadius::same(3);
    }
}
fn search_field(ui: &mut Ui, text: &mut String, width: f32, hint: &str) -> egui::Response {
    ui.scope(|ui| {
        search_style(ui);
        ui.add_sized(
            [width.max(10.), 20.],
            egui::TextEdit::singleline(text)
                .hint_text(hint)
                .font(egui::TextStyle::Small),
        )
    })
    .inner
}
fn navigation_button(ui: &mut Ui, mode: u8, enabled: bool, tooltip: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::splat(22.),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let color = Color32::from_gray(if enabled { 205 } else { 105 });
    let stroke = Stroke::new(1.5, color);
    let center = rect.center();
    if enabled && response.hovered() {
        ui.painter()
            .rect_filled(rect.shrink(1.), 2., Color32::from_white_alpha(16));
    }
    if mode == 0 {
        let pane = egui::Rect::from_center_size(center, Vec2::new(16., 12.));
        ui.painter()
            .rect_stroke(pane, 1., stroke, egui::StrokeKind::Inside);
        ui.painter().line_segment(
            [
                pane.left_top() + Vec2::new(5., 0.),
                pane.left_bottom() + Vec2::new(5., 0.),
            ],
            stroke,
        );
    } else {
        let direction = if mode == 1 { -1. } else { 1. };
        ui.painter().line_segment(
            [
                center + Vec2::new(-direction * 2., -5.),
                center + Vec2::new(direction * 3., 0.),
            ],
            stroke,
        );
        ui.painter().line_segment(
            [
                center + Vec2::new(direction * 3., 0.),
                center + Vec2::new(-direction * 2., 5.),
            ],
            stroke,
        );
    }
    response.on_hover_text(tooltip)
}
fn row(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    selected: bool,
    color: Color32,
    depth: usize,
) -> egui::Response {
    row_sized(ui, icon, name, selected, color, depth, 22.)
}
fn row_sized(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    selected: bool,
    color: Color32,
    depth: usize,
    height: f32,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, height), Sense::click_and_drag());
    if selected || response.hovered() {
        ui.painter().rect_filled(
            rect.shrink2(Vec2::new(1., 0.5)),
            2.,
            if selected {
                Color32::from_rgb(89, 89, 89)
            } else {
                Color32::from_white_alpha(12)
            },
        );
        if selected {
            ui.painter().rect_stroke(
                rect.shrink2(Vec2::new(1., 0.5)),
                2.,
                Stroke::new(1., Color32::from_rgb(128, 128, 128)),
                egui::StrokeKind::Inside,
            );
        }
    }
    let indent = depth as f32 * 13.;
    icon.paint(
        ui,
        rect.left_center() + Vec2::new(17. + indent, 0.),
        16. * (height / 22.).sqrt(),
        color,
    );
    let text = ui.painter().layout(
        name.to_owned(),
        FontId::proportional(12. * (height / 22.).sqrt()),
        Color32::from_gray(230),
        (width - 39. - indent).max(8.),
    );
    ui.painter()
        .with_clip_rect(rect.shrink2(Vec2::new(4., 0.)))
        .galley(
            rect.left_center() + Vec2::new(32. + indent, -text.size().y / 2.),
            text,
            Color32::WHITE,
        );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, name)
    });
    response
}
fn header(ui: &mut Ui, label: &str) {
    ui.add(egui::Label::new(
        RichText::new(label).size(10.).strong().color(MUTED),
    ));
}
fn collection_order<'a>(
    all: &'a [MediaCollection],
    kind: MediaCollectionKind,
    parent: Option<&str>,
    depth: usize,
    expanded: &std::collections::HashSet<String>,
    out: &mut Vec<(&'a MediaCollection, usize)>,
) {
    if depth > 32 {
        return;
    }
    for collection in all
        .iter()
        .filter(|c| c.kind == kind && c.parent_id.as_deref() == parent)
    {
        out.push((collection, depth));
        if expanded.contains(&collection.id) {
            collection_order(all, kind, Some(&collection.id), depth + 1, expanded, out);
        }
    }
}
fn local_ids(workspace: &Workspace, selected: Option<&str>, audio: bool) -> Vec<String> {
    selected
        .and_then(|id| workspace.media_collections.iter().find(|c| c.id == id))
        .map(|c| c.asset_ids.clone())
        .unwrap_or_else(|| {
            workspace
                .media
                .iter()
                .filter(|a| !audio || a.kind == MediaKind::Audio)
                .map(|a| a.id.clone())
                .collect()
        })
}
fn move_id(ids: &mut [String], id: &str, delta: isize) -> bool {
    let Some(index) = ids.iter().position(|i| i == id) else {
        return false;
    };
    let other = index as isize + delta;
    if other < 0 || other >= ids.len() as isize {
        return false;
    }
    ids.swap(index, other as usize);
    true
}
fn insert_before(ids: &mut Vec<String>, id: &str, before: Option<&str>) -> bool {
    let old = ids.clone();
    ids.retain(|i| i != id);
    let index = before
        .and_then(|before| ids.iter().position(|i| i == before))
        .unwrap_or(ids.len());
    ids.insert(index, id.into());
    *ids != old
}
fn catalog_matches(name: &str, parent: &str, query: &str, category: &str) -> bool {
    let text = format!("{parent} {name}").to_lowercase();
    query.split_whitespace().all(|word| text.contains(word))
        && (category == "New"
            || category
                .split_whitespace()
                .all(|word| text.contains(&word.to_lowercase())))
}
fn catalog_sections(
    all: &[MediaCollection],
    query: &str,
    category: &str,
) -> Vec<(String, Vec<MediaCollection>)> {
    fn visit(
        node: &MediaCollection,
        all: &[MediaCollection],
        query: &str,
        category: &str,
        depth: usize,
        out: &mut Vec<(String, Vec<MediaCollection>)>,
        loose: &mut Vec<MediaCollection>,
    ) {
        if depth > 64 {
            return;
        }
        let children: Vec<_> = all
            .iter()
            .filter(|c| {
                c.kind == MediaCollectionKind::Media && c.parent_id.as_deref() == Some(&node.id)
            })
            .collect();
        if children.iter().any(|child| {
            all.iter()
                .any(|c| c.parent_id.as_deref() == Some(&child.id))
        }) {
            for child in children {
                visit(child, all, query, category, depth + 1, out, loose);
            }
        } else if !children.is_empty() {
            let visible: Vec<_> = children
                .into_iter()
                .filter(|c| catalog_matches(&c.name, &node.name, query, category))
                .cloned()
                .collect();
            if !visible.is_empty() {
                out.push((node.name.clone(), visible));
            }
        } else if !node.asset_ids.is_empty() && catalog_matches(&node.name, "", query, category) {
            loose.push(node.clone());
        }
    }
    let mut sections = vec![];
    let mut loose = vec![];
    for root in all
        .iter()
        .filter(|c| c.kind == MediaCollectionKind::Media && c.parent_id.is_none())
    {
        visit(root, all, query, category, 0, &mut sections, &mut loose);
    }
    if !loose.is_empty() {
        sections.push(("Local collections".into(), loose));
    }
    sections
}
fn shuffle_ids(ids: &mut [String], mut seed: u64) {
    if ids.len() < 2 {
        return;
    }
    let before = ids.to_vec();
    for index in (1..ids.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        ids.swap(index, seed as usize % (index + 1));
    }
    if ids == before {
        ids.rotate_left(1);
    }
}
impl App {
    pub(crate) fn bottom(&mut self, root: &mut Ui) {
        if !self.ui_state.media_visible {
            return;
        }
        let mut state = std::mem::take(&mut self.media_ui);
        state.collection_regions.retain(|(_, _, audio)| *audio);
        if state
            .selected_collection
            .as_ref()
            .is_some_and(|id| !self.workspace.media_collections.iter().any(|c| &c.id == id))
        {
            state.selected_collection = None;
            if state.source == MediaSource::Collection {
                state.source = MediaSource::All;
            }
        }
        state.prune_navigation(&self.workspace.media_collections);
        state.record_navigation();
        let response = egui::Panel::bottom("media_bin")
            .resizable(true)
            .default_size(self.ui_state.media_height)
            .min_size(180.)
            .max_size((root.available_height() * 0.60).max(180.))
            .frame(egui::Frame::new().fill(CANVAS).inner_margin(0))
            .show(root, |ui| {
                let area = ui.max_rect();
                state.media_region = Some(area);
                let source_width = if state.sources_collapsed {
                    0.
                } else {
                    self.ui_state
                        .library_width
                        .clamp(150., 340.)
                        .min(ui.available_width() * 0.43)
                };
                let source_rect =
                    egui::Rect::from_min_size(area.min, Vec2::new(source_width, area.height()));
                let content_rect = egui::Rect::from_min_max(
                    egui::pos2(source_rect.right() + 1., area.top()),
                    area.max,
                );
                ui.painter().rect_filled(source_rect, 0., SOURCE);
                ui.painter().line_segment(
                    [source_rect.right_top(), source_rect.right_bottom()],
                    Stroke::new(1., Color32::BLACK),
                );
                // Child content may contain thousands of albums. Its virtual
                // minimum must not resize the operator's splitter/panel.
                if !state.sources_collapsed {
                    let mut source_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(source_rect)
                            .layout(egui::Layout::top_down(Align::Min)),
                    );
                    source_ui.set_clip_rect(source_rect.intersect(ui.clip_rect()));
                    self.media_sources(&mut source_ui, &mut state);
                }
                state.record_navigation();
                let mut content_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(content_rect)
                        .layout(egui::Layout::top_down(Align::Min)),
                );
                content_ui.set_clip_rect(content_rect.intersect(ui.clip_rect()));
                self.media_content(&mut content_ui, &mut state);
                state.record_navigation();
                ui.allocate_rect(area, Sense::hover());
                ui.painter().line_segment(
                    [area.left_top(), area.right_top()],
                    Stroke::new(1., Color32::BLACK),
                );
            });
        self.ui_state.media_height = response.response.rect.height();
        self.collection_dialog(root.ctx(), &mut state);
        self.media_ui = state;
    }
    fn media_sources(&mut self, ui: &mut Ui, state: &mut MediaUiState) {
        ui.spacing_mut().item_spacing = Vec2::new(0., 0.);
        egui::ScrollArea::vertical()
            .id_salt("media_sources")
            .max_height(ui.available_height())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(3.);
                ui.horizontal(|ui| {
                    ui.add_space(6.);
                    header(ui, self.tr("MEDIA", "МЕДИА"));
                });
                let response = row(
                    ui,
                    Icon::ProContent,
                    "ProContent",
                    false,
                    PURPLE,
                    0,
                );
                Icon::Globe.paint(ui,response.rect.right_center()-Vec2::new(25.,0.),13.,MUTED);
                (if state.catalog_collapsed { Icon::ChevronRight } else { Icon::ChevronDown })
                    .paint(ui,response.rect.right_center()-Vec2::new(9.,0.),12.,MUTED);
                response.clone().on_hover_text(self.tr("ProContent is not connected. Browse collections already available on this computer.","ProContent не подключён. Доступны коллекции, сохранённые на этом компьютере."));
                if response.clicked() {
                    if response.interact_pointer_pos().is_some_and(|p| p.x > response.rect.right()-18.) {
                        state.catalog_collapsed = !state.catalog_collapsed;
                    } else {
                        state.source = MediaSource::ProContent;
                        state.selected_collection = None;
                    }
                }
                if !state.catalog_collapsed {
                ui.horizontal(|ui| {
                    search_style(ui);
                    ui.add_space(23.);
                    ui.add_sized(
                        [ui.available_width() - 12., 21.],
                        egui::TextEdit::singleline(&mut state.catalog_search)
                            .hint_text(self.tr("Search content", "Поиск контента"))
                            .font(egui::TextStyle::Small),
                    );
                });
                for (category, icon, en, ru) in [
                    ("New", Icon::Sparkle, "New", "Новое"),
                    ("Motion Graphics", Icon::Lightning, "Motion Graphics", "Анимация"),
                    ("Cinematic", Icon::Star, "Cinematic", "Кино"),
                    ("Free", Icon::Heart, "Free", "Бесплатное"),
                    ("The Chosen", Icon::Bible, "The Chosen", "The Chosen"),
                ] {
                    if row(
                        ui,
                        icon,
                        self.tr(en, ru),
                        state.source == MediaSource::ProContent
                            && state.catalog_category == category,
                        MUTED,
                        1,
                    )
                    .clicked()
                    {
                        state.source = MediaSource::ProContent;
                        state.catalog_category = category.into();
                        state.selected_collection = None;
                    }
                }
                }
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 27.).max(60.);
                    ui.add_sized(
                        [width, 23.],
                        egui::Label::new(
                            RichText::new(self.tr("Playlists", "Плейлисты"))
                                .strong()
                                .size(12.),
                        )
                        .truncate(),
                    );
                    if Icon::Plus
                        .button(ui, self.tr("New media playlist", "Новый медиаплейлист"))
                        .clicked()
                    {
                        state.collection_dialog = Some(CollectionDialog {
                            id: None,
                            name: self.tr("Playlist", "Плейлист").into(),
                            parent: None,
                            kind: MediaCollectionKind::Media,
                        });
                    }
                });
                if self.workspace.media_collections.iter().all(|c|c.kind!=MediaCollectionKind::Media)&&row(
                    ui,
                    Icon::Media,
                    self.tr("All Media", "Все медиа"),
                    state.source == MediaSource::All,
                    MUTED,
                    1,
                )
                .clicked()
                {
                    state.source = MediaSource::All;
                    state.selected_collection = None;
                }
                let mut collections = vec![];
                collection_order(
                    &self.workspace.media_collections,
                    MediaCollectionKind::Media,
                    None,
                    0,
                    &state.expanded_collections,
                    &mut collections,
                );
                let collections: Vec<_> = collections
                    .into_iter()
                    .map(|(c, d)| (c.clone(), d))
                    .collect();
                for (collection, depth) in collections {
                    let has_children=self.workspace.media_collections.iter().any(|c|c.parent_id.as_deref()==Some(&collection.id));
                    let response = row(
                        ui,
                        if has_children{Icon::Folder}else{Icon::Playlist},
                        &collection.name,
                        state.source == MediaSource::Collection
                            && state.selected_collection.as_deref() == Some(&collection.id),
                        MUTED,
                        depth + 1,
                    );
                    if has_children{(if state.expanded_collections.contains(&collection.id){Icon::ChevronDown}else{Icon::ChevronRight}).paint(ui,response.rect.left_center()+Vec2::new(7.+depth as f32*13.,0.),11.,MUTED);}
                    state.collection_regions.push((response.rect,collection.id.clone(),false));
                    if response.clicked(){if has_children&&response.interact_pointer_pos().is_some_and(|p|p.x<response.rect.left()+18.+depth as f32*13.){if !state.expanded_collections.remove(&collection.id){state.expanded_collections.insert(collection.id.clone());}}else{state.source=MediaSource::Collection;state.selected_collection=Some(collection.id.clone());}}
                    self.collection_context(&response, &collection, state);
                    self.asset_drop(&response, &collection.id, None);
                }
                if row(
                    ui,
                    Icon::Video,
                    self.tr("Video Inputs", "Видеовходы"),
                    state.source == MediaSource::VideoInputs,
                    MUTED,
                    1,
                )
                .clicked()
                {
                    state.source = MediaSource::VideoInputs;
                    state.selected_collection = None;
                }
            });
    }
    fn media_content(&mut self, ui: &mut Ui, state: &mut MediaUiState) {
        ui.spacing_mut().item_spacing = Vec2::new(0., 0.);
        let rect = ui.max_rect();
        let breadcrumb = egui::Rect::from_min_size(rect.min, Vec2::new(rect.width(), 27.));
        let footer_height = if state.source == MediaSource::ProContent {
            0.
        } else {
            25.
        };
        let footer = egui::Rect::from_min_max(
            egui::pos2(rect.left(), rect.bottom() - footer_height),
            rect.max,
        );
        let body = egui::Rect::from_min_max(
            egui::pos2(rect.left(), breadcrumb.bottom()),
            egui::pos2(rect.right(), footer.top()),
        );
        ui.painter().rect_filled(breadcrumb, 0., TOOLBAR);
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(breadcrumb.shrink2(Vec2::new(7., 1.)))
                .layout(egui::Layout::left_to_right(Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 5.;
                let sources_response = navigation_button(
                    ui,
                    0,
                    true,
                    self.tr(
                        "Show or hide media sources",
                        "Показать или скрыть источники медиа",
                    ),
                );
                if sources_response.clicked() {
                    state.sources_collapsed = !state.sources_collapsed;
                }
                sources_response.context_menu(|ui| {
                    if ui.button(self.tr("All Media", "Все медиа")).clicked() {
                        state.source = MediaSource::All;
                        state.selected_collection = None;
                        ui.close();
                    }
                });
                if navigation_button(
                    ui,
                    1,
                    !state.navigation_back.is_empty(),
                    self.tr("Back", "Назад"),
                )
                .clicked()
                {
                    state.history_step(false);
                }
                if navigation_button(
                    ui,
                    2,
                    !state.navigation_forward.is_empty(),
                    self.tr("Forward", "Вперёд"),
                )
                .clicked()
                {
                    state.history_step(true);
                }
                ui.add_space(3.);
                match state.source {
                    MediaSource::ProContent => {
                        ui.label("ProContent");
                        ui.label(Icon::ChevronRight.text(13.).color(MUTED));
                        let category_icon = match state.catalog_category.as_str() {
                            "Motion Graphics" => Icon::Lightning,
                            "Cinematic" => Icon::Star,
                            "Free" => Icon::Heart,
                            "The Chosen" => Icon::Bible,
                            _ => Icon::Sparkle,
                        };
                        ui.label(category_icon.text(15.).color(MUTED));
                        ui.label(self.catalog_label(&state.catalog_category));
                    }
                    MediaSource::Collection => {
                        ui.label(self.tr("Playlists", "Плейлисты"));
                        ui.label(Icon::ChevronRight.text(13.).color(MUTED));
                        ui.add(
                            egui::Label::new(
                                state
                                    .selected_collection
                                    .as_ref()
                                    .and_then(|id| {
                                        self.workspace
                                            .media_collections
                                            .iter()
                                            .find(|c| &c.id == id)
                                    })
                                    .map(|c| c.name.as_str())
                                    .unwrap_or_default(),
                            )
                            .truncate(),
                        );
                    }
                    MediaSource::All => {
                        ui.label(self.tr("All Media", "Все медиа"));
                    }
                    MediaSource::VideoInputs => {
                        ui.label(self.tr("Video Inputs", "Видеовходы"));
                    }
                }
            },
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(body).layout(egui::Layout::top_down(Align::Min)),|ui|{
            if state.source==MediaSource::ProContent {self.catalog_content(ui,state);}
            else if state.source==MediaSource::VideoInputs {self.bin_empty(ui,Icon::Video,self.tr("No video inputs configured","Видеовходы не настроены"),self.tr("System capture and hardware inputs require an available device adapter.","Для захвата нужен доступный адаптер устройства."),ImportAction::None,state);}
            else {
                let ids=local_ids(&self.workspace,state.selected_collection.as_deref(),false);let query=self.media_search.to_lowercase();let filter=self.ui_state.media_filter;
                let assets:Vec<_>=ids.iter().filter_map(|id|self.workspace.media.iter().find(|a|&a.id==id)).filter(|a|filter.accepts(&a.kind)&&a.name.to_lowercase().contains(&query)).cloned().collect();
                self.media_assets(ui,state,&assets,false);
            }
        });
        if state.source == MediaSource::ProContent {
            return;
        }
        ui.painter()
            .rect_filled(footer, 0., Color32::from_rgb(44, 44, 44));
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(footer.shrink2(Vec2::new(5., 1.)))
                .layout(egui::Layout::left_to_right(Align::Center)),
            |ui| {
                if Icon::Plus
                    .button(ui, self.tr("Import media", "Импорт медиа"))
                    .clicked()
                {
                    self.import_bin_dialog(state, false);
                }
                let mut seconds = self.client.snapshot().state.transition_ms as f32 / 1000.;
                let transition = ui.add(
                    egui::DragValue::new(&mut seconds)
                        .range(0.0..=60.0)
                        .speed(0.05)
                        .fixed_decimals(1)
                        .suffix("s"),
                );
                if transition.changed() {
                    self.client.command(Command::SetTransition {
                        milliseconds: (seconds * 1000.).round() as u32,
                    });
                }
                transition.on_hover_text(self.tr("Global transition", "Общий переход"));
                let hint = self.tr("Filter", "Фильтр");
                search_field(
                    ui,
                    &mut self.media_search,
                    ui.available_width().min(170.) - 1.,
                    hint,
                );
                egui::ComboBox::from_id_salt("media_kind_filter")
                    .width(70.)
                    .selected_text(match self.ui_state.media_filter {
                        MediaFilter::All => self.tr("All", "Все"),
                        MediaFilter::Images => self.tr("Images", "Фото"),
                        MediaFilter::Videos => self.tr("Videos", "Видео"),
                        MediaFilter::Audio => self.tr("Audio", "Аудио"),
                    })
                    .show_ui(ui, |ui| {
                        for (value, en, ru) in [
                            (MediaFilter::All, "All", "Все"),
                            (MediaFilter::Images, "Images", "Фото"),
                            (MediaFilter::Videos, "Videos", "Видео"),
                            (MediaFilter::Audio, "Audio", "Аудио"),
                        ] {
                            let label = self.tr(en, ru);
                            ui.selectable_value(&mut self.ui_state.media_filter, value, label);
                        }
                    });
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    ui.add_sized(
                        [70., 18.],
                        egui::Slider::new(&mut state.zoom, 100.0..=300.0).show_value(false),
                    )
                    .on_hover_text(self.tr("Cue size", "Размер миниатюр"));
                    if Icon::Table
                        .button(ui, self.tr("List view", "Список"))
                        .clicked()
                    {
                        state.media_list = true;
                    }
                    if Icon::Grid
                        .button(ui, self.tr("Grid view", "Сетка"))
                        .clicked()
                    {
                        state.media_list = false;
                    }
                });
            },
        );
    }
    fn catalog_label<'a>(&self, key: &'a str) -> &'a str {
        match key {
            "New" => self.tr("New", "Новое"),
            "Motion Graphics" => self.tr("Motion Graphics", "Анимация"),
            "Cinematic" => self.tr("Cinematic", "Кино"),
            "Free" => self.tr("Free", "Бесплатное"),
            _ => key,
        }
    }
    fn catalog_content(&mut self, ui: &mut Ui, state: &mut MediaUiState) {
        let query = state.catalog_search.to_lowercase();
        let sections = catalog_sections(
            &self.workspace.media_collections,
            &query,
            &state.catalog_category,
        );
        egui::ScrollArea::vertical()
            .id_salt("offline_catalog")
            .max_height(ui.available_height())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if sections.is_empty() {
                    self.bin_empty(
                        ui,
                        Icon::Theme,
                        self.tr(
                            "No local collection matches",
                            "Подходящих локальных коллекций нет",
                        ),
                        self.tr("ProContent is not connected", "ProContent не подключён"),
                        ImportAction::None,
                        state,
                    );
                    return;
                }
                for (name, collections) in sections {
                    ui.add_space(6.);
                    ui.horizontal(|ui| {
                        ui.add_space(12.);
                        ui.label(RichText::new(name).size(16.));
                    });
                    self.album_cards(ui, state, &collections);
                }
            });
    }
    fn album_cards(
        &mut self,
        ui: &mut Ui,
        state: &mut MediaUiState,
        collections: &[MediaCollection],
    ) {
        ui.add_space(6.);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(18., 12.);
            ui.add_space(40.);
            let width = state.zoom.min((ui.available_width() - 16.).max(90.));
            for collection in collections {
                ui.allocate_ui_with_layout(
                    Vec2::new(width, width * 0.5625 + 20.),
                    egui::Layout::top_down(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 3.;
                        let (rect, response) = ui
                            .allocate_exact_size(Vec2::new(width, width * 0.5625), Sense::click());
                        ui.painter()
                            .rect_filled(rect, 8., Color32::from_rgb(38, 38, 38));
                        let cover = collection
                            .asset_ids
                            .iter()
                            .filter_map(|id| self.workspace.media.iter().find(|a| &a.id == id))
                            .find(|a| a.kind == MediaKind::Image)
                            .cloned();
                        if let Some(cover) = cover {
                            self.paint_media_image(ui, rect, &cover);
                        } else {
                            Icon::Playlist.paint(ui, rect.center(), 36., MUTED);
                        }
                        if response.clicked() {
                            state.source = MediaSource::Collection;
                            state.selected_collection = Some(collection.id.clone());
                        }
                        state.collection_regions.push((
                            response.rect,
                            collection.id.clone(),
                            false,
                        ));
                        self.collection_context(&response, collection, state);
                        self.asset_drop(&response, &collection.id, None);
                        ui.add_sized(
                            [width, 16.],
                            egui::Label::new(
                                RichText::new(&collection.name).size(11.).color(MUTED),
                            )
                            .truncate(),
                        );
                    },
                );
            }
        });
    }
    fn paint_media_image(&mut self, ui: &mut Ui, rect: egui::Rect, asset: &MediaAsset) {
        if !ui.is_rect_visible(rect) {
            return;
        }
        let mut slide = Slide::text("", "", "");
        slide.objects = vec![SlideObject {
            id: asset.id.clone(),
            name: asset.name.clone(),
            rect: presenter_core::Rect {
                x: 0.,
                y: 0.,
                width: 1920.,
                height: 1080.,
            },
            rotation: 0.,
            visible: true,
            fill: None,
            content: ObjectContent::Image {
                path: asset.path.clone(),
                opacity: 1.,
            },
        }];
        paint_thumbnail(
            &mut self.renderer,
            ui,
            rect,
            &slide,
            &RenderOptions::default(),
        );
    }
    fn media_assets(
        &mut self,
        ui: &mut Ui,
        state: &mut MediaUiState,
        assets: &[MediaAsset],
        audio: bool,
    ) {
        if assets.is_empty() {
            self.bin_empty(
                ui,
                if audio { Icon::Audio } else { Icon::Import },
                self.tr(
                    if audio {
                        "Import Audio"
                    } else {
                        "Import Media"
                    },
                    if audio {
                        "Импорт аудио"
                    } else {
                        "Импорт медиа"
                    },
                ),
                self.tr("Drop files here", "Перетащите файлы сюда"),
                if audio {
                    ImportAction::Audio
                } else {
                    ImportAction::Media
                },
                state,
            );
            return;
        }
        let live = self.client.snapshot().state.media.map(|a| a.id);
        egui::ScrollArea::vertical()
            .id_salt(if audio { "audio_cues" } else { "media_cues" })
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if state.media_list || audio {
                    for asset in assets {
                        let response = row_sized(
                            ui,
                            if asset.kind == MediaKind::Audio {
                                Icon::Audio
                            } else if asset.kind == MediaKind::Video {
                                Icon::Video
                            } else {
                                Icon::Media
                            },
                            &asset.name,
                            state.selected_asset.as_deref() == Some(&asset.id),
                            if live.as_deref() == Some(&asset.id) {
                                BLUE
                            } else {
                                MUTED
                            },
                            0,
                            if audio { 22. * state.audio_zoom } else { 22. },
                        );
                        self.asset_response(ui, &response, asset, state, audio);
                    }
                } else {
                    ui.add_space(10.);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(12., 10.);
                        ui.add_space(12.);
                        let width = state.zoom.min((ui.available_width() - 14.).max(90.));
                        for asset in assets {
                            ui.allocate_ui_with_layout(
                                Vec2::new(width, width * 0.5625 + 21.),
                                egui::Layout::top_down(Align::Center),
                                |ui| {
                                    let (rect, response) = ui.allocate_exact_size(
                                        Vec2::new(width, width * 0.5625),
                                        Sense::click_and_drag(),
                                    );
                                    ui.painter().rect_filled(
                                        rect,
                                        2.,
                                        Color32::from_rgb(24, 24, 24),
                                    );
                                    if asset.kind == MediaKind::Image {
                                        self.paint_media_image(ui, rect, asset);
                                    } else {
                                        (if asset.kind == MediaKind::Audio {
                                            Icon::Audio
                                        } else {
                                            Icon::Video
                                        })
                                        .paint(
                                            ui,
                                            rect.center(),
                                            34.,
                                            MUTED,
                                        );
                                    }
                                    if live.as_deref() == Some(&asset.id)
                                        || state.selected_asset.as_deref() == Some(&asset.id)
                                    {
                                        ui.painter().rect_stroke(
                                            rect,
                                            2.,
                                            Stroke::new(
                                                2.,
                                                if live.as_deref() == Some(&asset.id) {
                                                    Color32::from_rgb(244, 139, 36)
                                                } else {
                                                    BLUE
                                                },
                                            ),
                                            egui::StrokeKind::Inside,
                                        );
                                    }
                                    self.asset_response(ui, &response, asset, state, audio);
                                    ui.add_sized(
                                        [width, 18.],
                                        egui::Label::new(RichText::new(&asset.name).size(11.))
                                            .truncate(),
                                    );
                                },
                            );
                        }
                    });
                }
            });
    }
    fn asset_response(
        &mut self,
        _ui: &Ui,
        response: &egui::Response,
        asset: &MediaAsset,
        state: &mut MediaUiState,
        audio: bool,
    ) {
        if response.clicked() {
            state.selected_asset = Some(asset.id.clone());
            self.client.command(Command::SetMedia {
                media: Some(asset.clone()),
            });
        }
        response.dnd_set_drag_payload(MediaDrag {
            asset: asset.id.clone(),
        });
        response
            .clone()
            .on_hover_text(format!("{}\n{}", asset.name, asset.path));
        let selected = if audio {
            state.audio_collection.clone()
        } else {
            state.selected_collection.clone()
        };
        if let Some(collection) = selected.as_deref() {
            self.asset_drop(response, collection, Some(&asset.id));
        }
        response.context_menu(|ui| {
            ui.strong(&asset.name);
            if ui
                .button(self.tr("Take media live", "Запустить медиа"))
                .clicked()
            {
                self.client.command(Command::SetMedia {
                    media: Some(asset.clone()),
                });
                ui.close();
            }
            if ui
                .button(self.tr("Stop media", "Остановить медиа"))
                .clicked()
            {
                self.client.command(Command::Clear {
                    layer: Some(Layer::Media),
                });
                ui.close();
            }
            if asset.kind != MediaKind::Image {
                let mut edited = asset.clone();
                let looping = ui
                    .checkbox(&mut edited.looping, self.tr("Loop", "Повтор"))
                    .changed();
                let muted = ui
                    .checkbox(&mut edited.muted, self.tr("Mute", "Без звука"))
                    .changed();
                if looping || muted {
                    self.update_media_options(edited);
                }
            }
            if let Some(id) = selected.as_deref() {
                ui.separator();
                for (delta, en, ru) in [(-1, "Move up", "Выше"), (1, "Move down", "Ниже")] {
                    if ui.button(self.tr(en, ru)).clicked() {
                        if let Some(index) = self
                            .workspace
                            .media_collections
                            .iter()
                            .position(|c| c.id == id)
                        {
                            let mut ids = self.workspace.media_collections[index].asset_ids.clone();
                            if move_id(&mut ids, &asset.id, delta) {
                                self.checkpoint();
                                self.workspace.media_collections[index].asset_ids = ids;
                            }
                        }
                        ui.close();
                    }
                }
                if ui
                    .button(self.tr("Remove from playlist", "Убрать из плейлиста"))
                    .clicked()
                {
                    if let Some(index) = self
                        .workspace
                        .media_collections
                        .iter()
                        .position(|c| c.id == id)
                    {
                        self.checkpoint();
                        self.workspace.media_collections[index]
                            .asset_ids
                            .retain(|i| i != &asset.id);
                    }
                    ui.close();
                }
            }
            ui.separator();
            ui.label(self.tr("Add to playlist", "Добавить в плейлист"));
            let collections: Vec<_> = self
                .workspace
                .media_collections
                .iter()
                .filter(|c| c.kind != MediaCollectionKind::Audio || asset.kind == MediaKind::Audio)
                .map(|c| (c.id.clone(), c.name.clone()))
                .collect();
            for (id, name) in collections {
                if ui.button(name).clicked() {
                    self.add_asset_reference(&id, &asset.id, None);
                    ui.close();
                }
            }
        });
    }
    fn asset_drop(&mut self, response: &egui::Response, collection: &str, before: Option<&str>) {
        if response.dnd_hover_payload::<MediaDrag>().is_some() {
            response.ctx.layer_painter(response.layer_id).rect_stroke(
                response.rect,
                2.,
                Stroke::new(1., BLUE),
                egui::StrokeKind::Inside,
            );
        }
        if let Some(payload) = response.dnd_release_payload::<MediaDrag>()
            && before != Some(payload.asset.as_str())
        {
            self.add_asset_reference(collection, &payload.asset, before);
        }
    }
    fn add_asset_reference(&mut self, collection: &str, asset: &str, before: Option<&str>) {
        let Some(index) = self
            .workspace
            .media_collections
            .iter()
            .position(|c| c.id == collection)
        else {
            return;
        };
        let Some(media) = self.workspace.media.iter().find(|a| a.id == asset) else {
            return;
        };
        if self.workspace.media_collections[index].kind == MediaCollectionKind::Audio
            && media.kind != MediaKind::Audio
        {
            return;
        }
        let mut ids = self.workspace.media_collections[index].asset_ids.clone();
        if insert_before(&mut ids, asset, before) {
            self.checkpoint();
            self.workspace.media_collections[index].asset_ids = ids;
        }
    }
    fn collection_context(
        &mut self,
        response: &egui::Response,
        collection: &MediaCollection,
        state: &mut MediaUiState,
    ) {
        response.context_menu(|ui| {
            if ui
                .button(self.tr("Rename playlist…", "Переименовать…"))
                .clicked()
            {
                state.collection_dialog = Some(CollectionDialog {
                    id: Some(collection.id.clone()),
                    name: collection.name.clone(),
                    parent: collection.parent_id.clone(),
                    kind: collection.kind,
                });
                ui.close();
            }
            if ui
                .button(self.tr("New child playlist…", "Новый вложенный плейлист…"))
                .clicked()
            {
                state.collection_dialog = Some(CollectionDialog {
                    id: None,
                    name: self.tr("Playlist", "Плейлист").into(),
                    parent: Some(collection.id.clone()),
                    kind: collection.kind,
                });
                ui.close();
            }
            for (delta, en, ru) in [(-1, "Move up", "Выше"), (1, "Move down", "Ниже")] {
                if ui.button(self.tr(en, ru)).clicked() {
                    let siblings: Vec<_> = self
                        .workspace
                        .media_collections
                        .iter()
                        .enumerate()
                        .filter(|(_, c)| {
                            c.kind == collection.kind && c.parent_id == collection.parent_id
                        })
                        .map(|(i, _)| i)
                        .collect();
                    if let Some(pos) = siblings
                        .iter()
                        .position(|&i| self.workspace.media_collections[i].id == collection.id)
                    {
                        let other = pos as isize + delta;
                        if other >= 0 && other < siblings.len() as isize {
                            self.checkpoint();
                            self.workspace
                                .media_collections
                                .swap(siblings[pos], siblings[other as usize]);
                        }
                    }
                    ui.close();
                }
            }
            if ui
                .button(self.tr("Remove playlist", "Удалить плейлист"))
                .clicked()
            {
                self.checkpoint();
                let parent = collection.parent_id.clone();
                for child in &mut self.workspace.media_collections {
                    if child.parent_id.as_deref() == Some(&collection.id) {
                        child.parent_id = parent.clone();
                    }
                }
                self.workspace
                    .media_collections
                    .retain(|c| c.id != collection.id);
                if state.selected_collection.as_deref() == Some(&collection.id) {
                    state.selected_collection = None;
                    state.source = MediaSource::All;
                }
                if state.audio_collection.as_deref() == Some(&collection.id) {
                    state.audio_collection = None;
                }
                ui.close();
            }
        });
    }
    fn collection_dialog(&mut self, ctx: &egui::Context, state: &mut MediaUiState) {
        let Some(mut dialog) = state.collection_dialog.take() else {
            return;
        };
        let mut open = true;
        let mut save = false;
        egui::Window::new(self.tr("Media playlist", "Медиаплейлист"))
            .id(egui::Id::new("media_collection_editor"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(self.tr("Name", "Имя"));
                ui.text_edit_singleline(&mut dialog.name);
                ui.add_space(8.);
                save = ui
                    .add_enabled(
                        !dialog.name.trim().is_empty()
                            && dialog.name.len() <= 1024
                            && !dialog.name.chars().any(char::is_control),
                        egui::Button::new(self.tr("Save", "Сохранить")),
                    )
                    .clicked();
            });
        if save {
            self.checkpoint();
            if let Some(id) = &dialog.id {
                if let Some(collection) = self
                    .workspace
                    .media_collections
                    .iter_mut()
                    .find(|c| &c.id == id)
                {
                    collection.name = dialog.name.trim().into();
                }
            } else {
                let id = new_id();
                let parent = dialog.parent.filter(|parent| {
                    self.workspace
                        .media_collections
                        .iter()
                        .any(|c| &c.id == parent && c.kind == dialog.kind)
                });
                self.workspace.media_collections.push(MediaCollection {
                    id: id.clone(),
                    name: dialog.name.trim().into(),
                    parent_id: parent,
                    asset_ids: vec![],
                    kind: dialog.kind,
                });
                if dialog.kind == MediaCollectionKind::Audio {
                    state.audio_collection = Some(id);
                } else {
                    state.selected_collection = Some(id);
                    state.source = MediaSource::Collection;
                }
            }
        } else if open {
            state.collection_dialog = Some(dialog);
        }
    }
    fn bin_empty(
        &mut self,
        ui: &mut Ui,
        icon: Icon,
        title: &str,
        description: &str,
        action: ImportAction,
        state: &mut MediaUiState,
    ) {
        let import = !matches!(action, ImportAction::None);
        let audio = matches!(action, ImportAction::Audio);
        let size = Vec2::new(
            ui.available_width(),
            if audio {
                ui.available_height().max(0.)
            } else {
                ui.available_height().max(110.)
            },
        );
        let (rect, response) = ui.allocate_exact_size(
            size,
            if import {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let center = rect.center();
        let compact = audio && rect.height() < 125.;
        let show_title = !audio || rect.height() >= 75.;
        let icon_size = if compact {
            (rect.height() - if show_title { 30. } else { 10. }).clamp(12., 58.)
        } else if audio {
            80.
        } else {
            74.
        };
        let icon_rect = egui::Rect::from_center_size(
            center
                - Vec2::new(
                    0.,
                    if compact {
                        if show_title { 10. } else { 0. }
                    } else {
                        15.
                    },
                ),
            Vec2::splat(icon_size),
        );
        if rect.height() >= 24. {
            ui.painter()
                .rect_filled(icon_rect, 8., Color32::from_rgb(83, 83, 83));
            icon.paint(
                ui,
                icon_rect.center(),
                icon_size * 0.525,
                Color32::from_gray(195),
            );
        }
        if show_title {
            ui.painter().text(
                if compact {
                    icon_rect.center_bottom() + Vec2::new(0., 5.)
                } else {
                    center + Vec2::new(0., 39.)
                },
                Align2::CENTER_TOP,
                title,
                FontId::proportional(12.),
                Color32::WHITE,
            );
        }
        if !compact {
            ui.painter().text(
                center + Vec2::new(0., 59.),
                Align2::CENTER_TOP,
                description,
                FontId::proportional(10.),
                MUTED,
            );
        }
        if import && response.clicked() {
            self.import_bin_dialog(state, audio);
        }
    }
    fn import_bin_dialog(&mut self, state: &mut MediaUiState, audio: bool) {
        let mut dialog = rfd::FileDialog::new();
        dialog = if audio {
            dialog.add_filter(
                "Audio",
                &["mp3", "wav", "flac", "ogg", "m4a", "aac", "aiff"],
            )
        } else {
            dialog.add_filter(
                "Media",
                &[
                    "mp4", "mov", "mkv", "webm", "mp3", "wav", "flac", "ogg", "m4a", "aac", "png",
                    "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff",
                ],
            )
        };
        if let Some(paths) = dialog.pick_files() {
            self.import_bin_paths(paths, state, audio);
        }
    }
    fn import_bin_paths(&mut self, paths: Vec<PathBuf>, state: &mut MediaUiState, audio: bool) {
        if let Some(error) = &self.storage_error {
            self.status = error.clone();
            return;
        }
        let mut added = vec![];
        let mut failures = vec![];
        for path in paths {
            let Some(kind) = media_kind(&path) else {
                failures.push(
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                );
                continue;
            };
            if audio && kind != MediaKind::Audio {
                failures.push(
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                );
                continue;
            }
            match self.manage_asset(&path) {
                Ok(managed) => added.push(MediaAsset {
                    id: new_id(),
                    name: path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into(),
                    path: managed.to_string_lossy().into(),
                    kind,
                    looping: !audio,
                    muted: !audio,
                }),
                Err(error) => failures.push(error),
            }
        }
        if !added.is_empty() {
            self.checkpoint();
            let collection = if audio {
                state.audio_collection.as_deref()
            } else {
                state.selected_collection.as_deref()
            };
            if let Some(collection) = collection.and_then(|id| {
                self.workspace
                    .media_collections
                    .iter_mut()
                    .find(|c| c.id == id)
            }) {
                collection.asset_ids.extend(
                    added
                        .iter()
                        .filter(|asset| {
                            collection.kind != MediaCollectionKind::Audio
                                || asset.kind == MediaKind::Audio
                        })
                        .map(|a| a.id.clone()),
                );
            }
            self.workspace.media.extend(added);
            if !audio && state.source != MediaSource::Collection {
                state.source = MediaSource::All;
            }
        }
        self.status = if failures.is_empty() {
            self.tr("Media imported", "Медиа импортированы").into()
        } else {
            format!(
                "{}: {}",
                self.tr(
                    "Some files could not be imported",
                    "Часть файлов не импортирована"
                ),
                failures.join(", ")
            )
        };
    }
    pub(crate) fn handle_bin_file_drop(&mut self, ctx: &egui::Context) -> bool {
        let paths: Vec<_> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .collect()
        });
        if paths.is_empty() || paths.iter().any(|p| media_kind(p).is_none()) {
            return false;
        }
        let pointer = ctx.input(|i| i.pointer.hover_pos());
        let mut state = std::mem::take(&mut self.media_ui);
        if let Some((_, id, audio)) = pointer
            .and_then(|p| {
                state
                    .collection_regions
                    .iter()
                    .rev()
                    .find(|(rect, _, _)| rect.contains(p))
            })
            .cloned()
        {
            if audio {
                state.audio_collection = Some(id);
                state.audio_initialized = true;
            } else {
                state.selected_collection = Some(id);
                state.source = MediaSource::Collection;
            }
        }
        let audio = pointer.is_some_and(|p| state.audio_region.is_some_and(|r| r.contains(p)));
        let media = pointer.is_some_and(|p| state.media_region.is_some_and(|r| r.contains(p)));
        if audio || media {
            self.import_bin_paths(paths, &mut state, audio);
        }
        self.media_ui = state;
        audio || media
    }
    pub(crate) fn audio_bin(&mut self, ui: &mut Ui) {
        let mut state = std::mem::take(&mut self.media_ui);
        state.collection_regions.retain(|(_, _, audio)| !*audio);
        state.audio_region = Some(ui.max_rect());
        ui.spacing_mut().item_spacing = Vec2::new(0., 0.);
        let source_top = ui.cursor().top();
        let source_height = (ui.available_height() - 170.).clamp(48., 205.);
        egui::Frame::new()
            .fill(Color32::from_rgb(70, 70, 70))
            .inner_margin(egui::Margin::symmetric(3, 1))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    header(ui, self.tr("AUDIO", "АУДИО"));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if Icon::Plus
                            .button(ui, self.tr("New audio playlist", "Новый аудиоплейлист"))
                            .clicked()
                        {
                            state.collection_dialog = Some(CollectionDialog {
                                id: None,
                                name: self.tr("Playlist", "Плейлист").into(),
                                parent: None,
                                kind: MediaCollectionKind::Audio,
                            });
                        }
                    });
                });
                let audio: Vec<_> = self
                    .workspace
                    .media_collections
                    .iter()
                    .filter(|c| c.kind == MediaCollectionKind::Audio)
                    .map(|c| (c.id.clone(), c.name.clone()))
                    .collect();
                if state
                    .audio_collection
                    .as_ref()
                    .is_some_and(|id| !audio.iter().any(|(c, _)| c == id))
                {
                    state.audio_collection = None;
                }
                if !state.audio_initialized {
                    state.audio_collection = audio.first().map(|(id, _)| id.clone());
                    state.audio_initialized = true;
                }
                let selection_response = egui::ComboBox::from_id_salt("audio_playlist_selector")
                    .width(ui.available_width())
                    .selected_text(
                        state
                            .audio_collection
                            .as_ref()
                            .and_then(|id| audio.iter().find(|(c, _)| c == id))
                            .map(|(_, name)| name.as_str())
                            .unwrap_or(self.tr("All Audio", "Все аудио")),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut state.audio_collection,
                            None,
                            self.tr("All Audio", "Все аудио"),
                        );
                        for (id, name) in &audio {
                            ui.selectable_value(
                                &mut state.audio_collection,
                                Some(id.clone()),
                                name,
                            );
                        }
                    });
                for collection in self
                    .workspace
                    .media_collections
                    .iter()
                    .filter(|c| {
                        c.kind == MediaCollectionKind::Audio
                            && state.audio_collection.as_deref() == Some(&c.id)
                    })
                    .cloned()
                    .collect::<Vec<_>>()
                {
                    let response = &selection_response.response;
                    state
                        .collection_regions
                        .push((response.rect, collection.id.clone(), true));
                    self.collection_context(response, &collection, &mut state);
                    self.asset_drop(response, &collection.id, None);
                }
            });
        let cue_height = (source_height - (ui.cursor().top() - source_top)).max(48.);
        let ids = local_ids(&self.workspace, state.audio_collection.as_deref(), true);
        let query = state.audio_search.to_lowercase();
        let assets: Vec<_> = ids
            .iter()
            .filter_map(|id| self.workspace.media.iter().find(|a| &a.id == id))
            .filter(|a| a.kind == MediaKind::Audio && a.name.to_lowercase().contains(&query))
            .cloned()
            .collect();
        egui::Frame::new()
            .fill(Color32::from_rgb(70, 70, 70))
            .show(ui, |ui| {
                ui.set_height(cue_height);
                ui.set_width(ui.available_width());
                if !assets.is_empty() {
                    self.media_assets(ui, &mut state, &assets, true);
                } else {
                    ui.allocate_space(Vec2::new(ui.available_width(), cue_height));
                }
            });
        egui::Frame::new()
            .fill(TOOLBAR)
            .inner_margin(egui::Margin::symmetric(5, 1))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} {}",
                            assets.len(),
                            self.tr("ITEMS", "ЭЛЕМЕНТОВ")
                        ))
                        .size(10.),
                    );
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if Icon::Plus
                            .button(ui, self.tr("Import Audio", "Импорт аудио"))
                            .clicked()
                        {
                            self.import_bin_dialog(&mut state, true);
                        }
                    });
                });
            });
        let foot = 26.;
        let body_height = (ui.available_height() - foot).max(0.);
        ui.allocate_ui(Vec2::new(ui.available_width(), body_height), |ui| {
            ui.painter()
                .rect_filled(ui.max_rect(), 0., Color32::from_rgb(47, 47, 47));
            self.bin_empty(
                ui,
                Icon::Download,
                self.tr("Import Audio", "Импорт аудио"),
                "",
                ImportAction::Audio,
                &mut state,
            );
        });
        ui.horizontal(|ui| {
            if Icon::Shuffle
                .button(
                    ui,
                    self.tr("Shuffle current playlist", "Перемешать текущий плейлист"),
                )
                .clicked()
            {
                state.audio_shuffle = !state.audio_shuffle;
                if let Some(id) = state.audio_collection.clone() {
                    if let Some(index) = self
                        .workspace
                        .media_collections
                        .iter()
                        .position(|c| c.id == id)
                    {
                        let mut ids = self.workspace.media_collections[index].asset_ids.clone();
                        if ids.len() > 1 {
                            shuffle_ids(
                                &mut ids,
                                chrono::Utc::now().timestamp_subsec_nanos() as u64 + 1,
                            );
                            self.checkpoint();
                            self.workspace.media_collections[index].asset_ids = ids;
                        }
                    }
                } else {
                    let slots: Vec<_> = self
                        .workspace
                        .media
                        .iter()
                        .enumerate()
                        .filter(|(_, a)| a.kind == MediaKind::Audio)
                        .map(|(index, _)| index)
                        .collect();
                    let mut ids: Vec<_> = slots
                        .iter()
                        .map(|&i| self.workspace.media[i].id.clone())
                        .collect();
                    if ids.len() > 1 {
                        shuffle_ids(
                            &mut ids,
                            chrono::Utc::now().timestamp_subsec_nanos() as u64 + 1,
                        );
                        let assets: Vec<_> = ids
                            .iter()
                            .filter_map(|id| self.workspace.media.iter().find(|a| &a.id == id))
                            .cloned()
                            .collect();
                        self.checkpoint();
                        for (index, asset) in slots.into_iter().zip(assets) {
                            self.workspace.media[index] = asset;
                        }
                    }
                }
            }
            let hint = self.tr("Filter", "Фильтр");
            search_field(
                ui,
                &mut state.audio_search,
                (ui.available_width() - 100.).max(70.),
                hint,
            );
            ui.add_sized(
                [65., 18.],
                egui::Slider::new(&mut state.audio_zoom, 0.7..=1.6).show_value(false),
            )
            .on_hover_text(self.tr("Audio row size", "Размер строк аудио"));
        });
        if !self.ui_state.media_visible {
            self.collection_dialog(ui.ctx(), &mut state);
        }
        self.media_ui = state;
    }
}
fn media_kind(path: &Path) -> Option<MediaKind> {
    Some(
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" => MediaKind::Image,
            "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "aif" | "aiff" => MediaKind::Audio,
            "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" => MediaKind::Video,
            _ => return None,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Debug)]
    struct Dropped(PathBuf);
    impl egui::DroppedFile for Dropped {
        fn path(&self) -> &Path {
            &self.0
        }
        fn bytes(&self) -> Result<Vec<u8>, String> {
            std::fs::read(&self.0).map_err(|e| e.to_string())
        }
    }
    fn collection(id: &str, kind: MediaCollectionKind) -> MediaCollection {
        MediaCollection {
            id: id.into(),
            name: id.into(),
            parent_id: None,
            asset_ids: vec![],
            kind,
        }
    }
    #[test]
    fn importing_and_reordering_real_local_media_preserves_valid_collection_references() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, dir.path().join("app"), 0, true, None, false, false);
        app.workspace.media.clear();
        app.workspace.media_collections = vec![
            collection("media", MediaCollectionKind::Media),
            collection("audio", MediaCollectionKind::Audio),
        ];
        let image = dir.path().join("landscape.png");
        image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 255]))
            .save(&image)
            .unwrap();
        let second = dir.path().join("second.png");
        image::RgbaImage::from_pixel(2, 2, image::Rgba([30, 20, 10, 255]))
            .save(&second)
            .unwrap();
        let mut state = MediaUiState {
            source: MediaSource::Collection,
            selected_collection: Some("media".into()),
            audio_collection: Some("audio".into()),
            ..Default::default()
        };
        app.import_bin_paths(vec![image, second], &mut state, false);
        assert_eq!(app.workspace.media.len(), 2);
        let ids = app.workspace.media_collections[0].asset_ids.clone();
        assert_eq!(ids.len(), 2);
        assert!(
            app.workspace
                .media
                .iter()
                .all(|a| Path::new(&a.path).is_file())
        );
        app.workspace.validate().unwrap();
        let count = app.undo.len();
        app.add_asset_reference("audio", &ids[0], None);
        assert!(app.workspace.media_collections[1].asset_ids.is_empty());
        assert_eq!(app.undo.len(), count);
        app.add_asset_reference("media", &ids[1], Some(&ids[0]));
        assert_eq!(
            app.workspace.media_collections[0].asset_ids,
            [ids[1].clone(), ids[0].clone()]
        );
        app.workspace.validate().unwrap();
        let count = app.undo.len();
        app.add_asset_reference("media", &ids[1], Some(&ids[0]));
        assert_eq!(app.undo.len(), count);
        app.store
            .as_ref()
            .unwrap()
            .save_workspace(&app.workspace)
            .unwrap();
        let restored = app
            .store
            .as_ref()
            .unwrap()
            .load_workspace()
            .unwrap()
            .unwrap();
        assert_eq!(restored.media_collections, app.workspace.media_collections);
        assert_eq!(restored.media, app.workspace.media);
    }
    #[test]
    fn os_drop_uses_hovered_collection_and_rejects_image_in_audio_bin() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, dir.path().join("app"), 0, true, None, false, false);
        app.workspace.media.clear();
        app.workspace.media_collections = vec![
            collection("first", MediaCollectionKind::Media),
            collection("second", MediaCollectionKind::Media),
            collection("audio", MediaCollectionKind::Audio),
        ];
        let path = dir.path().join("drop.png");
        image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 255]))
            .save(&path)
            .unwrap();
        app.media_ui.selected_collection = Some("first".into());
        app.media_ui.media_region = Some(egui::Rect::from_min_size(
            egui::pos2(0., 0.),
            Vec2::new(300., 200.),
        ));
        app.media_ui.collection_regions.push((
            egui::Rect::from_min_size(egui::pos2(10., 10.), Vec2::new(100., 22.)),
            "second".into(),
            false,
        ));
        let input = egui::RawInput {
            events: vec![egui::Event::PointerMoved(egui::pos2(30., 20.))],
            dropped_files: vec![std::sync::Arc::new(Dropped(path.clone()))],
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| assert!(app.handle_bin_file_drop(ui.ctx())));
        output.textures_delta.clear();
        assert!(app.workspace.media_collections[0].asset_ids.is_empty());
        assert_eq!(app.workspace.media_collections[1].asset_ids.len(), 1);
        assert_eq!(app.media_ui.selected_collection.as_deref(), Some("second"));
        app.media_ui.audio_region = Some(egui::Rect::from_min_size(
            egui::pos2(400., 0.),
            Vec2::new(300., 200.),
        ));
        app.media_ui.audio_collection = Some("audio".into());
        let before = app.workspace.media.len();
        let input = egui::RawInput {
            events: vec![egui::Event::PointerMoved(egui::pos2(430., 80.))],
            dropped_files: vec![std::sync::Arc::new(Dropped(path))],
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| assert!(app.handle_bin_file_drop(ui.ctx())));
        output.textures_delta.clear();
        assert_eq!(app.workspace.media.len(), before);
        assert!(app.workspace.media_collections[2].asset_ids.is_empty());
        app.workspace.validate().unwrap();
    }
    #[test]
    fn bin_preferences_preserve_all_audio_and_skip_temporary_drop_regions() {
        let state = MediaUiState {
            source: MediaSource::All,
            audio_collection: None,
            audio_initialized: true,
            zoom: 170.,
            audio_zoom: 1.3,
            media_list: true,
            sources_collapsed: true,
            media_region: Some(egui::Rect::EVERYTHING),
            ..Default::default()
        };
        let json = serde_json::to_value(&state).unwrap();
        assert!(json.get("media_region").is_none());
        let restored: MediaUiState = serde_json::from_value(json).unwrap();
        assert!(restored.audio_initialized);
        assert!(restored.audio_collection.is_none());
        assert_eq!(restored.zoom, 170.);
        assert_eq!(restored.audio_zoom, 1.3);
        assert!(restored.media_list);
        assert!(restored.sources_collapsed);
        assert!(restored.media_region.is_none());
    }
    #[test]
    fn browser_history_moves_both_directions_prunes_deleted_collections_and_is_bounded() {
        let mut state = MediaUiState::default();
        state.record_navigation();
        state.catalog_category = "Free".into();
        state.record_navigation();
        state.source = MediaSource::Collection;
        state.selected_collection = Some("album".into());
        state.record_navigation();
        assert_eq!(state.navigation_back.len(), 2);
        state.history_step(false);
        assert!(state.source == MediaSource::ProContent);
        assert_eq!(state.catalog_category, "Free");
        state.history_step(false);
        assert_eq!(state.catalog_category, "New");
        state.history_step(true);
        assert_eq!(state.catalog_category, "Free");
        state.prune_navigation(&[]);
        assert!(state.navigation_forward.is_empty());
        state.source = MediaSource::All;
        state.record_navigation();
        assert!(state.navigation_forward.is_empty());
        for i in 0..100 {
            state.source = MediaSource::ProContent;
            state.catalog_category = format!("Category {i}");
            state.record_navigation();
        }
        assert_eq!(state.navigation_back.len(), 64);
        let json = serde_json::to_value(&state).unwrap();
        assert!(json.get("navigation_back").is_none());
        let restored: MediaUiState = serde_json::from_value(json).unwrap();
        assert!(restored.navigation_back.is_empty());
        assert!(restored.navigation_forward.is_empty());
        assert!(restored.navigation_current.is_none());
    }
    #[test]
    fn ordered_membership_shuffle_and_catalog_filters_are_deterministic_and_complete() {
        let mut ids = vec!["a".into(), "b".into(), "c".into(), "d".into()];
        assert!(move_id(&mut ids, "c", -1));
        assert_eq!(ids, ["a", "c", "b", "d"]);
        assert!(!move_id(&mut ids, "a", -1));
        assert!(insert_before(&mut ids, "d", Some("a")));
        assert_eq!(ids, ["d", "a", "c", "b"]);
        assert!(!insert_before(&mut ids, "d", Some("a")));
        let original = ids.clone();
        shuffle_ids(&mut ids, 123);
        assert_ne!(ids, original);
        ids.sort();
        assert_eq!(ids, ["a", "b", "c", "d"]);
        assert!(catalog_matches(
            "Motion Graphics Vol. 2",
            "August 2025",
            "graphics august",
            "Motion Graphics"
        ));
        assert!(!catalog_matches("Mighty River", "August 2025", "", "Free"));
        assert!(catalog_matches(
            "Mighty River",
            "August 2025",
            "river",
            "New"
        ));
    }
    #[test]
    fn large_catalog_does_not_expand_the_media_splitter_height() {
        let directory = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, directory.path().into(), 0, true, None, false, false);
        app.workspace.media_collections = vec![collection("August", MediaCollectionKind::Media)];
        for index in 0..100 {
            let mut child = collection(&format!("Album {index}"), MediaCollectionKind::Media);
            child.parent_id = Some("August".into());
            app.workspace.media_collections.push(child);
        }
        app.ui_state.media_height = 275.;
        for _ in 0..10 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1728., 951.),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.bottom(ui));
            output.textures_delta.clear();
            let rect = app.media_ui.media_region.unwrap();
            assert!(
                (rect.height() - 275.).abs() < 2.,
                "catalog changed splitter to {}",
                rect.height()
            );
            assert_eq!(
                app.ui_state.media_height, 275.,
                "persisted outer panel height drifted"
            );
        }
    }
    #[test]
    fn audio_bin_keeps_import_counts_and_filter_inside_short_and_full_viewports() {
        let directory = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, directory.path().into(), 0, true, None, false, false);
        for populated in [false, true] {
            app.workspace.media.clear();
            if populated {
                for index in 0..30 {
                    app.workspace.media.push(MediaAsset {
                        id: format!("audio-{index}"),
                        name: format!("Audio {index}"),
                        path: format!("audio-{index}.wav"),
                        kind: MediaKind::Audio,
                        looping: false,
                        muted: false,
                    });
                }
            }
            for height in [192., 260., 419.] {
                let region =
                    egui::Rect::from_min_size(egui::pos2(770., 528.), Vec2::new(510., height));
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1280., region.bottom()),
                    )),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(region).layout(egui::Layout::top_down(Align::Min)));
                    child.set_clip_rect(region);
                    app.audio_bin(&mut child);
                    assert!(child.min_rect().bottom() <= region.bottom()+0.5,
                        "audio controls exceeded {height}pt viewport by {}pt, populated={populated}", child.min_rect().bottom()-region.bottom());
                });
                output.textures_delta.clear();
            }
        }
    }
    #[test]
    #[ignore = "requires private screenshot-derived QA fixture"]
    fn private_interface_fixture_deserializes_and_references_only_real_files() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/qa/iteration4-interface-2026-10-27/fixture/workspace.json");
        let workspace: Workspace = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        workspace.validate().unwrap();
        assert_eq!(workspace.presentations.len(), 8);
        assert_eq!(workspace.playlists[1].sections.len(), 3);
        assert_eq!(workspace.media.len(), 6);
        for asset in &workspace.media {
            assert!(Path::new(&asset.path).is_file());
        }
        for presentation in &workspace.presentations {
            for slide in &presentation.slides {
                for object in &slide.objects {
                    if let ObjectContent::Image { path, .. } = &object.content {
                        assert!(Path::new(path).is_file());
                    }
                }
            }
        }
        let sections = catalog_sections(&workspace.media_collections, "", "New");
        assert_eq!(
            sections
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            ["August 2025", "July 2025"]
        );
        assert_eq!(sections[0].1.len(), 2);
    }
}
