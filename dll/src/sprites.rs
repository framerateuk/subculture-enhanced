//! Flat pictures in the world (mines, bubbles ...). The game works out their edges exactly, then cuts them to whole pixels
//! of its 640x480 picture (4c021f): on a big screen they jumped about and changed size. Here the exact edges are kept and
//! put back into the corners just before they are drawn.

use crate::{get, log, put};

type Edges = unsafe extern "C" fn(usize, usize, *mut [i32; 4]) -> i32;
type Clip = unsafe extern "C" fn(*mut [i32; 4], *mut [i32; 4], *const [i32; 4]) -> i32;
type Triangle = unsafe extern "system" fn(usize, usize, usize);

const EDGES: usize = 0x4c021f;
const CLIP: usize = 0x4bfded;
/// The game's way to grDrawTriangle, and the four corners it fills in.
const TRIANGLE: usize = 0x4c25b0;
const CORNERS: [usize; 4] = [0x8c2ad8, 0x8c2b18, 0x8c2b58, 0x8c2b98];

/// Left, top, width, height: cut to whole pixels, and exact.
static mut WHOLE: [i32; 4] = [0; 4];
static mut EXACT: [f32; 4] = [0.0; 4];
/// The picture being drawn is the one above.
static mut OURS: bool = false;

unsafe extern "C" fn edges(sprite: usize, point: usize, out: *mut [i32; 4]) -> i32 {
    let seen = std::mem::transmute::<usize, Edges>(EDGES)(sprite, point, out);
    if seen != 0 {
        let (size, camera, depth) = (get::<f32>(sprite + 0xc), get::<usize>(0x8ca988), get::<f32>(point + 0x24));
        let (w, h) = (get::<f32>(camera + 0x54) * size, get::<f32>(camera + 0x58) * size);
        // (the game's scale is in 65536ths of a pixel)
        let (sx, sy) = (get::<f32>(0x8cf01c) / 65536.0 / depth, get::<f32>(0x8cf020) / 65536.0 / depth);
        WHOLE = *out;
        EXACT = [(get::<f32>(point + 0x1c) - w / 2.0) * sx, (get::<f32>(point + 0x20) - h / 2.0) * sy, (w * sx).max(1.0), (h * sy).max(1.0)];
    }
    seen
}

/// `from`: part of the picture, `to`: place on the screen, `screen`: all of it. Trimming at the edge of the screen is ours.
unsafe extern "C" fn clip(from: *mut [i32; 4], to: *mut [i32; 4], screen: *const [i32; 4]) -> i32 {
    let clip = std::mem::transmute::<usize, Clip>(CLIP);
    OURS = *to == WHOLE && (*screen)[2] >= 640 && (*screen)[3] >= 480;
    WHOLE[2] = 0; // (used once)
    if !OURS {
        return clip(from, to, screen);
    }
    WHOLE = *to;
    let (mut a, mut b) = (*from, *to);
    clip(&mut a, &mut b, screen)
}

/// The first of the two triangles: all four corners are moved to the exact place.
unsafe extern "system" fn first(a: usize, b: usize, c: usize) {
    if OURS {
        for corner in CORNERS {
            for i in 0..2 {
                let offset = (get::<i32>(0x4ec5bc + 4 * i) >> 16) as f32;
                let part = (get::<f32>(corner + 4 * i) - offset - WHOLE[i] as f32) / WHOLE[i + 2] as f32;
                put(corner + 4 * i, offset + EXACT[i] + part * EXACT[i + 2]);
            }
        }
    }
    std::mem::transmute::<usize, Triangle>(TRIANGLE)(a, b, c)
}

pub unsafe fn install() {
    let calls = [
        (0x4bf793, EDGES, edges as *const () as usize),
        (0x4c03bf, EDGES, edges as *const () as usize),
        (0x4c0438, EDGES, edges as *const () as usize),
        (0x4c04a8, EDGES, edges as *const () as usize),
        (0x4bf8a2, CLIP, clip as *const () as usize),
        (0x4bfab2, TRIANGLE, first as *const () as usize),
        (0x4bfda0, TRIANGLE, first as *const () as usize),
    ];
    if !calls.iter().all(|(at, old, _)| get::<u8>(*at) == 0xe8 && get::<usize>(at + 1) == old.wrapping_sub(at + 5)) {
        log("sprites: other code there, left alone");
        return;
    }
    for (at, _, to) in calls {
        put(at + 1, to.wrapping_sub(at + 5));
    }
}
