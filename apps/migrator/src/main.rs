#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(test, windows, target_os = "macos"))]
mod content;
#[cfg(any(test, windows, target_os = "macos"))]
mod fonts;
#[cfg(any(test, windows, target_os = "macos"))]
mod migration;
#[cfg(any(test, windows, target_os = "macos"))]
mod preferences;
#[cfg(any(test, windows, target_os = "macos"))]
mod profile;

#[cfg(not(any(windows, target_os = "macos")))]
fn main() {
    eprintln!("Ekkya Migrator доступен для Windows и macOS.");
    std::process::exit(1);
}

#[cfg(any(windows, target_os = "macos"))]
mod ui;

#[cfg(any(windows, target_os = "macos"))]
fn main() {
    let args: Vec<_> = std::env::args_os()
        .skip(1)
        .filter(|a| !a.to_string_lossy().starts_with("-psn_"))
        .collect();
    if args.is_empty() {
        if let Err(e) = ui::start() {
            rfd::MessageDialog::new()
                .set_title("Ekkya Migrator")
                .set_level(rfd::MessageLevel::Error)
                .set_description(format!(
                    "Не удалось открыть мастер. Проверьте графический драйвер. {e}"
                ))
                .show();
            std::process::exit(1);
        }
    } else if let Err(error) = command(args) {
        eprintln!("{error:#}");
        std::process::exit(1);
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn command(args: Vec<std::ffi::OsString>) -> anyhow::Result<()> {
    use anyhow::{Context, bail, ensure};
    let mut job = migration::Request::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--source") => job.source = args.next().context("--source PATH")?.into(),
            Some("--output") => job.output = args.next().context("--output PATH")?.into(),
            Some("--fonts") => job.fonts = Some(args.next().context("--fonts PATH")?.into()),
            Some("--media") => job.media = Some(args.next().context("--media PATH")?.into()),
            Some("--system-fonts") => job.system_fonts = true,
            Some("--bundle") => job.bundle = true,
            Some("--check") => job.check = true,
            Some("--help" | "-h") => {
                println!(
                    "Ekkya Migrator --source DIR|FILE.presenter --output NEW_DIR [--fonts DIR] [--system-fonts] [--media DIR] [--bundle] [--check]"
                );
                return Ok(());
            }
            Some("--version" | "-V") => {
                println!("Ekkya Migrator {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            _ => bail!("Неизвестный параметр {arg:?}"),
        }
    }
    ensure!(
        !job.output.as_os_str().is_empty(),
        "Укажите --output, чтобы выбрать диск для подготовки данных"
    );
    let report = migration::run(&job, |s| eprintln!("{s}"))?;
    println!("{}", report.text());
    Ok(())
}
