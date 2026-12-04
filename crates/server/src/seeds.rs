// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::Failure;

pub trait SeedSource: Send {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), Failure>;
}
#[derive(Default)]
pub struct OsSeeds;

impl SeedSource for OsSeeds {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), Failure> {
        for _ in 0..4 {
            openssl::rand::rand_bytes(out).map_err(|_| Failure::Reply)?;
            if out.iter().any(|b| *b != 0) {
                return Ok(());
            }
        }
        Err(Failure::Reply)
    }
}
pub struct FixedSeeds {
    label: u8,
    counter: u32,
}

impl FixedSeeds {
    pub fn new(label: u8) -> Self {
        Self { label, counter: 0 }
    }
}

impl SeedSource for FixedSeeds {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), Failure> {
        self.counter = self.counter.wrapping_add(1);
        let counter = self.counter.to_le_bytes();
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = (self.label ^ counter[i % 4] ^ (i as u8).wrapping_mul(31)) | 1;
        }
        Ok(())
    }
}

pub fn fresh<const N: usize>(source: &mut dyn SeedSource) -> Result<[u8; N], Failure> {
    let mut seed = [0; N];
    source.fill(&mut seed)?;
    Ok(seed)
}
#[derive(Default)]
pub struct OsRandom;

impl nfs_world::application::Random for OsRandom {
    fn next_u32(&mut self) -> u32 {
        let mut bytes = [0; 4];
        for _ in 0..4 {
            if openssl::rand::rand_bytes(&mut bytes).is_ok() && bytes != [0; 4] {
                break;
            }
        }
        u32::from_le_bytes(bytes)
    }
}

/// How many of the session's first injected words key its AI randomness:
/// the host draws exactly these during admission (engine token, challenge
/// and fresh word), before any world tick runs.
const SESSION_WORDS: usize = 3;

/// The first words a session draws from its injected random source, shared
/// between the transport (which draws them) and the AI (which is keyed by them).
#[derive(Clone, Debug, Default)]
pub struct SessionWords(std::sync::Arc<std::sync::Mutex<Vec<u32>>>);

impl SessionWords {
    fn push(&self, word: u32) {
        if let Ok(mut words) = self.0.lock()
            && words.len() < SESSION_WORDS
        {
            words.push(word);
        }
    }
    fn key(&self) -> u64 {
        let words = self.0.lock().map(|w| w.clone()).unwrap_or_default();
        words.iter().fold(0x6a09_e667_f3bc_c908, |key, &word| {
            mix(key ^ u64::from(word))
        })
    }
}

/// Forwards the session's injected source and keeps its first words.
pub struct Tapped {
    inner: Box<dyn nfs_world::application::Random + Send>,
    words: SessionWords,
}

impl Tapped {
    pub fn new(inner: Box<dyn nfs_world::application::Random + Send>, words: SessionWords) -> Self {
        Self { inner, words }
    }
}

impl nfs_world::application::Random for Tapped {
    fn next_u32(&mut self) -> u32 {
        let word = self.inner.next_u32();
        self.words.push(word);
        word
    }
}

/// Host AI randomness (roaming rivals, traffic), derived from the session's
/// injected words and the world clock instead of drawn from the OS.
///
/// The words are the ones the host puts on the wire during admission, so a
/// replay that injects a recorded session's words draws the same AI values.
/// A value is keyed by the world tick, not by a draw counter or the exact
/// millisecond, so it does not depend on how many loop passes ran before it
/// or on sub-tick jitter between a live pass and its replayed counterpart.
#[derive(Clone, Debug, Default)]
pub struct AiRandom {
    words: SessionWords,
}

/// Independent draws taken at the same world time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiStream {
    Rival = 1,
    TrafficStart = 2,
    TrafficCar = 3,
    /// Phone reminder delays (`net::players::active_invitations::reminders`).
    Reminder = 4,
    /// A drag human's burnout target (`waitforburnout` RandomFloat #80,
    /// `net::players::events::drag_race`).
    DragBurnout = 5,
}

impl AiRandom {
    pub fn new(words: SessionWords) -> Self {
        Self { words }
    }
    /// The value for `stream` in the world tick holding `now_ms`. `salt` tells
    /// draws of one stream within a tick apart (for example the population's
    /// size before a spawn).
    pub fn word(&self, now_ms: u64, stream: AiStream, salt: u64) -> u32 {
        let tick = now_ms / AI_TICK_MS;
        let value = mix(self.words.key() ^ mix(tick.rotate_left(8) ^ stream as u64) ^ mix(!salt));
        (value >> 32) as u32
    }
}

/// The world tick that keys AI draws (the world loop's 50 ms tick).
const AI_TICK_MS: u64 = 50;

/// SplitMix64 finalizer.
fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_words_follow_the_injected_session_words_and_the_clock() {
        use nfs_world::application::{Fixed, Random};
        let draw = |words: [u32; 3]| {
            let shared = SessionWords::default();
            let mut host = Tapped::new(Box::new(Fixed::new(words)), shared.clone());
            let drawn: Vec<u32> = (0..4).map(|_| host.next_u32()).collect();
            assert_eq!(drawn, [words[0], words[1], words[2], 0]);
            AiRandom::new(shared)
        };
        let a = draw([1, 2, 3]);
        let b = draw([1, 2, 3]);
        let c = draw([1, 2, 4]);
        for now in [0, 50, 1_000_000] {
            for stream in [
                AiStream::Rival,
                AiStream::TrafficStart,
                AiStream::TrafficCar,
            ] {
                // Same words and tick: the same value, however often drawn.
                assert_eq!(a.word(now, stream, 0), b.word(now, stream, 0));
                assert_eq!(a.word(now, stream, 0), a.word(now + 49, stream, 0));
                assert_ne!(a.word(now, stream, 0), a.word(now, stream, 1));
            }
            assert_ne!(
                a.word(now, AiStream::Rival, 0),
                c.word(now, AiStream::Rival, 0)
            );
            assert_ne!(
                a.word(now, AiStream::TrafficStart, 0),
                a.word(now, AiStream::TrafficCar, 0)
            );
        }
        assert_ne!(
            a.word(49, AiStream::Rival, 0),
            a.word(50, AiStream::Rival, 0)
        );
    }

    #[test]
    fn os_seeds_are_nonzero_and_differ() {
        let mut source = OsSeeds;
        let a: [u8; 48] = fresh(&mut source).unwrap();
        let b: [u8; 48] = fresh(&mut source).unwrap();
        assert!(a.iter().any(|v| *v != 0));
        assert_ne!(a, b);
    }

    #[test]
    fn fixed_seeds_repeat_per_label_and_never_zero() {
        let mut one = FixedSeeds::new(7);
        let mut two = FixedSeeds::new(7);
        let a: [u8; 16] = fresh(&mut one).unwrap();
        assert_eq!(a, fresh::<16>(&mut two).unwrap());
        assert!(a.iter().all(|v| *v != 0));
        assert_ne!(a, fresh::<16>(&mut one).unwrap());
    }
}
