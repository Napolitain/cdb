# cdb

A command-line camera bridge, in the spirit of `adb`. It aims for complete support
of the Sony A7R V (ILCE-7RM5) on top of a generic PTP core that other cameras can use.

**Status:** early. Reading and changing settings works on a Sony A7R V with firmware
4.00 over USB on macOS; other cameras, Linux and Windows are untested. Set the camera's
USB Connection Mode to Remote Shooting (PC Remote) first.

```sh
cdb devices                          # connected cameras
cdb info                             # model, firmware, protocol, capabilities

cdb get [iso aperture ...]           # read settings
cdb set iso=800 aperture=2.8         # change settings
cdb explain iso                      # values it accepts, and whether it is locked
cdb history                          # changes made by cdb
cdb undo                             # reverse the last one

cdb shoot photos --count 3 --every 5 # take photos and copy them to a directory
cdb shoot photos --pixel-shift       # one whole Pixel Shift burst, switched on in the menu
cdb tether photos                    # copy photos as you take them, until Ctrl-C

cdb config save camera.toml          # settings as a file, made for git
cdb config diff camera.toml          # how the camera differs from it
cdb config apply camera.toml         # make the camera match it
cdb config export [FILE]             # copy the camera's own settings file
cdb preset save portrait iso aperture
cdb preset apply portrait            # also: preset list, preset show

cdb props [FILTER] [--unknown]       # every property the camera reports
cdb watch [FILTER]                   # print changes as they happen, until Ctrl-C
cdb learn                            # name unknown properties, step by step
```

Commands that change the camera accept `--dry-run`. Most commands accept `--json`, and
`--device ID` chooses between cameras. Presets and history live in `~/.cdb`, or in
`$CDB_HOME`.

On macOS, the system service `ptpcamerad` opens every camera so that photos can be imported, and
only one program can use a camera at a time. When it is in the way, cdb stops it and macOS
starts it again later; nothing is switched off. cdb leaves it alone while Photos or Image Capture is
open, or if `CDB_KEEP_PTPCAMERAD` is set. An import by another program would be interrupted.

Every change is read back from the camera before it is reported as done. cdb names
about 195 settings: image, drive, exposure, color, focus, movie and display. A
configuration holds those that can be changed at the time, so it is not a full backup
of the camera: button assignments, for example, are not included. cdb never changes
debug mode, network, USB power, date, file numbering or card formatting. A
value shown as `#9` has no documented meaning yet.

`shoot` and `tether` first set the camera to save photos both on its cards and on the
computer, and leave it so: no photo depends on a cable or on another disk. The camera's own
default while connected can be the computer only. With autofocus, the camera takes no photo
until it finds focus.

`shoot --only-computer` leaves the cards alone. Afterwards it puts the setting back, or on both
if it was the computer only. It is for tests that can be repeated: a photo that is not copied,
such as after a pulled cable or on a full disk, is lost.

`shoot --with mode=manual shutter-speed=10s` uses settings for those photos only, and
then puts everything back. This also works for the mode, whatever the dial says.

`shoot --pixel-shift` takes one Pixel Shift burst. First put the camera on a tripod, and in
its menu, under Shooting > Drive Mode > Pixel Shift Multi Shoot, switch the mode on and
choose 4 or 16 shots and the shortest interval. cdb then presses the shutter once and copies
files until every RAW file has arrived and the camera reports that it is done. If some are
missing it fails and says how many arrived, and never presses again. How long it waits
depends on the exposure, the interval and the number of shots. Ctrl-C stops the copying, but
not the burst in the camera. 16 uncompressed files of an A7R V take about 2 GB.

- The camera does not merge the files: open them in Sony's
  [Imaging Edge Desktop](https://support.d-imaging.sony.co.jp/support/ilc/psms/ilce7rm5/en/index.html).
- You switch the mode on and off by hand. Sony documents the USB controls that do so, but not
  for this camera, and cdb sends nothing whose effect is not documented. While the mode is
  on, the camera itself sets and locks other settings, such as uncompressed RAW and the
  electronic shutter. They return when you switch it off.
- While the mode is on, `shoot` without `--pixel-shift` presses nothing and says why, because
  it could return after a part of the burst.

With [Claude Code](https://claude.com/claude-code) and `uv`, `/camera-check` in this
repository runs a guided check of the camera and lens for faults and dirt, such as a
new lens or a dusty sensor. It takes and measures the photos, and says what to do. It also
measures the sharpness of a lens and sensor together (MTF50) from a printed chart. The
same chart measures an Android phone that saves RAW photos, through `adb`,
and puts both side by side: detail, distortion, dark corners, colour fringes and grain.
A second skill, `/cdb`, explains to Claude how to use the camera with cdb.

Lab-style comparisons of several cameras, with zoom steps, finished photos and a website,
live in [realdetail](https://github.com/Napolitain/realdetail).

`cdb config export` copies the file that the camera's Save/Load Settings menu makes, in
Sony's own format. It may contain personal data, so think before publishing it. cdb
cannot load it back; use the camera's menu for that.

`cdb learn` asks you to change a menu item on the camera, finds the property that moved,
and keeps your name for it in `~/.cdb/learned.toml`. Learned names only affect what `props`
and `watch` show. They never make a property writable.

- **Safe by design:** stock firmware only. cdb never modifies firmware, and refuses
  any PTP operation, and any write to a property, that is not on its allowlists
  (`crates/libcdb/src/safety.rs`).
- **Platforms:** Linux, macOS and Windows, with macOS developed first. There is also an app
  for [Android](#android-app).
- **Transport:** USB. [Wi-Fi](#wi-fi) is an experiment that is not built in by default.

See [AGENTS.md](AGENTS.md) for the safety, working, verification and commit policies.

```
crates/libcdb/         library, for any front end
  src/safety.rs        allowlists of PTP operations and writable properties
  src/ptp.rs           generic PTP: datasets, containers, sessions
  src/sony.rs          Sony extension: handshake and properties
  src/settings.rs      named settings: labels, planning and applying changes
  src/config.rs        configuration files
  src/editor.rs        what every front end does: change, undo, use files, shoot, tether
  src/capture.rs       taking photos and copying them
  src/capture/pixel_shift.rs  taking a Pixel Shift burst
  src/watch.rs         detecting property changes
  src/learn.rs         naming unknown properties with the user
  src/history.rs       change history for undo
  src/fake.rs          simulated A7R V for tests (feature `fake` for other crates)
  src/usb.rs           USB transport
  src/net.rs           PTP over a network, experimental (feature `wifi`, off by default)
  src/net/ssh.rs       SSH tunnel to the camera
  src/net/known.rs     cameras that were trusted
  src/usb/list.rs      finding cameras (not on Android, where the system does)
  src/usb/macos.rs     taking the camera from the photo import of macOS
crates/cdb/            command line
  src/cli.rs           parsing and printing
  src/cli/wifi.rs      trusting and opening a camera over the network (feature `wifi`)
  src/main.rs          binary (keep it thin, excluded from coverage and mutation)
crates/*/tests/        integration tests
android/bridge/        lets the app use the library (Rust and UniFFI, own workspace)
android/app/           Android app (Kotlin)
```

## Wi-Fi

Experimental, and **not yet tried with a real camera**, only with the simulated one. It is left
out unless you ask for it when building:

```sh
cargo build --release                            # USB only
cargo build --release -p cdb --features wifi     # USB and Wi-Fi

cdb --wifi 192.168.1.5 get iso                   # the camera's address
```

Every command then works as over USB, except `devices` and `shoot --only-computer`. The
connection always goes through SSH, so switch on Access Authen. in the camera's network menu.
Pairing without SSH is not supported.

The first time, cdb shows the camera's fingerprint. Compare it with the one under Access Authen.
Info: that proves that you reached your camera, and no password is sent before. cdb remembers the
fingerprint and the user name in `~/.cdb/wifi.toml`, but never the password, which it asks for each
time. If the camera gets a new fingerprint, such as after a reset, cdb refuses it until you
remove its entry there.

## Android app

The app in `android/` shows the camera's settings and changes them, undoes changes, takes
photos and tethers. Photos go to the cards and to `DCIM/cdb` in the phone's gallery. It uses
the same library as the command line, with the same allowlists. The phone needs Android 13,
a 64-bit ARM processor and USB host mode.

Connect the camera to the phone with a USB data cable, set to Remote Shooting, and allow the
access. If another app such as the gallery opens first, close it.

**Shoot** shows the last photo, a dial for aperture, shutter speed, ISO and exposure
compensation, and the shutter button. Each change can be undone from its message. While
**Tether** is on, photos taken with the camera's own button arrive on the phone. **Settings** lists
everything else, with a search. The screens are written with Jetpack Compose.

To build it, install the Android SDK with platform 37.2, build tools 37.0.0 and NDK
30.0.16248370, and a JDK 21:

```sh
rustup target add aarch64-linux-android
cd android
ANDROID_HOME=/path/to/sdk ./gradlew :app:assembleDebug :app:testDebugUnitTest :app:lintDebug
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

To try the app without a camera, build `:app:assembleSimulated` and install
`app/build/outputs/apk/simulated/app-simulated.apk`. It is a second app, "cdb simulated", which can only talk to
a simulated A7R V: settings, undo and photos work, and while tethering, a photo arrives every
few seconds. Its pictures go to `DCIM/cdb simulated`.

The tests need no phone. They draw each screen to `android/app/build/screens`.

`android/bridge` is not in the main workspace, so `cdb` gets none of its dependencies.

## Development

Hooks run via [prek](https://prek.j178.dev).

```sh
prek install                         # install pre-commit + pre-push hooks
cargo run
cargo test
prek run -a                          # pre-commit hooks
prek run -a --hook-stage pre-push    # pre-push hooks
```

- pre-commit: `cargo fmt`, `cargo clippy --fix`, `cargo clippy -D warnings`
- pre-push: `cargo clippy -D warnings`, `cargo llvm-cov` (tests + coverage gate)

Opinionated defaults:

- Toolchain pinned in `rust-toolchain.toml`; rustup downloads it automatically.
- Clippy `pedantic`, `nursery` and `cargo` groups, `unsafe_code` forbidden.
- `-C target-cpu=native` for all builds (`.cargo/config.toml`).
- Release profile: fat LTO, 1 codegen unit, stripped, `panic = "abort"`.

## Optional Nix shell

Installing the tools directly on NixOS (or another OS) remains supported. The
optional shell supports x86_64/aarch64 Linux and Apple Silicon macOS. With Nix
flakes enabled:

```sh
nix develop --command "$SHELL"       # keep your shell, aliases and prompt
# Or: nix develop                   # use Nix's default Bash shell
```

Then run the normal development commands in this README. The flake uses `github:NixOS/nixpkgs/nixpkgs-unstable`.
To refresh to the latest unstable packages, run `nix flake update nixpkgs`,
then leave and re-enter the shell. Commit the updated lock file with your project.

The shell supplies rustup, cargo-llvm-cov, cargo-mutants and a native linker.
Rustup still installs the compiler and components from `rust-toolchain.toml`.

## Complexity

Clippy's `cognitive_complexity` restriction lint is explicitly enabled and fails
above 15 through the existing `-D warnings` hooks and CI. The threshold lives in
`clippy.toml`. This is Clippy's own control-flow heuristic, not the same algorithm
as Sonar's cognitive complexity; Clippy has no separate cyclomatic-complexity lint.
See the [lint documentation](https://rust-lang.github.io/rust-clippy/master/index.html#cognitive_complexity)
for its limitations. Refactoring is manual.

## Coverage

[cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov) (`cargo install --locked cargo-llvm-cov`) runs the tests on pre-push and in CI, and fails below 80% line coverage (`--fail-under-lines` in `prek.toml`).

```sh
cargo llvm-cov --all-targets          # terminal summary
cargo llvm-cov --all-targets --html   # target/llvm-cov/html
cargo llvm-cov --all-targets --lcov --output-path lcov.info
```

## Property-based testing

[proptest](https://proptest-rs.github.io/proptest/) is a dev-dependency. It runs with `cargo test`. Failing cases are saved to `proptest-regressions/`; commit them so they're always replayed.

```rust
proptest::proptest! {
    #[test]
    fn sort_is_idempotent(mut v in proptest::collection::vec(0i32..100, 0..50)) {
        v.sort();
        let once = v.clone();
        v.sort();
        proptest::prop_assert_eq!(v, once);
    }
}
```

## Mutation testing

[cargo-mutants](https://mutants.rs) (`cargo install --locked cargo-mutants`), on demand and weekly in CI (`.github/workflows/mutation.yml`); fails if any mutant is missed:

```sh
prek run --hook-stage manual cargo-mutants --all-files
cargo mutants --in-diff <(git diff main)   # only mutants in your changes
```

Results are in `mutants.out/` (`missed.txt` lists survivors). Config in `.cargo/mutants.toml`.

## Profile-guided optimization

The pinned rustup toolchain includes `llvm-tools-preview` for
[rustc instrumentation PGO](https://doc.rust-lang.org/rustc/profile-guided-optimization.html).
Use its `cargo` and `rustc` on PATH (the Nix shell supplies rustup).
Create an executable `train.sh` that runs `"$1"` with representative inputs:

```sh
./tools/perf-build baseline
./tools/perf-build pgo -- ./train.sh
# Smoke test only: ./tools/perf-build pgo -- env
```

The helper builds instrumentation, runs training, merges with the matching LLVM
tool, then rebuilds with the profile. Training must exit normally to flush counts.
Both variants retain release **fat LTO**, one codegen unit, strip and panic settings.
Native CPU flags
match `.cargo/config.toml` by default; `RUSTFLAGS` / `CARGO_ENCODED_RUSTFLAGS`
are honored for both variants. Keep those defaults aligned if you edit the config.

Outputs: `target/pgo-baseline/<host>/release/cdb` and
`target/pgo-use/<host>/release/cdb`. Fresh profiles and input records live
under `target/pgo-data/`; fresh paths prevent stale Cargo profile-use builds.
Normal builds remain independent. Run profiling builds serially and retrain after
source/toolchain/workload changes; coverage profiles cannot be substituted.

Check the optimized executable's correctness and compare both binaries on separate
representative evaluation inputs with repeated runs (e.g. `hyperfine --warmup 3`).
Review missing-function warnings and compare latency, memory and size too; no gain
is guaranteed.

Stable rustc exposes instrumentation PGO here. AutoFDO and Propeller are not
provided as stable modes; sharing an LLVM backend is insufficient.
