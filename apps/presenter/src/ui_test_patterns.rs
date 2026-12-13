//! Device-independent test cards use the same slide renderer as the audience output.
use super::*;

#[derive(Clone, Copy, Default, PartialEq)]
enum Pattern {
    #[default]
    Bars,
    Grid,
    Alignment,
    Gray,
    White,
    Black,
}
#[derive(Clone, Default)]
struct PatternState {
    selected: Pattern,
    previous: Option<(String, Option<Slide>, Option<Slide>)>,
    preview: Option<(Pattern, Slide)>,
}
impl Pattern {
    const ALL: [Self; 6] = [
        Self::Bars,
        Self::Grid,
        Self::Alignment,
        Self::Gray,
        Self::White,
        Self::Black,
    ];
    fn name(self, ru: bool) -> &'static str {
        match (self, ru) {
            (Self::Bars, false) => "Color bars",
            (Self::Bars, true) => "Цветные полосы",
            (Self::Grid, false) => "Grid",
            (Self::Grid, true) => "Сетка",
            (Self::Alignment, false) => "Alignment",
            (Self::Alignment, true) => "Выравнивание",
            (Self::Gray, false) => "Grayscale",
            (Self::Gray, true) => "Градации серого",
            (Self::White, false) => "White",
            (Self::White, true) => "Белый",
            (Self::Black, false) => "Black",
            (Self::Black, true) => "Чёрный",
        }
    }
    fn slide(self) -> Slide {
        let mut slide = Slide::text(self.name(false), "", "");
        slide.objects.clear();
        slide.background = [0, 0, 0, 255];
        let mut rectangle = |x: f32, y: f32, w: f32, h: f32, color: [u8; 4]| {
            slide.objects.push(SlideObject {
                id: new_id(),
                name: "Pattern".into(),
                rect: presenter_core::Rect {
                    x,
                    y,
                    width: w,
                    height: h,
                },
                rotation: 0.,
                visible: true,
                fill: None,
                content: ObjectContent::Shape {
                    shape: ShapeKind::Rectangle,
                    fill: color,
                    stroke: [0; 4],
                    stroke_width: 0.,
                },
            });
        };
        match self {
            Self::Bars => {
                for (i, color) in [
                    [255, 255, 255, 255],
                    [255, 255, 0, 255],
                    [0, 255, 255, 255],
                    [0, 255, 0, 255],
                    [255, 0, 255, 255],
                    [255, 0, 0, 255],
                    [0, 0, 255, 255],
                ]
                .into_iter()
                .enumerate()
                {
                    rectangle(i as f32 * 1920. / 7., 0., 1920. / 7. + 1., 1080., color);
                }
            }
            Self::Gray => {
                for i in 0..16 {
                    let value = (i * 17) as u8;
                    rectangle(i as f32 * 120., 0., 120., 1080., [value, value, value, 255]);
                }
            }
            Self::Grid => {
                for x in 0..=16 {
                    rectangle(
                        (x as f32 * 120.).min(1916.),
                        0.,
                        4.,
                        1080.,
                        [200, 200, 200, 255],
                    );
                }
                for y in 0..=9 {
                    rectangle(
                        0.,
                        (y as f32 * 120.).min(1076.),
                        1920.,
                        4.,
                        [200, 200, 200, 255],
                    );
                }
                rectangle(958., 0., 4., 1080., [255, 80, 80, 255]);
                rectangle(0., 538., 1920., 4., [255, 80, 80, 255]);
            }
            Self::Alignment => {
                for inset in [0., 54., 108.] {
                    let color = if inset == 0. {
                        [255, 255, 255, 255]
                    } else {
                        [160, 160, 160, 255]
                    };
                    rectangle(inset, inset, 1920. - 2. * inset, 4., color);
                    rectangle(inset, 1076. - inset, 1920. - 2. * inset, 4., color);
                    rectangle(inset, inset, 4., 1080. - 2. * inset, color);
                    rectangle(1916. - inset, inset, 4., 1080. - 2. * inset, color);
                }
                rectangle(958., 400., 4., 280., [255; 4]);
                rectangle(820., 538., 280., 4., [255; 4]);
                let mut label = Slide::text("Resolution", "1920 × 1080", "")
                    .objects
                    .remove(0);
                label.rect = presenter_core::Rect {
                    x: 500.,
                    y: 700.,
                    width: 920.,
                    height: 160.,
                };
                slide.objects.push(label);
            }
            Self::White => slide.background = [255; 4],
            Self::Black => {}
        }
        slide
    }
}
impl App {
    pub(crate) fn open_test_patterns(&mut self) {
        self.ui_state.test_patterns_open = true;
    }
    pub(crate) fn test_patterns_dialog(&mut self, ctx: &egui::Context) {
        if !self.ui_state.test_patterns_open {
            return;
        }
        let key = egui::Id::new("test-pattern-state");
        let mut draft = ctx.data_mut(|d| d.get_temp::<PatternState>(key).unwrap_or_default());
        let ru = self.workspace.language == "ru";
        let tr = |en, russian| if ru { russian } else { en };
        let live = self.client.snapshot();
        let mut open = true;
        egui::Window::new(tr("Test Patterns","Тестовые изображения")).id(egui::Id::new("test-patterns-window"))
            .open(&mut open).default_width(680.).max_width((ctx.content_rect().width()-32.).max(300.)).show(ctx,|ui|{
                ui.horizontal_wrapped(|ui|{for pattern in Pattern::ALL{ui.selectable_value(&mut draft.selected,pattern,pattern.name(ru));}});
                if draft.preview.as_ref().is_none_or(|(pattern,_)| *pattern != draft.selected) {
                    draft.preview=Some((draft.selected,draft.selected.slide()));
                }
                let slide=draft.preview.as_ref().unwrap().1.clone();let width=ui.available_width().min(640.);
                let(rect,_)=ui.allocate_exact_size(Vec2::new(width,width*9./16.),Sense::hover());
                self.renderer.paint_slide(ui,rect,&slide,&RenderOptions::default());
                ui.add_space(8.);ui.label(tr("Showing a test pattern replaces the current slide on Audience screens. Other layers keep playing.","Тестовое изображение заменит текущий слайд на экранах аудитории. Остальные слои продолжат работу."));
                ui.horizontal_wrapped(|ui|{
                    if ui.add_enabled(live.connected,egui::Button::new(tr("Show pattern","Показать изображение"))).clicked(){
                        if draft.previous.is_none(){draft.previous=Some((live.state.presentation_name.clone(),live.state.current.clone(),live.state.next.clone()));}
                        self.client.command(Command::Take{presentation_name:tr("Test Patterns","Тестовые изображения").into(),slide,next:None});
                    }
                    if ui.add_enabled(live.connected&&draft.previous.is_some(),egui::Button::new(tr("Restore previous slide","Вернуть предыдущий слайд"))).clicked()
                        && let Some((name,current,next))=draft.previous.take(){
                        if let Some(slide)=current{self.client.command(Command::Take{presentation_name:name,slide,next});}else{self.client.command(Command::Clear{layer:Some(Layer::Slide)});}
                    }
                    if ui.add_enabled(live.connected,egui::Button::new(tr("Clear slide","Очистить слайд"))).clicked(){self.client.command(Command::Clear{layer:Some(Layer::Slide)});}
                });
            });
        ctx.data_mut(|d| d.insert_temp(key, draft));
        self.ui_state.test_patterns_open = open;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_test_card_is_a_valid_slide_and_does_not_start_media() {
        for pattern in Pattern::ALL {
            let slide = pattern.slide();
            assert_eq!(slide.width, 1920.);
            assert_eq!(slide.height, 1080.);
            assert!(slide.media.is_none());
            LiveState::default()
                .apply(Command::Take {
                    presentation_name: "Pattern".into(),
                    slide,
                    next: None,
                })
                .unwrap();
        }
    }
}
