//! Independent desktop tool windows. They share the operator state on the UI
//! thread. The render process owns the two independent output windows.
//! The same tool body can be composed into a single offscreen QA image.
use super::*;
use egui::{Context, CursorIcon, Pos2, Rect, ResizeDirection, ViewportBuilder, ViewportId, vec2};
use std::sync::{Arc, OnceLock};

static ICON: OnceLock<Arc<egui::IconData>> = OnceLock::new();

const SETTINGS_MIN: Vec2 = Vec2::new(662., 520.);
const SCREENS_MIN: Vec2 = Vec2::new(798., 525.);
const MEDIA_MIN: Vec2 = Vec2::new(760., 406.);

#[derive(Clone, Copy)]
struct Resizable {
    min: Vec2,
    saved: fn(&mut settings::SettingsUiState) -> &mut Option<[f32; 2]>,
}

fn resizable(id: &str) -> Option<Resizable> {
    match id {
        "settings" => Some(Resizable {
            min: SETTINGS_MIN,
            saved: |s| &mut s.preferences_size,
        }),
        "screens" => Some(Resizable {
            min: SCREENS_MIN,
            saved: |s| &mut s.screens_size,
        }),
        "media-inspector" => Some(Resizable {
            min: MEDIA_MIN,
            saved: |s| &mut s.media_inspector_size,
        }),
        _ => None,
    }
}

fn initial_size(requested: Vec2, saved: Option<[f32; 2]>, min: Vec2, available: Vec2) -> Vec2 {
    let max = (available - Vec2::splat(8.)).max(min);
    saved
        .map(Vec2::from)
        .filter(|s| s.is_finite() && s.x > 0. && s.y > 0.)
        .unwrap_or(requested)
        .clamp(min, max)
}

fn initial_position(parent: Option<Rect>, work: Option<Rect>, size: Vec2) -> Option<Pos2> {
    let valid = |r: &Rect| r.is_finite() && r.is_positive();
    let work = work.filter(valid);
    let center = parent.filter(valid).or(work)?.center();
    let pos = center - size * 0.5;
    Some(match work {
        Some(area) => pos.max(area.min).min((area.max - size).max(area.min)),
        None => pos,
    })
}

fn take_activation(pending: &mut Option<&'static str>, id: &str, exists: bool) -> bool {
    if *pending != Some(id) {
        return false;
    }
    *pending = None;
    exists // A newly created native window is already active.
}

/// Hit test in logical points, including the corners of a frameless window.
/// Larger corner targets make diagonal resizing work at fractional DPI.
pub(super) fn resize_edge(bounds: Rect, p: Pos2) -> Option<(ResizeDirection, CursorIcon)> {
    use ResizeDirection::*;
    if !bounds.contains(p) {
        return None;
    }
    let a = p - bounds.min;
    let b = bounds.max - p;
    let edge = 6.;
    let corner = 12.;
    let dir = if a.x < corner && a.y < corner {
        NorthWest
    } else if a.x < corner && b.y < corner {
        SouthWest
    } else if b.x < corner && a.y < corner {
        NorthEast
    } else if b.x < corner && b.y < corner {
        SouthEast
    } else if a.x < edge {
        West
    } else if b.x < edge {
        East
    } else if a.y < edge {
        North
    } else if b.y < edge {
        South
    } else {
        return None;
    };
    let icon = match dir {
        NorthWest | SouthEast => CursorIcon::ResizeNwSe,
        NorthEast | SouthWest => CursorIcon::ResizeNeSw,
        North | South => CursorIcon::ResizeVertical,
        West | East => CursorIcon::ResizeHorizontal,
    };
    Some((dir, icon))
}

fn drag_region(id: &str, bounds: Rect) -> Rect {
    // Never start a system drag over text inputs, navigation or caption buttons.
    let (left, right, height) = match id {
        "search" => return Rect::NOTHING,
        "settings" => (268., 101., 48.),
        "media-inspector" => (316., 340., 33.),
        "test-card" => (0., 102., 30.),
        "quick-text" => (0., 38., 22.),
        _ => (0., 44., 30.),
    };
    Rect::from_min_max(
        bounds.min + vec2(left, 0.),
        bounds.right_top() + vec2(-right, height),
    )
}

type FrameTest = fn(Rect, Pos2) -> Option<egui_winit::FrameGesture>;

fn frame_gesture(id: &str, bounds: Rect, p: Pos2) -> Option<egui_winit::FrameGesture> {
    use egui_winit::FrameGesture;
    if resizable(id).is_some()
        && !cfg!(target_os = "macos")
        && let Some((dir, _)) = resize_edge(bounds, p)
    {
        return Some(FrameGesture::Resize(dir));
    }
    drag_region(id, bounds)
        .contains(p)
        .then_some(FrameGesture::Move)
}

// Win32 queues a non-client mouse-down when starting a native move/resize.
// A slow frame can leave both the press and release in the input queue.
// Avoid starting a new grab after the physical button is already up.
pub(super) fn primary_still_down() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON},
            WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON},
        };
        // SAFETY: Both calls take scalar values only. GetAsyncKeyState reports
        // the physical button, even on systems with swapped mouse buttons.
        unsafe {
            let key = if GetSystemMetrics(SM_SWAPBUTTON) == 0 {
                VK_LBUTTON
            } else {
                VK_RBUTTON
            };
            GetAsyncKeyState(i32::from(key)) < 0
        }
    }
    #[cfg(not(windows))]
    true
}

fn native_gesture(id: &str, bounds: Rect, p: Pos2) -> Option<egui_winit::FrameGesture> {
    frame_gesture(id, bounds, p).filter(|_| primary_still_down())
}

fn frame_test(id: &str) -> FrameTest {
    match id {
        "settings" => |r, p| native_gesture("settings", r, p),
        "screens" => |r, p| native_gesture("screens", r, p),
        "media-inspector" => |r, p| native_gesture("media-inspector", r, p),
        "test-card" => |r, p| native_gesture("test-card", r, p),
        "quick-text" => |r, p| native_gesture("quick-text", r, p),
        "search" => |_, _| None,
        _ => |r, p| native_gesture("tool", r, p),
    }
}

impl App {
    // Re-selecting a tool from the operator must also restore a window
    // hidden behind it. Activate once, never on a background repaint.
    pub(crate) fn open_preferences_window(&mut self) {
        self.show_settings = true;
        self.ui_state.settings.minimized = false;
        self.ui_state.activate_tool = Some("settings");
    }

    pub(crate) fn open_audience_looks(&mut self) {
        self.ui_state.looks_open = true;
        self.ui_state.activate_tool = Some("audience-looks");
    }

    pub(crate) fn open_update_window(&mut self) {
        self.ui_state.check_update = true;
        self.ui_state.activate_tool = Some("check-updates");
    }

    pub(crate) fn open_capture_settings(&mut self) {
        self.ui_state.capture.open = true;
        self.ui_state.activate_tool = Some("capture");
    }

    pub(crate) fn open_screen_configuration(&mut self) {
        self.show_screens = true;
        self.ui_state.activate_tool = Some("screens");
    }

    pub(crate) fn use_tool_viewports(&self, ctx: &Context) -> bool {
        self.ui_state.desktop_layout
            && self.screenshot.is_none()
            && !ctx.embed_viewports()
            && ctx.viewport_id() == ViewportId::ROOT
    }
    pub(crate) fn tool_window(
        &mut self,
        ctx: &Context,
        id: &str,
        title: &str,
        size: [f32; 2],
        body: impl Fn(&mut App, &Context),
    ) -> bool {
        let viewport = ViewportId::from_hash_of(("desktop-tool-window", id));
        let (parent, exists, monitor) = ctx.input(|i| {
            (
                i.viewport().inner_rect,
                i.raw.viewports.contains_key(&viewport),
                i.viewport().monitor_size,
            )
        });
        let sizing = resizable(id);
        let requested = Vec2::from(size);
        let work = if !exists {
            crate::startup::work_area(ctx)
        } else {
            None
        };
        let size = if let Some(spec) = sizing.filter(|_| !exists) {
            let available = work
                .map(|r| r.size())
                .or(monitor)
                .unwrap_or(ctx.content_rect().size());
            let saved = *(spec.saved)(&mut self.ui_state.settings);
            initial_size(requested, saved, spec.min, available)
        } else {
            requested
        };
        let mut builder = ViewportBuilder::default()
            .with_title(format!("Ekkya Studio · {title}"))
            .with_app_id(DESKTOP_ID)
            .with_icon(ICON.get_or_init(|| Arc::new(application_icon())).clone())
            .with_decorations(false)
            .with_resizable(sizing.is_some())
            .with_transparent(true)
            .with_taskbar(false)
            .with_active(true);
        if let Some(spec) = sizing {
            builder = builder.with_min_inner_size(spec.min);
            // AppKit owns resizing. Winit's drag_resize_window is unavailable on macOS.
            if cfg!(target_os = "macos") {
                builder = builder
                    .with_decorations(true)
                    .with_titlebar_shown(false)
                    .with_title_shown(false)
                    .with_titlebar_buttons_shown(false)
                    .with_fullsize_content_view(true);
            }
        }
        // Subsequent requests must not force the initial size and centre while
        // the compositor is resizing a window (particularly from its top left).
        if !exists || sizing.is_none() {
            builder = builder.with_inner_size(size);
        }
        let position = if exists {
            None
        } else {
            initial_position(parent, work, size)
        };
        if let Some(pos) = position {
            builder = builder.with_position(pos);
        }
        let parent_scale = ctx.pixels_per_point();
        let activate = take_activation(&mut self.ui_state.activate_tool, id, exists);
        let mut open = true;
        ctx.show_viewport_immediate(viewport, builder, |root, _| {
            let child = root.ctx().clone();
            let esc = !egui::Popup::is_any_open(&child)
                && child.input(|i| i.key_pressed(egui::Key::Escape));
            if child.input(|i| i.viewport().close_requested())
                || esc && !matches!(id, "capture" | "screens" | "settings" | "keyboard")
            {
                open = false;
                return;
            }
            // On mixed-DPI desktops the OS may create the child on another
            // monitor. Convert the parent's global origin just once, before
            // the user can drag the window to another display.
            if let Some(pos) = position
                && parent_scale != child.pixels_per_point()
            {
                child.send_viewport_cmd(egui::ViewportCommand::OuterPosition(
                    pos * (parent_scale / child.pixels_per_point()),
                ));
            }
            if activate {
                child.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                child.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            let bounds = child.content_rect();
            let normal = child.input(|i| {
                let v = i.viewport();
                v.minimized != Some(true) && v.maximized != Some(true) && v.fullscreen != Some(true)
            });
            if let Some(spec) = sizing
                && normal
            {
                let actual = bounds.size();
                let saved = (spec.saved)(&mut self.ui_state.settings);
                let previous = saved.map(Vec2::from).unwrap_or(requested);
                // The compositor rounds sizes to whole physical pixels. Don't
                // turn that rounding into a different preference on each DPI.
                let tolerance = 0.55 / child.pixels_per_point();
                if actual.is_finite()
                    && (actual - spec.min).min_elem() >= -tolerance
                    && (actual - previous).abs().max_elem() > tolerance
                {
                    *saved = Some(actual.max(spec.min).into());
                }
            }
            body(self, &child);
            let ready = !egui::Popup::is_any_open(&child);
            egui_winit::set_frame_hit_test(&child, ready.then(|| frame_test(id)));
            if ready
                && normal
                && !child.input(|i| i.pointer.any_down())
                && sizing.is_some()
                && let Some((_, cursor)) = child
                    .pointer_hover_pos()
                    .and_then(|p| resize_edge(bounds, p))
            {
                child.set_cursor_icon(cursor);
            }
        });
        if !open {
            ctx.request_repaint_of(ViewportId::ROOT);
        }
        open
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_winit::FrameGesture;

    #[test]
    fn all_eight_resize_zones_match_their_cursor_and_edges_win_over_move() {
        use CursorIcon::*;
        use ResizeDirection::*;
        let bounds = Rect::from_min_size(Pos2::new(130., 71.5), SETTINGS_MIN);
        let (w, h) = (bounds.width(), bounds.height());
        for (x, y, edge, cursor) in [
            (10., 10., NorthWest, ResizeNwSe),
            (w / 2., 2., North, ResizeVertical),
            (w - 2., 8., NorthEast, ResizeNeSw),
            (w - 3., h / 2., East, ResizeHorizontal),
            (w - 10., h - 10., SouthEast, ResizeNwSe),
            (w / 2., h - 2., South, ResizeVertical),
            (3., h - 7., SouthWest, ResizeNeSw),
            (3., h / 2., West, ResizeHorizontal),
        ] {
            let p = bounds.min + vec2(x, y);
            assert_eq!(resize_edge(bounds, p), Some((edge, cursor)));
            if !cfg!(target_os = "macos") {
                for id in ["settings", "screens", "media-inspector"] {
                    assert!(
                        matches!(frame_gesture(id, bounds, p),Some(FrameGesture::Resize(d)) if d == edge)
                    );
                }
            }
        }
        assert!(resize_edge(bounds, bounds.center()).is_none());
        assert!(resize_edge(bounds, bounds.min - vec2(0.25, 0.)).is_none());
    }

    #[test]
    fn inspector_drag_stays_between_selector_and_tabs_at_every_size() {
        for size in [MEDIA_MIN, vec2(1066., 443.), vec2(1284.5, 545.25)] {
            let bounds = Rect::from_min_size(Pos2::new(11., 12.5), size);
            let hit = |x, y| frame_gesture("media-inspector", bounds, bounds.min + vec2(x, y));
            for (x, y) in [
                (315., 16.),
                (size.x - 339., 20.),
                (size.x - 25., 16.),
                (335., 34.),
                (335., size.y / 2.),
            ] {
                assert!(hit(x, y).is_none());
            }
            assert!(matches!(hit(335., 21.), Some(FrameGesture::Move)));
        }
    }

    #[test]
    fn opening_and_refocusing_only_consume_the_matching_request_once() {
        for exists in [false, true] {
            let mut pending = Some("media-inspector");
            assert!(!take_activation(&mut pending, "settings", true));
            assert_eq!(pending, Some("media-inspector"));
            assert_eq!(
                take_activation(&mut pending, "media-inspector", exists),
                exists
            );
            assert!(!take_activation(&mut pending, "media-inspector", true));
            assert_eq!(pending, None);
        }
    }

    #[test]
    fn native_inspector_keeps_resized_bounds_and_only_focuses_on_request() {
        use egui::{RawInput, ViewportCommand, ViewportInfo};
        let ctx = Context::default();
        ctx.set_embed_viewports(false);
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::open(&ctx, dir.path().into(), 0, true, None, false, false);
        const ID: &str = "media-inspector";
        let viewport = ViewportId::from_hash_of(("desktop-tool-window", ID));
        Context::set_immediate_viewport_renderer(move |ctx, mut child| {
            assert_eq!(child.ids.this, viewport);
            let mut input = RawInput {
                viewport_id: viewport,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(973., 510.))),
                ..Default::default()
            };
            input.viewports.insert(
                viewport,
                ViewportInfo {
                    parent: Some(ViewportId::ROOT),
                    native_pixels_per_point: Some(1.25),
                    ..Default::default()
                },
            );
            let mut out = ctx.run_ui(input, |ui| (child.viewport_ui_cb)(ui));
            out.textures_delta.clear();
        });
        let frame = |app: &mut App, exists| {
            let mut input = RawInput::default();
            let root = input.viewports.get_mut(&ViewportId::ROOT).unwrap();
            root.inner_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1440., 900.)));
            root.monitor_size = Some(vec2(1920., 1080.));
            root.native_pixels_per_point = Some(1.5);
            if exists {
                input.viewports.insert(viewport, ViewportInfo::default());
            }
            let mut out = ctx.run_ui(input, |ui| {
                assert!(app.tool_window(ui.ctx(), ID, "Media", [1066., 443.], |_, _| {}));
            });
            out.textures_delta.clear();
            out.viewport_output[&viewport].clone()
        };
        let first = frame(&mut app, false);
        assert_eq!(first.builder.resizable, Some(true));
        assert_eq!(first.builder.min_inner_size, Some(MEDIA_MIN));
        let pos = first.builder.position.unwrap();
        assert!(first.commands.iter().any(|cmd|
            matches!(cmd, ViewportCommand::OuterPosition(p) if (*p - pos * 1.2).length() < 0.01)
        ));
        assert_eq!(
            app.ui_state.settings.media_inspector_size,
            Some([973., 510.])
        );
        assert_eq!(app.ui_state.settings.screens_size, None);
        app.ui_state.activate_tool = Some(ID);
        let active = frame(&mut app, true);
        assert_eq!(active.builder.inner_size, None);
        assert_eq!(active.builder.position, None);
        assert!(matches!(
            active.commands.as_slice(),
            [ViewportCommand::Minimized(false), ViewportCommand::Focus]
        ));
        assert!(frame(&mut app, true).commands.is_empty());
    }

    #[test]
    fn work_area_clamps_windows_on_offset_monitors_and_preserves_the_caption() {
        let work = Rect::from_min_size(Pos2::new(-1536., 28.), vec2(1536., 836.));
        let requested = vec2(1066., 443.);
        let parent = Rect::from_min_size(Pos2::new(-370., 720.), vec2(280., 231.));
        let size = initial_size(requested, Some([2500., 900.]), MEDIA_MIN, work.size());
        assert_eq!(size, vec2(1528., 828.));
        let pos = initial_position(Some(parent), Some(work), size).unwrap();
        assert_eq!(pos, work.max - size);
        assert_eq!(initial_position(None, None, size), None);
        assert_eq!(
            initial_position(None, Some(work), size),
            Some(work.min + vec2(4., 4.))
        );
        let small = Rect::from_min_size(work.min, vec2(600., 300.));
        assert_eq!(
            initial_position(Some(parent), Some(small), MEDIA_MIN),
            Some(work.min)
        );
        for bad in [[f32::NAN, 500.], [-1., 500.], [f32::INFINITY, 10.]] {
            assert_eq!(
                initial_size(requested, Some(bad), MEDIA_MIN, work.size()),
                requested
            );
        }
    }
    #[test]
    fn editable_fields_navigation_and_close_buttons_do_not_initiate_drag() {
        let r = Rect::from_min_size(Pos2::ZERO, SETTINGS_MIN);
        for (x, y) in [
            (84., 24.),
            (238., 23.),
            (263., 30.),
            (344., 58.),
            (580., 24.),
            (640., 24.),
        ] {
            assert!(frame_test("settings")(r, Pos2::new(x, y)).is_none());
        }
        assert!(frame_test("search")(r, Pos2::new(88., 12.)).is_none());
        assert!(frame_test("screens")(r, Pos2::new(640., 15.)).is_none());
        for id in ["settings", "screens"] {
            assert!(matches!(
                frame_gesture(id, r, Pos2::new(345., 21.)),
                Some(FrameGesture::Move)
            ));
        }
    }
}
