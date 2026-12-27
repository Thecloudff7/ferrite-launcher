//! Reconoce el modpack de una instancia para ponerle su logo cuando no trajo ninguno.

use crate::instance::{Instance, InstanceManager, PackSource};

/// Modpacks conocidos: su `slug` en CurseForge y las palabras con las que se los nombra.
/// Gana el primero que encaje, así que los derivados van antes que el pack del que salen.
const KNOWN: &[(&str, &[&str])] = &[
    (
        "gt-new-horizons",
        &["gtnh", "gt new horizons", "gregtech new horizons"],
    ),
    (
        "all-the-mods-10-sky",
        &["all the mods 10 to the sky", "atm10 to the sky", "atm10sky"],
    ),
    (
        "all-the-mods-9-to-the-sky",
        &["all the mods 9 to the sky", "atm9 to the sky", "atm9sky"],
    ),
    ("all-the-mods-10", &["all the mods 10", "atm10", "atm 10"]),
    ("all-the-mods-9", &["all the mods 9", "atm9", "atm 9"]),
    ("all-the-mods-8", &["all the mods 8", "atm8", "atm 8"]),
    ("rlcraft-dregora", &["rlcraft dregora"]),
    ("rlcraft", &["rlcraft"]),
    ("skyfactory-4", &["skyfactory 4", "sky factory 4"]),
];

/// `slug` de CurseForge del modpack que nombra `name`, si es uno conocido. Solo cuentan
/// palabras enteras: «CGI: GTNH 2.9.2» sí, «gtnhx» no.
pub fn known_slug(name: &str) -> Option<&'static str> {
    let words: Vec<String> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let text = format!(" {} ", words.join(" "));
    KNOWN
        .iter()
        .find(|(_, names)| names.iter().any(|n| text.contains(&format!(" {n} "))))
        .map(|(slug, _)| *slug)
}

/// Las dos salieron del mismo modpack, aunque sea en versiones distintas.
fn same_pack(a: &Instance, b: &Instance) -> bool {
    let same_source = match (&a.source, &b.source) {
        (
            Some(PackSource::Modrinth { project_id: x, .. }),
            Some(PackSource::Modrinth { project_id: y, .. }),
        ) => x == y,
        (
            Some(PackSource::Curseforge { mod_id: x, .. }),
            Some(PackSource::Curseforge { mod_id: y, .. }),
        ) => x == y,
        _ => false,
    };
    same_source || known_slug(&a.name).is_some_and(|s| known_slug(&b.name) == Some(s))
}

/// Logo de otra instancia del mismo modpack que ya lo tenga.
pub async fn sibling_icon(instances: &InstanceManager, inst: &Instance) -> Option<Vec<u8>> {
    for other in instances.list().await.ok()? {
        if other.id != inst.id
            && same_pack(inst, &other)
            && let Some(icon) = instances.original_icon(&other.id).await
        {
            return Some(icon);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n0000";

    #[test]
    fn recognizes_packs_by_name() {
        for name in [
            "CGI: GTNH 2.9.2",
            "GT New Horizons",
            "GT New Horizons (copia)",
            "GT-New-Horizons-2.8.4",
        ] {
            assert_eq!(known_slug(name), Some("gt-new-horizons"), "{name}");
        }
        assert_eq!(known_slug("All the Mods 10 8.8"), Some("all-the-mods-10"));
        assert_eq!(
            known_slug("All the Mods 10: To the Sky"),
            Some("all-the-mods-10-sky")
        );
        for name in ["Survival", "gtnhx", "All the Mods 100", ""] {
            assert_eq!(known_slug(name), None, "{name}");
        }
    }

    #[tokio::test]
    async fn borrows_the_logo_only_from_the_same_pack() {
        let tmp = tempfile::tempdir().unwrap();
        let m = InstanceManager::new(tmp.path());
        let new = async |name: &str| m.create(name, "1.7.10", None, None).await.unwrap();
        let with_logo = new("CGI: GTNH 2.9.2").await;
        m.set_icon(&with_logo.id, PNG).await.unwrap();

        let same = new("GT New Horizons").await;
        assert_eq!(sibling_icon(&m, &same).await.as_deref(), Some(PNG));
        let other = new("Survival").await;
        assert_eq!(sibling_icon(&m, &other).await, None);
    }

    #[test]
    fn same_source_is_the_same_pack() {
        let inst = |mod_id| -> Instance {
            serde_json::from_value(serde_json::json!({
                "id": "x", "name": "Mi pack", "version": "1.20.1", "created_at": 0,
                "source": { "platform": "curseforge", "mod_id": mod_id, "file_id": 1 }
            }))
            .unwrap()
        };
        assert!(same_pack(&inst(7), &inst(7)));
        assert!(!same_pack(&inst(7), &inst(8)));
    }
}
