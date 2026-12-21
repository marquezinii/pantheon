//! Embed the Pantheon icon (and version info) in the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.png");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if let Err(err) = embed_icon() {
        println!("cargo:warning=ícone do executável não embutido: {err}");
    }
}

fn embed_icon() -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR")?);
    let ico = out_dir.join("pantheon.ico");
    let image = image::open("assets/icon.png")?.to_rgba8();
    let image = image::imageops::resize(&image, 256, 256, image::imageops::FilterType::Lanczos3);
    image.save_with_format(&ico, image::ImageFormat::Ico)?;

    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(ico.to_str().ok_or("caminho inválido")?);
    resource.set("ProductName", "Pantheon");
    resource.set("FileDescription", "Pantheon — equipe de engenharia de IAs");
    resource.compile()?;
    Ok(())
}
