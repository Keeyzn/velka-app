fn main() {
    // Langues compressées (deflate) : environ 630 Ko de moins dans l'exe ; seule la langue choisie est décompressée,
    // à sa première utilisation (`i18n::table`).
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/velka.ico");
    println!("cargo:rerun-if-changed=src/lang");
    let sortie = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR")).join("lang");
    std::fs::create_dir_all(&sortie).expect("dossier des langues");
    for e in std::fs::read_dir("src/lang").expect("src/lang") {
        let p = e.expect("src/lang").path();
        if p.extension().is_some_and(|x| x == "tsv") {
            let brut = std::fs::read(&p).expect("langue");
            let z = miniz_oxide::deflate::compress_to_vec(&brut, 10);
            std::fs::write(sortie.join(p.file_name().expect("nom")), z).expect("langue compressée");
        }
    }
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/velka.ico");
        res.set("ProductName", "Velka");
        res.set("FileDescription", "Velka");
        // Version des propriétés du fichier = version du paquet (sinon Windows affiche une ancienne valeur).
        let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
        res.set("FileVersion", &version);
        res.set("ProductVersion", &version);
        if let Err(e) = res.compile() {
            println!("cargo:warning=icône non intégrée : {e}");
        }
    }
}
