# Ally RGB Control

A small, independent, MIT-licensed tool for the original ROG Ally (RC71L) and ROG Ally X (RC72L/RC72LA) running SteamOS. No Decky, Windows, kernel patch, permanent daemon, network service, or dependency installs. The UI is a **local browser-based desktop interface**, not an in-game overlay; it invokes the same Rust CLI. It does not contact the internet.

**0.2.0 alpha — brightness confirmed on a physical Ally with v0.1.0; v0.2.0 color and effects require device testing.** The new build addresses the stock driver color limitation and adds descriptor-sized Aura commands. The Steam Deck itself and newer Xbox Ally models are not supported in this release. No real hardware write is performed merely by opening the app.

## Try the release

On your ROG Ally in SteamOS Desktop Mode, open Konsole and run:

```sh
mkdir -p ~/Downloads/allyrgb-v0.2.0
cd ~/Downloads/allyrgb-v0.2.0
base=https://raw.githubusercontent.com/asbourlotos/steamos-rogally-ledcontrol/allyrgb-v0.2.0/releases/v0.2.0
curl -fLO "$base/allyrgb-0.2.0-linux-x86_64.tar.gz" && curl -fLO "$base/SHA256SUMS"
sha256sum -c SHA256SUMS && tar -xzf allyrgb-0.2.0-linux-x86_64.tar.gz
cd allyrgb-0.2.0-linux-x86_64
```

The checksum must report OK before extracting. This prebuilt alpha is hosted on the testing branch so you can try it without a compiler. Once extracted, run:

```sh
./allyrgb status --json
./allyrgb ui --demo          # preview without touching hardware
./install.sh                 # optional: installs into ~/.local/bin and adds launcher
./allyrgb ui                 # launches a local browser window
```

If your Downloads directory is mounted noexec, copy the extracted folder to your home directory first. Run the installer without sudo; no system files are modified. A terminal remains open for the UI, which listens only on a random localhost port with a random URL token and checks write-request origin/host. Close it to stop the UI. Uninstall with the supplied uninstall.sh or run `~/.local/bin/allyrgb-uninstall` after installation. Close the UI first. The uninstall script removes the executable, launch icon, shortcuts and helper commands, not saved hardware state; it never turns the rings back on. If you explicitly granted temporary access, run `./permission.sh revoke` and/or `./permission.sh sleep-revoke` for the respective grants before uninstalling (or reboot to restore defaults).

## Commands

```sh
allyrgb status --json
allyrgb off
allyrgb brightness 50
allyrgb color '#A7BAFF'
allyrgb sleep off
```

If not on PATH, use ~/.local/bin/allyrgb or ./allyrgb. Brightness is scaled to the driver's maximum, and brightness/color/sleep writes are checked against the driver. These are **driver values**, not a guarantee of visible output; stock drivers may not control an autonomous rainbow animation. Color uses only known kernel RGB layouts. Driver writes can require permission. Stock SteamOS drivers exposing four packed 24-bit zones can clamp intensity to 255, making red/green or full RGB impossible; the app disables that unreliable path and directs you to Aura instead. [Investigation](https://github.com/gloverthe/AllyRGB). Try the GUI without sudo first; if a driver write is denied, use the CLI with sudo for that specific command, not the whole UI.

## Experimental MCU commands

Only for the original Ally and Ally X. These are opt-in, gated on matching DMI model, USB identity, unique N-KEY Aura vendor usage, and supported feature/output report IDs and declared lengths. Modern firmware uses the 0x5A lighting path; older variants exposing only 0x5D use that path. The modern effect sequence reinitializes the LED page before staging/commit/apply. Nothing sends arbitrary commands or zone-sync packets. The raw mode is still experimental. They may not be available on every firmware/SteamOS version. Do not guess interface names or bypass detection. No arbitrary HID reports are accepted.

```sh
allyrgb off --experimental
allyrgb brightness 66 --experimental
allyrgb color '#A7BAFF' --experimental
allyrgb effect static '#A7BAFF' medium right --experimental
allyrgb effect rainbow '#A7BAFF' slow right --experimental
allyrgb power off off off off --experimental
```

Choose the direct Aura checkbox before using the color picker or effects on a stock driver. If the rings remain dark, use the separate MCU brightness control, not the driver brightness (which can switch the controller back to static/software mode). Brightness uses four hardware levels (off/low/medium/high); color/effect is global, not per-zone. Power arguments explicitly specify boot, awake, sleep, shutdown (in that order). They may persist on the MCU. To keep sleep unchanged, prefer the brightness command rather than rewriting the four power flags. Verify visually after each action and after a reboot; do not rely on the reported send result as proof the light changed. If an effect sequence fails, stop and inspect the result. Do not repeatedly send random packets.

The stock SteamOS driver doesn't reliably expose current mode or MCU power flags. The UI displays **Unknown** rather than inventing values, and shows last requests separately. Requests made under sudo may be saved under root's account instead of the desktop user's state directory. Other software or sleep/resume can change the hardware independently.

### Temporary device access

If the app discovers the exact Aura interface but cannot write it, SteamOS may have hidden it from the desktop user. No permissions are changed by installation. Run the following **as your ordinary user** from this extracted folder, review the displayed node, and enter your sudo password if you wish to grant temporary access:

```sh
./permission.sh grant
./allyrgb status --json
./allyrgb ui
```

Refresh the UI after the grant and enable direct Aura control. This gives your desktop account read/write access to the single validated ASUS controller HID interface, so other apps under your account can also access it while granted. It does not set a world-writable mode or persistent udev rule. Reboot/reconnect may clear the ACL; revoke explicitly with `./permission.sh revoke`. If setfacl is unavailable, run individual explicit commands like `sudo ./allyrgb color '#A7BAFF' --experimental` after reviewing the source and verifying the archive, **not a root browser UI**. If you do not want to grant access, you can continue using driver brightness. If sleep animation is readable but not writable, `./permission.sh sleep-grant` temporarily changes ownership of the single verified root-owned sysfs sleep attribute to your account; this does not toggle the lights. Refresh the UI. Revoke with `./permission.sh sleep-revoke` or reboot. If this is not available, use an individual `sudo ./allyrgb sleep off` if you specifically intend to disable it.

If the app reports no matching HID interface, run `./allyrgb diagnose`. This is read-only and reports model, kernel/BIOS versions, candidate HID interfaces, report types/lengths and LED state, not serial numbers. Do not manually pick an arbitrary hidraw device, disable InputPlumber, install kernel modules, or run permission changes globally. Only one LED manager should control the rings.

## Development

Rust stable, no crates or runtime dependencies. Release uses Linux musl for a self-contained binary.

```sh
rustup target add x86_64-unknown-linux-musl
cargo test --locked
./packaging/build-release.sh
```

Source: src/main.rs (CLI, sysfs, local HTTP bridge), src/protocol.rs (restricted packet encoding and detection), src/ui.html (UI). The local UI calls the executable for every real status read or command, without a shell. Demo mode never invokes hardware controls.

## Protocol references and limitations

- [Linux LED class](https://docs.kernel.org/leds/leds-class.html) and [hidraw interface](https://docs.kernel.org/hid/hidraw.html).
- [SteamOS issue 2260](https://github.com/ValveSoftware/SteamOS/issues/2260): confirms exposed LED interface and separate sleep control.
- [SteamOS issue 2371](https://github.com/ValveSoftware/SteamOS/issues/2371): documents hardware brightness and effect staging sequence. This implementation does not copy or install the kernel patch.
- [ROG Ally LED Control protocol documentation](https://github.com/bhoot1234567890/ROG-Ally-LED-Control): public protocol facts for the two original models, HID identity and power masks; no source code reused. Its report format is not verified on our physical hardware, and not all versions use the same report IDs.
- [Handheld Daemon RGB protocol](https://github.com/hhd-dev/hhd/blob/master/src/hhd/device/rog_ally/hid.py): modern driver report, mode and speed encoding.
- [SteamOS direct Aura investigation](https://github.com/Dragonk/decky-ally-rgb): explains permissions, 0x5A effect commit and LED-page initialization; our independent implementation does not install Decky or a service.
- [Handheld Daemon rainbow issue](https://github.com/hhd-dev/ally-fix): explains why model-specific command validation matters. This utility does not implement the risky zone-sync command, firmware updates, or arbitrary registers.

The MIT license applies to the original implementation; external references retain their respective licenses. Driver/firmware readback is a future milestone, as are other models and Game Mode integration.
