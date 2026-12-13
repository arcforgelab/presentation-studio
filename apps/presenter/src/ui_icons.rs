//! Open licensed Phosphor icons. Code points are from phosphor-icons/web regular.
//! Source and MIT license are recorded alongside the bundled font.
use egui::{Color32, FontFamily, FontId, RichText, Ui, Vec2};
#[derive(Clone, Copy)]
pub enum Icon {
    Search,
    Text,
    Theme,
    Play,
    Edit,
    Reflow,
    Bible,
    More,
    Media,
    Live,
    Circle,
    Audio,
    Stage,
    Timer,
    Message,
    Props,
    Macro,
    Plus,
    Grid,
    Table,
    Easy,
    Next,
    Clear,
    Video,
    Settings,
    Library,
    Playlist,
    Slide,
    Import,
    Notifications,
    Status,
    ChevronUp,
    ChevronDown,
    ChevronRight,
    Filter,
    Folder,
    Globe,
    Shuffle,
    Download,
    Sparkle,
    Lightning,
    Star,
    Heart,
    ProContent,
    LookDefault,
    Notes,
    Timeline,
    Target,
    Transition,
}
impl Icon {
    pub fn glyph(self) -> &'static str {
        match self {
            Self::Search => "\u{e30c}",
            Self::Text => "\u{e6ee}",
            Self::Theme => "\u{e464}",
            Self::Play => "\u{e3d0}",
            Self::Edit => "\u{e3b4}",
            Self::Reflow => "\u{e48a}",
            Self::Bible => "\u{e0e6}",
            Self::More => "\u{e1fe}",
            Self::Media => "\u{e2ca}",
            Self::Live => "\u{e0f2}",
            Self::Circle => "\u{e18a}",
            Self::Audio => "\u{e340}",
            Self::Stage => "\u{e3a8}",
            Self::Timer => "\u{e492}",
            Self::Message => "\u{e398}",
            Self::Props => "\u{e466}",
            Self::Macro => "\u{e85e}",
            Self::Plus => "\u{e3d4}",
            Self::Grid => "\u{e296}",
            Self::Table => "\u{e2f2}",
            Self::Easy => "\u{e2f0}",
            Self::Next => "\u{e5a6}",
            Self::Clear => "\u{e4f6}",
            Self::Video => "\u{e4da}",
            Self::Settings => "\u{e270}",
            Self::Library => "\u{e0e6}",
            Self::Playlist => "\u{e2f2}",
            Self::Slide => "\u{e23a}",
            Self::Import => "\u{e20c}",
            Self::Notifications => "\u{e0ce}",
            Self::Status => "\u{e4c4}",
            Self::ChevronUp => "\u{e13c}",
            Self::ChevronDown => "\u{e136}",
            Self::ChevronRight => "\u{e13a}",
            Self::Filter => "\u{e266}",
            Self::Folder => "\u{e24a}",
            Self::Globe => "\u{e288}",
            Self::Shuffle => "\u{e422}",
            Self::Download => "\u{e03e}",
            Self::Sparkle => "\u{e6a2}",
            Self::Lightning => "\u{e2de}",
            Self::Star => "\u{e46a}",
            Self::Heart => "\u{e2a8}",
            Self::ProContent => "\u{e036}",
            Self::LookDefault => "\u{ea64}",
            Self::Notes => "\u{e198}",
            Self::Timeline => "\u{e67c}",
            Self::Target => "\u{e47c}",
            Self::Transition => "\u{e792}",
        }
    }
    pub fn font(size: f32) -> FontId {
        FontId::new(size, FontFamily::Name("studio-icons".into()))
    }
    pub fn text(self, size: f32) -> RichText {
        RichText::new(self.glyph()).font(Self::font(size))
    }
    pub fn button(self, ui: &mut Ui, label: &str) -> egui::Response {
        ui.add(
            egui::Button::new(self.text(18.0))
                .frame(false)
                .min_size(Vec2::splat(25.0)),
        )
        .on_hover_text(label)
    }
    pub fn paint(self, ui: &Ui, center: egui::Pos2, size: f32, color: Color32) {
        ui.painter().text(
            center,
            egui::Align2::CENTER_CENTER,
            self.glyph(),
            Self::font(size),
            color,
        );
    }
}
