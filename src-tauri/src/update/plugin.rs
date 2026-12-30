//! The versions of the updater plugin: the address and the key it trusts are the configuration's.
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tauri::AppHandle;
use tauri_plugin_updater::{Error, Update, UpdaterExt};

use super::agenda::{Failure, Offer, Source};

/// With no word from the server for this long, it is gone. No limit for a whole package: a slow connection is no failure.
const SILENCE: Duration = Duration::from_secs(60);

pub struct Published(pub AppHandle);

#[async_trait]
impl Source for Published {
    async fn check(&self) -> Result<Option<Arc<dyn Offer>>, Failure> {
        let builder = self.0.updater_builder().configure_client(|client| client.connect_timeout(SILENCE).read_timeout(SILENCE));
        #[cfg(feature = "control")]
        let builder = builder.endpoints(test_endpoint().into_iter().collect()).map_err(failure)?;
        let found = builder.build().map_err(failure)?.check().await.map_err(failure)?;
        Ok(found.map(|update| Arc::new(update) as Arc<dyn Offer>))
    }
}

/// `LINEA_UPDATER_URL` (control builds only): the only place a test's versions come from.
#[cfg(feature = "control")]
pub fn test_endpoint() -> Option<tauri::Url> {
    std::env::var("LINEA_UPDATER_URL").ok()?.parse().ok()
}

#[async_trait]
impl Offer for Update {
    fn version(&self) -> String {
        self.version.clone()
    }

    fn notes(&self) -> Option<String> {
        self.body.clone()
    }

    async fn download(&self, percent: &(dyn Fn(u8) + Send + Sync)) -> Result<Vec<u8>, Failure> {
        let mut got = 0u64;
        let chunk = |len: usize, total: Option<u64>| {
            got += len as u64;
            if let Some(total) = total.filter(|total| *total > 0) {
                percent((got.min(total) * 100 / total) as u8);
            }
        };
        Update::download(self, chunk, || ()).await.map_err(failure)
    }

    fn is_its_own(&self, package: &[u8]) -> bool {
        self.verify(package).is_ok()
    }

    fn install(&self, package: &[u8], restart: bool) -> Result<(), String> {
        self.clone().restart_after_install(restart).install(package).map_err(|error| error.to_string())
    }
}

fn failure(error: Error) -> Failure {
    let failure = match &error {
        Error::Minisign(_) | Error::Base64(_) | Error::SignatureUtf8(_) | Error::SignedVersionMismatch { .. } | Error::MissingSignedVersion => Failure::Signature,
        Error::Reqwest(error) if !error.is_decode() => Failure::Network,
        Error::Network(_) | Error::Io(_) => Failure::Network,
        _ => Failure::Manifest,
    };
    tracing::warn!(%error, "the new version did not come");
    failure
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_error_has_its_reason() {
        let mismatch = Error::SignedVersionMismatch { signed: "0.0.1".into(), announced: "9.0.0".into() };
        for (error, reason) in [
            (mismatch, Failure::Signature),
            (Error::MissingSignedVersion, Failure::Signature),
            (Error::Network("Download request failed with status: 404".into()), Failure::Network),
            (Error::ReleaseNotFound, Failure::Manifest),
            (Error::TargetsNotFound(vec![]), Failure::Manifest),
        ] {
            assert_eq!(failure(error), reason);
        }
    }
}
