//! The CD music. The game plays tracks through MCI, volume through the aux device, and looks every 10 s whether a
//! track has ended (43b0e0). Here the CD is the folder `Music` (`Track02.flac` on), played through waveOut, and a
//! track that is to repeat goes on at once.

use crate::{get, log, put};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;
use windows::Win32::Media::Audio::*;

const RATE: u64 = 44100;
/// Frames in a buffer, buffers waiting: a quarter of a second.
const FRAMES: usize = 2205;
const BUFFERS: usize = 5;

/// 0 to FFFFh, as the game's slider sets it.
static VOLUME: AtomicU32 = AtomicU32::new(0xffff);
/// Whether the game is in front (else the music is silent, as the sounds are).
pub static FRONT: AtomicBool = AtomicBool::new(true);
static PLAYING: AtomicBool = AtomicBool::new(false);
/// Track, and the frame in it that is heard.
static TRACK: AtomicU32 = AtomicU32::new(0);
static AT: AtomicU32 = AtomicU32::new(0);
static PLAYER: Mutex<Option<Sender<Option<Song>>>> = Mutex::new(None);

struct Song {
    track: u32,
    from: u64,
    again: bool,
}

/// None: silence.
fn order(song: Option<Song>) {
    PLAYING.store(song.is_some(), Relaxed);
    if let Some(s) = &song {
        TRACK.store(s.track, Relaxed);
        AT.store(s.from as u32, Relaxed);
    }
    let mut player = PLAYER.lock().unwrap_or_else(|e| e.into_inner());
    let to = player.get_or_insert_with(|| {
        let (to, orders) = channel();
        std::thread::spawn(move || play(orders));
        to
    });
    let _ = to.send(song);
}

/// For test runs: a track from a second on, repeated.
pub fn test(track: u32, second: u32) {
    order(Some(Song { track, from: second as u64 * RATE, again: true }));
}
pub fn about() -> String {
    format!("track {} at {:.1} s{}, volume {:x}", TRACK.load(Relaxed), AT.load(Relaxed) as f32 / RATE as f32, if PLAYING.load(Relaxed) { "" } else { " (stopped)" }, VOLUME.load(Relaxed))
}

/// mciSendCommandA. Times are track, minute, second, frame (1/75 s), a byte each.
unsafe extern "system" fn command(_device: u32, what: u32, flags: u32, more: usize) -> u32 {
    match what {
        // MCI_OPEN: the device's number
        0x803 => put(more + 4, 1u32),
        // MCI_PLAY from (4): always one track, repeated if [527030]
        0x806 if flags & 4 != 0 => {
            let [track, m, s, f] = get::<[u8; 4]>(more + 4).map(u64::from);
            let again = get::<u32>(0x527030) != 0;
            log(&format!("music: track {track}{}", if again { ", repeated" } else { "" }));
            order(Some(Song { track: track as u32, from: ((m * 60 + s) * 75 + f) * RATE / 75, again }));
        }
        // MCI_STATUS: 2 where it is, 4 whether it plays
        0x814 => {
            let t = AT.load(Relaxed) as u64 * 75 / RATE;
            put(more + 4, match get::<u32>(more + 8) {
                2 => u32::from_le_bytes([TRACK.load(Relaxed) as u8, (t / 4500) as u8, (t / 75 % 60) as u8, (t % 75) as u8]),
                4 => 525 + PLAYING.load(Relaxed) as u32,
                _ => 0,
            });
        }
        _ => {}
    }
    0
}
/// mciSendStringA: "set cdaudio time format tmsf", "stop cdaudio", "pause cdaudio", "close cdaudio"
unsafe extern "system" fn text(text: *const i8, _: usize, _: u32, _: usize) -> u32 {
    if !std::ffi::CStr::from_ptr(text).to_bytes().starts_with(b"set") {
        order(None);
    }
    0
}
unsafe extern "system" fn devices() -> u32 {
    1
}
/// auxGetDevCapsA: only "is a CD" (AUXCAPS_CDAUDIO, +28h) is looked at.
unsafe extern "system" fn caps(_: usize, to: usize, size: u32) -> u32 {
    std::ptr::write_bytes(to as *mut u8, 0, size.min(0x30) as usize);
    put(to + 0x28, 1u16);
    0
}
unsafe extern "system" fn volume(_: u32, to: *mut u32) -> u32 {
    *to = VOLUME.load(Relaxed) * 0x10001;
    0
}
unsafe extern "system" fn set_volume(_: u32, v: u32) -> u32 {
    VOLUME.store(v & 0xffff, Relaxed);
    0
}

/// Puts these in place of the game's WINMM functions (its import table).
pub unsafe fn install() {
    for (at, to) in [
        (0x8cd5d8, command as *const () as usize),
        (0x8cd5dc, text as *const () as usize),
        (0x8cd5cc, devices as *const () as usize),
        (0x8cd5b4, caps as *const () as usize),
        (0x8cd5c0, volume as *const () as usize),
        (0x8cd5d0, set_volume as *const () as usize),
    ] {
        put(at, to);
    }
    // Started with the music at 0, the game turned it off for good (call 43b0d0), whatever the slider did later.
    if get::<[u8; 5]>(0x485422) == [0xe8, 0xa9, 0x5c, 0xfb, 0xff] {
        put(0x485422, [0x90u8; 5]);
    } else {
        log("music: other code at 485422");
    }
}

/// A track being read.
struct Samples {
    reader: claxon::FlacReader<std::fs::File>,
    block: Option<claxon::Block>,
    taken: u32,
    /// Frames read.
    at: u64,
}
impl Samples {
    fn open(track: u32, from: u64) -> Option<Samples> {
        let file = format!("Music/Track{track:02}.flac");
        let reader = match claxon::FlacReader::open(&file) {
            Ok(r) if r.streaminfo().channels == 2 && r.streaminfo().bits_per_sample == 16 => r,
            _ => {
                log(&format!("music: {file} is missing or no 16-bit stereo"));
                return None;
            }
        };
        let mut s = Samples { reader, block: None, taken: 0, at: 0 };
        // (FLAC has to be read up to there)
        while s.at < from && s.next().is_some() {}
        Some(s)
    }
    fn next(&mut self) -> Option<[i32; 2]> {
        while self.block.as_ref().is_none_or(|b| self.taken >= b.duration()) {
            let old = self.block.take().map_or_else(Vec::new, |b| b.into_buffer());
            self.block = Some(self.reader.blocks().read_next_or_eof(old).ok().flatten()?);
            self.taken = 0;
        }
        let b = self.block.as_ref()?;
        self.taken += 1;
        self.at += 1;
        Some([0, 1].map(|c| b.sample(c, self.taken - 1)))
    }
}

struct Buffer {
    data: Box<[i16; FRAMES * 2]>,
    head: Box<WAVEHDR>,
    used: bool,
    /// The track's frame after it.
    after: u64,
}

/// The thread that plays.
fn play(orders: Receiver<Option<Song>>) {
    let format = WAVEFORMATEX { wFormatTag: 1, nChannels: 2, nSamplesPerSec: RATE as u32, nAvgBytesPerSec: RATE as u32 * 4, nBlockAlign: 4, wBitsPerSample: 16, cbSize: 0 };
    let mut out = HWAVEOUT::default();
    let r = unsafe { waveOutOpen(Some(&mut out), WAVE_MAPPER, &format, None, None, CALLBACK_NULL) };
    if r != 0 {
        log(&format!("music: no sound output ({r})"));
        return;
    }
    let size = size_of::<WAVEHDR>() as u32;
    let mut buffers: Vec<Buffer> = (0..BUFFERS).map(|_| Buffer { data: Box::new([0; FRAMES * 2]), head: Default::default(), used: false, after: 0 }).collect();
    for b in &mut buffers {
        b.head.lpData = windows::core::PSTR(b.data.as_mut_ptr().cast());
        b.head.dwBufferLength = (FRAMES * 4) as u32;
        unsafe { waveOutPrepareHeader(out, &mut *b.head, size) };
    }
    let mut song: Option<(Song, Samples)> = None;
    let mut gain = 0.0f32;
    loop {
        let order = if song.is_some() { orders.recv_timeout(Duration::from_millis(10)) } else { orders.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        match order {
            Ok(order) => {
                unsafe { waveOutReset(out) };
                buffers.iter_mut().for_each(|b| b.used = false);
                song = order.and_then(|s| {
                    let from = Samples::open(s.track, s.from)?;
                    Some((s, from))
                });
                gain = VOLUME.load(Relaxed) as f32 / 65535.0;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let mut ended = song.is_none();
        if let Some((s, samples)) = &mut song {
            for b in &mut buffers {
                if b.used && b.head.dwFlags & WHDR_DONE != 0 {
                    b.used = false;
                    AT.store(b.after as u32, Relaxed);
                }
                if b.used || ended {
                    continue;
                }
                let volume = if FRONT.load(Relaxed) { VOLUME.load(Relaxed) as f32 / 65535.0 } else { 0.0 };
                for f in b.data.chunks_exact_mut(2) {
                    let v = match samples.next() {
                        None if s.again => {
                            // From the start, without a gap.
                            if let Some(new) = Samples::open(s.track, 0) {
                                *samples = new;
                                log(&format!("music: track {} again", s.track));
                            }
                            samples.next()
                        }
                        v => v,
                    };
                    ended |= v.is_none();
                    // (no steps to be heard when the slider moves)
                    gain += (volume - gain) * 0.002;
                    for (to, v) in f.iter_mut().zip(v.unwrap_or_default()) {
                        *to = (v as f32 * gain) as i16;
                    }
                }
                b.after = samples.at;
                b.used = true;
                unsafe { waveOutWrite(out, &mut *b.head, size) };
            }
        }
        if ended && song.take().is_some() {
            PLAYING.store(false, Relaxed);
        }
    }
}

/// The volume from our menu, 0 to 1.
pub fn set(v: f32) {
    VOLUME.store((v.clamp(0.0, 1.0) * 65535.0) as u32, Relaxed);
}
