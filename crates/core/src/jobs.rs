use std::sync::Mutex;

use tokio_util::sync::CancellationToken;

/// Tracks the latest translation job; starting a new one cancels the previous.
#[derive(Default)]
pub struct Jobs {
    current: Mutex<Option<(u64, CancellationToken)>>,
}

impl Jobs {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn start(&self, seq: u64) -> CancellationToken {
        let token = CancellationToken::new();
        let mut cur = self.current.lock().unwrap();
        if let Some((_, old)) = cur.replace((seq, token.clone())) {
            old.cancel();
        }
        token
    }

    pub fn cancel_all(&self) {
        if let Some((_, t)) = self.current.lock().unwrap().take() {
            t.cancel();
        }
    }
}
