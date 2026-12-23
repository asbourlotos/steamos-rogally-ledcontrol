# Ally RGB Control

A small, independent, MIT-licensed tool for the original ROG Ally (RC71L) and ROG Ally X (RC72L/RC72LA) running SteamOS. No Decky, Windows, kernel patch, permanent daemon, network service, or dependency installs. The UI is a **local browser-based desktop interface**, not an in-game overlay; it invokes the same Rust CLI. It does not contact the internet.

**0.1.0 alpha — hardware unverified.** Tested in x86-64 Linux and against simulated UI/protocol cases, not a physical Ally. The Steam Deck itself and newer Xbox Ally models are not supported in this release. No real hardware write is performed merely by opening the app.

## Try the release

On your ROG Ally in SteamOS Desktop Mode, open Konsole and run:

```sh
mkdir -p ~/Downloads/allyrgb-v0.1.0
cd ~/Downloads/allyrgb-v0.1.0
base=https://raw.githubusercontent.com/asbourlotos/steamos-rogally-ledcontrol/allyrgb-v0.1.0/releases/v0.1.0
curl -fLO "$base/allyrgb-0.1.0-linux-x86_64.tar.gz" && curl -fLO "$base/SHA256SUMS"
sha256sum -c SHA256SUMS && tar -xzf allyrgb-0.1.0-linux-x86_64.tar.gz
cd allyrgb-0.1.0-linux-x86_64
```

The checksum must report OK before extracting. This prebuilt alpha is hosted on the testing branch so you can try it without a compiler. Once extracted, run:

```sh
./allyrgb status --json
./allyrgb ui --demo          # preview without touching hardware
./install.sh                 # optional: installs into ~/.local/bin and adds launcher
./allyrgb ui                 # launches a local browser window
```

If your Downloads directory is mounted noexec, copy the extracted folder to your home directory first. Run the installer without sudo; no system files are modified. A terminal remains open for the UI, which listens only on a random localhost port with a random URL token and checks write-request origin/host. Close it to stop the UI. Uninstall with the supplied uninstall.sh.

## Commands

```sh
allyrgb status --json
allyrgb off
allyrgb brightness 50
allyrgb color '#A7BAFF'
allyrgb sleep off
```

If not on PATH, use ~/.local/bin/allyrgb or ./allyrgb. Brightness is scaled to the driver's maximum, and brightness/color/sleep writes are checked against the driver. These are **driver values**, not a guarantee of visible output; stock drivers may not control an autonomous rainbow animation. Color uses only known kernel RGB layouts. Driver writes can require permission. Try the GUI without sudo first; if a driver write is denied, use the CLI with sudo for that specific command, not the whole UI.

## Experimental MCU commands

Only for the original Ally and Ally X. These are opt-in, gated on matching DMI model, USB identity, exactly one HID device and its expected Aura feature-report descriptor. They may not be available on every firmware/SteamOS version. Do not guess interface names or bypass detection. No arbitrary HID reports are accepted.

```sh
allyrgb off --experimental
allyrgb brightness 66 --experimental
allyrgb effect static '#A7BAFF' medium right --experimental
allyrgb effect rainbow '#A7BAFF' slow right --experimental
allyrgb power off off off off --experimental
```

Brightness uses four hardware levels (off/low/medium/high); color/effect is global, not per-zone. Power arguments explicitly specify boot, awake, sleep, shutdown (in that order). They may persist on the MCU. To keep sleep unchanged, prefer the brightness command rather than rewriting the four power flags. Verify visually after each action and after a reboot; do not rely on the reported send result as proof the light changed. If an effect sequence fails, stop and inspect the result. Do not repeatedly send random packets.

The stock SteamOS driver doesn't reliably expose current mode or MCU power flags. The UI displays **Unknown** rather than inventing values, and shows last requests separately. Requests made under sudo may be saved under root's account instead of the desktop user's state directory. Other software or sleep/resume can change the hardware independently.

If status reports an Aura interface but says it is not writable, the UI disables experimental commands. To test raw commands, use the specific CLI command with sudo or (advanced) inspect the exact detected node and, if comfortable, temporarily grant your user an ACL on that **single** device with `sudo setfacl -m u:$(id -un):rw /dev/hidrawN` (replace N only with the exact number from status; optional setfacl may not be installed). That ACL can be removed with `sudo setfacl -x u:$(id -un) /dev/hidrawN` and is generally lost on re-enumeration. Never chmod all HID devices or run the browser UI with sudo. No permission changes are made by the installer.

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
- [Handheld Daemon rainbow issue](https://github.com/hhd-dev/ally-fix): explains why model-specific command validation matters. This utility does not implement the risky zone-sync command, firmware updates, or arbitrary registers.

The MIT license applies to the original implementation; external references retain their respective licenses. Driver/firmware readback is a future milestone, as are other models and Game Mode integration.
