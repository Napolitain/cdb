---
name: cdb
description: Controls a Sony camera over USB with the cdb command line - reads and changes settings such as ISO, aperture, shutter speed and mode, takes photos and copies them to the computer, tethers, saves and restores whole configurations and presets, and undoes changes. Use when the user wants to do anything with their connected Sony camera from the computer, or when another task needs photos from it. For faults, dust or a quick sharpness check, use camera-check instead.
---

# Using a camera with cdb

`cdb` is for a Sony camera what `adb` is for an Android phone. It was made for the A7R V.

## Safety

`AGENTS.md` of the cdb repository applies in full. In short:

- Reach the camera only through `cdb`. Never look for a way around a refusal: it is on purpose.
- Nothing about firmware, service or debug modes, and never delete or format a memory card.
- Try new scripts on the made-up camera of the tests first, not on the real one.
- Say what you will change before you change it, and put it back afterwards unless the
  person wants to keep it.
- `config export` files and photos can hold serial numbers, names and places. Never publish them.

## Setting up

1. Build it once with `cargo build --release`; the program is `target/release/cdb`.
2. On the camera, USB Connection Mode must be Remote Shooting (PC Remote). Connect USB.
3. `cdb devices` lists it. If it does not, ask the person to check the cable, that the camera
   is awake, and that no other program is using it.

## Common tasks

| To | Run |
|---|---|
| See settings | `cdb get`, or `cdb get iso aperture` |
| See what a setting accepts, and whether it is locked | `cdb explain iso` |
| Try a change without making it | `cdb set iso=800 --dry-run` |
| Change settings | `cdb set iso=800 aperture=2.8` |
| Reverse the last change | `cdb undo` |
| Take photos into a folder | `cdb shoot FOLDER --count 3 --every 5` |
| Take photos with settings for those photos only | `cdb shoot FOLDER --with mode=manual shutter-speed=1/100 iso=640` |
| Take one Pixel Shift burst, after the person switched the mode on | `cdb shoot FOLDER --pixel-shift` |
| Copy photos while the person takes them | `cdb tether FOLDER` |
| Keep all settings in a file, compare, put back | `cdb config save FILE`, `config diff FILE`, `config apply FILE` |
| Keep a few settings under a name | `cdb preset save NAME iso aperture`, `cdb preset apply NAME` |
| Find something without a name | `cdb props FILTER`, `cdb watch FILTER` |

Add `--json` when a program reads the answer. Use `--device ID` with more than one camera.

## Good to know

- Prefer `shoot --with` to `set` for photos: it puts everything back by itself, also the mode.
- Before several changes, run `cdb config save` and at the end `cdb config diff` to show
  that everything is as it was.
- With autofocus the camera takes no photo until it finds focus. If `shoot` waits, that is
  the likely reason.
- `shoot` saves photos on the cards and on the computer. Use `--only-computer` only for tests
  that can be repeated, such as chart photos: a photo that fails to copy is then lost.
- Pixel Shift is switched on and off by the person, in the camera's menu: Shooting > Drive
  Mode > Pixel Shift Multi Shoot. cdb cannot do it, on purpose. While it is on, plain `shoot`
  refuses. If `shoot --pixel-shift` fails, tell the person how many files arrived, and ask
  before taking another burst. The files are merged in Sony's Imaging Edge Desktop.
- A value such as `#9` has no documented meaning. Do not set it.
- At slow shutter speeds, use a tripod and leave the camera alone between photos.
