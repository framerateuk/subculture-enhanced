//! The game stands still while our menu is open: its clock (timeGetTime) and its sounds.

use crate::{get, log, put};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use windows::Win32::Media::timeGetTime;

/// Time taken out so far, and since when the clock stands (0: it goes).
static OUT: AtomicU32 = AtomicU32::new(0);
static SINCE: AtomicU32 = AtomicU32::new(0);
/// Sounds stopped: buffer, repeats.
static mut SOUNDS: Vec<(usize, bool)> = Vec::new();

unsafe extern "system" fn clock() -> u32 {
    let since = SINCE.load(Relaxed);
    (if since != 0 { since } else { timeGetTime() }).wrapping_sub(OUT.load(Relaxed))
}
pub fn stop_clock() {
    if SINCE.load(Relaxed) == 0 {
        SINCE.store(unsafe { timeGetTime() }.max(1), Relaxed);
    }
}
pub fn start_clock() {
    let since = SINCE.load(Relaxed);
    if since != 0 {
        OUT.fetch_add(unsafe { timeGetTime() }.wrapping_sub(since), Relaxed);
        SINCE.store(0, Relaxed);
    }
}

type Status = unsafe extern "system" fn(usize, *mut u32) -> i32;
type Stop = unsafe extern "system" fn(usize) -> i32;
type Play = unsafe extern "system" fn(usize, u32, u32, u32) -> i32;
unsafe fn of<T: Copy>(buffer: usize, at: usize) -> T {
    get(get::<usize>(buffer) + at)
}

/// The mixer's voices (18h bytes each: buffer, priority, sample or -1).
pub unsafe fn stop_sounds() {
    let voices = get::<usize>(0x4e5e3c);
    if voices == 0 || get::<u32>(0x8c5800) == 0 {
        return;
    }
    for i in 0..get::<usize>(0x87c630).min(64) {
        let (buffer, sample) = (get::<usize>(voices + i * 0x18), get::<i32>(voices + i * 0x18 + 8));
        let mut status = 0;
        if buffer != 0 && sample != -1 && of::<Status>(buffer, 0x24)(buffer, &mut status) == 0 && status & 1 != 0 && !SOUNDS.iter().any(|s| s.0 == buffer) {
            of::<Stop>(buffer, 0x48)(buffer);
            SOUNDS.push((buffer, status & 4 != 0));
        }
    }
}
pub unsafe fn start_sounds() {
    for (buffer, again) in std::mem::take(&mut SOUNDS) {
        of::<Play>(buffer, 0x30)(buffer, 0, 0, again as u32);
    }
}

/// 1 less the part of 100 dB that the effects slider takes off, and those 100 dB.
static mut KEEPS: f32 = 1.0;
static ALL: f32 = 10000.0;
/// The slider took off at most 20 dB: at 0 the sounds could still be heard. Now as the ear has it, and silence at 0.
pub unsafe fn effects_volume() {
    let v = get::<f32>(crate::menu::EFFECTS).clamp(0.0, 1.0);
    KEEPS = if v < 0.004 { 0.0 } else { 1.0 + 0.4 * v.log10() };
}

/// `softer`: left and right a third as strong (divisor 127 at 465335, 465460: up to 50 dB less on the other side).
pub unsafe fn separation(softer: bool) {
    for at in [0x465335usize, 0x465460] {
        if get::<u8>(at) == 0xb9 && [127, 381].contains(&get::<u32>(at + 1)) {
            put(at + 1, if softer { 381u32 } else { 127 });
        }
    }
}

pub unsafe fn install() {
    put(0x8cd5e0, clock as *const () as usize);
    let volume: [(usize, &[u8]); 6] = [
        (0x46537f, &[0xd8, 0x25, 0xb8, 0x58, 0x8c, 0]),
        (0x465404, &[0xd8, 0x25, 0xb8, 0x58, 0x8c, 0]),
        (0x465aff, &[0xd8, 0x25, 0xb8, 0x58, 0x8c, 0]),
        (0x465385, &[0x8d, 0x86, 0xd0, 0x07, 0, 0]),
        (0x46540a, &[0x8d, 0x86, 0xd0, 0x07, 0, 0]),
        (0x465b05, &[0xd8, 0x0d, 0xac, 0x57, 0x4d, 0]),
    ];
    if volume.iter().any(|(at, b)| std::slice::from_raw_parts(*at as *const u8, 6) != *b) {
        log("effects volume: other code there, left alone");
        return;
    }
    for (at, _) in &volume[..3] {
        put(at + 2, &raw const KEEPS as usize);
    }
    for (at, _) in &volume[3..5] {
        put(at + 2, 10000u32);
    }
    put(0x465b05 + 2, &raw const ALL as usize);
}
