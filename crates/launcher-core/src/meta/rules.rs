use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::os::Env;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RuleAction {
    Allow,
    Disallow,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OsRule {
    pub name: Option<String>,
    pub arch: Option<String>,
    /// Regex sobre la versión del sistema. Se ignora: solo afecta a detalles de Windows 10.
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub action: RuleAction,
    pub os: Option<OsRule>,
    #[serde(default)]
    pub features: HashMap<String, bool>,
}

impl Rule {
    fn matches(&self, env: &Env) -> bool {
        if let Some(os) = &self.os {
            if os
                .name
                .as_deref()
                .is_some_and(|n| n != env.os.mojang_name())
            {
                return false;
            }
            if let Some(arch) = os.arch.as_deref() {
                let ours = match env.arch {
                    crate::os::Arch::X86 => "x86",
                    crate::os::Arch::X86_64 => "x86_64",
                    crate::os::Arch::Arm64 => "arm64",
                };
                if arch != ours {
                    return false;
                }
            }
        }
        self.features.iter().all(|(k, v)| env.feature(k) == *v)
    }
}

/// Sin reglas se permite; con reglas, gana la última que encaje (por defecto, no).
pub fn allowed(rules: &[Rule], env: &Env) -> bool {
    if rules.is_empty() {
        return true;
    }
    rules
        .iter()
        .rfind(|r| r.matches(env))
        .is_some_and(|r| r.action == RuleAction::Allow)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::{Arch, OsName};

    fn env(os: OsName) -> Env {
        Env {
            os,
            arch: Arch::X86_64,
            features: HashMap::new(),
        }
    }

    fn rules(raw: &str) -> Vec<Rule> {
        serde_json::from_str(raw).unwrap()
    }

    #[test]
    fn allow_all_but_osx() {
        let r = rules(r#"[{"action":"allow"},{"action":"disallow","os":{"name":"osx"}}]"#);
        assert!(allowed(&r, &env(OsName::Linux)));
        assert!(!allowed(&r, &env(OsName::Osx)));
    }

    #[test]
    fn only_on_linux() {
        let r = rules(r#"[{"action":"allow","os":{"name":"linux"}}]"#);
        assert!(allowed(&r, &env(OsName::Linux)));
        assert!(!allowed(&r, &env(OsName::Windows)));
    }

    #[test]
    fn features_default_to_false() {
        let r = rules(r#"[{"action":"allow","features":{"is_demo_user":true}}]"#);
        let mut e = env(OsName::Linux);
        assert!(!allowed(&r, &e));
        e.features.insert("is_demo_user".into(), true);
        assert!(allowed(&r, &e));
    }

    #[test]
    fn arch_rule() {
        let r = rules(r#"[{"action":"allow","os":{"arch":"x86"}}]"#);
        assert!(!allowed(&r, &env(OsName::Windows)));
    }
}
