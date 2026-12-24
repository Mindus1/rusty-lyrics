# Rusty lyrics

Two lines of synced Spotify lyrics on the [WinRust](https://github.com/HuhDept/WinRust) bar: the current line in white, the next one greyed out below it.

```text
 [apps]                         the line being sung  |  ^  tray   Wi-Fi  Vol   12:34
                                  the line after it  |                         24.12.
```

- New lines scroll in, the text slides out of the tray and back into it, and a ♪ sways while nobody sings.
- After a minute of pause the text disappears until you press play.
- No synced lyrics? `(◕︿◕✿) Oh no, no lyrics!` `Let's just hum along ♪`
- Clicks go through to the bar. WinRust itself is not changed.

## Install

You need Windows 10 or 11, WinRust with its bar, and the Spotify desktop app.

1. Download `rusty-lyrics.exe` from the [latest release](https://github.com/Mindus1/rusty-lyrics/releases/latest) and put it in a folder where it can stay.
2. Start it once. From then on WinRust starts it at sign-in.

The program is not signed, so Windows SmartScreen may warn you: **More info**, then **Run anyway**. Every release is built from this repository by [GitHub Actions](.github/workflows/release.yml).

## Settings

Press Alt+Space, type `Rusty lyrics: settings`, change a word and save. It takes effect at once. With the **Rusty lyrics** mod from WinRust's mod store, the mod's settings button opens the same file.

| Setting | Values |
|---|---|
| `show` | `on`, `off` |
| `side` | `right` (beside the tray), `left` (the left end of the bar) |
| `language` | `en`, `de`, `es`, `fr`, `zh`: the program's messages, not the lyrics |

The file is `%APPDATA%\WinRust\mods\settings\rusty-lyrics.ini`.

## Good to know

- The bar does not keep room free for the text. With very many open apps their icons can run under it.
- It shows on the main monitor's bar, and only on a horizontal one.
- Windows' "Animation effects" setting turns the movement off here, too.

## What it sends

The song playing in Spotify is read from Windows' media controls, no Spotify account is involved. For each new song its artist, title and length go to [LRCLIB](https://lrclib.net). Only when LRCLIB has no lyrics, artist and title also go to the [Lyrica](https://github.com/Wilooper/Lyrica) server that [Equicord](https://github.com/Equicord/Equicord)'s MusicControls plugin uses. Nothing else is sent, and nothing about your music is stored.

## Uninstall

End **Rusty lyrics** in Task Manager, then delete the program and `rusty-lyrics-start.txt` in `%APPDATA%\WinRust\mods`.

## Build

```powershell
cargo build --release
cargo test                 # add -- --include-ignored to also ask the real lyrics services
```

## License

[MIT](LICENSE)
