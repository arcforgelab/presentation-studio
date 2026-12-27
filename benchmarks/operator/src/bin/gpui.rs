use ekkya_operator_bench::*;
use gpui::{
    App, Bounds, Context, RenderImage, Window, WindowBounds, WindowOptions, div, img, prelude::*,
    px, rgb, size,
};
use gpui_platform::application;
use std::sync::Arc;
struct Operator {
    scene: Scene,
    images: Vec<Arc<RenderImage>>,
    preview: Option<Arc<RenderImage>>,
}
fn pixels(mut image: image::RgbaImage) -> Arc<RenderImage> {
    for p in image.pixels_mut() {
        p.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![image::Frame::new(image)]))
}
impl Render for Operator {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let size = window.viewport_size();
        let (selected, new, position_px) = self.scene.tick(size.width.into(), size.height.into());
        if let Some(image) = new {
            self.preview = Some(pixels(image));
        }
        let fill = |x, y, w, h, c| {
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(w))
                .h(px(h))
                .bg(rgb(c))
        };
        let text = |x, y, name: String| {
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .text_size(px(13.))
                .text_color(rgb(0xffffff))
                .child(name)
        };
        let image = |x, y, w, h, t: Arc<RenderImage>| {
            img(t).absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h))
        };
        let mut root = div()
            .relative()
            .size_full()
            .bg(rgb(0x202020))
            .child(fill(0., 0., W, 60., 0x414141));
        for (i, name) in LABELS.iter().enumerate() {
            root = root.child(text(20. + i as f32 * 150., 20., name.to_string()));
        }
        root = root
            .child(fill(0., 60., 180., 820., 0x333333))
            .child(fill(1020., 60., 480., 820., 0x323232));
        for i in 0..CARDS {
            let (x, y) = position(i);
            let bg = if selected == i { 0x2b73ce } else { 0x493b65 };
            root = root
                .child(fill(
                    0.,
                    81. + i as f32 * 26.,
                    180.,
                    24.,
                    if selected == i { bg } else { 0x333333 },
                ))
                .child(text(10., 85. + i as f32 * 26., caption(i)))
                .child(image(x, y, 192., 108., self.images[i % 6].clone()))
                .child(fill(x, y + 108., 192., 22., bg))
                .child(text(x + 6., y + 111., caption(i)));
        }
        root = root.child(fill(1036., 84., 448., 252., 0));
        if let Some(t) = &self.preview {
            root = root.child(image(1036., 84., 448., 252., t.clone()));
        }
        if fast() {
            window.request_animation_frame();
        }
        root.child(fill(1036., 340., position_px, 3., 0x5146e6))
            .child(text(1036., 351., caption(selected)))
    }
}
fn main() {
    application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(W), px(H)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                is_resizable: false,
                ..Default::default()
            },
            |_, cx| {
                cx.new(|cx: &mut Context<Operator>| {
                    if !fast() {
                        cx.spawn(async move |this, cx| {
                            loop {
                                cx.background_executor().timer(period()).await;
                                if this.update(cx, |_, cx| cx.notify()).is_err() {
                                    break;
                                }
                            }
                        })
                        .detach();
                    }
                    Operator {
                        scene: Scene::start(),
                        images: assets().into_iter().map(pixels).collect(),
                        preview: None,
                    }
                })
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
