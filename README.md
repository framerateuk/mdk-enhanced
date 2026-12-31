# MDK Enhanced

**Shiny's 1997 classic with a modern renderer, true widescreen, 60 frames a second and full controller support.**

The original Windows game, with GPU rendering, high resolution, ultrawide, twin-stick controls, a new menu and proper saving and
loading. No emulator, no wrappers, one program.

<p align="center">
  <img src="assets/ice-ultrawide.jpg" width="100%" alt="MDK Enhanced on Windows at 3840 x 1600: Kurt fires his chain gun on a snowy ledge between steep walls of blue ice, white peaks and a red evening sky beyond, across the whole width">
</p>
<p align="center"><em>On Windows at 3840 x 1600 (21:9 ultrawide).</em></p>

<table>
  <tr>
    <td width="33%"><img src="assets/city.jpg" alt="Kurt runs down a paved street firing at an alien, leaning towers with yellow windows on the left and a tall building ahead"></td>
    <td width="33%"><img src="assets/planet.jpg" alt="Kurt fires on a glowing orange floor ringed by black spikes, a huge yellow planet in a red sky behind them"></td>
    <td width="33%"><img src="assets/dive.jpg" alt="Kurt dives through thin cloud towards red mountains and the minecrawler far below, missiles and radar rings around him"></td>
  </tr>
</table>

<p align="center"><em>In widescreen, with the Modern Renderer.</em></p>

**MDK** (Shiny Entertainment, 1997) running on Windows 10 / 11 and on the Steam Deck. The game's own code still runs the show, with
a modern renderer, menu and controller support around it.

> [!IMPORTANT]
> No game files are included. You need MDK from GOG: **<https://www.gog.com/en/game/mdk>**
>
> If you do not own it yet, please buy it there. GOG do great work keeping old games like this one alive and running on today's
> computers, and every copy sold supports that.

## What this project is (and what it isn't)

This project is about keeping an old game going. MDK was made for Windows 95 and the 3D cards of 1997. The aim is to let it feel at
home on modern systems, in a way that suits modern screens and modern controllers and does what players expect today, so that
people can keep playing the games they own.

It **isn't** a remaster. There are no new models, no hi-res textures and no attempt to make everything HD or 4K. Kurt, his world
and the music are the ones from 1997. They are drawn sharply, smoothly and at the shape of your screen, and the game
underneath is still the original.

## What's new

### The picture

- **The Modern Renderer**: the original drew into a letterboxed box of 600 x 360 on a 3dfx card. Here everything is drawn on the GPU
  (Direct3D 11) at your display's resolution, with anti-aliasing.
- **True widescreen**, at any aspect ratio up to ultrawide: no letterbox, more of the world at the sides, nothing stretched.
- **The full-size textures**: the 3dfx version shrank the game's textures to fit the card. Here they are as the artists made them.
- **60 frames a second**: the game itself runs at 30, and still does, so its speed and timing are untouched. The movement in between
  is drawn as well. 120 on a display that is fast enough.
- **CRT filters**: 108 RetroArch CRT shaders (crt-royale, crt-geom, crt-guest-advanced and many more), through a built-in port
  of [ShaderGlass](https://github.com/mausimus/ShaderGlass). Off by default.

### The controls

- **Twin-stick controls**: move with one stick, look and aim with the other. The game pre-dates the idea.
- **Three sets of buttons**: one on foot, one for diving and vehicles, one for sniping. The game's state picks the right one.
- **Three layouts**, and your own: any action on any button.
- **Always run**, and **free look** on or off, for those who prefer it the way it was.
- **Keyboard and mouse** work as they always did, and every key can be changed.

### Saving and the menus

- **A pause menu** with a quicksave, eight save slots, and a list of your saved games with level, date and picture.
- **One menu for all settings**: press View (or F10). The game waits while it is open.
- The game's own sound, controls and display pages lead there as well.

### The rest

- **It sets itself up** from your GOG copy, which is only read, never changed.
- **The original look** is still there: set the renderer to *Original (3dfx)*, or press Ctrl+F6 to compare.

## Setting up

1. Install MDK with GOG (Galaxy or the offline installer).
2. Make a new folder and unzip [this program](../../releases/latest) into it.
3. Run `MDKEnhanced.exe`.

The first start finds your GOG copy and copies the game from it into a folder named `game`, with your saved games. If it is not found,
choose `MDK3DFX.EXE` in the folder where GOG installed MDK. The GOG copy is not needed after that.

To update, replace `MDKEnhanced.exe` with the new one. Your saved games and settings stay.

### Steam Deck

1. Put a copy of the folder where GOG installed MDK beside `MDKEnhanced.exe`, anywhere on the Deck.
2. In Desktop Mode, open Steam: *Games > Add a Non-Steam Game to My Library*, browse to `MDKEnhanced.exe` and add it.
3. In the shortcut's *Properties*:
   - *Compatibility*: force **Proton 11**.
   - *Launch options*: none needed.
   - *Controller*: the **Gamepad** layout.
4. Back in Gaming Mode, play.

## Controls

The *Twin stick* layout. The others, and your own buttons, are in the menu under *Controller*.

| Action | Controller |
|---|---|
| **On foot** | |
| Walk, step aside | Left stick |
| Turn, look | Right stick |
| Fire | RT |
| Sniper view | LT |
| Jump, parachute | A (hold for the parachute) |
| Run | Hold LB |
| Use item | X |
| Next / previous item | Y / B, or D-pad right / left |
| **Diving and vehicles** | |
| Steer | Either stick; the buttons are the same |
| **Sniping** | |
| Aim | Right stick |
| Step aside, zoom | Left stick (zoom also D-pad up / down) |
| Fire | RT |
| Next / previous bullet | RB / LB |
| Leave the sniper view | LT or B |

| Menus | Controller | Keyboard |
|---|---|---|
| Pause menu | Menu (Start) | Esc |
| Settings | View (Back) | F10 |
| Save / load | in the pause menu | F2 / F3 |
| Move, change | D-pad or left stick | Arrow keys or mouse |
| Select / back | A / B | Enter / Esc |
| Previous / next tab | LB / RB | Page Up / Page Down |
| Delete a saved game | X | Del |
| Original picture / Modern Renderer | | Ctrl+F6 |

**Controllers: XInput** (Xbox controllers and pads that act as one). For a PlayStation controller, add the game to Steam as
a non-Steam game with Steam Input on, or use DS4Windows, so that it appears as an Xbox controller.

## Settings

Press **View** (keyboard: F10) and change the tab with LB / RB. They are kept in the folder `game`: `MDKEnhanced.ini`,
`mdkcrt.ini` and the game's own `MDK.CFG`.

| | |
|---|---|
| **Graphics** | |
| Renderer | *Modern Renderer*, or *Original (3dfx)*: the picture of 1997 |
| Resolution | your display's, or fewer lines |
| Anti-aliasing | off, 2x, 4x (default), 8x |
| Textures | smooth or sharp |
| Brightness, detail | the game's own options |
| Pictures a second | 30 (original), 60 (default), 120 |
| Show frame rate | a counter in the corner |
| **CRT** | the CRT filters and their settings |
| **Audio** | |
| Music, sound effects | 0 to 100% |
| **Controller** | |
| Layout | Twin stick, Twin stick left-handed, Classic, or your own |
| Sticks and buttons | for walking, for diving and vehicles, and for sniping |
| Always run, free look | on or off |
| Turning and aiming speed, dead zone, inverted look | |
| **Keyboard**, **Mouse** | every key; the mouse's buttons, speed, and whether it looks up and down on foot |

## Saved games

The pause menu saves and loads: a quicksave and eight slots. As in the original, saving works in the levels, not during a dive. They
are the game's own files, in `game\Saves`, so its *Saved Game* page lists them too. Games you saved with the GOG version come along
when it is set up.

## Known limits

- **Not yet played through from start to end.** All six levels start and look right, but the later ones, the vehicles and the tunnels
  between levels have had little testing. If something looks wrong, Ctrl+F6 shows the original picture: please open an issue.
- The tunnels between levels, the menus and the films run at the game's own 30 frames a second.
- The sniper view keeps its helmet picture, with black sides on a wide screen.
- GOG's version only. The 1997 CD does not have the 3dfx program this builds on.

If something goes wrong, `game\mdk.log` often says why.

## How it works

`MDKEnhanced.exe` copies the game's files from your GOG copy and starts `MDK3DFX.EXE`, the version for 3dfx cards, unchanged. That
program draws through a DLL named `glide2x.dll`, once the 3dfx card's driver. Ours has the same name: it draws the picture with
Direct3D 11, and makes all other changes in memory while the game runs. It is written in Rust. Nothing of the game itself is in this
repository.

- **The launcher** (`launcher/`): the first-run window, the copy, and the start of the game.
- **The Modern Renderer** (`dll/src/glide.rs`, `gpu.rs`, `shader.hlsl`): the 3dfx card's functions, on the GPU.
- **The pictures in between** (`between.rs`): 60 frames a second from the game's 30.
- **The CRT filters** (`crt/`, `dll/src/crt_menu.rs`).
- **The menus** (`menu.rs`, `pause.rs`, `overlay.rs`, `settings.rs`), **the controller** (`pad.rs`), and the game's clock and sounds
  while a menu is open (`still.rs`).

## Building from source

On Windows, with Rust (stable), Visual Studio 2022's C++ build tools and Git Bash:

```
rustup target add i686-pc-windows-msvc x86_64-pc-windows-msvc
sh build.sh
```

The program is `dist/MDKEnhanced.exe`. `sh build.sh test` runs the tests, and `python release/make_zip.py` packs the zip.

The CRT shader library is not in this repository. The release has it inside; to build with it, make the file with the `srtool
crt-pack` tool of [racrally-recomp](https://github.com/framerateuk/racrally-recomp) and put it at `work/crt-shaders.pak`. Without it
everything else works, and the CRT tab says that it is missing.

## Legal

This project contains **no part of the original game**: no game data and no executables. It sets up and runs the copy you provide.

*MDK* is © 1997 Shiny Entertainment. This project is not affiliated with or endorsed by the game's rights holders or GOG.

The code is released under the **GNU General Public License v3.0** ([LICENSE](LICENSE)).

## Credits

- **Shiny Entertainment**, for the original game.
- **GOG**, for keeping it available.
- **Rick-Barber**, for [ScreamerRally-Recomp](https://github.com/Rick-Barber/ScreamerRally-Recomp): the menu comes from it.
- **mausimus**, for ShaderGlass, and the libretro shader authors (CRT filters).
- Developed with [Claude Code](https://claude.com/claude-code).
