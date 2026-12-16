use serde::{Deserialize, Serialize};

use crate::Result;

pub const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VersionType {
    Release,
    Snapshot,
    OldBeta,
    OldAlpha,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionSummary {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: VersionType,
    pub url: String,
    pub sha1: String,
    pub release_time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Latest {
    pub release: String,
    pub snapshot: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionManifest {
    pub latest: Latest,
    pub versions: Vec<VersionSummary>,
}

impl VersionManifest {
    pub async fn fetch(http: &reqwest::Client) -> Result<Self> {
        Ok(http
            .get(MANIFEST_URL)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?)
    }

    pub fn find(&self, id: &str) -> Option<&VersionSummary> {
        self.versions.iter().find(|v| v.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_manifest() {
        let raw = r#"{"latest":{"release":"1.21.1","snapshot":"24w33a"},"versions":[
            {"id":"1.21.1","type":"release","url":"https://x/1.21.1.json","time":"t",
             "releaseTime":"2024-08-08T12:24:45+00:00","sha1":"abc","complianceLevel":1},
            {"id":"b1.7.3","type":"old_beta","url":"https://x/b.json","time":"t",
             "releaseTime":"2011-07-07T22:00:00+00:00","sha1":"def","complianceLevel":0}]}"#;
        let m: VersionManifest = serde_json::from_str(raw).unwrap();
        assert_eq!(m.latest.release, "1.21.1");
        assert_eq!(m.find("b1.7.3").unwrap().kind, VersionType::OldBeta);
    }
}
