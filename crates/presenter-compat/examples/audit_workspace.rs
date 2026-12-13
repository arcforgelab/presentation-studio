//! Imports a real copied Documents workspace into disposable managed storage.
//! Records data/relocation checks; never runs the original application's binaries.
use presenter_compat::import_workspace_with_assets;
use presenter_core::{ObjectContent, ObjectFill};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fs, path::Path};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args.len() != 2 {
        return Err("usage: audit_workspace INPUT_DIR OUTPUT_JSON".into());
    }
    let managed = tempfile::tempdir()?;
    let report = import_workspace_with_assets(Path::new(&args[0]), managed.path())?;
    let workspace = presenter_core::Workspace {
        presentations: report.presentations.clone(),
        playlists: report.playlists.clone(),
        media: report.media.clone(),
        media_collections: report.media_collections.clone(),
        ..Default::default()
    };
    workspace.validate()?;
    let mut fill_images = 0;
    let mut image_objects = 0;
    let mut unresolved = 0;
    for p in &report.presentations {
        for s in &p.slides {
            for o in &s.objects {
                if let Some(ObjectFill::Image { path, .. }) = &o.fill {
                    fill_images += 1;
                    if !Path::new(path).is_file() {
                        unresolved += 1;
                    }
                }
                if let ObjectContent::Image { path, .. } = &o.content {
                    image_objects += 1;
                    if !Path::new(path).is_file() {
                        unresolved += 1;
                    }
                }
            }
            if let Some(media) = &s.media
                && !Path::new(&media.path).is_file()
            {
                unresolved += 1;
            }
        }
    }
    let mut native_export_verified = 0;
    for doc in &report.native_documents {
        let id = doc.presentation().id;
        let p = report
            .presentations
            .iter()
            .find(|p| p.id == id)
            .ok_or("native presentation missing")?;
        let bytes = doc.export(p)?;
        let check = presenter_compat::ProDocument::parse(&bytes)?;
        if check.kind() != presenter_compat::NativeKind::Theme && check.presentation().id != id {
            return Err("native document identity changed".into());
        }
        native_export_verified += 1;
    }
    let originals=report.native_playlists.iter().map(|p|Ok(json!({"kind":p.kind,"sha256":format!("{:x}",Sha256::digest(p.original_bytes())),"noop_exact":p.export_renamed(&HashMap::new())?==p.original_bytes(),"root_children":p.root().children.len()}))).collect::<Result<Vec<_>,presenter_compat::CompatError>>()?;
    let output = json!({"schema":2,"media_collections":report.media_collections,"media_collection_asset_links":report.media_collections.iter().map(|c|c.asset_ids.len()).sum::<usize>(),"playlist_section_count":report.playlists.iter().map(|p|p.sections.len()).sum::<usize>(),"native_app_open_verified":false,"workspace_valid":true,"presentations":report.presentations.len(),"themes":report.presentations.iter().filter(|p|p.category=="Theme").count(),"slides":report.presentations.iter().map(|p|p.slides.len()).sum::<usize>(),"media_assets":report.media.len(),"media_all_exist":report.media.iter().all(|m|Path::new(&m.path).is_file()),"image_fills":fill_images,"image_objects":image_objects,"unresolved_references":unresolved,"native_documents_export_reparse":native_export_verified,"native_playlists":originals,"playlists":report.playlists.iter().map(|p|json!({"name":p.name,"id":p.id,"items":p.presentation_ids,"sections":p.sections})).collect::<Vec<_>>(),"warnings":report.warnings});
    if let Some(parent) = Path::new(&args[1]).parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&args[1], serde_json::to_vec_pretty(&output)?)?;
    println!(
        "{} presentations, {} playlists, {} media; {native_export_verified} native export/reparse checks; {unresolved} unresolved references",
        report.presentations.len(),
        report.playlists.len(),
        report.media.len()
    );
    Ok(())
}
