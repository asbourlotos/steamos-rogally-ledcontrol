# Ally RGB Control

A small, independent, MIT-licensed tool for the original ROG Ally (RC71L) and ROG Ally X (RC72L/RC72LA) running SteamOS. No Decky, Windows, kernel patch, network service, or dependency installs. Optional systemd restoration uses a short-lived Rust process for native effects and an active worker only for software-generated effects. The UI is a **local browser-based desktop interface**, not an in-game overlay; it invokes the same Rust CLI. It does not contact the internet.

**0.4.0 feature release — brightness, native Aura, Comet and Starlight have been confirmed on a physical RC71L in earlier builds.** The previous build was verified on a real Ally in both Desktop and Gaming Mode. This release brings profile activation, stopping and temporary access into the UI, plus three new software effects and a wider speed range. The new administrative prompts and effects still require physical Ally verification. The Steam Deck itself and newer Xbox Ally models are not supported in this release. No real hardware write is performed merely by opening the app.

## Try the release

On your ROG Ally in SteamOS Desktop Mode, open Konsole and run:

```sh
mkdir -p ~/Downloads/allyrgb-v0.4.0
cd ~/Downloads/allyrgb-v0.4.0
base=https://raw.githubusercontent.com/asbourlotos/steamos-rogally-ledcontrol/main/releases/v0.4.0
curl -fLO "$base/allyrgb-0.4.0-linux-x86_64.tar.gz" && curl -fLO "$base/SHA256SUMS"
sha256sum -c SHA256SUMS && tar -xzf allyrgb-0.4.0-linux-x86_64.tar.gz
cd allyrgb-0.4.0-linux-x86_64
```

The checksum must report OK before extracting. The v0.4.0 installer allows compatible 0.3.x and 0.4.x CLI patch versions; run `./profile-service.sh check` to verify without sudo or service changes. This prebuilt alpha is included in the repository so you can try it without a compiler. Once extracted, run:

```sh
./allyrgb status --json
./allyrgb ui --demo          # preview without touching hardware
./install.sh                 # optional: installs into ~/.local/bin and adds launcher
./allyrgb ui                 # launches a local browser window
```

If your Downloads directory is mounted noexec, copy the extracted folder to your home directory first. Run the installer without sudo; no system files are modified. A terminal remains open for the UI, which listens only on a random localhost port with a random URL token and checks write-request origin/host. Close it to stop the UI. Uninstall with the supplied uninstall.sh or run `~/.local/bin/allyrgb-uninstall` after installation. Close the UI first. The uninstall script removes the executable, launch icon, shortcuts and helper commands, plus optional root-owned restoration files if installed (sudo may prompt). It does not erase your saved draft or write hardware preference changes. If you explicitly granted temporary access, run `./permission.sh revoke` and/or `./permission.sh sleep-revoke` for the respective grants before uninstalling (or reboot to restore defaults).

## Commands

```sh
allyrgb status --json
allyrgb off
allyrgb brightness 50
allyrgb color '#A7BAFF'
allyrgb sleep off
```

If not on PATH, use ~/.local/bin/allyrgb or ./allyrgb. Brightness is scaled to the driver's maximum, and brightness/color/sleep writes are checked against the driver. These are **driver values**, not a guarantee of visible output; stock drivers may not control an autonomous rainbow animation. Color uses only known kernel RGB layouts. Driver writes can require permission. Stock SteamOS drivers exposing four packed 24-bit zones can clamp intensity to 255, making red/green or full RGB impossible; the app disables that unreliable path and directs you to Aura instead. [Investigation](https://github.com/gloverthe/AllyRGB). Try the GUI without sudo first; if a driver write is denied, use the CLI with sudo for that specific command, not the whole UI.

## Everyday use

1. Open Ally RGB Control and select an effect in **Lighting profile**.
2. Choose color, brightness, speed and direction. Preview is optional; use **Grant temporary access** if the device blocks direct preview.
3. **Save & activate** saves the draft, asks for system authentication once, installs/replaces the boot and wake profile and refreshes status. **Save draft** saves without changing lighting or needing authentication.
4. **Stop restoration** disables boot/wake restoration and stops the animation worker, preserving the saved choices. Use Save & activate to re-enable it.
5. **Device access** offers grant/revoke for the validated Aura device and, where supported, the separate sleep attribute. No permanent access rule or passwordless sudo is installed.

The default OS password prompt uses [polkit/pkexec](https://polkit.pages.freedesktop.org/polkit/pkexec.1.html); the page does not ask for or receive your password. If the session lacks a graphical authentication agent, select **Terminal password prompt** first, then click the desired action. A Konsole window invokes sudo with the specific operation and stays open so you can read the result; close it to refresh status. If neither prompt is visible in Gaming Mode, perform authenticated setup in Desktop Mode. The installed profile continues running in Gaming Mode. No privileged browser/server, network listener, sudoers entry, app-managed password storage or permanent polkit rule is added.

The authenticated CLI revalidates supported hardware, the exact requested action, caller UID and profile fields. Temporary grants affect only the validated HID interface or sleep attribute. The root-owned program and service files are installed atomically from the authenticated running executable and embedded service templates, not arbitrary paths or shell commands. Legacy CLI scripts below remain available as fallbacks.

## UI crash diagnostics (0.4.0)

Close older UI instances before updating. Extract this release and run `./install.sh` (no sudo), then launch `./allyrgb ui`. There is no need to reinstall or stop a working boot/wake lighting service.

The terminal prints a per-session log path under `~/.local/state/allyrgb/logs/` (or `$XDG_STATE_HOME/allyrgb/logs/`). Logs include Unix timestamps, startup, a minute heartbeat, request duration, CLI command names, errors, panic/backtrace information, and the server's exit code or terminating signal. Logs never include the random browser URL/session token or command bodies. Detailed log events are capped at approximately 2 MiB per session; final errors and exits are still written. No upload or telemetry.

If it stops responding, keep the terminal open long enough to note the error, then press Ctrl+C. Share the session log (review its contents first) from the printed path. If the desktop closed the whole process, list the latest log files with:

```sh
ls -lt "${XDG_STATE_HOME:-$HOME/.local/state}/allyrgb/logs/" | head
```

A normal Ctrl+C is logged separately from an unexpected server exit. A process-level supervisor can report a child crash even if its Rust error handler cannot run. A killed supervisor, total system failure or power loss may leave only the last written entries. The UI uses bounded concurrent connections, a four-second request deadline and an eight-second hardware command timeout (20 seconds for preview; up to 150 seconds for authenticated actions). One hardware operation at a time; a timed-out operation is not retried automatically. The browser displays a disconnected status and disables hardware controls if the server is unavailable. The optional lighting service remains independent.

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

## Saved profiles, boot and wake restoration (optional)

Your tested native Aura settings may be overwritten by the SteamOS driver on boot, sleep/wake, or another LED manager. The UI's **Saved lighting profile** section lets you select an effect, fixed or random color, brightness, rate and direction. Save the draft without touching the hardware, or use Preview to test it first (enable direct Aura control for previews).

```sh
# Example CLI equivalent of saving a draft
./allyrgb profile-save breathe '#A7BAFF' medium right 33
# Activate automatic restoration in Gaming Mode and Desktop Mode
./profile-service.sh install
```

The explicit installation step requires sudo. It copies the verified binary and a validated, root-owned settings file to `/etc/allyrgb`; systemd units live in `/etc/systemd/system`. It does not modify kernel files, add sudoers/polkit rules, or change permanent HID permissions. A resume unit uses systemd's sleep.target lifecycle to restart the profile process after waking. It waits four seconds, then allows up to 20 more seconds for the validated controller interface to return. It does not indefinitely fight another LED manager. If SteamOS overwrites its state later, manual restart may be required; this is the hardware acceptance test.

**To activate a changed draft**, click Save profile draft, then run:

```sh
./profile-service.sh sync
# or, if installed via install.sh:
~/.local/bin/allyrgb-profile-service sync
```

The UI distinguishes the locally saved draft from the installed boot/wake profile. Save & activate uses system authentication to install and restart the service. The legacy sync script uses sudo. Neither makes the browser server privileged or allows the root service to read a user-writable configuration. The normal driver brightness and sleep controls do not automatically rewrite the saved startup profile; use an Off profile to keep the rings off at boot/wake. The sleep animation and all four MCU power flags are left unchanged by profile application.

```sh
./profile-service.sh status
journalctl -u allyrgb-profile.service -n 30 --no-pager
./profile-service.sh stop      # stop and disable boot/wake restoration, retain profile
./profile-service.sh sync      # re-enable and apply draft
./profile-service.sh remove    # remove both units and root-owned files
```

Uninstall removes the optional restoration service too. A native profile sends the effect and brightness, then exits; the custom worker below runs only for the selected software effect. A four-second delay is expected every boot/wake or sync.

## Custom effects

The original Ally exposes **four RGB zones**, two half-rings per stick. This does not imply individual physical pixels or arbitrary spatial gradients. Each zone is one color at a time; the diffuser may blend colors. The software animates color/brightness over time using the documented volatile four-zone report (0x5A D1 08 0C), without repeatedly committing settings to the MCU.

- **Starlight:** independently timed smooth twinkles, with a faint base glow, fixed color or random colors picked per twinkle. Slow/medium/fast control fade duration.
- **Comet:** a moving highlight with a fading tail across four zones, direction and speed control, fixed color or a new random color each full cycle.
- **Color Wave:** a smooth phase-shifted brightness wave over four zones; with random color enabled, the wave interpolates between palette colors.
- **Scanner:** a back-and-forth sweep with a soft tail; choose starting direction, fixed color or a new random color per sweep.
- **Strobe:** hard on/off across all four zones, fixed color or a new random color per flash. Slow 0.5 Hz, Medium 1 Hz, Fast 2 Hz. The UI requires explicit acknowledgment of the flashing-light warning; avoid if flashing lights cause discomfort or seizures.

For the other software effects, Slow now uses a 4400 ms base period, Medium 1400 ms, Fast 425 ms (slow half the former rate and fast twice the former rate). Native Aura exposes three firmware-defined speed levels, so its settings are unchanged. Four zones are solid individually; these animations blend in time, not by individually addressing physical LEDs within a zone.
- **Random color:** choose random for Static or Breathing and a color is chosen on every application/restore. Color Cycle and Rainbow have their own built-in color sequences.

```sh
./allyrgb profile-preview starlight random medium right 33
./allyrgb profile-save starlight random medium right 33
./profile-service.sh sync
```

Preview only lasts eight seconds, then leaves the last frame until another effect is applied. The saved software animation runs at at most eight updates/second as a single small worker while selected; it will stop when the service is stopped or a different saved profile is activated. To avoid competing writes, stop any running custom profile before previewing or changing live driver/Aura settings. The direct four-zone feature requires the validated 0x5A report; it is unavailable on unrecognized firmware. New effects and widened speeds need physical verification on RC71L/RC72L. No unsupported per-key effects, zone-sync commands, firmware changes, or arbitrary reports are sent.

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
- [Four-zone volatile RGB report](https://lists.openwall.net/linux-kernel/2024/08/06/358): documented driver protocol for four RGB zones.
- [systemd sleep.target lifecycle](https://www.freedesktop.org/software/systemd/man/latest/systemd.special.html#sleep.target): resume via ExecStop and StopWhenUnneeded.
- [Handheld Daemon rainbow issue](https://github.com/hhd-dev/ally-fix): explains why model-specific command validation matters. This utility does not implement the risky zone-sync command, firmware updates, or arbitrary registers.

The MIT license applies to the original implementation; external references retain their respective licenses. Driver/firmware readback is a future milestone, as are other models and Game Mode integration.
