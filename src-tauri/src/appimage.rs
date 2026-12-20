//! Integración del AppImage con el menú de aplicaciones (solo Linux).
//!
//! La primera vez que se ejecuta como AppImage se ofrece copiarlo a una carpeta oculta
//! y crear un `.desktop` para que lo vean rofi, dmenu y los menús de escritorio. La
//! elección se guarda (también el «no») para no volver a preguntar.
//!
//! El actualizador de Tauri reemplaza el fichero al que apunta `$APPIMAGE`. Al lanzar
//! desde el menú ese es la copia guardada, así que las actualizaciones la modifican a
//! ella y el `.desktop` sigue valiendo.

#[cfg(target_os = "linux")]
mod imp {
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    const ICON: &[u8] = include_bytes!("../icons/128x128.png");
    const APP_FILE: &str = "Ferrite-Launcher.AppImage";
    const DESKTOP_FILE: &str = "ferrite-launcher.desktop";

    fn data_home() -> Option<PathBuf> {
        let from_env = |k: &str| {
            std::env::var_os(k)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        from_env("XDG_DATA_HOME").or_else(|| from_env("HOME").map(|h| h.join(".local/share")))
    }

    fn app_dir() -> Option<PathBuf> {
        data_home().map(|d| d.join("ferrite-launcher"))
    }

    fn choice_file() -> Option<PathBuf> {
        app_dir().map(|d| d.join("menu-choice"))
    }

    /// Ruta del AppImage en ejecución, si lo es.
    fn running_appimage() -> Option<PathBuf> {
        std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && p.is_file())
    }

    /// `true` si hay que preguntar: es un AppImage, no es ya la copia guardada y aún no se eligió.
    pub fn should_ask() -> bool {
        let (Some(current), Some(dir), Some(choice)) =
            (running_appimage(), app_dir(), choice_file())
        else {
            return false;
        };
        if choice.exists() {
            return false;
        }
        let stored = dir.join(APP_FILE);
        std::fs::canonicalize(&current).ok() != std::fs::canonicalize(&stored).ok()
    }

    fn save_choice(yes: bool) -> Result<(), String> {
        let file = choice_file().ok_or("No se encontró la carpeta de datos")?;
        std::fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(file, if yes { "yes" } else { "no" }).map_err(|e| e.to_string())
    }

    /// Cita un valor para la clave `Exec` de un `.desktop`.
    fn exec_quote(p: &Path) -> String {
        let mut out = String::from("\"");
        for c in p.to_string_lossy().chars() {
            match c {
                '"' | '`' | '$' | '\\' => {
                    out.push_str("\\\\");
                    out.push(c);
                }
                '%' => out.push_str("%%"),
                _ => out.push(c),
            }
        }
        out.push('"');
        out
    }

    fn install() -> Result<(), String> {
        let current = running_appimage().ok_or("No se está ejecutando como AppImage")?;
        let data = data_home().ok_or("No se encontró la carpeta de datos")?;
        let dir = app_dir().ok_or("No se encontró la carpeta de datos")?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

        // Copia a un temporal y renombra, para no dejar un fichero a medias.
        let target = dir.join(APP_FILE);
        let tmp = dir.join(format!("{APP_FILE}.tmp"));
        std::fs::copy(&current, &tmp).map_err(|e| format!("No se pudo copiar el AppImage: {e}"))?;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &target).map_err(|e| e.to_string())?;

        let icon_dir = data.join("icons/hicolor/128x128/apps");
        std::fs::create_dir_all(&icon_dir).map_err(|e| e.to_string())?;
        std::fs::write(icon_dir.join("ferrite-launcher.png"), ICON).map_err(|e| e.to_string())?;

        let apps = data.join("applications");
        std::fs::create_dir_all(&apps).map_err(|e| e.to_string())?;
        let desktop = format!(
            "[Desktop Entry]\nType=Application\nName=Ferrite Launcher\nComment=Launcher de Minecraft hecho en Rust\n\
             Exec={}\nIcon=ferrite-launcher\nTerminal=false\nCategories=Game;\nKeywords=minecraft;launcher;\nStartupNotify=true\n",
            exec_quote(&target)
        );
        std::fs::write(apps.join(DESKTOP_FILE), desktop).map_err(|e| e.to_string())?;

        // Opcionales: refrescan las cachés si las herramientas existen.
        let _ = std::process::Command::new("update-desktop-database")
            .arg(&apps)
            .status();
        let _ = std::process::Command::new("gtk-update-icon-cache")
            .args(["-q", "-t", "-f"])
            .arg(data.join("icons/hicolor"))
            .status();
        Ok(())
    }

    pub fn answer(accept: bool) -> Result<(), String> {
        if accept {
            install()?;
        }
        save_choice(accept)
    }
}

/// ¿Hay que preguntar si añadir el launcher al menú? Siempre `false` fuera de un AppImage de Linux.
#[tauri::command]
pub fn appimage_menu_should_ask() -> bool {
    #[cfg(target_os = "linux")]
    return imp::should_ask();
    #[cfg(not(target_os = "linux"))]
    false
}

/// Guarda la elección y, si acepta, copia el AppImage y crea el acceso del menú.
#[tauri::command]
pub fn appimage_menu_answer(accept: bool) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    return imp::answer(accept);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = accept;
        Ok(())
    }
}
