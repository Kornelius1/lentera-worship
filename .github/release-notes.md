<h1 align="center">Lentera Worship v{{VERSION}}</h1>

<p align="center">
  Presentation software for song lyrics, Bible verses, and worship slides.<br>
  Free and open source.
</p>

<p align="center">
  <a href="https://github.com/Kornelius1/lentera-worship/releases/download/v{{VERSION}}/LenteraWorship_{{VERSION}}_x64-setup.exe">
    <img src="https://raw.githubusercontent.com/Kornelius1/lentera-worship/main/docs/images/download-button-en.svg" alt="Download Lentera Worship for Windows" width="300">
  </a>
</p>

---

## ✨ What's new

### Editor and slides
- **Props and messages** in the slide editor, saved and opened with the session.
- **Export session** with a choice of foreground slides, background slides, props, messages, or any combination.
- **Screens** output to choose which display shows the slides.
- **Stage timer** for countdowns on stage.
- **Clear all** hides everything at once. Labeled "Clear" for familiarity.
- **Collapsible panels** for library, foreground, background, preview, and messages, with a layout reset option.
- **Guide lines** in the editor are more accurate.
- **Copy style, paste style, and apply style to group** for transform, opacity, and rotation.
- **Media style** copy and paste, including fit mode and alpha for videos with an alpha channel.
- **Preview modes** from lightweight static to live native preview.
- **Bulk tagging.** Right-click a multi-selection in the library and set or clear tags for all selected items.
- **Sorting** keeps groups sorted after adding files, with natural ordering (2 before 10).

### Outputs and control
- **NDI output** with a source name and per-layer selection.
- **Spout output** with per-layer selection and frame rate.
- **Remote web** control from a phone or computer on the same Wi-Fi, using an address and PIN or QR code.
- **MIDI input** for next, previous, clear, blank, and clear all. Tested with loopMIDI.

### Beta
- **MIDI output** not yet tested with external devices.
- **OSC** input and output. Not yet tested with external controllers.

## ⚠️ Notes
- Remote web uses plain HTTP (not encrypted). Use it only on a network you trust, and avoid public or shared Wi-Fi during a live event.

## 📥 Install (Windows)

1. Click the button above, or pick a file from **Assets** below:
   - `LenteraWorship_{{VERSION}}_x64-setup.exe` (recommended)
   - `LenteraWorship_{{VERSION}}_x64_en-US.msi` (for managed deployment)
2. Run the installer. If you see a blue "Windows protected your PC" warning, click **More info**, then **Run anyway**.

> **Why the warning?** The app is not yet digitally signed (no paid certificate). It does not mean the file contains a virus. The full source code is available in this repository.

This installer includes the NDI® runtime (see the license page shown during installation).

## 🔐 Verify your download

{{CHECKSUMS}}

To check in PowerShell:

```powershell
Get-FileHash .\<file-name> -Algorithm SHA256
```

NDI® is a registered trademark of Vizrt NDI AB. [ndi.video](https://ndi.video/)