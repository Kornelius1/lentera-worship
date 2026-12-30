<p align="center">
  <img src="docs/images/logo.png" alt="Lentera Worship logo" width="120">
</p>

<h1 align="center">Lentera Worship</h1>

<p align="center">
  English | <a href="README.id.md">Bahasa Indonesia</a>
</p>

<p align="center">
  Presentation software for song lyrics, Bible verses, and worship slides.<br>
  Free for noncommercial use. Source available.
</p>

<p align="center">
  <a href="https://github.com/Kornelius1/lentera-worship/releases/latest">
    <img src="docs/images/download-button-en.svg" alt="Download Lentera Worship for Windows" width="300">
  </a>
</p>
<p align="center">
  <img src="https://img.shields.io/github/downloads/Kornelius1/lentera-worship/total?style=flat&label=downloads&labelColor=0A1F3D&color=EA2227" alt="Total downloads">
  <img src="https://img.shields.io/github/v/release/Kornelius1/lentera-worship?style=flat&label=release&labelColor=0A1F3D&color=F0BE5F" alt="Latest release">
  <img src="https://img.shields.io/badge/license-PolyForm%20Strict-EA2227?style=flat&labelColor=0A1F3D" alt="License">
</p>

https://github.com/user-attachments/assets/71da713c-bd73-4080-beab-ed725771b907

## Features

- **Song lyrics**: display lyrics slide by slide
- **Bible verses**: show scripture during the service
- **Projector view**: a clean output screen for the projector
- **Editor**: props, messages, guide lines, copy and paste style, and media alpha support
- **Export and save**: save or open sessions with props and messages, and export any combination of slides, props, and messages
- **Screens and stage timer**: choose the output display and show a countdown timer for the stage
- **Remote web**: control from a phone or computer on the same Wi-Fi, using an address and PIN or QR code
- **MIDI input**: next, previous, clear, blank, and clear all (tested with loopMIDI)
- **OSC and MIDI output** (beta): not yet tested with external controllers and devices
- **NDI output**: send the output over the network to NDI-compatible software ([ndi.video](https://ndi.video))
- **Spout output**: share the output with Spout-compatible software on Windows

<p align="center">
  <img src="docs/images/Screenshot1.png" alt="Empty workspace, ready to build a service" width="49%">
  <img src="docs/images/Screenshot2.png" alt="Workspace with songs and verses in the service order" width="49%">
</p>
<p align="center">
  <img src="docs/images/Screenshot3.png" alt="Projector output window" width="49%">
  <img src="docs/images/Screenshot4.png" alt="Bible verse view" width="49%">
</p>

## Download (Windows)

Get the latest installer from the [Releases page](https://github.com/Kornelius1/lentera-worship/releases/latest).
We recommend the `-setup.exe` file for most users. The `.msi` is for managed deployment.

> **About the Windows warning:** you may see "Windows protected your PC".
> Click **More info**, then **Run anyway**. The warning appears because the app
> is not yet digitally signed (no paid certificate), not because it contains a virus.

> **Remote web security:** remote web uses plain HTTP and is not encrypted. Use it only on a network you trust, and avoid public or shared Wi-Fi during a live event.

### Verify your download

Each release page lists SHA256 checksums. To check your file in PowerShell:

```powershell
Get-FileHash .\<file-name> -Algorithm SHA256
```

Compare the result with the checksum on the release page.

## Content and copyright

The license below covers the application code only. Song lyrics and Bible
translations may be protected by copyright. Make sure you have the right to use
any content you add.

## Bible translations

The app downloads Bible translations from [eBible.org](https://ebible.org). Each keeps its own license:

| Translation                          | License       |
| ------------------------------------ | ------------- |
| TSI (Terjemahan Sederhana Indonesia) | CC BY-SA 4.0  |
| BFA (Alkitab Gratis untuk Semua)     | CC BY-SA 4.0  |
| BSB (Berean Standard Bible)          | Public domain |
| WEB (World English Bible)            | Public domain |

The app uses the internet to download these translations. Their licenses are
separate from this project's license.

## NDI

NDI output is optional when building from source (`--features ndi`). Release
installers include it and bundle the NDI runtime (`Processing.NDI.Lib.x64.dll`)
from the NDI SDK by Vizrt NDI AB. That library is licensed under the
[NDI SDK License Agreement](http://ndi.link/ndisdk_license)
and is **not** covered by this project's license.

NDI® is a registered trademark of Vizrt NDI AB. [ndi.video](https://ndi.video)
Lentera Worship is not affiliated with or endorsed by Vizrt NDI AB.

**Build from source with NDI:** install the NDI SDK, copy `Bin\x64\Processing.NDI.Lib.x64.dll`
from the SDK to `src-tauri/libs/`, then run (from the `lentera-worship` folder):

```bash
cargo tauri build --features ndi --config src-tauri/tauri.ndi.conf.json
```

## Build from source

Requirements: [Rust](https://rustup.rs) 1.90 or newer, [Node.js](https://nodejs.org),
and the Tauri CLI.

```bash
cargo install tauri-cli --version "^2" --locked
cd lentera-worship
npm install
cargo tauri dev          # run in development
cargo tauri build        # build the installer
```

Building is permitted for noncommercial use of the unmodified source only.

## Privacy

Lentera Worship does not collect or transmit personal data. The only network
activity is downloading Bible translations from eBible.org when you choose to,
optional NDI and Spout output on your local network, and optional remote web,
OSC, and MIDI control on your local network.

## Contributing

Bug reports and suggestions are welcome through Issues. Pull requests are not accepted.

## Support the project

Lentera Worship is currently free for noncommercial use. If it helps you, you can support its development on [Saweria](https://saweria.co/lenteraworship).

## License

Starting with v0.1.8, Lentera Worship is licensed under [PolyForm Strict 1.0.0](LICENSE). It is free for noncommercial use, including church services. You may not modify, redistribute, or sell it without written permission. Third-party components keep their own licenses, see [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

## Third-party

Third-party components are not covered by the PolyForm Strict license and keep their own licenses, including FFmpeg (LGPL 2.1 or later), SpoutLibrary, the NDI runtime, and Font Awesome Free. See [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) for details and source links.
