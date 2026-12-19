fn main() {
    local_env();
    tauri_build::build()
}

/// Lee `.env.local` (en la raíz del repo, ignorado por git) para incrustar al compilar
/// valores que no deben ir en el repositorio, como el secreto del cliente de Google.
/// Una variable de entorno con el mismo nombre tiene prioridad.
fn local_env() {
    const KEYS: &[&str] = &[
        "MC_LAUNCHER_GOOGLE_CLIENT_ID",
        "MC_LAUNCHER_GOOGLE_CLIENT_SECRET",
        "CURSEFORGE_API_KEY",
    ];
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.env.local");
    println!("cargo:rerun-if-changed={}", path.display());
    for k in KEYS {
        println!("cargo:rerun-if-env-changed={k}");
    }
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    for line in text.lines() {
        let Some((k, v)) = line.trim().split_once('=') else {
            continue;
        };
        let (k, v) = (k.trim(), v.trim().trim_matches('"'));
        if KEYS.contains(&k) && !v.is_empty() && std::env::var(k).is_err() {
            println!("cargo:rustc-env={k}={v}");
        }
    }
}
