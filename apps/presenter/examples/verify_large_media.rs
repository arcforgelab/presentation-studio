//! Verify streaming imports and exports of a real local video. Uses a private
//! temporary directory. Requires free storage for up to two copies at a time.
use presenter_core::{MediaAsset, MediaKind, Workspace, new_id};
use std::{
    io::Read,
    path::{Path, PathBuf},
    time::Instant,
};

fn same_bytes(original: &Path, copy: &Path) -> anyhow::Result<()> {
    let mut a = std::fs::File::open(original)?;
    let mut b = std::fs::File::open(copy)?;
    anyhow::ensure!(a.metadata()?.len() == b.metadata()?.len());
    let mut x = vec![0; 256 * 1024];
    let mut y = vec![0; 256 * 1024];
    loop {
        let n = a.read(&mut x)?;
        if n == 0 {
            break;
        }
        b.read_exact(&mut y[..n])?;
        anyhow::ensure!(x[..n] == y[..n], "media contents differ");
    }
    Ok(())
}

fn memory() {
    #[cfg(target_os = "linux")]
    if let Ok(data) = std::fs::read_to_string("/proc/self/status")
        && let Some(line) = data.lines().find(|l| l.starts_with("VmHWM:"))
    {
        println!("{line}");
    }
}

fn main() -> anyhow::Result<()> {
    let input = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or_else(|| anyhow::anyhow!("missing mp4 test file"))?,
    )
    .canonicalize()?;
    let length = input.metadata()?.len();
    let out = PathBuf::from(std::env::args_os().nth(2).unwrap_or_else(|| ".".into()));
    let dir = tempfile::tempdir_in(out)?;
    let source = dir.path().join("source");
    let original = presenter_store::Store::open(&source)?;
    let mut workspace = Workspace::demo();
    let asset = MediaAsset {
        markers: Vec::new(),
        presentation: Default::default(),
        id: new_id(),
        name: "large.mp4".into(),
        path: input.to_string_lossy().into_owned(),
        kind: MediaKind::Video,
        muted: true,
        looping: true,
    };
    workspace.media.push(asset.clone());
    workspace.presentations[0].slides[0].media = Some(asset);
    println!("Video size {length} bytes");
    {
        let native = presenter_compat::export_new(&workspace.presentations[0])?;
        let doc = presenter_compat::ProDocument::parse(&native)?;
        let native_dir = tempfile::tempdir_in(dir.path())?;
        let package = native_dir.path().join("show.proBundle");
        let started = Instant::now();
        let report = presenter_compat::export_bundle(&doc, &workspace.presentations[0], &package)?;
        anyhow::ensure!(report.media_files == 1 && report.media_bytes == length);
        println!("Native package write {:?}", started.elapsed());
        memory();
        let started = Instant::now();
        let imported =
            presenter_compat::import_path_with_assets(&package, &native_dir.path().join("media"))?;
        println!("Native package read {:?}", started.elapsed());
        memory();
        anyhow::ensure!(imported.media.len() == 1);
        let linked = &imported.presentations[0].slides[0]
            .media
            .as_ref()
            .unwrap()
            .path;
        same_bytes(&input, Path::new(linked))?;
        println!("Native media compare passed");
        memory();
    }
    {
        let package = dir.path().join("show.presenter");
        let started = Instant::now();
        original.export_bundle(&package, &workspace)?;
        println!("Studio package write {:?}", started.elapsed());
        memory();
        let target = presenter_store::Store::open(&dir.path().join("destination"))?;
        let started = Instant::now();
        let imported = target.import_bundle(&package)?;
        println!("Studio package read {:?}", started.elapsed());
        memory();
        let linked = &imported.presentations[0].slides[0]
            .media
            .as_ref()
            .unwrap()
            .path;
        anyhow::ensure!(linked == &imported.media[0].path);
        same_bytes(&input, Path::new(linked))?;
        println!("Studio media compare passed");
        memory();
    }
    Ok(())
}
