# Sub Culture Enhanced

**Criterion's 1997 underwater adventure with a modern renderer, widescreen and full controller support.**

The original Windows 95 game, with GPU rendering, high resolution, ultrawide, twice the draw distance, analogue controls and a
new menu. No emulator, no wrappers, one program.

<p align="center">
  <img src="assets/bohine-ultrawide.jpg" width="100%" alt="Sub Culture Enhanced on Windows at 3840 x 1600: a small brown submarine over the towers and walkways of Bohine City, a ray gliding past on the left, cliffs fading into blue-green water across the whole width">
</p>
<p align="center"><em>Bohine City, on Windows at 3840 x 1600 (21:9 ultrawide).</em></p>

<table>
  <tr>
    <td width="50%"><img src="assets/reef.jpg" alt="A submarine over a reef between brown and green plants, a fish swimming by on the left"></td>
    <td width="50%"><img src="assets/velcova.jpg" alt="Velcova Station: a dark tower on the sea bed under a purple water surface, the submarine flying past it"></td>
  </tr>
</table>

<p align="center"><em>Touka Reef and Velcova Station, with the Modern Renderer.</em></p>

**Sub Culture** (Criterion Studios / Ubi Soft, 1997) running on Windows 10 / 11 and on the Steam Deck. The game's own code still
runs the show, with a modern renderer, menu, sound track and controller support around it.

> [!IMPORTANT]
> No game files are included. You need your own English Sub Culture CD.

## What this project is (and what it isn't)

This project is about keeping an old game going. Sub Culture is long past its sell-by date: it was made for Windows 95 and 3dfx
cards, and it isn't sold any more. The aim is to get it working on modern systems, in a way that suits modern screens and modern
controllers and does what players expect today, so that people can keep playing the games they own.

It **isn't** a remaster. There are no new models, no hi-res textures and no attempt to make everything HD or 4K. The submarines,
the cities and the music are the ones from the 1997 CD. They are drawn sharply, smoothly and at the shape of your screen, and the
game underneath is still the original.

## Why this exists

Sub Culture had an amazing atmosphere that other underwater games have failed to match. The trading system was excellent and
the combat was fun, and I haven't played another game like it. It isn't sold anywhere any more, and getting your own copy
running today means fighting a CD check, CD-audio music and a 3dfx card nobody has. This sorts that out, and then gives it the
picture and the controls it deserved.

## What's new

### The picture

- **The Modern Renderer**: the original drew 640 x 480 on a 3dfx card. Here everything is drawn on the GPU (Direct3D 11) at your
  display's resolution, with anti-aliasing.
- **Widescreen**, at any aspect ratio up to ultrawide: you see more of the sea at the sides (Hor+), nothing is stretched.
- **See further**: up to twice as far through the water, without losing the murk. The original distance is still there.
- **The right shape**: the original showed the world a third too wide. Fixed, and you can switch it back.
- **Steady mines and plants**: flat pictures in the world jumped from pixel to pixel. Now they move smoothly.
- **CRT filters**: 108 RetroArch CRT shaders (crt-royale, crt-geom, crt-guest-advanced and many more), through a built-in port
  of [ShaderGlass](https://github.com/mausimus/ShaderGlass). Off by default.

### The controls

- **Controllers as they should be**: any Xbox controller works from the first start, with nothing to calibrate.
- **Analogue throughout**: steering follows the stick, the engine follows the trigger, and the right stick lifts and sinks you as
  gently as you like. The game itself only knew the engines as on or off; you can have that back too.
- **Menus and cities with the controller**: the D-pad jumps from button to button, the left stick moves the pointer.
- **Four control schemes**, and your own: any action on any button.
- **Questions name the right buttons**: "(Y/N)" becomes "(A/B)" when you play with the controller.
- **Keyboard and mouse** work as they always did.

### The menu

- **One menu for everything**: press View (or F10) while flying or in a menu. The game waits while it is open.
- The game's own Graphics, Controls and Audio buttons lead there as well.

### The rest

- **It installs the game for you**, straight from your CD image, in a few seconds. No setup program.
- **The CD's soundtrack**, without the CD: kept without any loss, and without the silence of up to ten seconds that the original
  left before a track started again.
- **Softer stereo**: a sound a little to one side was almost silent on the other. The original way is an option.
- **Quit means quit**, at once.
- **The original look** is still there: set the renderer to *Original (3dfx)*, or press Ctrl+F6 to compare.

## Setting up

1. Make a new folder and unzip this program into it.
2. Put your CD in the same folder, as a CD image (`.cue` and `.bin`).
3. Run `SubCultureEnhanced.exe`.

```
SubCultureEnhanced.exe
SC_ENGLISH.cue
SC_ENGLISH.bin
```

The image's name does not matter, and if there is none in the folder, a window asks you for it. The first start installs the
game into a folder named `game` (about 330 MB). If it is interrupted, just run it again.

**The CD image is not needed after that.**

An `.iso` works too, but has no music. The CD has to be the English version 1.14 of October 1997; the program checks this, and
says so if yours is another one.

To update, replace `SubCultureEnhanced.exe` with the new one. Your saved games and settings stay.

### Steam Deck

1. Set up the folder as above, anywhere on the Deck.
2. In Desktop Mode, open Steam: *Games > Add a Non-Steam Game to My Library*, browse to `SubCultureEnhanced.exe` and add it.
3. In the shortcut's *Properties*:
   - *Compatibility*: force **Proton 11**.
   - *Launch options*: none needed.
   - *Controller*: the **Gamepad** layout.
4. Back in Gaming Mode, play.

It runs at 60 pictures a second with the Deck limited to 7 W and anti-aliasing off. If you use a limit that low, turn
anti-aliasing down first.

## Controls

The *Standard* scheme. The others, and your own buttons, are in the menu under *Controls*.

| Action | Controller | Keyboard |
|---|---|---|
| Steer | Left stick | Arrow keys |
| Forward / reverse | RT / LT | A / Z |
| Engines up / down | Right stick or D-pad | S / X |
| Fire | A | Space |
| Use tool | RB | Left Ctrl |
| Next weapon | LB or D-pad right | |
| Next tool | D-pad left | |
| Map | X | |
| Change view | Y | |
| Yes / no, when the game asks | A / B | Y / N |
| The game's main menu | Menu (Start) | Esc |
| Skip a film | Any button | Esc |
| **Menus and cities** | | |
| Move | D-pad (from button to button) or left stick | Mouse |
| Press | A | Left button |
| Back | B or Menu (Start) | Esc |
| **The menu** | | |
| Open / close | View (Back) | F10 |
| Move, change | D-pad or left stick | Arrow keys or mouse |
| Previous / next tab | LB / RB | Page Up / Page Down |
| **To compare** | | |
| Original picture / Modern Renderer | | Ctrl+F6 |
| Original / corrected proportions | | Ctrl+F7 |

The game's other keys work as its manual says. The keys can be changed on the game's own page: *Controls > Keys and old
joysticks*.

**Controllers: XInput** (Xbox controllers and pads that act as one). For a PlayStation controller, add the game to Steam as
a non-Steam game with Steam Input on, or use DS4Windows, so that it appears as an Xbox controller.

## Settings

Press **View** (keyboard: F10) and change the tab with LB / RB. They are kept in the folder `game`: `subculture.ini`,
`subculturecrt.ini` and the game's own `control.cfg`.

| | |
|---|---|
| **Graphics** | |
| Renderer | *Modern Renderer*, or *Original (3dfx)*: the picture of 1997 |
| Resolution | your display's, or fewer lines |
| Anti-aliasing | off, 2x, 4x, 8x (default) |
| Textures | smooth or sharp |
| Draw distance | original, 1.5 times, 2 times (default) |
| Picture shape | *Whole screen*, or *Original (4:3)* |
| Proportions | *Corrected*, or *Original (wide)* |
| Lens flare, water surface, quality rendering | the game's own options |
| Show frame rate | a counter in the corner |
| **CRT** | the CRT filters and their settings |
| **Audio** | |
| Music, sound effects | 0 to 100% |
| Separation | *Softer*, or *Original (strong)* |
| Swap left and right | on or off |
| **Controls** | |
| Control scheme | Standard, Twin stick, Trigger fire, Original joypad, or your own |
| Buttons | one for each action |
| Dead zone, sensitivity, inverted steering | for the stick that steers |
| Analogue triggers, analogue other stick | on, or all or nothing as in 1997 |
| Yes and no are called | A and B, Y and N, or as last used |
| Steer with | keyboard or mouse, without a controller |

## Saved games

They are the game's own files, in the folder `game`: the `.sav` files and `save.cfg`. To go on with games from an existing copy
of Sub Culture, install first, then copy those files into `game`.

## Known limits

- The menus, cities and films are the game's own pictures, in 4:3: black bars at the sides on a wide screen.
- The instruments stay in the middle on a wide screen.
- It runs at up to 60 pictures a second.
- Not yet played through from start to end. If something looks wrong, Ctrl+F6 shows the original picture: please open an issue.
- Only the 3dfx version of the game is installed; the CD's other versions are not needed.
- Images from CloneCD (`.ccd`) and Alcohol 120% (`.mds`) should work, but have not been tried with a real one.

If something goes wrong, `game\subculture.log` often says why.

## How it works

`SubCultureEnhanced.exe` copies the game's files from your CD image and makes a changed copy of `SC3DFX.EXE`, the version for 3dfx
cards: 7 bytes, for the CD check and a stray mouse pointer. The CD's original stays beside it as `sc3dfx_cd.exe`. That program
draws through a DLL named `glide2x.dll`, once the 3dfx card's driver. Ours has the same name: it draws the picture with Direct3D
11, and makes all other changes in memory while the game runs. It is written in Rust. Nothing of the game itself is in this
repository.

- **The launcher** (`launcher/`): the first-run window, the install, the changed bytes (`patches.rs`), and the start of the game.
- **The CD image** (`disc/`): reads `.cue`, `.ccd`, `.mds` and `.iso` images, their files and music tracks.
- **The Modern Renderer** (`dll/src/glide.rs`, `gpu.rs`, `shader.hlsl`): the 3dfx card's functions, on the GPU.
- **The world** (`water.rs`, `sprites.rs`, `mines.rs`): the water surface for a wide view, and the steady flat pictures.
- **The CRT filters** (`crt/`, `dll/src/crt_menu.rs`).
- **The menu** (`menu.rs`, `overlay.rs`, `settings.rs`), **the music** (`music.rs`), **the controller** (`pad.rs`), and the game's
  clock and sounds while the menu is open (`still.rs`).

## Building from source

On Windows, with Rust (stable), Visual Studio 2022's C++ build tools and Git Bash:

```
rustup target add i686-pc-windows-msvc x86_64-pc-windows-msvc
sh build.sh
```

The program is `dist/SubCultureEnhanced.exe`. `sh build.sh test` runs the tests, and `python release/make_zip.py` packs the zip.

The CRT shader library is not in this repository. The release has it inside; to build with it, make the file with the `srtool
crt-pack` tool of [racrally-recomp](https://github.com/framerateuk/racrally-recomp) and put it at `work/crt-shaders.pak`. Without it
everything else works, and the CRT tab says that it is missing.

## The earlier kit

This repository used to hold a set of Python scripts that prepared the game for dgVoodoo2 and ogg-winmm. They are still here,
under the tag [`python-kit`](../../tree/python-kit). This program does what they did for the 3dfx version, and needs neither.

## Legal

This project contains **no part of the original game**: no game data and no executables. It installs and runs the copy you
provide.

*Sub Culture* is © 1997 Criterion Studios / Ubi Soft. This project is not affiliated with or endorsed by the game's rights
holders.

The code is released under the **GNU General Public License v3.0** ([LICENSE](LICENSE)).

## Credits

- **Criterion Studios**, for the original game, and **Ubi Soft**, who published it.
- **Rick-Barber**, for [ScreamerRally-Recomp](https://github.com/Rick-Barber/ScreamerRally-Recomp): the menu and the CD
  image reader come from it.
- **mausimus**, for ShaderGlass, and the libretro shader authors (CRT filters).
- **claxon** and **flacenc**, the FLAC libraries used for the music.
- Developed with [Claude Code](https://claude.com/claude-code).
