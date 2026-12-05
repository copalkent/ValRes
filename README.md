# ValRes

A lightweight, open-source Windows **Valorant True Stretch** & display resolution utility built with **Rust** and **Tauri**.

<p align="center">
  <img src="src/menu_valres.png" alt="ValRes UI" width="760" />
</p>

---

## Features
- **Instant True Stretch Switching:** Uses native Win32 `ChangeDisplaySettingsW` at your display's maximum refresh rate with `dmDisplayFixedOutput` left at default so your GPU stretches `1440 × 1080` (or any custom resolution) full-screen with **no black bars**.
- **Global Hotkey Toggle (`F9` default):** Press `F9` (configurable to `F8`, `F10`, `F11`, or `Ctrl+Shift+R`) anytime in-game or in the lobby to toggle between `1920 × 1080` and your chosen stretched resolution.
- **Built-in Device Manager Monitor Toggle:** Enable or disable PnP monitors directly inside ValRes (using `SetupDiCallClassInstaller` / elevated `pnputil.exe`) without opening Windows Device Manager. Includes a fail-safe preventing you from disabling your last active display.
- **Saved Custom Resolutions:** Enter any `Width × Height`, click **Save** to keep it in your preset list across restarts, or **Apply** immediately.
- **Instant Startup & Single-Instance Lock:** Zero external network dependencies at launch, and opening ValRes while it's already running focuses the existing window instead of spawning duplicates.
- **System Tray:** Closing (`×`) hides ValRes to the system tray so your hotkey keeps working in the background. Right-click the tray icon → **Quit** to exit completely.

---

## Safety & Anti-Cheat (Is This Bannable?)

**No — ValRes is 100% safe and not bannable.**

- **Standard Windows APIs Only:** ValRes only calls official Windows display (`EnumDisplaySettingsW`, `ChangeDisplaySettingsW`) and Device Manager (`SetupDiCallClassInstaller`, `pnputil.exe`) APIs—the exact same operations performed by Windows Display Settings and Device Manager.
- **Zero Game Interaction:** ValRes **never** reads, writes, hooks, injects into, or interacts with Valorant's process memory, files, or Riot Vanguard. It does not automate in-game inputs or clicks.
- **100% Open Source:** Every line of Rust and HTML/JS source code is available in this repository for full inspection, security review, and self-building.

---

## How to Use (Valorant True Stretch)

1. **Disable Secondary / Internal Monitor (if needed):**
   - Open **ValRes** and use the **Device Manager Monitors** panel on the right to disable your extra/internal display.
2. **One-Time Valorant Video Setup:**
   - Open **Valorant** → **Settings** → **Video** → **General**.
   - Set **Display Mode** to **Fullscreen** and **Aspect Ratio Method** to **Fill**, then click **Apply**.
   - Switch **Display Mode** to **Windowed Fullscreen** and click **Apply**.
3. **Toggle In-Game:**
   - Keep `1920 × 1080` in the lobby.
   - Once in-game, press **`F9`** (or click `1440 × 1080` in ValRes) to switch to stretched resolution with no black bars.
   - Press **`F9`** again to switch back to `1920 × 1080`.

---

## Build from Source (Release `.exe`)

### Prerequisites
- [Node.js](https://nodejs.org/)
- [Rust](https://www.rust-lang.org/tools/install) (with MSVC Build Tools for Windows)

### Commands
```powershell
npm install
npm run tauri build
```

The compiled installer and standalone `.exe` will be output to:
- `src-tauri/target/release/valres.exe`
- `src-tauri/target/release/bundle/nsis/` (NSIS installer)
- `src-tauri/target/release/bundle/msi/` (MSI installer)

### Development
```powershell
npm run tauri dev
```

---

## License

Licensed under the [MIT License](LICENSE) — free to use, review, modify, and distribute.
