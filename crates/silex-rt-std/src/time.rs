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

/// Échéance d'une attente de `std` (`futex_wait` de ses verrous) :
/// aucune sans durée, sinon `now + timeout` saturée, jamais 0 (que
/// Basalte lit « ne pas attendre » et rend `WouldBlock`, qu'on ne saurait
/// plus distinguer d'un réveil) : une durée nulle est une échéance passée.
#[must_use]
pub fn wait_deadline(now: u64, timeout: Option<Duration>) -> u64 {
    timeout.map_or(u64::MAX, |t| deadline(now, t).max(1))
}

/// Ce que `futex_wait` de `std` rend : faux seulement si l'échéance est
/// passée ; un réveil, un mot qui avait changé ou un refus du noyau rendent
/// vrai (réveil possiblement fallacieux, que les verrous de `std` savent
/// traiter : ils relisent leur mot).
#[must_use]
pub fn woken<E>(result: Result<(), E>, timed_out: impl Fn(&E) -> bool) -> bool {
    match result {
        Ok(()) => true,
        Err(e) => !timed_out(&e),
    }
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

    #[test]
    fn wait_deadline_is_never_zero() {
        assert_eq!(wait_deadline(100, None), u64::MAX);
        assert_eq!(wait_deadline(100, Some(Duration::from_nanos(5))), 105);
        assert_eq!(wait_deadline(0, Some(Duration::ZERO)), 1);
        assert_eq!(wait_deadline(7, Some(Duration::MAX)), u64::MAX);
    }

    #[test]
    fn only_the_deadline_means_not_woken() {
        let timed_out = |e: &&str| *e == "timed out";
        assert!(woken(Ok::<(), &str>(()), timed_out));
        assert!(!woken(Err("timed out"), timed_out));
        assert!(woken(Err("would block"), timed_out));
        assert!(woken(Err("anything else"), timed_out));
    }
}
