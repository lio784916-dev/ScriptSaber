use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

fn main() -> io::Result<()> {
    if env::var_os("CARGO_CFG_TARGET_OS").as_deref() != Some("windows".as_ref()) {
        return Ok(());
    }
    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest"));
    let dist = manifest_dir.join("../web/dist");
    println!("cargo:rerun-if-changed={}", dist.display());
    let index = dist.join("index.html");
    if !index.is_file() {
        return Err(io::Error::other(
            "Studio Web assets are missing. Run npm run build in tools/Studio/web.",
        ));
    }

    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"));
    let mut generated = fs::File::create(output.join("assets.rs"))?;
    writeln!(generated, "static ASSETS: &[Asset] = &[")?;
    write_asset(&mut generated, "/", "text/html; charset=utf-8", &index)?;

    let mut entries = fs::read_dir(dist.join("assets"))?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let file_name = entry
            .file_name()
            .into_string()
            .map_err(|_| io::Error::other("Studio Web asset name is not UTF-8"))?;
        let content_type = match file_name.rsplit_once('.').map(|(_, extension)| extension) {
            Some("js") => "text/javascript; charset=utf-8",
            Some("css") => "text/css; charset=utf-8",
            _ => continue,
        };
        write_asset(
            &mut generated,
            &format!("/assets/{file_name}"),
            content_type,
            &entry.path(),
        )?;
    }
    writeln!(generated, "];")
}

fn write_asset(
    mut output: impl Write,
    route: &str,
    content_type: &str,
    file: &Path,
) -> io::Result<()> {
    let file = file
        .to_str()
        .ok_or_else(|| io::Error::other("Studio Web asset path is not UTF-8"))?;
    writeln!(
        output,
        "    Asset {{ route: {route:?}, content_type: {content_type:?}, bytes: include_bytes!({file:?}) }},",
    )
}
