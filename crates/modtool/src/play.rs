//! Sounds heard: one at a time, by Windows, from memory.

use hp2::audio::Pcm;
use parking_lot::Mutex;
use std::time::Instant;

/// The one heard now: its number, and its bytes, which Windows reads while it plays.
static NOW: Mutex<(u64, Vec<u8>)> = Mutex::new((0, Vec::new()));

/// The checks hear nothing: only the clock runs.
#[cfg(any(test, feature = "check"))]
fn windows(_: Option<&[u8]>) {}
#[cfg(not(any(test, feature = "check")))]
fn windows(wav: Option<&[u8]>) {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    // SAFETY: the bytes stay in NOW, unchanged, until another sound is played or this one is stopped
    unsafe {
        match wav {
            Some(b) => PlaySoundW(b.as_ptr().cast(), std::ptr::null_mut(), SND_ASYNC | SND_MEMORY | SND_NODEFAULT),
            None => PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0),
        };
    }
}

/// A sound that was started.
#[derive(Clone, Debug)]
pub struct Playing {
    id: u64,
    since: Instant,
    from: f64,
    lasts: f64,
}
/// The sound from a second of it on, instead of the one heard.
pub fn play(p: &Pcm, from: f64) -> Playing {
    let first = ((from.max(0.0) * p.rate as f64) as usize).min(p.len());
    let part = Pcm::new(p.ch, p.rate, p.data[first * p.ch..].to_vec());
    let mut now = NOW.lock();
    windows(None);
    *now = (now.0 + 1, part.wav());
    windows(Some(&now.1));
    Playing { id: now.0, since: Instant::now(), from: first as f64 / p.rate.max(1) as f64, lasts: part.seconds() }
}
impl Playing {
    /// The second it is at; none: it is over, or another one is heard.
    pub fn at(&self) -> Option<f64> {
        let gone = self.since.elapsed().as_secs_f64();
        (gone < self.lasts && NOW.lock().0 == self.id).then_some(self.from + gone)
    }
    pub fn stop(&self) {
        let mut now = NOW.lock();
        if now.0 == self.id {
            windows(None);
            *now = (now.0 + 1, Vec::new());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_sound_is_heard_at_a_time() {
        let p = Pcm::new(2, 1000, vec![0; 8000]);
        let a = play(&p, 1.5);
        assert!(a.at().is_some_and(|t| (1.5..2.0).contains(&t)));
        let b = play(&p, 0.0);
        assert!(a.at().is_none() && b.at().is_some());
        a.stop();
        assert!(b.at().is_some(), "only its own");
        b.stop();
        assert!(b.at().is_none());
        assert!(play(&p, 9.0).at().is_none(), "nothing left of it");
    }
}
