//! Read-only private corpus validation; no native fixture or image is bundled.
//! cargo run -p presenter-render --example audit_native_text -- THEMES_DIR OUTPUT_DIR
use presenter_compat::{ProDocument, wire::Message};
use presenter_core::{ObjectContent, TextCapitalization, TextFit, TextInsets, TextVerticalAlign};
use presenter_render::Renderer;
use std::{fs, path::Path};

#[derive(Default)]
struct Audit {
    files: usize,
    text_objects: usize,
    alignment: [usize; 3],
    insets: usize,
    allcaps: usize,
    allcaps_changed_rasters: usize,
    container_affected: usize,
    affected: usize,
    changed_rasters: usize,
    container_edits_verified: usize,
    rtf_and_unknown_fields_preserved: usize,
    samples: Vec<serde_json::Value>,
    sample_categories: std::collections::HashSet<String>,
}

/// Remove only the fields deliberately edited by this audit; every remaining
/// byte, including opaque RTF and unknown nested margin fields, must survive.
fn without_container_fields(mut theme: Message) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let templates = theme
        .all(3)
        .map(|field| Message::parse(&field.value))
        .collect::<Result<Vec<_>, _>>()?;
    for (template_index, mut template) in templates.into_iter().enumerate() {
        let mut base = template.child(1)?;
        let wrappers = base
            .all(1)
            .map(|field| Message::parse(&field.value))
            .collect::<Result<Vec<_>, _>>()?;
        for (object_index, mut wrapper) in wrappers.into_iter().enumerate() {
            let mut element = wrapper.child(1)?;
            if element.field(13).is_none() {
                continue;
            }
            let mut text = element.child(13)?;
            text.clear(6);
            text.clear(7);
            let mut attributes = text.child(3)?;
            attributes.clear(2);
            text.set_child(3, &attributes);
            let mut margins = text.child(8)?;
            for field in 1..=4 {
                margins.clear(field);
            }
            if margins.fields.is_empty() {
                text.clear(8);
            } else {
                text.set_child(8, &margins);
            }
            element.set_child(13, &text);
            wrapper.set_child(1, &element);
            base.replace_occurrence(1, object_index, wrapper.encode())?;
        }
        template.set_child(1, &base);
        theme.replace_occurrence(3, template_index, template.encode())?;
    }
    Ok(theme.encode())
}
fn visit(
    path: &Path,
    output: &Path,
    renderer: &mut Renderer,
    audit: &mut Audit,
) -> Result<(), Box<dyn std::error::Error>> {
    if path.is_dir() {
        let mut children = Vec::new();
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            if !entry.file_type()?.is_symlink() {
                children.push(entry.path());
            }
        }
        children.sort();
        for child in children {
            visit(&child, output, renderer, audit)?;
        }
        return Ok(());
    }
    if path.file_name().is_none_or(|name| name != "Theme") {
        return Ok(());
    }
    let bytes = fs::read(path)?;
    let native = Message::parse(&bytes)?;
    let document = ProDocument::parse_theme(
        &bytes,
        path.parent()
            .and_then(|parent| parent.file_name())
            .and_then(|name| name.to_str())
            .unwrap_or("Theme"),
    )?;
    let presentation = document.presentation();
    if document.export(&presentation)? != bytes {
        return Err("No-op native export changed the original bytes".into());
    }
    let mut edited = presentation.clone();
    let mut edited_count = 0;
    for object in edited
        .slides
        .iter_mut()
        .flat_map(|slide| &mut slide.objects)
    {
        if let ObjectContent::Text { text } = &mut object.content {
            text.vertical_align = match text.vertical_align {
                TextVerticalAlign::Top => TextVerticalAlign::Middle,
                TextVerticalAlign::Middle => TextVerticalAlign::Bottom,
                TextVerticalAlign::Bottom => TextVerticalAlign::Top,
            };
            text.insets.left += 1.0;
            text.insets.right += 2.0;
            text.insets.top += 3.0;
            text.insets.bottom += 4.0;
            text.fit = if text.fit == TextFit::Down {
                TextFit::None
            } else {
                TextFit::Down
            };
            text.capitalization = if text.capitalization == TextCapitalization::AllCaps {
                TextCapitalization::None
            } else {
                TextCapitalization::AllCaps
            };
            edited_count += 1;
        }
    }
    let export = document.export(&edited)?;
    let reimported = ProDocument::parse_theme(&export, &presentation.name)?.presentation();
    if edited != reimported {
        return Err("Native text-container edits did not survive export and reimport".into());
    }
    audit.container_edits_verified += edited_count;
    if without_container_fields(native.clone())?
        != without_container_fields(Message::parse(&export)?)?
    {
        return Err("Text-container export modified RTF or an unrelated native field".into());
    }
    audit.rtf_and_unknown_fields_preserved += edited_count;
    audit.files += 1;
    for (slide_index, field) in native.all(3).enumerate() {
        let base = Message::parse(&field.value)?.child(1)?;
        let slide = &presentation.slides[slide_index];
        for wrapper in base.all(1) {
            let element = Message::parse(&wrapper.value)?.child(1)?;
            if element.field(13).is_none() {
                continue;
            }
            let text = element.child(13)?;
            let expected_alignment = match text.uint(6) {
                0 => TextVerticalAlign::Top,
                1 => TextVerticalAlign::Middle,
                2 => TextVerticalAlign::Bottom,
                _ => return Err("Unrecognized native vertical alignment in private corpus".into()),
            };
            let margins = text.child(8)?;
            let expected_capitalization = if text.child(3)?.uint(2) == 1 {
                TextCapitalization::AllCaps
            } else {
                TextCapitalization::None
            };
            let expected_insets = TextInsets {
                left: margins.double(1, 0.0) as f32,
                right: margins.double(2, 0.0) as f32,
                top: margins.double(3, 0.0) as f32,
                bottom: margins.double(4, 0.0) as f32,
            };
            let native_id = element.child(1)?.text(1);
            let object = slide
                .objects
                .iter()
                .find(|object| object.id == native_id)
                .ok_or("Native text object is missing from the projection")?;
            let ObjectContent::Text { text } = &object.content else {
                return Err("Expected a projected native text object".into());
            };
            if text.vertical_align != expected_alignment
                || text.insets != expected_insets
                || text.capitalization != expected_capitalization
            {
                return Err(format!("Projection mismatch in slide {slide_index}").into());
            }
            audit.text_objects += 1;
            audit.alignment[element.child(13)?.uint(6) as usize] += 1;
            let has_insets = expected_insets != TextInsets::default();
            audit.insets += usize::from(has_insets);
            let has_case = expected_capitalization == TextCapitalization::AllCaps;
            audit.allcaps += usize::from(has_case);
            let has_container = expected_alignment != TextVerticalAlign::Middle || has_insets;
            audit.container_affected += usize::from(has_container);
            if !has_container && !has_case {
                continue;
            }
            audit.affected += 1;
            let mut isolated = slide.clone();
            isolated.width = object.rect.width;
            isolated.height = object.rect.height;
            isolated.background = [25, 26, 30, 255];
            let mut object = object.clone();
            object.rect.x = 0.0;
            object.rect.y = 0.0;
            object.fill = None;
            isolated.objects = vec![object];
            let width = 600;
            let height = ((600.0 * isolated.height / isolated.width).round() as u32).clamp(80, 600);
            let actual = renderer.export_slide(&isolated, width, height)?;
            if has_case {
                let mut case_only = isolated.clone();
                let ObjectContent::Text { text } = &mut case_only.objects[0].content else {
                    unreachable!()
                };
                text.capitalization = TextCapitalization::None;
                let uncased = renderer.export_slide(&case_only, width, height)?;
                if actual != uncased {
                    audit.allcaps_changed_rasters += 1;
                    if audit.allcaps_changed_rasters <= 2 {
                        let index = audit.allcaps_changed_rasters;
                        actual.save(output.join(format!("allcaps-{index}-native.png")))?;
                        uncased.save(output.join(format!("allcaps-{index}-previous.png")))?;
                    }
                }
            }
            let ObjectContent::Text { text: before } = &mut isolated.objects[0].content else {
                unreachable!()
            };
            before.vertical_align = TextVerticalAlign::Middle;
            before.insets = TextInsets::default();
            before.capitalization = TextCapitalization::None;
            let previous = renderer.export_slide(&isolated, width, height)?;
            let pixels_changed = actual
                .pixels()
                .zip(previous.pixels())
                .filter(|(actual, previous)| actual != previous)
                .count();
            if pixels_changed > 0 {
                audit.changed_rasters += 1;
                if audit.samples.len() < 6
                    && audit
                        .sample_categories
                        .insert(format!("{expected_alignment:?}:{has_insets}:{has_case}"))
                {
                    let sample_index = audit.samples.len();
                    let filename = format!("sample-{sample_index}-native.png");
                    actual.save(output.join(&filename))?;
                    let baseline = format!("sample-{sample_index}-previous.png");
                    previous.save(output.join(&baseline))?;
                    audit.samples.push(serde_json::json!({
                        "native":filename,"previous":baseline,
                        "vertical_alignment":expected_alignment,"insets":expected_insets,
                        "capitalization":expected_capitalization,
                        "changed_pixels":pixels_changed,
                    }));
                }
            }
        }
    }
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args.len() != 2 {
        return Err("usage: audit_native_text THEMES_DIR OUTPUT_DIR".into());
    }
    let output = Path::new(&args[1]);
    fs::create_dir_all(output)?;
    let mut audit = Audit::default();
    visit(
        Path::new(&args[0]),
        output,
        &mut Renderer::default(),
        &mut audit,
    )?;
    let result = serde_json::json!({
        "schema":1,"original_app_visual_verified":false,
        "files":audit.files,"text_objects":audit.text_objects,
        "vertical_alignment":{"top":audit.alignment[0],"middle":audit.alignment[1],"bottom":audit.alignment[2]},
        "objects_with_insets":audit.insets,"affected_objects":audit.affected,
        "text_container_affected_objects":audit.container_affected,
        "allcaps_objects":audit.allcaps,"allcaps_changed_text_rasters":audit.allcaps_changed_rasters,
        "changed_text_rasters":audit.changed_rasters,"samples":audit.samples,
        "container_edits_reimported":audit.container_edits_verified,
        "rtf_and_unrelated_native_fields_preserved":audit.rtf_and_unknown_fields_preserved,
    });
    fs::write(
        output.join("evidence.json"),
        serde_json::to_vec_pretty(&result)?,
    )?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
