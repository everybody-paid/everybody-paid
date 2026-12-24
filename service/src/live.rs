//! The pulse behind `/v1/live`: the follower beats when it has stored something new, and whoever watches
//! looks at what is addressed to him. Closing ends every stream, so that a stop is not held up.

use tokio::sync::watch;

/// Streams of all users together, and of one user.
pub const MOST: usize = 2_000;
pub const MOST_PER_USER: usize = 6;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Beat {
    pub count: u64,
    pub closing: bool,
}

pub struct Pulse(watch::Sender<Beat>);

impl Default for Pulse {
    fn default() -> Self {
        Pulse(watch::Sender::new(Beat::default()))
    }
}

impl Pulse {
    pub fn beat(&self) {
        self.0.send_modify(|b| b.count += 1);
    }

    pub fn close(&self) {
        self.0.send_modify(|b| b.closing = true);
    }

    pub fn listen(&self) -> watch::Receiver<Beat> {
        self.0.subscribe()
    }

    /// How many are watching: with somebody there the chain is read more often.
    pub fn watching(&self) -> usize {
        self.0.receiver_count()
    }
}
