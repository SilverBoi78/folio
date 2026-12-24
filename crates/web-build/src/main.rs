use std::path::Path;
use std::process::Command;

use anyhow::{Context, ensure};

fn main() -> anyhow::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let target =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), Into::into);
    let status = Command::new(cargo)
        .current_dir(&root)
        .args(["build", "--locked", "--release", "-p", "folio-web"])
        .args(["--target", "wasm32-unknown-unknown"])
        .status()
        .context("could not run cargo")?;
    ensure!(
        status.success(),
        "the browser core didn't compile. If the target is missing, run: rustup target add wasm32-unknown-unknown"
    );
    let out = root.join("ui/wasm");
    wasm_bindgen_cli_support::Bindgen::new()
        .input_path(target.join("wasm32-unknown-unknown/release/folio_web.wasm"))
        .web(true)?
        .typescript(false)
        .generate(&out)?;
    let size = std::fs::metadata(out.join("folio_web_bg.wasm"))?.len();
    println!("ui/wasm is ready ({} kB)", size / 1000);
    Ok(())
}
