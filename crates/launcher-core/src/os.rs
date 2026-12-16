//! Cómo llama Mojang a cada sistema y arquitectura.

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsName {
    Windows,
    Osx,
    Linux,
}

impl OsName {
    pub fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::Osx
        } else {
            Self::Linux
        }
    }

    /// Nombre que usan las reglas de los JSON de versión.
    pub fn mojang_name(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Osx => "osx",
            Self::Linux => "linux",
        }
    }

    pub fn classpath_separator(self) -> &'static str {
        if self == Self::Windows { ";" } else { ":" }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arch {
    X86,
    X86_64,
    Arm64,
}

impl Arch {
    pub fn current() -> Self {
        match std::env::consts::ARCH {
            "x86" => Self::X86,
            "aarch64" => Self::Arm64,
            _ => Self::X86_64,
        }
    }

    /// Valor de `${arch}` en los clasificadores de nativos antiguos.
    pub fn bits(self) -> &'static str {
        if self == Self::X86 { "32" } else { "64" }
    }
}

/// Entorno contra el que se evalúan las reglas (`rules`) de Mojang.
#[derive(Debug, Clone)]
pub struct Env {
    pub os: OsName,
    pub arch: Arch,
    /// `is_demo_user`, `has_custom_resolution`, `has_quick_plays_support`...
    pub features: HashMap<String, bool>,
}

impl Env {
    pub fn current() -> Self {
        Self {
            os: OsName::current(),
            arch: Arch::current(),
            features: HashMap::new(),
        }
    }

    pub fn feature(&self, name: &str) -> bool {
        self.features.get(name).copied().unwrap_or(false)
    }

    /// Clave de plataforma del manifiesto de runtimes de Java de Mojang.
    pub fn java_platform(&self) -> Option<&'static str> {
        Some(match (self.os, self.arch) {
            (OsName::Linux, Arch::X86_64) => "linux",
            (OsName::Linux, Arch::X86) => "linux-i386",
            (OsName::Osx, Arch::X86_64) => "mac-os",
            (OsName::Osx, Arch::Arm64) => "mac-os-arm64",
            (OsName::Windows, Arch::X86_64) => "windows-x64",
            (OsName::Windows, Arch::X86) => "windows-x86",
            (OsName::Windows, Arch::Arm64) => "windows-arm64",
            _ => return None,
        })
    }
}
