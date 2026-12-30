//! The mines' sway. The game took its angle from a whole number, a tenth of the frames counted (490264): the push changed
//! by jumps, and the faster the pictures came the quicker the jumps. Here it flows, at the pace of 25 pictures a second.

use crate::{get, log, put};

/// The game's: number of the frame, and its length (25 a second = 1).
const FRAME: usize = 0x8c57a4;
const STEP: usize = 0x8c57a8;

static mut LAST: i32 = 0;
static mut TIME: f64 = 0.0;

/// `mine`: the object's own data. The push of this frame.
unsafe extern "C" fn sway(mine: usize) -> f32 {
    let (frame, step) = (get::<i32>(FRAME), get::<f32>(STEP));
    if frame != LAST {
        (LAST, TIME) = (frame, TIME + step as f64 / 10.0);
    }
    // (not all in time with each other)
    let angle = TIME + (mine >> 4) as f64;
    (angle.sin() / 1000.0) as f32
}

pub unsafe fn install() {
    const FROM: usize = 0x490264;
    const TO: usize = 0x49028b;
    if get::<[u8; 9]>(FROM) != [0xb9, 0x0a, 0, 0, 0, 0x8b, 0x46, 0x18, 0x99] || get::<[u8; 4]>(TO) != [0x8d, 0x4c, 0x24, 0x10] {
        log("mines: other code there, left alone");
        return;
    }
    for at in FROM..TO {
        put(at, 0x90u8);
    }
    // push esi; call sway; add esp, 4 (the push is in st0, as after the game's own)
    put(FROM, [0x56u8, 0xe8]);
    put(FROM + 2, (sway as *const () as usize).wrapping_sub(FROM + 6));
    put(FROM + 6, [0x83u8, 0xc4, 0x04]);
}
