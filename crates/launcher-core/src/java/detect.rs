//! Busca Javas ya instalados en el sistema para poder reutilizarlos.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;

use crate::os::{Arch, OsName};

/// Un Java instalado, con lo que dice de sí mismo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JavaInfo {
    /// Ruta al ejecutable `java`.
    pub path: PathBuf,
    /// Versión principal: 8, 17, 21...
    pub major: u32,
    /// Versión completa (`17.0.9`, `1.8.0_392`).
    pub version: String,
    /// `None` si no se reconoce la arquitectura.
    #[serde(skip)]
    pub arch: Option<Arch>,
    pub vendor: Option<String>,
}

/// Versión principal a partir de `java.version`: `1.8.0_392` -> 8, `17.0.9` -> 17, `21-ea` -> 21.
pub fn parse_major(version: &str) -> Option<u32> {
    let mut parts = version.split(['.', '-', '+', '_']);
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 {
        parts.next()?.parse().ok()
    } else {
        Some(first)
    }
}

pub fn parse_arch(s: &str) -> Option<Arch> {
    match s.trim() {
        "amd64" | "x86_64" | "x64" => Some(Arch::X86_64),
        "aarch64" | "arm64" => Some(Arch::Arm64),
        "x86" | "i386" | "i686" => Some(Arch::X86),
        _ => None,
    }
}

/// Interpreta la salida de `java -XshowSettings:properties -version`.
pub fn parse_properties(path: &Path, output: &str) -> Option<JavaInfo> {
    let prop = |key: &str| {
        output.lines().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            (k.trim() == key).then(|| v.trim().to_owned())
        })
    };
    let version = prop("java.version")?;
    Some(JavaInfo {
        path: path.to_path_buf(),
        major: parse_major(&version)?,
        arch: prop("os.arch").and_then(|a| parse_arch(&a)),
        vendor: prop("java.vendor").filter(|v| !v.is_empty()),
        version,
    })
}

/// Ejecuta `java` y lee su versión. `None` si no arranca o no es un Java.
pub async fn probe(path: &Path) -> Option<JavaInfo> {
    let mut cmd = tokio::process::Command::new(path);
    cmd.args(["-XshowSettings:properties", "-version"])
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        // No abrir una ventana de consola por cada Java que se prueba.
        cmd.creation_flags(0x0800_0000);
    }
    let out = tokio::time::timeout(Duration::from_secs(10), cmd.output())
        .await
        .ok()?
        .ok()?;
    // Los datos salen por stderr, pero según el Java pueden salir por stdout.
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    parse_properties(path, &text)
}

pub fn exe_name(os: OsName) -> &'static str {
    if os == OsName::Windows {
        "java.exe"
    } else {
        "java"
    }
}

/// `home/bin/java` si existe.
pub fn exe_in_home(home: &Path, os: OsName) -> Option<PathBuf> {
    let exe = home.join("bin").join(exe_name(os));
    exe.is_file().then_some(exe)
}

/// Dónde se instalan los Java en cada sistema. Cada carpeta contiene un Java por subcarpeta.
pub fn search_roots(
    os: OsName,
    home: Option<&Path>,
    env: &dyn Fn(&str) -> Option<PathBuf>,
) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(h) = home {
        roots.extend([
            h.join(".jdks"),
            h.join(".sdkman/candidates/java"),
            h.join(".asdf/installs/java"),
            h.join(".local/share/mise/installs/java"),
        ]);
    }
    match os {
        OsName::Linux => roots.extend(
            [
                "/usr/lib/jvm",
                "/usr/lib64/jvm",
                "/usr/java",
                "/opt/java",
                "/opt/jdks",
            ]
            .map(PathBuf::from),
        ),
        OsName::Osx => {
            roots.extend(
                [
                    "/Library/Java/JavaVirtualMachines",
                    "/opt/homebrew/opt",
                    "/usr/local/opt",
                ]
                .map(PathBuf::from),
            );
            if let Some(h) = home {
                roots.push(h.join("Library/Java/JavaVirtualMachines"));
            }
        }
        OsName::Windows => {
            const VENDORS: [&str; 9] = [
                "Java",
                "Eclipse Adoptium",
                "Eclipse Foundation",
                "Microsoft",
                "Zulu",
                "Amazon Corretto",
                "BellSoft",
                "Semeru",
                "AdoptOpenJDK",
            ];
            for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
                if let Some(pf) = env(var) {
                    roots.extend(VENDORS.iter().map(|v| pf.join(v)));
                }
            }
            if let Some(local) = env("LOCALAPPDATA") {
                roots.push(local.join("Programs").join("Eclipse Adoptium"));
            }
        }
    }
    roots
}

/// Carpetas «home» (con `bin/java` dentro) que cuelgan de `roots`.
pub fn homes_under(roots: &[PathBuf], os: OsName) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        let mut children: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        children.sort();
        for c in children {
            // `.jdk` de macOS y el `openjdk` de Homebrew guardan el Java más adentro.
            for sub in ["", "Contents/Home", "libexec/openjdk.jdk/Contents/Home"] {
                let h = if sub.is_empty() {
                    c.clone()
                } else {
                    c.join(sub)
                };
                if exe_in_home(&h, os).is_some() {
                    out.push(h);
                    break;
                }
            }
        }
    }
    out
}

/// Ejecutables `java` candidatos: `JAVA_HOME`, las carpetas habituales y el `PATH`.
pub fn candidates(
    os: OsName,
    home: Option<&Path>,
    env: &dyn Fn(&str) -> Option<PathBuf>,
) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    if let Some(jh) = env("JAVA_HOME")
        && let Some(exe) = exe_in_home(&jh, os)
    {
        found.push(exe);
    }
    found.extend(
        homes_under(&search_roots(os, home, env), os)
            .iter()
            .filter_map(|h| exe_in_home(h, os)),
    );
    if let Some(path) = env("PATH") {
        for dir in std::env::split_paths(OsStr::new(&path)) {
            let exe = dir.join(exe_name(os));
            if exe.is_file() {
                found.push(exe);
            }
        }
    }
    // Sin repetidos (symlinks como `default-java` o `java` en el PATH apuntan al mismo).
    let mut seen = HashSet::new();
    found.retain(|p| seen.insert(std::fs::canonicalize(p).unwrap_or_else(|_| p.clone())));
    found
}

/// Todos los Javas del sistema que funcionan, ordenados de mayor a menor versión.
pub async fn detect_system() -> Vec<JavaInfo> {
    let os = OsName::current();
    let home = directories::BaseDirs::new().map(|d| d.home_dir().to_path_buf());
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let paths = candidates(os, home.as_deref(), &env);
    let probes = futures::future::join_all(paths.iter().map(|p| probe(p))).await;
    let mut list: Vec<JavaInfo> = probes.into_iter().flatten().collect();
    // Dos rutas pueden ser el mismo Java (p. ej. enlace en /usr/bin): quedarse con una.
    let mut seen = HashSet::new();
    list.retain(|j| {
        seen.insert((
            j.major,
            j.version.clone(),
            j.vendor.clone(),
            j.arch.map(|a| a as u8),
        ))
    });
    list.sort_by(|a, b| b.major.cmp(&a.major).then_with(|| a.path.cmp(&b.path)));
    list
}

/// En Windows `javaw.exe` no abre una ventana de consola; en el resto, la misma ruta.
pub fn windowed(path: &Path, os: OsName) -> PathBuf {
    if os == OsName::Windows {
        let w = path.with_file_name("javaw.exe");
        if w.is_file() {
            return w;
        }
    }
    path.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    const JAVA17: &str = "Property settings:\n    java.home = /usr/lib/jvm/temurin-17\n    java.vendor = Eclipse Adoptium\n    java.version = 17.0.9\n    os.arch = amd64\n\nopenjdk version \"17.0.9\" 2023-10-17\n";

    #[test]
    fn parses_major_versions() {
        assert_eq!(parse_major("1.8.0_392"), Some(8));
        assert_eq!(parse_major("17.0.9"), Some(17));
        assert_eq!(parse_major("21"), Some(21));
        assert_eq!(parse_major("25-ea"), Some(25));
        assert_eq!(parse_major("11.0.2+9"), Some(11));
        assert_eq!(parse_major("basura"), None);
    }

    #[test]
    fn parses_settings_output() {
        let j = parse_properties(Path::new("/x/java"), JAVA17).unwrap();
        assert_eq!(j.major, 17);
        assert_eq!(j.version, "17.0.9");
        assert_eq!(j.arch, Some(Arch::X86_64));
        assert_eq!(j.vendor.as_deref(), Some("Eclipse Adoptium"));
        assert!(parse_properties(Path::new("/x/java"), "bash: java: not found").is_none());
        let old = "    java.version = 1.8.0_392\n    os.arch = aarch64\n";
        let j = parse_properties(Path::new("j"), old).unwrap();
        assert_eq!((j.major, j.arch), (8, Some(Arch::Arm64)));
    }

    fn fake_home(root: &Path, name: &str) -> PathBuf {
        let h = root.join(name);
        std::fs::create_dir_all(h.join("bin")).unwrap();
        std::fs::write(h.join("bin/java"), b"").unwrap();
        h
    }

    #[test]
    fn finds_homes_in_known_roots() {
        let tmp = tempfile::tempdir().unwrap();
        let jvm = tmp.path().join("jvm");
        fake_home(&jvm, "temurin-17");
        fake_home(&jvm, "temurin-21");
        std::fs::create_dir_all(jvm.join("vacio")).unwrap();
        // formato `.jdk` de macOS
        fake_home(&jvm.join("zulu-8.jdk"), "Contents/Home");
        let homes = homes_under(&[jvm.clone(), tmp.path().join("no-existe")], OsName::Linux);
        assert_eq!(
            homes,
            [
                jvm.join("temurin-17"),
                jvm.join("temurin-21"),
                jvm.join("zulu-8.jdk/Contents/Home"),
            ]
        );
    }

    #[test]
    fn candidates_include_java_home_and_path_without_duplicates() {
        let tmp = tempfile::tempdir().unwrap();
        let h = fake_home(tmp.path(), "jdk");
        let other = fake_home(tmp.path(), "otro");
        let path = std::env::join_paths([h.join("bin"), other.join("bin")]).unwrap();
        let env = |k: &str| match k {
            "JAVA_HOME" => Some(h.clone()),
            "PATH" => Some(PathBuf::from(&path)),
            _ => None,
        };
        // (además salen los Java reales de esta máquina: solo se miran los de la prueba)
        let list: Vec<_> = candidates(OsName::Linux, None, &env)
            .into_iter()
            .filter(|p| p.starts_with(tmp.path()))
            .collect();
        assert_eq!(list, [h.join("bin/java"), other.join("bin/java")]);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn probes_a_real_executable() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("java");
        std::fs::write(
            &exe,
            "#!/bin/sh\necho '    java.version = 21.0.1' >&2\necho '    os.arch = amd64' >&2\n",
        )
        .unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let info = probe(&exe).await.unwrap();
        assert_eq!((info.major, info.arch), (21, Some(Arch::X86_64)));
        assert!(probe(&tmp.path().join("nada")).await.is_none());
    }
}
