//! Cherche sur GitHub une version plus récente. Rien n'est téléchargé : la
//! fenêtre propose seulement d'ouvrir la page des releases.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use eframe::egui;
use tokio::runtime::Handle;

const LATEST: &str = "https://api.github.com/repos/sk2001/Tunnel-Connect/releases/latest";
/// Adresse fixe : rien de ce que répond le serveur n'est ouvert.
pub const DOWNLOAD: &str = "https://github.com/sk2001/Tunnel-Connect/releases/latest";

/// La version plus récente, une fois trouvée.
pub type Found = Arc<Mutex<Option<String>>>;

pub fn check(runtime: &Handle, found: Found, context: egui::Context) {
    runtime.spawn(async move {
        // Sans réponse, on n'en parle pas : ce n'est qu'un avis.
        if let Ok(tag) = latest().await
            && let Some(version) = newer(&tag, env!("CARGO_PKG_VERSION"))
        {
            *found
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(version);
            context.request_repaint();
        }
    });
}

async fn latest() -> anyhow::Result<String> {
    // Échoue seulement si un fournisseur est déjà en place.
    std::sync::Arc::unwrap_or_clone(iroh_relay::tls::default_provider())
        .install_default()
        .ok();
    let client = reqwest::Client::builder()
        .user_agent(concat!("tunnel-connect/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(10))
        .build()?;
    let body = client
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let release: serde_json::Value = serde_json::from_slice(&body)?;
    let tag = release["tag_name"].as_str();
    Ok(tag.ok_or_else(|| anyhow::anyhow!("no tag"))?.to_owned())
}

/// `tag` s'il désigne une version après `current`.
fn newer(tag: &str, current: &str) -> Option<String> {
    let parse = |text: &str| -> Option<[u32; 3]> {
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
        let mut version = [0; 3];
        for number in &mut version {
            *number = parts.next()?.parse().ok()?;
        }
        parts.next().is_none().then_some(version)
    };
    let found = parse(tag)?;
    (found > parse(current)?).then(|| found.map(|n| n.to_string()).join("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "contacte GitHub"]
    async fn reads_the_latest_release() {
        let tag = latest().await.unwrap();
        assert!(newer(&tag, "0.0.0").is_some(), "{tag}");
    }

    #[test]
    fn compares_versions_by_number() {
        assert_eq!(newer("v2.0.10", "2.0.9"), Some("2.0.10".to_owned()));
        assert_eq!(newer("v2.0.0", "2.0.0"), None);
        assert_eq!(newer("v1.9.9", "2.0.0"), None);
        assert_eq!(newer("nightly", "2.0.0"), None);
    }
}
