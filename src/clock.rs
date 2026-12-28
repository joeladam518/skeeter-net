//! "What time is it?", behind a trait so tests can choose.

use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) trait Clock {
    /// Unix time in seconds.
    fn now(&self) -> u64;
}

/// The real clock.
pub(crate) struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}

#[cfg(test)]
pub(crate) mod fake {
    use std::cell::Cell;
    use std::rc::Rc;

    /// A clock tests can move. Clones share the same time.
    #[derive(Clone)]
    pub(crate) struct FakeClock(pub Rc<Cell<u64>>);

    impl FakeClock {
        pub(crate) fn at(t: u64) -> Self {
            FakeClock(Rc::new(Cell::new(t)))
        }

        pub(crate) fn advance(&self, secs: u64) {
            self.0.set(self.0.get() + secs);
        }
    }

    impl super::Clock for FakeClock {
        fn now(&self) -> u64 {
            self.0.get()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakeClock;
    use super::*;

    #[test]
    fn the_system_clock_is_after_2025() {
        assert!(SystemClock.now() > 1_735_689_600);
    }

    #[test]
    fn fake_clock_clones_share_the_time() {
        let test_handle = FakeClock::at(1000);
        let plugins_copy: Box<dyn Clock> = Box::new(test_handle.clone());
        test_handle.advance(60);
        assert_eq!(plugins_copy.now(), 1060);
    }
}
