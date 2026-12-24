use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

fn main() -> io::Result<()> {
    println!("cargo::rerun-if-env-changed=FOLIO_WEB_DIR");
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("cargo sets this"));
    let web = env::var_os("FOLIO_WEB_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("../../ui/dist-web"));
    println!("cargo::rerun-if-changed={}", web.display());
    let out = PathBuf::from(env::var("OUT_DIR").expect("cargo sets this"));

    println!("cargo::rerun-if-env-changed=FOLIO_REQUIRE_WEB");
    assert!(
        web.join("index.html").is_file() || env::var_os("FOLIO_REQUIRE_WEB").is_none(),
        "the web app isn't built. Run: npm run build:web --workspace ui"
    );
    let mut files = Vec::new();
    if web.join("index.html").is_file() {
        collect(&web, &web, &mut files)?;
        files.sort();
    }
    let mut code = String::from("pub static FILES: &[File] = &[\n");
    for (n, (path, file)) in files.iter().enumerate() {
        let bytes = fs::read(file)?;
        let zipped = !matches!(
            file.extension().and_then(|e| e.to_str()),
            Some("woff2" | "png")
        );
        let kept = out.join(format!("web-{n}"));
        if zipped {
            let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
            gz.write_all(&bytes)?;
            fs::write(&kept, gz.finish()?)?;
        } else {
            fs::write(&kept, &bytes)?;
        }
        writeln!(
            code,
            "File {{ path: {path:?}, tag: {:?}, zipped: {zipped}, bytes: include_bytes!({:?}) }},",
            format!("\"{}\"", &blake3::hash(&bytes).to_hex()[..16]),
            kept.display().to_string()
        )
        .expect("writing to a string works");
    }
    code.push_str("];\n");
    fs::write(out.join("web_files.rs"), code)
}

fn collect(root: &Path, dir: &Path, files: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect(root, &path, files)?;
        } else {
            let name = path
                .strip_prefix(root)
                .expect("inside the folder")
                .to_string_lossy()
                .replace('\\', "/");
            files.push((name, path));
        }
    }
    Ok(())
}
