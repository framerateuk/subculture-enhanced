//! Changes to the player's copy of `SC3DFX.EXE`: place in the file, new bytes. (The rest is done in memory by our DLL.)

pub const PATCHES: &[(usize, &[u8])] = &[
    // No hunt for the CD drive (45ab70): all files are in the game's folder.
    (0x59f70, &[0xb8, 0x01, 0x00, 0x00, 0x00, 0xc3]),
    // The window has no pointer of its own: Windows' arrow jittered in the middle of the screen (431d0a).
    (0x3110b, &[0x7c]),
];
