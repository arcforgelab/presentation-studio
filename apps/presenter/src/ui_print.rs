//! Local print preview. One rendered slide at a time, on a background thread.
//! Only image data and escaped labels enter the printable document.
use super::*;
use base64::{prelude::BASE64_STANDARD, write::EncoderWriter};
use image::ImageEncoder;
use std::{
    io::{BufWriter, Write},
    path::Path,
    sync::mpsc::{self, Receiver},
    time::Duration,
};
use tempfile::NamedTempFile;

#[derive(Default)]
pub(crate) struct PrintState {
    pub open: bool,
    selected_only: bool,
    notes: bool,
    layout: usize,
    job: Option<Receiver<Result<NamedTempFile, String>>>,
    preview: Option<NamedTempFile>,
}
const PER_PAGE: [usize; 3] = [1, 2, 4];

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn render_sheet(
    mut out: impl Write,
    document: &Presentation,
    order: &[usize],
    per_page: usize,
    notes: bool,
    ru: bool,
    fonts: WorkspaceFonts,
) -> anyhow::Result<()> {
    anyhow::ensure!(!order.is_empty() && PER_PAGE.contains(&per_page));
    let title = escape(&document.name);
    let lang = if ru { "ru" } else { "en" };
    let label = if ru {
        "Печать или PDF"
    } else {
        "Print or save PDF"
    };
    let paper = if per_page == 2 {
        "portrait"
    } else {
        "landscape"
    };
    let (cols, rows) = match per_page {
        1 => (1, 1),
        2 => (1, 2),
        _ => (2, 2),
    };
    let (page_w, page_h) = if per_page == 2 {
        (190, 275)
    } else {
        (275, 190)
    };
    write!(
        out,
        r#"<!doctype html><html lang="{lang}"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none';img-src data:;style-src 'unsafe-inline';script-src 'unsafe-inline'">
<title>{title} · Ekkya Studio</title><style>
@page {{size:A4 {paper};margin:9mm}}
*{{box-sizing:border-box}}body{{font:10pt system-ui,sans-serif;background:#292932;color:#242434;margin:0}}
header{{position:sticky;top:0;display:flex;justify-content:space-between;align-items:center;padding:14px 5vw;background:#181822;color:#fff;font-size:14px}}
button{{font:inherit;background:#6954e5;color:white;border:0;border-radius:6px;padding:9px 18px;cursor:pointer}}
section{{width:{page_w}mm;height:{page_h}mm;padding:4mm;background:white;margin:14px auto;display:grid;gap:5mm;grid-template-columns:repeat({cols},minmax(0,1fr));grid-template-rows:repeat({rows},minmax(0,1fr));break-after:page}}
section:last-of-type{{break-after:auto}}figure{{margin:0;min-height:0;display:flex;flex-direction:column;gap:2mm}}
img{{flex:1 1 auto;min-height:0;object-fit:contain;width:100%}}
figcaption{{overflow:hidden;white-space:nowrap;text-overflow:ellipsis}}p{{white-space:pre-wrap;margin:0;overflow-wrap:anywhere;max-height:28%;overflow:auto}}
@media print{{header{{display:none}}body{{background:white}}section{{margin:0;padding:0}}p{{overflow:hidden}}}}
</style><header><strong>Ekkya Studio</strong><button onclick="window.print()">{label}</button></header>"#
    )?;
    let mut renderer = Renderer::default();
    renderer.set_workspace_fonts(fonts);
    for (index, &origin) in order.iter().enumerate() {
        let slide = &document.slides[origin];
        if index.is_multiple_of(per_page) {
            write!(out, "<section>")?;
        }
        let edge = if per_page == 4 { 1024. } else { 1600. };
        let ratio = edge / slide.width.max(slide.height);
        let (w, h) = (
            (ratio * slide.width).round().max(1.) as u32,
            (ratio * slide.height).round().max(1.) as u32,
        );
        let frame = super::slide_export::print_image(&mut renderer, slide, w, h)?;
        write!(
            out,
            r#"<figure><img alt="{}" src="data:image/png;base64,"#,
            index + 1
        )?;
        let mut encoded = EncoderWriter::new(&mut out, &BASE64_STANDARD);
        image::codecs::png::PngEncoder::new(&mut encoded).write_image(
            &frame,
            w,
            h,
            image::ExtendedColorType::Rgba8,
        )?;
        encoded.finish()?;
        drop(encoded);
        write!(
            out,
            "\"><figcaption><b>{}</b>　{title}　{}</figcaption>",
            index + 1,
            escape(&slide.name)
        )?;
        if notes && !slide.notes.trim().is_empty() {
            write!(out, "<p>{}</p>", escape(&slide.notes))?;
        }
        write!(out, "</figure>")?;
        if (index + 1).is_multiple_of(per_page) || index + 1 == order.len() {
            write!(out, "</section>")?;
        }
    }
    write!(out, "</html>")?;
    out.flush()?;
    Ok(())
}

fn make_sheet(
    document: &Presentation,
    order: &[usize],
    per_page: usize,
    notes: bool,
    ru: bool,
    fonts: WorkspaceFonts,
) -> anyhow::Result<NamedTempFile> {
    let mut dest = tempfile::Builder::new()
        .prefix("Ekkya-Studio-")
        .suffix(".html")
        .tempfile()?;
    render_sheet(
        BufWriter::new(dest.as_file_mut()),
        document,
        order,
        per_page,
        notes,
        ru,
        fonts,
    )?;
    Ok(dest)
}

impl App {
    pub(super) fn open_studio_link(&mut self, url: &'static str) {
        if let Err(e) = open::that_detached(url) {
            self.notify(
                format!(
                    "{}  {e}",
                    self.tr("Cannot open the browser", "Не удалось открыть браузер")
                ),
                true,
            );
        }
    }

    fn open_preview(&mut self, path: &Path) {
        if let Err(e) = open::that_detached(path) {
            self.notify(
                format!(
                    "{}  {e}",
                    self.tr("Cannot open the preview", "Не удалось открыть предпросмотр")
                ),
                true,
            );
        }
    }

    pub(super) fn print_tools(&mut self, ctx: &egui::Context) {
        let mut dialog = std::mem::take(&mut self.ui_state.views.print);
        let ru = self.workspace.language == "ru";
        let tr = |en, r| if ru { r } else { en };
        if let Some(job) = &dialog.job {
            match job.try_recv() {
                Ok(Ok(file)) => {
                    self.open_preview(file.path());
                    dialog.preview = Some(file);
                    dialog.job = None;
                    dialog.open = false;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(60))
                }
                failed => {
                    let msg = if let Ok(Err(error)) = failed {
                        error
                    } else {
                        String::new()
                    };
                    self.notify(
                        format!(
                            "{}  {msg}",
                            tr("Print preview failed", "Не удалось подготовить страницы")
                        ),
                        true,
                    );
                    dialog.job = None;
                }
            }
        }
        if dialog.open {
            let mut open = true;
            let mut start = false;
            egui::Window::new(tr("Print","Печать"))
                .id(egui::Id::new("print-presentation")).open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .collapsible(false).resizable(false).default_width(424.)
                .show(ctx,|ui| {
                    let Some(doc) = self.selected() else {return};
                    ui.strong(&doc.name);
                    ui.separator();
                    ui.add_enabled_ui(dialog.job.is_none(), |ui| {
                        ui.horizontal(|ui|{
                            ui.radio_value(&mut dialog.selected_only,false,tr("Presentation","Презентация"));
                            ui.radio_value(&mut dialog.selected_only,true,tr("Selected slides","Выбранные слайды"));
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr("Slides per page","Слайдов на странице"));
                            for (i,n) in PER_PAGE.iter().enumerate(){
                                ui.selectable_value(&mut dialog.layout,i,n.to_string());
                            }
                        });
                        ui.checkbox(&mut dialog.notes,tr("Include speaker notes","Добавить заметки докладчика"));
                        let count=if dialog.selected_only {self.selected_slide_indices().len()}else{self.play_order().len()};
                        let pages=count.div_ceil(PER_PAGE[dialog.layout]);
                        ui.label(if ru{format!("Слайдов {count}  ·  Страниц {pages}")}else{format!("{count} slides  ·  {pages} pages")});
                        ui.weak(tr("The preview opens locally in your browser. Video and sound are omitted. Check long notes before printing.",
                            "Предпросмотр откроется в браузере. Видео и звук пропускаются. Перед печатью проверьте, что длинные заметки поместились на странице."));
                        ui.separator();
                        start=ui.add_enabled(count>0,egui::Button::new(tr("Open print preview…","Открыть предпросмотр печати…"))).clicked();
                    });
                    if dialog.job.is_some(){ui.spinner();ui.label(tr("Preparing pages…","Подготовка страниц…"));}
                });
            dialog.open = open;
            if !open {
                dialog.job = None;
            } else if start && let Some(doc) = self.selected().cloned() {
                let order = if dialog.selected_only {
                    self.selected_slide_indices()
                } else {
                    self.play_order()
                };
                let count = PER_PAGE[dialog.layout];
                let notes = dialog.notes;
                let (send, recv) = mpsc::channel();
                dialog.job = Some(recv);
                let fonts = self.renderer.workspace_fonts();
                std::thread::spawn(move || {
                    let _ = send.send(
                        make_sheet(&doc, &order, count, notes, ru, fonts)
                            .map_err(|e| e.to_string()),
                    );
                });
                ctx.request_repaint_after(Duration::from_millis(60));
            }
        }
        self.ui_state.views.print = dialog;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn print_escapes_input_preserves_repeats_and_omits_notes_by_default() {
        let mut p = Workspace::demo().presentations.remove(0);
        let mut s = Slide::text("<tag>", "Привет", "");
        s.notes = "private <script>alert(1)</script> &".into();
        p.name = "A&B </title>".into();
        p.slides = vec![s];
        let mut data = Vec::new();
        render_sheet(&mut data, &p, &[0, 0, 0], 2, true, true, Default::default()).unwrap();
        let html = String::from_utf8(data).unwrap();
        assert_eq!(html.matches("<section>").count(), 2);
        assert_eq!(html.matches("data:image/png;base64,").count(), 3);
        assert!(html.contains("A&amp;B &lt;/title&gt;"));
        assert!(!html.contains("<script>"));
        assert!(html.contains("private &lt;script&gt;"));
        let mut page = Vec::new();
        render_sheet(&mut page, &p, &[0], 1, false, false, Default::default()).unwrap();
        assert!(!String::from_utf8(page).unwrap().contains("private"));
    }
}
