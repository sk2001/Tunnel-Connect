//! Donne à l'exécutable Windows son icône (dessinée par tools/make_icon.py)
//! et ses informations de fichier ; la version vient de Cargo.toml.

fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/tunnel-connect.ico");
    // La cible compte, pas la machine qui compile.
    // Sans la fenêtre, ces ressources finiraient dans l'application qui intègre
    // la bibliothèque.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var_os("CARGO_FEATURE_GUI").is_some()
    {
        // Ce que Windows affiche : propriétés du fichier, gestionnaire des tâches.
        winresource::WindowsResource::new()
            .set_icon("assets/tunnel-connect.ico")
            .set("ProductName", "Tunnel-Connect")
            .set("FileDescription", "Tunnel-Connect")
            .set("CompanyName", "Tunnel-Connect contributors")
            .set(
                "LegalCopyright",
                "Tunnel-Connect contributors - MIT OR Apache-2.0",
            )
            .compile()?;
    }
    Ok(())
}
