//! Inspect a user-supplied private reference without disclosing paths or content.
use presenter_profile::{ConfigurationFile, NativeProfile};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or("usage: inspect <ProPresenter or Configuration directory>")?;
    let path = std::path::Path::new(&path);
    let profile = NativeProfile::load(path)?;
    let dir = if path.join("Workspace").is_file() {
        path.to_path_buf()
    } else {
        path.join("Configuration")
    };
    for file in ConfigurationFile::ALL {
        if let Some(source) = profile.original_file(file) {
            assert_eq!(source, std::fs::read(dir.join(file.filename()))?);
        }
    }
    println!("{}", serde_json::to_string_pretty(&profile.inspection())?);
    Ok(())
}
