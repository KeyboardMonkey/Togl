<p align="center"><img src="assets/togl.svg" width="88" alt=""></p>
<h1 align="center">Togl</h1>
<p align="center"><b>27 Windows settings, one click each.</b><br>A small window next to the clock that shows how every setting is right now, and changes it when you click.</p>

<p align="center">
  <a href="https://github.com/KeyboardMonkey/Togl/releases/download/1.0.0/togl-1.0.0.exe"><img src="assets/readme/download.webp" height="46" alt="Download for Windows"></a>
  &nbsp;
  <a href="https://togl.bukhari.dev"><img src="assets/readme/try.webp" height="46" alt="Try it in your browser"></a>
</p>
<p align="center">Windows 10 and 11, 64 bit. One 700 KB file. Free and open source.</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/hero-dark.webp">
    <img src="assets/readme/hero-light.webp" width="100%" alt="The three pages of the Togl window with switches such as HDR, Refresh rate, Dark mode and Bluetooth, clocks for three cities, and brightness and volume bars">
  </picture>
</p>

HDR is in Settings. Hidden files are in Explorer. The camera is in Device Manager, and pointer precision is in a dialog you open once a year. Togl puts them all in one window, one click away.

**Not sure yet?** [togl.bukhari.dev](https://togl.bukhari.dev) has a working copy of the window. Click the tiles there and nothing on your PC changes.

## Why you will like it

- **You see before you click.** Every tile shows its live status, also when you changed the setting somewhere else. Amber means on.
- **All screens at once.** HDR and 60 or 120 Hz switch on every screen that has them. Brightness and volume work together or one by one.
- **Real off switches.** Turn off the camera, microphones, main speaker or Ethernet as devices, the way Device Manager does.
- **More than switches.** Three clocks with live seconds, a screenshot tile, quick notes, a currency converter and the Recycle Bin.
- **Small and private.** One exe, written in Rust. No installer, no account, no telemetry. It [connects to nothing](#internet) until you allow the currency converter.

### Put your favourites first

Press the pencil, drag the tiles where you want them, and make each one small or wide.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/arrange-dark.webp">
    <img src="assets/readme/arrange-light.webp" width="400" alt="Arranging the tiles: HDR is being dragged to a new place">
  </picture>
</p>

### Make it any size

Keep it tiny in a corner, or pull it large until every tile is on one page. Togl remembers the place and the size.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/sizes-dark.webp">
    <img src="assets/readme/sizes-light.webp" width="100%" alt="Togl as a small window, a wide window and a large window with every tile on one page">
  </picture>
</p>

<p align="center"><sub>The pictures show example settings.</sub></p>

## Install

1. **[Download togl-1.0.0.exe](https://github.com/KeyboardMonkey/Togl/releases/download/1.0.0/togl-1.0.0.exe)** and put it in a folder on this PC where it can stay. All versions are on the [releases page](https://github.com/KeyboardMonkey/Togl/releases).
2. Start it. Windows may show "Windows protected your PC", because the exe is not signed yet. Choose **More info**, then **Run anyway**.
3. The window opens. From then on, Togl starts with Windows, quietly next to the clock. **Undo** in the last line of the window takes that back.

<details>
<summary><b>Check your download</b></summary>
<br>

Run this in PowerShell, in the folder with the download:

```powershell
Get-FileHash togl-1.0.0.exe
```

It must show this SHA-256 value, which is also in `togl-1.0.0.exe.sha256`:

```
8f21ae84a71a0bcb5848d216bdd441ecef66236c495830576e1f0cc408eb1bfc
```

</details>

A copy on a USB stick, in a network folder or in the folder for temporary files does not add itself to the start of Windows.

On Windows 11, Togl also keeps its icon visible next to the clock. Windows has no official way for a program to do that, so Togl sets the switch you find in Settings under "Other system tray icons", for its own icon only and only once. On Windows 10, drag the icon out from behind the small arrow.

## All switches

| Switch | What it does |
| --- | --- |
| HDR | HDR on all screens that have it |
| Refresh rate | 60 or 120 Hz on all screens that have both, at the same resolution |
| Contrast theme | Your contrast theme |
| Dark mode | Dark colours for apps and Windows |
| Mute mic | Mutes every microphone. It says "Muted" only when all of them are |
| Bluetooth, Wi-Fi | The radios |
| Keep awake | The PC and its screen stay on while Togl runs |
| Best performance | Windows 11 power mode, and back to the mode you had |
| Auto-hide taskbar | The Windows setting of that name |
| Hidden files, File extensions | Shown or hidden in Explorer |
| Desktop icons | Shown or hidden |
| Mouse accel. | "Enhance pointer precision" |
| Animations | The animation effects of Windows |
| Shutdown timer | Shuts the PC down in 60 minutes. Click again to cancel. A click also cancels a shutdown that something else has announced |
| Wi-Fi off on LAN | Turns Wi-Fi off while a network cable is connected, and on again when it is unplugged |
| Night tint | A warm colour over all screens |
| Metered Wi-Fi | Marks the connected Wi-Fi network as metered |
| Energy saver | On battery only |
| Do not disturb | Hides notification banners |
| Currency | Converts between 48 currencies. See "Internet" |
| Camera, Mic device, Speaker device, Ethernet | Switches the device itself off, as Device Manager does. See "Admin rights" |
| Language | Switches to your next keyboard language, for all programs |

Five more kinds of tiles do or show something:

| Tile | What it does |
| --- | --- |
| Clock | The time with seconds, and the date. A click opens the clock app of Windows with its alarms |
| Second and third clock | The time in a city you pick from 54. A click changes the city |
| Screenshot | Hides Togl and opens the Snipping Tool, like Windows + Shift + S |
| Quick note | Opens Sticky Notes, the notes app of Windows |
| Recycle Bin | Shows how many items are in it and their size, for all drives together. A click asks whether to empty it. What is emptied is gone for good |

If something is missing on your PC, its tile is grey and says why.

## Use

- **Click a tile** to switch it. Amber means on.
- **Pencil:** arrange the tiles. Drag a tile to move it, and hold it at the edge to take it to another page. Pull the handle at its right side to make it small or wide. The round arrow brings back the first order.
- **Move** the window by any empty place in it. **Resize** it at its edges, also while you arrange the tiles: more room gives more columns and fewer pages, and once all tiles are on one page, they grow. Togl remembers place and size.
- **Cross:** closes the window. Togl stays next to the clock, and a click on its icon opens the window again.
- **Pin:** keep the window on top of all others.
- **Mouse wheel** turns the pages, and moves a bar when the pointer is on it.
- **Small arrow** beside a bar: every screen, or every speaker and microphone, on its own.
- **Keyboard:** Tab and Enter, left and right for pages and bars, Esc to close. While arranging, Enter changes the size of a tile and Shift with left or right moves it.
- **New version:** just start it. It ends the old one, takes its place and keeps your settings. Point at the icon to see which version is running.
- **Right-click the icon** for "Start with Windows" and "Exit". Only "Exit" ends Togl.
- **Small i** at the bottom left: version, author, source code and website.

## Admin rights

Togl runs without admin rights. Only four switches need them: Camera, Mic device, Speaker device and Ethernet. They stay grey until you click **Unlock with admin** and confirm Windows' prompt.

This starts a second, hidden copy of Togl with admin rights. It accepts eight-byte messages that name one of these four switches and on or off. It finds the devices by itself, has no window and no internet access, and ends together with the panel, or after 15 minutes without a request.

If you use these four switches, keep the exe in a folder that only administrators can change, such as `C:\Program Files\Togl`. In "Downloads", another program could replace it, and the next admin prompt would start that program.

- A device that is off stays off after a restart, until you switch it on again. Without Togl, you can do that in Device Manager.
- **Camera** leaves infrared cameras for Windows Hello on.
- **Mic device** covers all microphones, **Speaker device** the main output only.
- Microphone and speakers often share one device. Togl tells you and asks first.
- Togl switches on only what it has switched off itself.

## Internet

Togl connects to nothing until you turn on the currency switch and confirm. Then it gets one table of rates from [api.frankfurter.dev](https://frankfurter.dev), one successful download a day. After a failed one, it tries again every ten minutes while the panel is open. Your amount and your currencies stay on the PC. Windows itself may check that site's certificate online. Without a connection, Togl uses the last rates and shows their date.

The links behind the small "i" open in your browser when you click them.

## Good to know

- **Metered Wi-Fi** is a Windows setting for that network. It stays after Togl is closed. Some PCs allow the change only with admin rights.
- **Energy saver** works by raising the battery level at which Windows turns it on. Switch it off in Togl to put your own level back.
- **Best performance** stays after Togl is closed. **Night tint**, **Keep awake** and the shutdown timer end with Togl, and Wi-Fi comes back if Togl had turned it off.
- **Night tint** belongs to Togl. Windows offers no way to control its own Night light.
- **Do not disturb** uses a part of Windows that Microsoft has not documented. It is available on Windows 11 24H2 and 25H2 only, and an update may end that.
- **Mute mic** mutes the microphones that are connected at that moment. One that you plug in later is live, and the tile then says "Partly muted".
- **Brightness** needs a screen that can be controlled over its cable (DDC/CI). Many have a setting for that in their own menu, and it can be off. Some lock their brightness while HDR is on, and most TVs do not offer it at all.
- **Wi-Fi off on LAN** does not notice the cable when Hyper-V shares that adapter through an external switch.
- **Screenshot** presses Windows + Shift + S for you. Windows ignores that while a program with admin rights is in front. Press the keys yourself then.
- A newer Togl replaces the running one when you start it. An older one asks first. **Night tint**, **Keep awake** and the shutdown timer end with the copy that is replaced.
- The panel has no screen reader support yet.

## Remove

1. Switch the camera, microphone, speaker and Ethernet back on if Togl turned them off.
2. Right-click the icon, clear "Start with Windows" and choose "Exit".
3. Delete the exe and the folder `%APPDATA%\Togl`.
4. If you used the switches that need admin rights, delete the list of switched-off devices, in a terminal with admin rights: `reg delete HKLM\SOFTWARE\Togl /f`

## Build

```powershell
cargo build --release --locked
```

You need Rust with the MSVC tools. The unit tests also run on Linux and macOS with `cargo test`. The published exe comes from the [build workflow](.github/workflows/ci.yml) of this repository.

`tests/windows.rs` checks the switches on a real Windows. It changes settings for a moment and puts them back:

```powershell
cargo test --test windows -- --ignored --test-threads=1 --nocapture
```

## License

[MIT](LICENSE). Exchange rates by [Frankfurter](https://frankfurter.dev).

Made by [Syed Bokhari](https://ishaqzafar.com). Website: [togl.bukhari.dev](https://togl.bukhari.dev)
