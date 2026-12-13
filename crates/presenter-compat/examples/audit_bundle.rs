//! Test schema-based ZIP export using real media from the copied native workspace.
//! This generates its presentation; it is not a genuine native .pro fixture.
use presenter_compat::{
    ProDocument, export_bundle, export_presentation, import_path_with_assets,
    import_workspace_with_assets,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::Path};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args.len() != 2 {
        return Err("usage: audit_bundle NATIVE_WORKSPACE OUTPUT_DIR".into());
    }
    let temporary = tempfile::tempdir()?;
    let source = import_workspace_with_assets(Path::new(&args[0]), temporary.path())?;
    let mut media = source
        .presentations
        .into_iter()
        .filter(|p| p.category == "Media");
    let mut presentation = media
        .next()
        .ok_or("no media presentation in supplied workspace")?;
    for p in media {
        presentation.slides.extend(p.slides);
    }
    presentation.name = "Generated presentation with supplied media".into();
    let doc = ProDocument::parse(&export_presentation(&presentation)?)?;
    let output = Path::new(&args[1]);
    fs::create_dir_all(output)?;
    let destination = output.join("native-media-portable.zip");
    let report = export_bundle(&doc, &doc.presentation(), &destination)?;
    let imported = import_path_with_assets(&destination, &temporary.path().join("reimport"))?;
    let slides = &imported.presentations[0].slides;
    if slides.len() != presentation.slides.len() {
        return Err("slide count changed".into());
    }
    let mut matched = 0;
    for (old, new) in presentation.slides.iter().zip(slides) {
        let old = old.media.as_ref().ok_or("source media missing")?;
        let new = new.media.as_ref().ok_or("reimport media missing")?;
        if fs::read(&old.path)? != fs::read(&new.path)? {
            return Err("media bytes changed".into());
        }
        matched += 1;
    }
    let mut zip = zip::ZipArchive::new(fs::File::open(&destination)?)?;
    let mut native = vec![];
    zip.by_name("presentation.pro")?.read_to_end(&mut native)?;
    let decoded = ProDocument::parse(&native)?.presentation();
    let relative = decoded
        .slides
        .iter()
        .filter_map(|s| s.media.as_ref())
        .all(|m| m.path.starts_with("Media/asset-") && !m.path.contains('\\'));
    if !relative {
        return Err("export contains a non-relative supported media path".into());
    }
    let output = json!({"schema":1,"native_app_import_verified":false,"presentation_generated_from_supplied_media":true,"media_files":report.media_files,"media_bytes":report.media_bytes,"slides":slides.len(),"media_byte_identical_after_reimport":matched,"supported_urls_relative":relative,"zip_entries":zip.len(),"zip_sha256":format!("{:x}",Sha256::digest(fs::read(&destination)?)),"warnings":report.warnings});
    fs::write(
        Path::new(&args[1]).join("bundle-export.json"),
        serde_json::to_vec_pretty(&output)?,
    )?;
    println!(
        "{} media, {matched} byte-identical after ZIP reimport; supported paths relative",
        report.media_files
    );
    Ok(())
}
