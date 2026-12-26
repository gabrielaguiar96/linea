use std::sync::Arc;

use tokio::sync::Notify;

/// Rung when there is something new to show, so that whoever shows it (the app's ticker) looks now and not at its next turn.
/// Rung many times while nobody waits, it is heard once.
#[derive(Clone, Default)]
pub struct Bell(Arc<Notify>);

impl Bell {
    pub fn ring(&self) {
        self.0.notify_one();
    }

    pub async fn rung(&self) {
        self.0.notified().await;
    }
}
