use std::sync::Mutex;

/// Delivers every value to all current subscribers.
#[derive(Debug)]
pub(crate) struct Broadcast<T> {
    /// `None` once closed: no more values, and new subscribers get an ended stream.
    subscribers: Mutex<Option<Vec<flume::Sender<T>>>>,
}

impl<T: Clone> Broadcast<T> {
    pub(crate) fn new() -> Self {
        Self {
            subscribers: Mutex::new(Some(Vec::new())),
        }
    }

    pub(crate) fn subscribe(&self) -> flume::Receiver<T> {
        let (tx, rx) = flume::unbounded();
        if let Some(subscribers) = self.lock().as_mut() {
            subscribers.push(tx);
        }
        rx
    }

    pub(crate) fn send(&self, value: &T) {
        if let Some(subscribers) = self.lock().as_mut() {
            subscribers.retain(|tx| tx.send(value.clone()).is_ok());
        }
    }

    /// Ends every subscriber's stream.
    pub(crate) fn close(&self) {
        self.lock().take();
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Vec<flume::Sender<T>>>> {
        self.subscribers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_subscriber_gets_every_value_until_closed() {
        let broadcast = Broadcast::new();
        let (a, b) = (broadcast.subscribe(), broadcast.subscribe());
        broadcast.send(&1);
        drop(b);
        broadcast.send(&2);
        assert_eq!(a.try_iter().collect::<Vec<_>>(), [1, 2]);

        broadcast.close();
        assert!(a.recv().is_err());
        assert!(broadcast.subscribe().recv().is_err());
    }
}
