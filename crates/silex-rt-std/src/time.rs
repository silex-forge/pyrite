//! Échéances du noyau, en nanosecondes de l'horloge monotone (logique
//! pure, essayée sur l'hôte et sous Miri).
//!
//! Basalte compte le temps en nanosecondes sur 64 bits (`clock_now`) et
//! prend des échéances absolues (`futex_wait`, `wait`), où `u64::MAX` veut
//! dire « aucune ». Une durée de `std` (`Duration`) va jusqu'à 2⁶⁴ s : elle
//! est saturée, jamais tronquée en silence vers une échéance plus proche.

use core::time::Duration;

/// Nanosecondes de `duration`, saturées à `u64::MAX`.
#[must_use]
pub fn duration_ns(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}

/// Échéance absolue `now + duration`, saturée à `u64::MAX` : une durée
/// qui dépasse l'horloge devient « aucune échéance », ce qui est son sens.
#[must_use]
pub fn deadline(now: u64, duration: Duration) -> u64 {
    now.saturating_add(duration_ns(duration))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_in_nanoseconds() {
        assert_eq!(duration_ns(Duration::ZERO), 0);
        assert_eq!(duration_ns(Duration::from_millis(10)), 10_000_000);
        assert_eq!(duration_ns(Duration::new(3, 7)), 3_000_000_007);
    }

    #[test]
    fn long_durations_saturate() {
        assert_eq!(duration_ns(Duration::MAX), u64::MAX);
        // 2⁶⁴ ns ≈ 584 ans : la première durée qui ne tient plus.
        assert_eq!(duration_ns(Duration::new(18_446_744_074, 0)), u64::MAX);
        assert_eq!(
            duration_ns(Duration::new(18_446_744_073, 709_551_615)),
            u64::MAX
        );
    }

    #[test]
    fn deadline_adds_and_saturates() {
        assert_eq!(deadline(5, Duration::from_nanos(7)), 12);
        assert_eq!(deadline(u64::MAX - 1, Duration::from_nanos(7)), u64::MAX);
        assert_eq!(deadline(1, Duration::MAX), u64::MAX);
        assert_eq!(deadline(42, Duration::ZERO), 42);
    }
}
