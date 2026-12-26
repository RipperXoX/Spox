//! Stops the music after a while. It lives here because the window, and every timer in it, goes
//! away when Spox is closed to the tray.

use std::future::Future;
use std::sync::Mutex;
use std::time::Duration;
use tauri::async_runtime::JoinHandle;

#[derive(Default)]
pub struct SleepTimer(Mutex<Option<Running>>);

struct Running {
    /// Unix time in milliseconds.
    ends_at: i64,
    task: JoinHandle<()>,
}

impl SleepTimer {
    /// Replaces the timer that runs. Returns when the new one ends.
    pub fn start(&self, length: Duration, then: impl Future<Output = ()> + Send + 'static) -> i64 {
        let ends_at = chrono::Utc::now().timestamp_millis() + length.as_millis() as i64;
        let task = tauri::async_runtime::spawn(async move {
            tokio::time::sleep(length).await;
            then.await;
        });
        self.replace(Some(Running { ends_at, task }));
        ends_at
    }

    pub fn stop(&self) {
        self.replace(None);
    }

    pub fn ends_at(&self) -> Option<i64> {
        let ends_at = self.0.lock().ok()?.as_ref()?.ends_at;
        (ends_at > chrono::Utc::now().timestamp_millis()).then_some(ends_at)
    }

    fn replace(&self, next: Option<Running>) {
        let Ok(mut running) = self.0.lock() else { return };
        if let Some(old) = std::mem::replace(&mut *running, next) {
            old.task.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::sync::Arc;

    #[test]
    fn a_new_timer_replaces_the_old_one_and_a_stopped_one_never_ends() {
        let ended = Arc::new(AtomicU8::new(0));
        let mark = |value: u8| {
            let ended = Arc::clone(&ended);
            async move {
                ended.fetch_add(value, Ordering::Relaxed);
            }
        };
        let timer = SleepTimer::default();
        assert!(timer.ends_at().is_none());
        timer.start(Duration::from_millis(30), mark(1));
        timer.start(Duration::from_millis(60), mark(2));
        assert!(timer.ends_at().is_some());
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(ended.load(Ordering::Relaxed), 2);
        assert!(timer.ends_at().is_none());

        timer.start(Duration::from_millis(50), mark(4));
        timer.stop();
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(ended.load(Ordering::Relaxed), 2);
    }
}
