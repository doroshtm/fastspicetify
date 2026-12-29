# How fastspicetify works

Spicetify themes, including `user.css`, `color.ini` and `theme.js`, and extensions, on a patched [spotifast](https://github.com/crmne/spotifast). The app stays native: no webview and no browser engine.

## Parts

1. **The page** (`runtime/page.html`). Each part of spotifast's interface is described once, under the class names Spotify's page uses. A `data-part` name ties it to the place that draws it.
2. **CSS engine** (`engine/src/css.rs`, `style.rs`, `value.rs`). Works out every part's style when a theme starts and when its script changes something, never per frame. Matching rules are kept, so a new song only works values out again.
3. **Script engine** (`engine/src/script.rs`). Scripts run in QuickJS. `runtime/dom.js` and `runtime/spicetify.js` give them `document` and `Spicetify`. Everything goes through one function, `__host`, which Rust answers.
4. **Drawing** (`src/spice/draw.rs` in the patch). Views ask it for a colour, corner or box by part name, with their own as the fallback. Without a theme they draw exactly as before.
5. **Backdrop** (`src/spice/backdrop.rs`, `warp.rs` in the patch). A picture behind the app is shrunk, blurred and coloured once per song into one small texture. Moving covers follow the arithmetic of `@kawarp/core` (MIT, Better Lyrics), the library most of these themes load, and match its reference frames.
6. **Themes page** (`engine/src/market.rs`, and `src/ui/themes.rs` and `src/spice/store.rs` in the patch). Reads the catalogue Spicetify's Marketplace uses and honours its blocklist.

## Extensions

Each extension has a script engine of its own, so one that fails or is stopped leaves the others alone.

1. **Spicetify's interface** (`runtime/extension.js`). Menus, popups, buttons, shortcuts, the player, the queue and the library. React is Preact, which behaves the same and is 26 KB.
2. **Drawing** (`engine/src/flow.rs`, `layout.rs`). What an extension puts in the page is styled by the same CSS engine as themes, laid out with [taffy](https://github.com/DioxusLabs/taffy) and handed over as boxes, words, pictures and fields, which `src/spice/shown.rs` in the patch paints. It is worked out again only when something changes.
3. **The app's parts** (`src/spice/extensions.rs` in the patch). Buttons and menu entries are drawn by the app in its own style. Marks on the progress bar, and clicks on it, work because the page knows where the app drew it.
4. **Questions to Spotify.** GraphQL, Cosmos and Web API requests are turned into Web API reads that the app makes itself. An extension only sees a stand-in for the sign-in.
5. **The internet.** Only https, only servers whose name is in the extension's own code, never this computer's network whatever a name stands for, and at most 8 MB an answer.
6. **What cannot be taken back.** Removing saved songs other than the one playing, opening a web page, pressing the app's own controls and closing the app only work within 3 seconds of a click or key the extension received. Playlists can never be changed.
7. **Limits.** Scripts, selectors and layout share a quarter of a second for each call, and three misses stop the extension and take away what it drew. It may have the app hold 64 MB. One that closes the app while it starts is switched off the next time.

What is left out: writing to playlists, removing from the queue, WebGL, video, sound, workers, web sockets and IndexedDB. The catalogue marks the best known ones that depend on those.

## Speed

| What | Limit |
|---|---|
| No theme selected | No CSS or script engine running, and no measurable difference from stock |
| Still theme | No more redraws than stock |
| Song change | Scripts and restyle together fit in one 16 ms frame for ordinary themes |
| Script memory | 64 MB hard cap per theme |
| Playback progress events | Only sent if a script listens, at most once a second for themes and four times for extensions, never while the window is hidden |
| Moving background | 15 redraws a second, half without focus, none when paused, hidden or asked for less motion |
| Words a script rewrites, such as the song's time | No restyling |
| Endless script | Stopped by a time limit; the app carries on |

Measured in demo mode, playing a song (`tools/measure.ps1`):

| | Redraws a second | Theme code per redraw | Private memory |
|---|---|---|---|
| Stock spotifast | not counted | none | 83 MB |
| No theme | 4.1 | 0.001 ms | 84 MB |
| Default Dynamic, still | 4.1 | 0.05 ms | 91 MB |
| Default Dynamic, moving | 14.9 | 0.05 ms | 91 MB |
| Dribbblish Dynamic | 4.1 | 0.4 ms | 92 MB |
| Hazy | 4.1 | 0.17 ms | 93 MB |

With extensions, in the same demo:

| | Redraws a second | Their code per redraw | Private memory |
|---|---|---|---|
| None on | 4.1 | 0.002 ms | 87 to 91 MB |
| Six of Spicetify's own | 4.1 | 0.05 ms | 99 MB |
| With Loopy Loop too, which follows the song | 5.1 | 0.5 ms | 101 MB |

Each takes 15 to 30 ms to start.

Process CPU varies by about 1.5% of a core between identical runs, so only the moving background stands out: 5.7%, against 0.6 to 1.6% for everything else.

Restyling after a song change takes a few milliseconds: 2.1 for Hazy, 2.6 for Dribbblish Dynamic and 12.7 for Default Dynamic, the heaviest of the three.

## Safety

- Scripts never receive the Spotify sign-in token. The app answers known Spotify requests from its own data.
- Themes' scripts have no file or network access, and extensions no file access. Both may read the covers of what plays.
- A theme's pictures are only loaded from Spotify's servers or from addresses written in the theme, since one a script makes up could tell its server what is playing. An extension's may also come from the servers its code names.
- The themed app is never replaced by spotifast's updater, as long as it keeps its own name.

## Updates

The app uses spotifast's updater (`fastframe-update`) with this repository's releases. It looks at the newest one at start and once a day, downloads its package, checks it against `checksums.txt`, and swaps the program at the next start. If the new one does not start, the old one comes back.

- It only replaces a copy with `fastspicetify-portable.txt` beside it, which the packages have and a build of your own does not. Any other copy is told about the release and shown its page.
- If you go back to an older version on purpose, the app does not update you again to the one you left, only to later ones. It remembers that one under a name of its own, since spotifast uses the same settings file and its version numbers are higher.

To release version x.y.z:

1. Set it in `engine/Cargo.toml` and build, which also puts it in `spotifast/Cargo.lock`.
2. Run `tools/publish.ps1 -Version x.y.z` on Windows and `bash tools/publish.sh x.y.z` on Linux, and put both packages in `dist/`.
3. Run `bash tools/checksums.sh x.y.z`.
4. Publish a release tagged `vx.y.z` with both packages and `checksums.txt`. Without that file nobody is updated.

## Backgrounds

Where a theme's background comes from, in this order:

1. The canvas its script gives to `@kawarp/core`.
2. A picture on Spotify's page or panels, or in a layer its script adds. On a page nothing shows through, it is drawn on the page.
3. For a theme that clears the page and paints the cover with code this app does not run (WebGL, 2D canvas): a plain blurred cover.

Some themes draw covers so faint that they look like no background: Default Dynamic was turned down to about 11% in October 2026. Such covers are shown stronger, up to a brightness that keeps words readable. The Themes page has a switch back to the theme's own strength (`"faint": true` in `config.json`).

Pictures a theme names beside its sheet are found when it is installed, in `assets/` as Spicetify's Marketplace does, or right beside it.

## Limits on what a theme may change

Themes are written for Spotify's page, so a rule can do more here than its author meant. These keep the app usable:

- A control is hidden only by a rule for the control or a box right around it, not by one for a whole panel.
- Play, skip, back, forward, devices, volume, Settings, the library filters and the song's times are never hidden.
- If a theme's script builds its own player buttons, spotifast's stay, because the script's are not drawn. The same goes for the progress bar.
- Sizes are kept where the controls still fit: a player bar of 64 to 120 points, a play button of 28 to 56.
- An icon that cannot be read or drawn leaves spotifast's own.
- Words that would vanish on a theme's panel or picture are made lighter or darker, by as little as it takes, so a song's colour stays its own.

## Not done

- Themes' own row heights in lists, scrollbar styles and hidden table headers.
- Icons set by rewriting the path of Spotify's SVG (`d: path()`), and those cut from one sheet of many.
- Settings windows and menus that themes add through React.
- CSS animations.
- `woff2` fonts. `ttf` and `otf` ones are used, as are fonts installed on the computer.
- Rearranging the panels: spotifast's layout stays, and its search field keeps its shape.
- Frosted glass: panels are plain translucent ones, which looks the same over a blurred picture.
- macOS, which is untested.

## Tests

`cargo test` in `engine/` covers the engine. The tests with real themes need `THEMES` set to a folder holding clones of JulienMaille's `spicetify-dynamic-theme` and `dribbblish-dynamic-theme`, named `JulienMaille_<repository>`, and `cargo test -- --include-ignored`.

`cargo run --release --example installAddons <folder>` downloads every extension in the live catalogue, and `--example extensions <file>` runs one against made-up answers, opening its menus and pressing its buttons.

`cargo run --release --example installAll <folder>` downloads every theme in the live catalogue, and `--example styles -- --log <theme folders>` runs the engine on them and shows what each script could not do.

A demo build plays scripted steps, such as `SPICE_DEMO_STEPS="3 menu Trashbin;5 click 640,400;6 key F"`, each with the second it happens at.

`tools/tests.sh` runs spotifast's own tests with the patch in place. Apart from `publish.sh`, the tools are for Windows, the `.sh` ones in Git Bash. The other tools keep their profiles and screenshots in `work/`, or in the folder `WORK` names.
