<p align="center">
  <img src="docs/images/island.webp" width="100%" alt="Smooth Island. The island switches between music playback, volume, a calendar reminder, a Telegram notification and a focus timer.">
</p>

<p align="center">
  <strong><a href="https://github.com/nspdog/smooth-island/releases/download/island-0.7.1-grid/Smooth-Island-0.7.1-grid-win64.zip">Download for Windows 11 x64</a></strong> · <a href="docs/ISLAND.en.md">User guide</a> · <a href="https://t.me/nspdev">Telegram</a>
</p>

**Smooth Island** is a fork of [Smooth 0.7.1](https://github.com/fursonek/smooth/tree/v0.7.1) by [fursonek](https://github.com/fursonek). It replaces the Windows taskbar and Start menu.

## Changes in this fork

- **Dynamic Island.** The Home panel moves to the top of the screen and hides when idle. <kbd>Alt</kbd> + <kbd>Space</kbd> opens or closes it on the monitor under the pointer.
- **Notifications.** Alerts and system controls appear automatically. Swipe up, left or right to dismiss them.
- **Start menu.** <kbd>Win</kbd> opens a larger, centered menu. Drag pins to any cell, leave gaps or add rows. Drag a tile’s corner to resize it to 100%, 150% or 175%.
- **Folders.** Drag one app onto another to create a folder. Folders resize as you add or remove apps. Click the name to rename a folder.

![Moving a pinned app to the end of the first row in Start and pinning a Chrome tab to the dock](docs/images/start-chrome.webp)

- **Dock size.** Drag or scroll the divider next to Start to resize the dock from 70% to 150% in 5% steps. Other panels keep their scale.
- **Window placement.** When the dock reserves space, new and maximized windows can sit flush with it. Resizing the dock leaves other windows in place.
- **Chrome tabs.** Drop a detached tab or URL onto the unlocked dock to pin the site with its favicon. Each click opens a new Chrome window.
- **AI limits.** The widget shows active and recent Codex chats and ChatGPT notifications. Draft a prompt in the widget and send it from Codex.
- **End task.** Close an app from the Memory, CPU or GPU widget after confirmation. Protected processes show a lock.

## Run

Close Smooth and back up `%LOCALAPPDATA%\Smooth` if you already use it. Both versions share settings.

Extract the ZIP and run `smooth.exe`. To preview the dock alongside the Windows taskbar, run `.\smooth.exe --try` in PowerShell.

> This build is unsigned. **Update now** replaces Island with upstream Smooth. Download Island updates from [Releases](https://github.com/nspdog/smooth-island/releases).

---

<a href="https://t.me/nspdev"><img align="right" width="106" src="docs/images/nspdev.svg" alt="nspdev. on Telegram"></a>

[Build from source](docs/ISLAND.en.md#build-smooth-island) · [Privacy](docs/ISLAND.en.md#privacy) · [Architecture](docs/DESIGN.md) · [Telegram](https://t.me/nspdev)

[GPL-3.0](LICENSE) · `motion`, `shapes` and `compose` are available under MIT or Apache-2.0. Weather data from [Open-Meteo](https://open-meteo.com/) (CC BY 4.0).
