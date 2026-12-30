<h1 align="center">Lentera Worship v{{VERSION}}</h1>

<p align="center">
  Presentation software for song lyrics, Bible verses, and worship slides.<br>
  Free for noncommercial use. Source available.
</p>

<p align="center">
  <a href="https://github.com/Kornelius1/lentera-worship/releases/download/v{{VERSION}}/LenteraWorship_{{VERSION}}_x64-setup.exe">
    <img src="https://raw.githubusercontent.com/Kornelius1/lentera-worship/main/docs/images/download-button-en.svg" alt="Download Lentera Worship for Windows" width="300">
  </a>
</p>

---

## 📄 License

Starting with v0.1.8, Lentera Worship is licensed under [PolyForm Strict 1.0.0](https://github.com/Kornelius1/lentera-worship/blob/v{{VERSION}}/LICENSE). Third-party components keep their own licenses, see [THIRD-PARTY-NOTICES.md](https://github.com/Kornelius1/lentera-worship/blob/v{{VERSION}}/THIRD-PARTY-NOTICES.md).

## ✨ Features

### Presentation and editor

- **Lyrics and Bible verses.** Show song lyrics and scripture slide by slide.
- **Slide editor.** Add props and messages, saved and opened with your session. Guide lines help with accurate placement.
- **Style tools.** Copy, paste, and apply to group for transform, opacity, and rotation. Media styles include fit mode and alpha for videos with an alpha channel.
- **Backgrounds and layout.** Control your background, lock the aspect ratio, or set a custom size.
- **Auto-fit text.** Long text shrinks to fit its box.
- **Slide names.** Thumbnails follow the slide text, or keep the name you give them.

### Workflow

- **Flexible workspace.** Collapse the library, foreground, background, preview, and message panels, or reset the layout.
- **Library tools.** Tag several items at once. Groups stay sorted in natural order (2 before 10).
- **Preview modes.** From a lightweight static preview to a live native preview.
- **Export sessions.** Choose any combination of foreground slides, background slides, props, and messages.

### Display and control

- **Screens and stage timer.** Choose the output display and show a countdown on stage.
- **Clear and fullscreen.** Hide everything at once with **Clear**, or bring the display back to fullscreen.
- **NDI and Spout output.** Choose which layers to send, with a source name for NDI and a frame rate for Spout.
- **Remote web.** Control from a phone or computer on the same Wi-Fi, using an address and PIN or QR code.
- **MIDI input.** Next, previous, clear, blank, and clear all, with a channel dropdown. Tested with loopMIDI.
- **OSC and MIDI output** (beta). Not yet tested with external controllers and devices. OSC commands are accepted only from this computer unless you add other IP addresses.

## ⚠️ Notes
- Remote web uses plain HTTP (not encrypted). Use it only on a network you trust, and avoid public or shared Wi-Fi during a live event.
- OSC has no PIN, and IP filtering can be bypassed by address spoofing. If you allow other devices, use a password-protected Wi-Fi reserved for the production team.

## 📥 Install (Windows)

1. Click the button above, or pick a file from **Assets** below:
   - `LenteraWorship_{{VERSION}}_x64-setup.exe` (recommended)
   - `LenteraWorship_{{VERSION}}_x64_en-US.msi` (for managed deployment)
2. Run the installer. If you see a blue "Windows protected your PC" warning, click **More info**, then **Run anyway**.

> **Why the warning?** The app is not yet digitally signed (no paid certificate). It does not mean the file contains a virus. The source code is available in this repository.

This installer includes the NDI® runtime (see the license page shown during installation).

## 🔐 Verify your download

{{CHECKSUMS}}

To check in PowerShell:

```powershell
Get-FileHash .\<file-name> -Algorithm SHA256
```

NDI® is a registered trademark of Vizrt NDI AB. [ndi.video](https://ndi.video/)