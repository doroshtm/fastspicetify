# fastspicetify

[Spicetify](https://spicetify.app) themes on [spotifast](https://github.com/crmne/spotifast). A small CSS engine works out each theme's look and theme scripts run in an embedded interpreter, so spotifast remains fast and light.

![Four themes: Default Dynamic twice, Dribbblish Dynamic and Lushy](docs/preview.jpg)

Unofficial, and not affiliated with Spotify, Spicetify or spotifast. Please report problems here, not to them.

## What works

- **A Themes page in the app.** Browse Spicetify's catalogue, then install, switch, change colour scheme or remove. It is the sparkles icon in the top bar.
- **`color.ini` and `user.css`.** Colours, gradients, borders, corners, shadows, spacing, fonts and hover effects.
- **`theme.js`.** Themes can follow the playing song, and add buttons to the top bar and a line under the song.
- **Backgrounds.** Blurred, moving or fixed pictures behind the app. Covers too faint to notice are shown stronger, and the Themes page has a switch for the theme's own strength.
- **Controls.** Themes can hide some, resize the player bar, play button, covers and volume slider, and bring their own icons.

spotifast keeps its own layout under every theme. Without a theme it looks and runs as it always does.

## What does not

- Settings windows that themes add, CSS animations and `woff2` fonts.
- Themes that rebuild Spotify's whole page, or draw their own canvases, show only in part.
- Linux and macOS are untested.

[DESIGN.md](DESIGN.md) has the full list, how it all works, and measurements.

## Build

You need Windows, Git, [Rust](https://rustup.rs) 1.98 or newer, and a C compiler. It is tested with the `x86_64-pc-windows-gnu` toolchain and GCC 15 from [WinLibs](https://winlibs.com).

```powershell
git clone https://github.com/doroshtm/fastspicetify
cd fastspicetify
.\build.ps1
```

This downloads spotifast 0.19.0, applies the patch in `patches/`, and puts `spotifast-themed.exe` and `fastspicetify.exe` in `dist\`. The last step is slow: allow 10 minutes or more. MilkDrop and Soloist's visualisers are left out of this build.

## Use

Open `spotifast-themed.exe` and pick a theme on its Themes page. Signing in works as in spotifast.

- **With spotifast installed,** both share settings and sign-in.
- **With a portable spotifast,** put both files from `dist\` in its folder, beside `spotifast-portable.txt`.

Only one of the two apps can be open at a time. Keep the name `spotifast-themed.exe`: spotifast's updater replaces a portable copy named `spotifast.exe` with the original app.

To use a theme folder of your own, choose it from a terminal and restart the app:

```powershell
.\dist\fastspicetify.exe use C:\path\to\theme-folder Dark-Base
```

## Safety

A theme's script cannot reach your sign-in, your files or the network, and is stopped if it takes too long. It can see what is playing and read its cover, control playback as a button would, and keep its own settings. Pictures are only loaded from Spotify, or from addresses written in the theme itself.

## Layout

| Folder | What it holds |
|---|---|
| `engine/` | The Rust crate that reads and installs themes, works out their CSS and runs their scripts |
| `runtime/` | The page as themes see it, and the JavaScript that gives scripts `document` and `Spicetify` |
| `patches/` | The changes to spotifast itself |
| `tools/` | Quick builds, screenshots and measurements for working on it |

## Licence

[MIT](LICENSE). [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) covers spotifast and the other work this builds on.
