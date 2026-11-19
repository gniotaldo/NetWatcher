use std::time::{Instant, SystemTime};

#[derive(Clone, Debug)]
pub struct EventEnvelope<T> {
    pub occurred_at: SystemTime,
    pub monotonic_at: Instant,
    pub payload: T,
}

impl<T> EventEnvelope<T> {
    pub fn now(payload: T) -> Self {
        Self {
            occurred_at: SystemTime::now(),
            monotonic_at: Instant::now(),
            payload,
        }
    }
}
