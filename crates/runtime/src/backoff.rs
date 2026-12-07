//! Crash-loop-aware restart policy.
//!
//! Ported behaviour from omp GUI `sidecar.ts`: exponential backoff per
//! consecutive failure, a stability window that resets the counter, and a hard
//! stop after too many consecutive failures.

use std::time::Duration;

/// Backoff parameters. Defaults follow `docs/architecture/implementation-notes.md` §5.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackoffPolicy {
    /// Delay before the first automatic restart.
    pub base: Duration,
    /// Ceiling for the exponential delay.
    pub max: Duration,
    /// A process alive this long is considered stable and resets the counter.
    pub stability_window: Duration,
    /// Consecutive failures after which automation gives up.
    pub max_consecutive_failures: u32,
}

impl Default for BackoffPolicy {
    fn default() -> Self {
        Self {
            base: Duration::from_millis(500),
            max: Duration::from_secs(30),
            stability_window: Duration::from_secs(60),
            max_consecutive_failures: 5,
        }
    }
}

/// Outcome of a supervised process exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartDecision {
    /// Restart after `delay`.
    Restart { delay: Duration },
    /// Stop restarting; surface a manual-retry state to the UI.
    GiveUp,
}

#[derive(Debug)]
pub struct Backoff {
    policy: BackoffPolicy,
    consecutive_failures: u32,
}

impl Backoff {
    pub fn new(policy: BackoffPolicy) -> Self {
        Self {
            policy,
            consecutive_failures: 0,
        }
    }

    pub fn policy(&self) -> BackoffPolicy {
        self.policy
    }

    pub fn consecutive_failures(&self) -> u32 {
        self.consecutive_failures
    }

    /// The process ran for `uptime`. Returns whether to restart, and when.
    pub fn on_exit(&mut self, uptime: Duration) -> RestartDecision {
        if uptime >= self.policy.stability_window {
            self.consecutive_failures = 0;
        }

        if self.consecutive_failures >= self.policy.max_consecutive_failures {
            return RestartDecision::GiveUp;
        }

        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        RestartDecision::Restart {
            delay: self.delay_for(self.consecutive_failures),
        }
    }

    /// Successful manual restart resets the loop-protection state.
    pub fn reset(&mut self) {
        self.consecutive_failures = 0;
    }

    /// `base * 2^(failures - 1)`, clamped to `max`.
    fn delay_for(&self, failures: u32) -> Duration {
        let exponent = failures.saturating_sub(1).min(31);
        let multiplier = 1u32.checked_shl(exponent).unwrap_or(u32::MAX);
        self.policy
            .base
            .saturating_mul(multiplier)
            .min(self.policy.max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn backoff() -> Backoff {
        Backoff::new(BackoffPolicy {
            base: Duration::from_millis(500),
            max: Duration::from_secs(30),
            stability_window: Duration::from_secs(60),
            max_consecutive_failures: 5,
        })
    }

    #[test]
    fn delay_doubles_on_consecutive_failures() {
        let mut b = backoff();
        let delays: Vec<Duration> = (0..4)
            .map(|_| match b.on_exit(Duration::from_secs(1)) {
                RestartDecision::Restart { delay } => delay,
                RestartDecision::GiveUp => panic!("should not give up yet"),
            })
            .collect();
        assert_eq!(
            delays,
            vec![
                Duration::from_millis(500),
                Duration::from_millis(1000),
                Duration::from_millis(2000),
                Duration::from_millis(4000),
            ]
        );
    }

    #[test]
    fn delay_is_clamped_to_max() {
        let mut b = backoff();
        let mut last = Duration::ZERO;
        for _ in 0..5 {
            if let RestartDecision::Restart { delay } = b.on_exit(Duration::from_secs(1)) {
                last = delay;
            }
        }
        assert_eq!(last, Duration::from_secs(8));

        let mut b = Backoff::new(BackoffPolicy {
            base: Duration::from_secs(10),
            max: Duration::from_secs(30),
            ..BackoffPolicy::default()
        });
        assert_eq!(
            b.on_exit(Duration::from_secs(1)),
            RestartDecision::Restart {
                delay: Duration::from_secs(10)
            }
        );
        assert_eq!(
            b.on_exit(Duration::from_secs(1)),
            RestartDecision::Restart {
                delay: Duration::from_secs(20)
            }
        );
        assert_eq!(
            b.on_exit(Duration::from_secs(1)),
            RestartDecision::Restart {
                delay: Duration::from_secs(30)
            }
        );
    }

    #[test]
    fn stable_run_resets_the_counter() {
        let mut b = backoff();
        b.on_exit(Duration::from_secs(1));
        b.on_exit(Duration::from_secs(1));
        assert_eq!(b.consecutive_failures(), 2);

        assert_eq!(
            b.on_exit(Duration::from_secs(61)),
            RestartDecision::Restart {
                delay: Duration::from_millis(500)
            }
        );
        assert_eq!(b.consecutive_failures(), 1);
    }

    #[test]
    fn gives_up_after_max_consecutive_failures() {
        let mut b = backoff();
        for _ in 0..5 {
            assert!(matches!(
                b.on_exit(Duration::from_millis(1)),
                RestartDecision::Restart { .. }
            ));
        }
        assert_eq!(b.on_exit(Duration::from_millis(1)), RestartDecision::GiveUp);
    }

    #[test]
    fn manual_reset_clears_the_loop() {
        let mut b = backoff();
        for _ in 0..5 {
            b.on_exit(Duration::from_millis(1));
        }
        b.reset();
        assert!(matches!(
            b.on_exit(Duration::from_millis(1)),
            RestartDecision::Restart { .. }
        ));
    }
}
