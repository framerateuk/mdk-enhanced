MDK Enhanced
============

MDK (Shiny Entertainment, 1997) on Windows 10 / 11 and the Steam Deck, with a modern renderer, true
widescreen, 60 frames a second and full controller support around the game's own code.

No game files are included. You need MDK from GOG:

  https://www.gog.com/en/game/mdk

If you do not own it yet, please buy it there. GOG do great work keeping old games like this one alive
and running on today's computers, and every copy sold supports that.


WHAT'S NEW

- GPU rendering at your display's resolution, with anti-aliasing and the game's full-size textures
- True widescreen, up to ultrawide: no letterbox, more of the world at the sides, nothing stretched
- 60 frames a second at the game's original speed (120 on a display that is fast enough)
- 108 CRT filters (off by default)
- Twin-stick controls for Xbox controllers, with separate schemes for walking, for diving and
  vehicles, and for sniping
- A menu of its own: graphics, sound, control layouts, your own buttons, keys, mouse
- The original 3dfx picture, if you want it


SETTING UP

1. Install MDK with GOG (Galaxy or the offline installer).
2. Make a new folder and unzip this program into it.
3. Run MDKEnhanced.exe.

The first start finds your GOG copy and copies the game from it into a folder named game, with your
saved games. If it is not found, choose MDK3DFX.EXE in the folder where GOG installed MDK. Your GOG copy
is only read, never changed, and is not needed after that.

To update, replace MDKEnhanced.exe. Your saved games and settings stay.

Steam Deck: put a copy of the folder where GOG installed MDK beside MDKEnhanced.exe, add MDKEnhanced.exe
to Steam as a non-Steam game and force Proton 11. No launch options. Controller: the Gamepad layout.


CONTROLS (the Twin stick layout; others in the menu)

  On foot                    Controller
  -------------------------  ------------------------------
  Walk, step aside           Left stick
  Turn, look                 Right stick
  Fire                       RT
  Sniper view                LT
  Jump, parachute            A (hold for the parachute)
  Run                        Hold LB
  Use item                   X
  Next / previous item       Y / B, or D-pad right / left

  Diving and vehicles: either stick steers; the buttons are the same.

  Sniping
  -------------------------  ------------------------------
  Aim                        Right stick
  Step aside, zoom           Left stick (zoom also D-pad up / down)
  Fire                       RT
  Next / previous bullet     RB / LB
  Leave the sniper view      LT or B

  Pause menu                 Menu (Start); Esc on the keyboard
  Settings                   View (Back); F10 on the keyboard

Keyboard and mouse work as in the original; every key can be changed in the menu.
Ctrl+F6 changes between the Modern Renderer and the original 3dfx picture.

Controllers: XInput (Xbox controllers and pads that act as one). For a PlayStation controller use
Steam Input or DS4Windows.


SAVED GAMES

The pause menu saves and loads: a quicksave and eight slots. F2 and F3 open it at the right page. As in the
original, saving works in the levels, not during a dive. "Saved Game" in the main menu lists the same games.
To delete one, choose it on the Save or Load page and press X (Del on the keyboard).

They are in game\Saves, the settings in game\MDKEnhanced.ini and game\MDK.CFG. If something goes wrong,
game\mdk.log often says why.


LEGAL

This program contains no part of the original game. MDK is (c) 1997 Shiny Entertainment; this project is
not affiliated with or endorsed by its rights holders or GOG. The program is free software under the GNU
General Public License v3.0 (LICENSE.txt); see NOTICE.txt for the parts it is built from.
