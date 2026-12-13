//! Read-only audit of user-supplied native files. No proprietary fixture is copied.
//! cargo run -p presenter-compat --example audit_corpus -- INPUT_DIR OUTPUT_JSON
use presenter_compat::{ProDocument, wire::Message};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

fn visit(
    root: &Path,
    path: &Path,
    records: &mut Vec<serde_json::Value>,
) -> Result<(), Box<dyn std::error::Error>> {
    if path.is_dir() {
        let mut entries = fs::read_dir(path)?
            .map(|e| e.map(|e| e.path()))
            .collect::<std::io::Result<Vec<_>>>()?;
        entries.sort();
        for entry in entries {
            visit(root, &entry, records)?;
        }
    } else {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if name != "Theme"
            && !ext.eq_ignore_ascii_case("pro")
            && !ext.eq_ignore_ascii_case("protheme")
        {
            return Ok(());
        }
        let bytes = fs::read(path)?;
        let relative = path.strip_prefix(root)?.to_string_lossy();
        let mut record = serde_json::json!({"path": relative, "bytes":bytes.len(), "sha256":format!("{:x}",Sha256::digest(&bytes))});
        match ProDocument::parse(&bytes) {
            Ok(doc) => {
                let mut p = doc.presentation();
                record["id"] = p.id.clone().into();
                record["kind"] = format!("{:?}", doc.kind()).into();
                record["slides"] = p.slides.len().into();
                record["objects"] = p
                    .slides
                    .iter()
                    .map(|s| s.objects.len())
                    .sum::<usize>()
                    .into();
                record["text_objects"] = p
                    .slides
                    .iter()
                    .flat_map(|s| &s.objects)
                    .filter(|o| matches!(o.content, presenter_core::ObjectContent::Text { .. }))
                    .count()
                    .into();
                record["styled_ranges"] = p
                    .slides
                    .iter()
                    .flat_map(|s| &s.objects)
                    .map(|o| match &o.content {
                        presenter_core::ObjectContent::Text { text } => text.spans.len(),
                        _ => 0,
                    })
                    .sum::<usize>()
                    .into();
                record["noop_exact"] = (doc.export(&p)? == bytes).into();
                let mut uniform_candidates = 0;
                let mut uniform_verified = 0;
                for (si, slide) in p.slides.iter().enumerate() {
                    for (oi, object) in slide.objects.iter().enumerate() {
                        if let presenter_core::ObjectContent::Text { text } = &object.content
                            && text.spans.is_empty()
                            && !text.text.is_empty()
                        {
                            uniform_candidates += 1;
                            let mut edited = p.clone();
                            let presenter_core::ObjectContent::Text { text } =
                                &mut edited.slides[si].objects[oi].content
                            else {
                                unreachable!()
                            };
                            text.text.push_str(" Ж😀");
                            let expected = text.text.clone();
                            if let Ok(out) = doc.export(&edited) {
                                let reloaded = ProDocument::parse(&out)?.presentation();
                                let presenter_core::ObjectContent::Text { text } =
                                    &reloaded.slides[si].objects[oi].content
                                else {
                                    unreachable!()
                                };
                                if text.text != expected {
                                    return Err(
                                        format!("uniform edit mismatch in {relative}").into()
                                    );
                                }
                                uniform_verified += 1;
                            }
                        }
                    }
                }
                record["uniform_text_edit_candidates"] = uniform_candidates.into();
                record["uniform_text_edit_verified"] = uniform_verified.into();
                let staging = tempfile::tempdir()?;
                match presenter_compat::import_path_with_assets(path, staging.path()) {
                    Ok(imported) => {
                        record["managed_assets_copied"] = imported.media.len().into();
                        record["managed_import_export_reparse"] = imported
                            .native_documents
                            .iter()
                            .zip(&imported.presentations)
                            .all(|(d, p)| {
                                d.export(p)
                                    .is_ok_and(|bytes| ProDocument::parse(&bytes).is_ok())
                            })
                            .into();
                        record["unresolved_asset_warnings"] = imported
                            .warnings
                            .iter()
                            .filter(|w| w.contains("could not be resolved"))
                            .count()
                            .into();
                    }
                    Err(error) => record["managed_import_error"] = error.to_string().into(),
                }
                if let Some(obj) = p.slides.iter_mut().flat_map(|s| &mut s.objects).next() {
                    obj.rect.x += 1.;
                    match doc.export(&p) {
                        Ok(out) => {
                            let imported = ProDocument::parse(&out)?.presentation();
                            record["geometry_edit_reparse"] =
                                (imported.slides[0].objects[0].rect.x
                                    == p.slides[0].objects[0].rect.x)
                                    .into();
                        }
                        Err(err) => record["geometry_error"] = err.to_string().into(),
                    }
                }
                record["warnings"] = serde_json::json!(doc.warnings());
                if let Ok(info) = Message::parse(&bytes)
                    .and_then(|m| m.child(1))
                    .and_then(|m| m.child(4))
                {
                    record["native_version"] = format!(
                        "{}.{}.{} ({})",
                        info.uint(1),
                        info.uint(2),
                        info.uint(3),
                        info.text(4)
                    )
                    .into();
                }
            }
            Err(err) => record["error"] = err.to_string().into(),
        }
        records.push(record);
    }
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args.len() != 2 {
        return Err("usage: audit_corpus INPUT_DIR OUTPUT_JSON".into());
    }
    let mut records = vec![];
    visit(Path::new(&args[0]), Path::new(&args[0]), &mut records)?;
    let parsed = records.iter().filter(|r| r.get("error").is_none()).count();
    let exact = records.iter().filter(|r| r["noop_exact"] == true).count();
    let output = serde_json::json!({"schema":1,"native_app_open_verified":false,"files":records,"summary":{"files":records.len(),"parsed":parsed,"noop_exact":exact}});
    if let Some(parent) = Path::new(&args[1]).parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&args[1], serde_json::to_vec_pretty(&output)?)?;
    println!(
        "{} native files; {parsed} parsed; {exact} byte-exact no-op exports",
        records.len()
    );
    Ok(())
}
