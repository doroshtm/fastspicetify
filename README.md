# fastspicetify

[Spicetify](https://spicetify.app) themes on [spotifast](https://github.com/crmne/spotifast). A small CSS engine works out each theme's look and theme scripts run in an embedded interpreter, so spotifast remains fast and light.

![](docs/preview.jpg)

On the picture above, four themes: Default Dynamic twice, Dribbblish Dynamic and Lushy.

Unofficial, and not affiliated with Spotify, Spicetify or spotifast. Please report problems here, not to them.

## What works

- **A Themes page in the app.** Browse Spicetify's catalogue, then install, switch, change colour scheme or remove. It is the sparkles icon in the top bar.
- **Extensions.** The same page has Spicetify's extensions, to install and switch on or off. Tested in the app: Shuffle+, Bookmark, Trash Bin, Loopy Loop, Keyboard Shortcut, Full App Display, Song Stats and Writeify.
- **Styles.** Colours, gradients, borders, corners, shadows, spacing, fonts and hover effects.
- **Theme scripts.** Themes can follow the playing song, and add buttons to the top bar and a line under the song.
- **Backgrounds.** Blurred, moving or fixed pictures behind the app. Covers too faint to notice are shown stronger, and the Themes page has a switch for the theme's own strength.
- **Controls.** Themes can hide some, resize the player bar, play button, covers and volume slider, and bring their own icons.

spotifast keeps its own layout under every theme. Without a theme it looks and runs as it always does.

## What does not

- Settings windows that themes add, CSS animations and `woff2` fonts.
- Extensions that need WebGL, video or Spotify's own page. Beautiful Lyrics does not load anywhere, since its server is gone, and Spicy Lyrics only allows Spotify's own app.
- Extensions cannot change your playlists.
- Themes that rebuild Spotify's whole page, or draw their own canvases, show only in part.
- macOS is untested.

[DESIGN.md](DESIGN.md) has the full list, how it all works, and measurements.

## Download

[Releases](https://github.com/doroshtm/fastspicetify/releases/latest) has a build for Windows and one for Linux, both for 64-bit Intel and AMD.

- **Windows:** unpack the zip where the app should stay and open `fastspicetify.exe`.
- **Linux:** unpack the archive and run `fastspicetify`. It needs glibc 2.34 and PipeWire 0.3.50 or newer, as in Ubuntu 24.04, Debian 12 and Rocky Linux 9. Ubuntu 22.04 is too old.

```bash
tar xzf fastspicetify-v*-linux-gnu.tar.gz
./fastspicetify-v*-linux-gnu/fastspicetify
```

The first start adds fastspicetify to the Start menu, or to the applications menu on Linux. If you delete that entry, it stays deleted.

**Autoupdates**: the app looks once a day for updates, downloads a new version and installs it the next time it starts. Settings can turn this off. For it to work, keep `fastspicetify-portable.txt`, which comes in the download, beside the app. The command-line tool is not updated with it.

## Build

You need Git, [Rust](https://rustup.rs) 1.98 or newer, and a C compiler.

**Windows** is tested with the `x86_64-pc-windows-gnu` toolchain and GCC 15 from [WinLibs](https://winlibs.com).

```powershell
git clone https://github.com/doroshtm/fastspicetify
cd fastspicetify
powershell -ExecutionPolicy Bypass -File .\build.ps1
```

**Linux** also needs the development files of ALSA, PipeWire and Clang. It is tested on Rocky Linux 9.

```bash
# Debian and Ubuntu
sudo apt install build-essential pkg-config libasound2-dev libpipewire-0.3-dev libclang-dev
```

```bash
# Fedora
sudo dnf install gcc make pkgconf-pkg-config alsa-lib-devel pipewire-devel clang-devel
```

```bash
git clone https://github.com/doroshtm/fastspicetify
cd fastspicetify
bash build.sh
```

Either script downloads spotifast 0.19.0, applies the patch in `patches/`, and puts the app, `fastspicetify`, and its command-line tool, `fastspicetify_cli`, in `dist`. The last step is slow: allow 10 minutes or more. MilkDrop and Soloist's visualisers are left out of this build.

## Use

Open `fastspicetify` and pick a theme on its Themes page. Signing in works as in spotifast.

- **With spotifast installed,** both share settings and sign-in. Its Flatpak on Linux keeps its own, so there you sign in again.
- **With portable spotifast,** which only Windows has, put everything from the zip in its folder, beside `spotifast-portable.txt`. Keep the name `fastspicetify.exe`: spotifast's updater replaces a portable copy named `spotifast.exe` with the original app.

Only one of the two apps can be open at a time.

To use a theme folder of your own, choose it from a terminal and restart the app:

```powershell
# Windows
.\fastspicetify_cli.exe use C:\path\to\theme-folder Dark-Base
```

```bash
# Linux
./fastspicetify_cli use ~/path/to/theme-folder Dark-Base
```

## Safety

Themes and extensions never get your sign-in or reach your files, and are stopped if they take too long. Extensions can use the internet, change your saved songs and read some of your data, such as your library and what you play, so install only what you trust.

A theme's script cannot use the network. It can see what is playing and read its cover, control playback as a button would, like or unlike that song, and keep its own settings. Pictures are only loaded from Spotify, or from addresses written in the theme itself.

## Layout

| Folder | What it holds |
|---|---|
| `engine/` | The Rust crate that reads and installs themes and extensions, works out their CSS, runs their scripts and lays out what they draw |
| `runtime/` | The page as themes see it, and the JavaScript that gives scripts `document` and `Spicetify` |
| `patches/` | The changes to spotifast itself |
| `tools/` | Quick builds, screenshots and measurements for working on it |

## Licence

[MIT](LICENSE). [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) covers spotifast and the other work this builds on.
