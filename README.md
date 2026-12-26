# <img src="assets/icon.svg" width="40" align="top" alt=""> Rusty lyrics

> [!IMPORTANT]
> **This repository is deprecated and archived: Rusty lyrics is part of [WinRust](https://github.com/HuhDept/WinRust) now.**
>
> It comes with WinRust's bar in the first release after v0.8.9, with new features and WinRust's own updates. Its code lives in [`plugins/rusty-lyrics`](https://github.com/HuhDept/WinRust/tree/main/plugins/rusty-lyrics) there, and that is the place for issues and ideas, too.
>
> Once you have that release, uninstall this program (Windows Settings, **Apps**, **Installed apps**), then press Alt+Space and run `Rusty lyrics: on`. Your settings are kept. Until then version 0.1.2 from here goes on working.

Two lines of synced Spotify lyrics on the [WinRust](https://github.com/HuhDept/WinRust) bar: the current line in white, the next one greyed out below it.

![Two lines on the bar left of the tray: the line being sung and the next one; below, the message for a song without lyrics](screenshot.png)

- New lines scroll in, the text slides out of the tray and back into it, and a ♪ sways while nobody sings.
- After a minute of pause the text disappears until you press play.
- No synced lyrics? `(◕︿◕✿) Oh no, no lyrics!` `Let's just hum along ♪`
- Clicks go through to the bar. WinRust itself is not changed.

## Install

You need Windows 10 or 11, WinRust with its bar, and the Spotify desktop app.

Download `rusty-lyrics-setup.exe` from the [latest release](https://github.com/Mindus1/rusty-lyrics/releases/latest) and run it. It needs no administrator, and from then on WinRust starts the program at sign-in.

The installer is not signed, so Windows SmartScreen may warn you: **More info**, then **Run anyway**. Every release is built from this repository by [GitHub Actions](.github/workflows/ci.yml).

If you still have the single `rusty-lyrics.exe` of version 0.1.1 or older, delete it after installing.

## Update

Press Alt+Space, type `Rusty lyrics update` and press Enter. If there is a newer version, it asks before installing it.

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

The song playing in Spotify is read from Windows' media controls, no Spotify account is involved. For each new song its artist, title and length go to [LRCLIB](https://lrclib.net). The updater asks GitHub for the latest release, only when you start it. Nothing else is sent, and nothing about your music is stored.

## Uninstall

Windows Settings, **Apps**, **Installed apps**, **Rusty lyrics**. Your settings file stays.

## Build

```powershell
cargo build --release
cargo test                 # add -- --include-ignored to also ask LRCLIB and GitHub
iscc installer.iss         # packs target\rusty-lyrics-setup.exe, needs Inno Setup 6.7
```

To release, raise the version in `Cargo.toml` and push a tag with the same number, such as `v1.2.3`. CI does the rest.

## License

[MIT](LICENSE)
