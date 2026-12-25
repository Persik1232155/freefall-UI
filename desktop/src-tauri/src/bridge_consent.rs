use std::time::{Duration, Instant};

pub const REMOTE_CHALLENGE: &str = "opencode-remote-v1";
pub const CORE_CHALLENGE: &str = "freefall-core-v1";
const TTL: Duration = Duration::from_secs(90);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RemoteConsent {
    #[default]
    Idle,
    Pending(Instant),
    Accepted,
    Declined,
    Expired,
    Cancelled,
    Consumed,
}

pub struct RemotePermit(());

impl RemoteConsent {
    pub fn begin(&mut self, now: Instant) -> Result<(), &'static str> {
        if *self != Self::Idle { return Err("A remote consent challenge already exists."); }
        *self = Self::Pending(now.checked_add(TTL).ok_or("Could not set consent deadline.")?);
        Ok(())
    }

    pub fn poll(&mut self, now: Instant) -> Self {
        if matches!(*self, Self::Pending(deadline) if now >= deadline) { *self = Self::Expired; }
        *self
    }

    pub fn answer(&mut self, challenge: &str, accepted: bool, now: Instant) -> Result<(), &'static str> {
        if challenge != REMOTE_CHALLENGE || !matches!(self.poll(now), Self::Pending(_)) {
            return Err("No matching pending OpenCode sharing consent.");
        }
        *self = if accepted { Self::Accepted } else { Self::Declined };
        Ok(())
    }

    pub fn consume(&mut self) -> Result<RemotePermit, &'static str> {
        if *self != Self::Accepted { return Err("OpenCode sharing consent was not accepted."); }
        *self = Self::Consumed;
        Ok(RemotePermit(()))
    }

    pub fn cancel(&mut self) { if !matches!(*self, Self::Declined | Self::Expired) { *self = Self::Cancelled; } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn challenge_must_match_and_acceptance_is_one_shot() {
        let now=Instant::now();let mut latch=RemoteConsent::default();
        assert!(latch.answer(REMOTE_CHALLENGE,true,now).is_err());
        assert!(latch.consume().is_err());latch.begin(now).unwrap();
        assert!(latch.begin(now).is_err());assert!(latch.answer(CORE_CHALLENGE,true,now).is_err());
        assert!(latch.consume().is_err());latch.answer(REMOTE_CHALLENGE,true,now).unwrap();
        assert!(latch.answer(REMOTE_CHALLENGE,true,now).is_err());latch.consume().unwrap();
        assert!(latch.consume().is_err());assert!(latch.begin(now).is_err());
    }

    #[test]
    fn decline_timeout_and_stop_never_arm() {
        let now=Instant::now();let mut declined=RemoteConsent::default();declined.begin(now).unwrap();
        declined.answer(REMOTE_CHALLENGE,false,now).unwrap();assert_eq!(declined,RemoteConsent::Declined);assert!(declined.consume().is_err());
        let mut expired=RemoteConsent::default();expired.begin(now).unwrap();assert_eq!(expired.poll(now+TTL),RemoteConsent::Expired);
        assert!(expired.answer(REMOTE_CHALLENGE,true,now+TTL).is_err());assert!(expired.consume().is_err());
        let mut cancelled=RemoteConsent::default();cancelled.begin(now).unwrap();cancelled.cancel();
        assert!(cancelled.answer(REMOTE_CHALLENGE,true,now).is_err());assert!(cancelled.consume().is_err());
        let mut accepted=RemoteConsent::default();accepted.begin(now).unwrap();accepted.answer(REMOTE_CHALLENGE,true,now).unwrap();accepted.cancel();
        assert!(accepted.consume().is_err());
    }

    #[test]
    fn concurrent_answers_allow_only_one_transition() {
        let now=Instant::now();let latch=Arc::new(Mutex::new(RemoteConsent::default()));latch.lock().unwrap().begin(now).unwrap();
        let threads:Vec<_>=(0..8).map(|_|{let latch=latch.clone();std::thread::spawn(move||latch.lock().unwrap().answer(REMOTE_CHALLENGE,true,now).is_ok())}).collect();
        let successes=threads.into_iter().map(|t|t.join().unwrap()).filter(|ok|*ok).count();assert_eq!(successes,1);
        latch.lock().unwrap().consume().unwrap();assert!(latch.lock().unwrap().consume().is_err());
    }
}
