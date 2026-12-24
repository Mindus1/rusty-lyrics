//! Two lines of synced Spotify lyrics on the WinRust bar: beside the tray, or at its left end.
//! A click-through window of its own just above the bar: WinRust itself stays untouched. The settings are those of the
//! "Rusty lyrics" mod in WinRust's mod store, whose settings button opens the file this program reads.
#![windows_subsystem = "windows"]

mod lyrics;

use lyrics::{NOTE, State, Track};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Result, w};

const TICK_MS: u32 = 200;
const RETRY: Duration = Duration::from_secs(30);
const PAUSE: Duration = Duration::from_secs(60); // paused this long, the text leaves
const SLIDE: Duration = Duration::from_millis(800); // the text appears or disappears
const ROLL: Duration = Duration::from_millis(400); // it changes
const SWAY_SECS: f64 = 2.4; // a note goes to the side and back
// logical pixels, scaled with the bar
const WIDTH: i32 = 360;
const GAP: i32 = 16; // from the text to the tray or the screen's edge
const DIVIDER: i32 = 5; // the bar's own line, left of the tray: GAP leaves as much air on both sides of it
const SWAY: i32 = 8;
const FONT: i32 = 13;
const ROW: i32 = 18;
const NEXT_LINE_OPACITY: u32 = 140; // of 255

/// Where the text stands: our window, the bar's scale, whether it is at the bar's left end, and whether the bar is light.
#[derive(Clone, Copy, PartialEq)]
struct Spot {
    r: RECT,
    dpi: i32,
    left: bool,
    light: bool,
}

struct Lyrics {
    track: Track,
    state: State,
    since: Instant,
}

impl Lyrics {
    fn new(track: Track, state: State) -> Self {
        Self { track, state, since: Instant::now() }
    }
}

static LYRICS: Mutex<Option<Lyrics>> = Mutex::new(None);

/// Keeps an answer only while its song is still the current one and has no lyrics yet.
fn publish(slot: &Mutex<Option<Lyrics>>, track: &Track, state: State) {
    if let Some(l) = slot.lock().unwrap().as_mut().filter(|l| l.track == *track && !matches!(l.state, State::Synced(_))) {
        *l = Lyrics::new(track.clone(), state);
    }
}

fn fetch(track: Track) {
    std::thread::spawn(move || {
        let state = lyrics::lrclib(&track);
        let missing = !matches!(state, State::Synced(_));
        publish(&LYRICS, &track, state);
        if missing && let s @ State::Synced(_) = lyrics::lyrica(&track) {
            publish(&LYRICS, &track, s);
        }
    });
}

fn spotify(manager: &Manager) -> Option<Session> {
    let is_spotify = |s: &Session| s.SourceAppUserModelId().is_ok_and(|id| id.to_string().to_lowercase().contains("spotify"));
    manager.GetSessions().ok()?.into_iter().find(is_spotify)
}

/// (position now, length) in ms, and whether it plays.
fn timeline(s: &Session) -> Result<(i64, i64, bool)> {
    let t = s.GetTimelineProperties()?;
    let len = t.EndTime()?.Duration / 10_000;
    let since_1601 = SystemTime::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_millis() as i64) + 11_644_473_600_000;
    let age = since_1601 - t.LastUpdatedTime()?.UniversalTime / 10_000;
    let playing = s.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing;
    Ok((lyrics::position(t.Position()?.Duration / 10_000, age, playing), len, playing))
}

fn track(s: &Session, len_ms: i64) -> Result<Track> {
    let p = s.TryGetMediaPropertiesAsync()?.join()?;
    Ok(Track { artist: p.Artist()?.to_string(), title: p.Title()?.to_string(), len_ms })
}

const DEFAULTS: &str = "\
# Rusty lyrics: change the word after a = and save. It takes effect at once.

# on or off
show = on

# right (beside the tray) or left (the left end of the bar)
side = right

# language of the messages: en, de, es, fr or zh
language = en
";

struct Settings {
    show: bool,
    left: bool,
    lang: String,
}

impl Settings {
    /// None for an empty file: an editor is just writing it.
    fn parse(ini: &str) -> Option<Self> {
        let ini = ini.to_lowercase();
        let value = |key| ini.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == key).map_or("", |(_, v)| v.trim());
        (!ini.trim().is_empty()).then(|| Self { show: value("show") != "off", left: value("side") == "left", lang: value("language").into() })
    }

    fn read() -> Option<Self> {
        Self::parse(&std::fs::read_to_string(mods()?.join(SETTINGS)).ok()?)
    }
}

/// WinRust's mods folder.
fn mods() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join(r"WinRust\mods"))
}

const SETTINGS: &str = r"settings\rusty-lyrics.ini"; // where the store looks for the settings of rusty-lyrics.rhai
const START: &str = "rusty-lyrics-start.txt";

/// The mod with which WinRust starts this program at sign-in: script mods, the ones with a settings button, cannot.
fn start_mod(exe: &Path) -> String {
    let exe = exe.display();
    format!(
        "# Starts Rusty lyrics together with WinRust. The program writes this file itself; to uninstall, delete both.\n\
         startup Rusty lyrics = \"{exe}\"\n\
         command Rusty lyrics: start = \"{exe}\"\n\
         command Rusty lyrics: settings = notepad.exe \"%APPDATA%\\WinRust\\mods\\{SETTINGS}\"\n"
    )
}

/// Leaves the settings file and the start mod where WinRust finds them.
fn install() -> std::io::Result<()> {
    let Some(mods) = mods().filter(|m| m.parent().is_some_and(Path::exists)) else { return Ok(()) }; // no WinRust here
    let (settings, start) = (mods.join(SETTINGS), mods.join(START));
    if !settings.exists() {
        std::fs::create_dir_all(mods.join("settings"))?;
        std::fs::write(settings, DEFAULTS)?;
    }
    let text = start_mod(&std::env::current_exe()?);
    if std::fs::read_to_string(&start).ok().as_ref() != Some(&text) {
        std::fs::write(start, text)?;
    }
    Ok(())
}

/// The WinRust styles with a light bar, where white text could not be read.
fn light_bar() -> bool {
    let file = std::env::var_os("ProgramData").map(|d| PathBuf::from(d).join(r"WinRust\style.txt"));
    let style = file.and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    ["win11-light", "road", "win98"].contains(&style.trim())
}

/// True once Spotify has been paused for a while.
fn rested(paused: &mut Option<Instant>, playing: bool, now: Instant) -> bool {
    if playing {
        *paused = None;
        return false;
    }
    now - *paused.get_or_insert(now) >= PAUSE
}

/// How far a line is on its way out (0 at rest, 1 gone) when the whole movement is at `p`. It draws back a little before it
/// goes, and the second line follows the first.
fn pull(p: f32, line: usize) -> f32 {
    let p = (p * 1.15 - 0.15 * line as f32).clamp(0.0, 1.0);
    2.0 * p * p * p - p * p
}

/// Our window on this bar: the text and the air up to what it disappears into, the tray's divider or the screen's edge.
fn span(bar: RECT, tray_left: i32, dpi: i32, left: bool) -> RECT {
    let room = GAP * dpi / 96 + WIDTH * dpi / 96;
    let end = tray_left - DIVIDER * dpi / 96;
    if left {
        RECT { right: (bar.left + room).min(end), ..bar }
    } else {
        RECT { left: (tray_left - room).max(bar.left), right: end, ..bar }
    }
}

/// The WinRust bar and where the text goes above it. None: no bar, hidden, or standing on a side.
fn place(left: bool) -> Option<(HWND, Spot)> {
    unsafe {
        let bar = FindWindowW(w!("topbar"), None).ok().filter(|&b| IsWindowVisible(b).as_bool())?;
        let pid = |h| {
            let mut p = 0;
            GetWindowThreadProcessId(h, Some(&mut p));
            p
        };
        // the bar keeps a hidden "Shell_TrayWnd" with the tray's place in it; Explorer may have one of its own
        let mut host = None;
        loop {
            host = Some(FindWindowExW(None, host, w!("Shell_TrayWnd"), None).ok()?);
            if host.map(pid) == Some(pid(bar)) {
                break;
            }
        }
        let (mut b, mut tray) = (RECT::default(), RECT::default());
        GetWindowRect(bar, &mut b).ok()?;
        GetWindowRect(FindWindowExW(host, None, w!("TrayNotifyWnd"), None).ok()?, &mut tray).ok()?;
        let dpi = GetDpiForWindow(bar) as i32;
        let r = span(b, tray.left, dpi, left);
        (b.right - b.left > b.bottom - b.top && r.right > r.left && r.bottom > r.top).then(|| (bar, Spot { r, dpi, left, light: light_bar() }))
    }
}

/// How wide this text is drawn in this much room.
fn width(dc: HDC, text: &mut [u16], room: i32, format: DRAW_TEXT_FORMAT) -> i32 {
    let mut size = RECT { right: room, ..Default::default() }; // in no room at all it measures only "…"
    unsafe { DrawTextW(dc, text, &mut size, format | DT_CALCRECT) };
    size.right - size.left
}

/// The lines that pass by when the text changes, from the old two at the top to the new two at the bottom.
fn strip(old: &[String; 2], new: &[String; 2]) -> Vec<String> {
    let known = usize::from(old[1] == new[0]); // the next line became the current one
    old.iter().chain(&new[known..]).cloned().collect()
}

/// How bright a line is in this row (of 255): 0 is the current line's, 1 the next one's. Beyond them it fades.
fn light(row: f32) -> u32 {
    let next = NEXT_LINE_OPACITY as f32;
    let v = if row < 0.0 { 255.0 * (1.0 + row) } else if row < 1.0 { 255.0 + (next - 255.0) * row } else { next * (2.0 - row) };
    v.max(0.0).round() as u32
}

/// How far a note sways towards the middle of the bar (0 to 1): fully as the current line, not at all as the next one.
fn sway(secs: f64, row: f32) -> f32 {
    let swing = 0.5 - 0.5 * (secs / SWAY_SECS * std::f64::consts::TAU).cos();
    swing as f32 * (1.0 - row).clamp(0.0, 1.0)
}

/// Windows' "animation effects" setting.
fn motion() -> bool {
    let mut on = BOOL(1);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&raw mut on as _), Default::default()) };
    on.as_bool()
}

/// Calls `frame` for every picture on the screen, with 0 to 1. Only with 1 when nothing should move.
fn animate(length: Duration, frame: impl Fn(f32) -> Result<()>) {
    let on = motion();
    let start = Instant::now();
    loop {
        let t = if on { (start.elapsed().as_secs_f32() / length.as_secs_f32()).min(1.0) } else { 1.0 };
        let _ = frame(t);
        if t == 1.0 {
            return;
        }
        let _ = unsafe { DwmFlush() }; // until the next picture
    }
}

/// Draws the lines, scrolled up by `scroll` rows. `gone`: 0 at rest, 1 when they have disappeared into the tray or the
/// screen's edge.
fn paint(hwnd: HWND, Spot { r, dpi, left, light: bar }: Spot, lines: &[String], scroll: f32, gone: f32) -> Result<()> {
    let (w, h, row) = (r.right - r.left, r.bottom - r.top, ROW * dpi / 96);
    let air = GAP * dpi / 96 - if left { 0 } else { DIVIDER * dpi / 96 }; // between the text and where it disappears
    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let dc = CreateCompatibleDC(None);
        let font = CreateFontW(-FONT * dpi / 96, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI"));
        let (old_bitmap, old_font) = (SelectObject(dc, bitmap.into()), SelectObject(dc, font.into()));
        SetTextColor(dc, COLORREF(0xFFFFFF));
        SetBkMode(dc, TRANSPARENT);
        let format = DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX | if left { DT_LEFT } else { DT_RIGHT };
        let secs = if motion() { SystemTime::UNIX_EPOCH.elapsed().map_or(0.0, |d| d.as_secs_f64()) } else { 0.0 };
        let notes: Vec<bool> = lines.iter().map(|l| l == NOTE).collect();
        let mut lines: Vec<Vec<u16>> = lines.iter().map(|l| l.encode_utf16().collect()).collect();
        let mut way = 0; // until the longer line is gone
        for text in lines.iter_mut().filter(|t| !t.is_empty()) {
            way = way.max(width(dc, text, w - air, format) + air);
        }
        let mut rows = vec![(0, 0); h as usize]; // for each row of pixels: its brightness, and how far it is into the next pixel
        for (i, text) in lines.iter_mut().enumerate().filter(|(_, t)| !t.is_empty()) { // DrawTextW crashes on an empty slice's pointer
            let at = i as f32 - scroll;
            let top = h / 2 + ((at - 1.0) * row as f32).round() as i32;
            let out = way as f32 * pull(gone, i) - if notes[i] { (SWAY * dpi) as f32 / 96.0 * sway(secs, at) } else { 0.0 };
            let x = if left { air as f32 - out } else { out };
            (top.max(0)..(top + row).min(h)).for_each(|y| rows[y as usize] = (light(at), ((x - x.floor()) * 256.0) as u32));
            let from = x.floor() as i32;
            DrawTextW(dc, text, &mut RECT { left: from, top, right: from + w - air, bottom: top + row }, format);
        }
        let _ = GdiFlush();
        // GDI drew white on black and knows no opacity: the brightness is the opacity
        let ink = if bar { 0x0100_0000 } else { 0x0101_0101 }; // black or white, premultiplied
        for (y, line) in std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize).chunks_exact_mut(w as usize).enumerate() {
            let (light, part) = rows[y];
            for x in (0..line.len()).rev() {
                // a slow movement is smooth only in parts of a pixel: a bit of this one, a bit of the one before
                let before = if x > 0 { line[x - 1] & 0xFF } else { 0 };
                let v = ((line[x] & 0xFF) * (256 - part) + before * part) / 256;
                let edge = (if left { x } else { line.len() - 1 - x } as u32).min(air as u32); // it dissolves on its last bit of the way
                line[x] = v * light / 255 * edge / air as u32 * ink;
            }
        }
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let (at, size) = (POINT { x: r.left, y: r.top }, SIZE { cx: w, cy: h });
        let shown = UpdateLayeredWindow(hwnd, None, Some(&at), Some(&size), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        SelectObject(dc, old_bitmap);
        SelectObject(dc, old_font);
        let _ = (DeleteObject(font.into()), DeleteObject(bitmap.into()), DeleteDC(dc));
        shown
    }
}

/// Shows our window just above the bar, not simply on top: menus and full screen windows cover the text like they cover
/// the bar. Windows refuses a place under a window of an elevated program (the bar's own popups and helpers), so this
/// goes up from the bar to the first place it allows.
fn raise(hwnd: HWND, bar: HWND) {
    let mut above = bar;
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_SHOWNA); // this also puts it on top, so it comes first
        }
        while let Ok(next) = GetWindow(above, GW_HWNDPREV) {
            above = next;
            if above == hwnd || SetWindowPos(hwnd, Some(above), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE).is_ok() {
                return;
            }
        }
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); // the bar is on top of all
    }
}

struct App {
    hwnd: HWND,
    manager: Option<Manager>,
    ticks: u32,
    set: Settings,
    paused: Option<Instant>,
    fetch_due: bool, // a new song was seen once: fetched when it is still there at the next look
    seen: Option<Spot>, // at the last look
    painted: Option<(Spot, [String; 2])>, // None: the text is not there
}

impl App {
    fn tick(&mut self) {
        self.ticks += 1;
        if self.ticks.is_multiple_of(2) && let Some(set) = Settings::read() {
            if set.left != self.set.left {
                self.leave(); // it comes back at the other end
            }
            self.set = set;
        }
        if self.update().is_none() {
            self.leave();
        }
    }

    /// None: there is nothing to show.
    fn update(&mut self) -> Option<()> {
        let (bar, spot) = place(self.set.left)?;
        let still = self.seen.replace(spot) == Some(spot);
        if self.manager.as_ref().is_none_or(|m| m.GetSessions().is_err()) {
            self.manager = Manager::RequestAsync().and_then(|a| a.join()).ok();
        }
        let session = spotify(self.manager.as_ref()?)?;
        let (pos, len, playing) = timeline(&session).ok()?;
        if self.ticks.is_multiple_of(2) && let Ok(track) = track(&session, len) {
            self.follow(track);
        }
        if rested(&mut self.paused, playing, Instant::now()) || !self.set.show {
            return None;
        }
        let soon = pos + ROLL.as_millis() as i64 / 2; // a new line is halfway in when it is sung
        let now: [String; 2] = lyrics::show(&LYRICS.lock().unwrap().as_ref()?.state, soon, &self.set.lang).into();
        match &self.painted {
            Some((at, old)) if *at == spot && *old == now => {
                if now[0] == NOTE {
                    animate(Duration::from_millis(TICK_MS.into()), |_| {
                        std::thread::sleep(Duration::from_millis(12)); // about 60 pictures a second are enough for this
                        paint(self.hwnd, spot, &now, 0.0, 0.0)
                    });
                }
            }
            Some((at, old)) if *at == spot => {
                let strip = strip(old, &now);
                let rows = strip.len() as f32 - 2.0;
                animate(ROLL, |t| paint(self.hwnd, spot, &strip, rows * t * t * (3.0 - 2.0 * t), 0.0));
            }
            Some(_) => paint(self.hwnd, spot, &now, 0.0, 0.0).ok()?, // the bar moved, the text with it
            None if !still => return None, // the bar is still on its way
            None => {
                paint(self.hwnd, spot, &now, 0.0, 1.0).ok()?;
                raise(self.hwnd, bar);
                animate(SLIDE, |t| paint(self.hwnd, spot, &now, 0.0, 1.0 - t));
            }
        }
        self.painted = Some((spot, now));
        raise(self.hwnd, bar);
        Some(())
    }

    /// The text disappears. When the bar itself is gone or on its way, it goes with the bar.
    fn leave(&mut self) {
        let Some((spot, lines)) = self.painted.take() else { return };
        if place(self.set.left).is_some_and(|(_, now)| now == spot) {
            animate(SLIDE, |t| paint(self.hwnd, spot, &lines, 0.0, t));
        }
        let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    /// Notices a new song and fetches its lyrics; skipped songs are not asked for.
    fn follow(&mut self, track: Track) {
        let mut slot = LYRICS.lock().unwrap();
        match slot.as_mut().filter(|l| l.track == track) {
            None => {
                *slot = Some(Lyrics::new(track, State::Loading));
                self.fetch_due = true;
            }
            Some(l) if self.fetch_due || matches!(l.state, State::Offline) && l.since.elapsed() > RETRY => {
                l.since = Instant::now();
                self.fetch_due = false;
                fetch(track);
            }
            _ => {}
        }
    }
}

extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, msg, wp, lp) }
}

fn main() -> Result<()> {
    unsafe {
        // WinRust starts its mods again whenever its launcher restarts: one of us is enough
        let _one = CreateMutexW(None, false, w!("rusty-lyrics"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let _ = install(); // without it the program works all the same, with its defaults
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let instance = GetModuleHandleW(None)?;
        let class = w!("rusty-lyrics");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance.into(), lpszClassName: class, ..Default::default() });
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        let hwnd = CreateWindowExW(style, class, w!("Rusty lyrics"), WS_POPUP, 0, 0, 1, 1, None, None, Some(instance.into()), None)?;
        SetTimer(Some(hwnd), 1, TICK_MS, None);
        let mut app = App { hwnd, manager: None, ticks: 0, set: Settings::read().or_else(|| Settings::parse(DEFAULTS)).unwrap(), paused: None, fetch_due: false, seen: None, painted: None };
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_TIMER {
                app.tick();
            } else {
                DispatchMessageW(&msg);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str) -> Track {
        Track { artist: "a".into(), title: title.into(), len_ms: 1000 }
    }

    #[test]
    fn late_answer_for_a_skipped_song_is_dropped() {
        let slot = Mutex::new(Some(Lyrics::new(track("new"), State::Loading)));
        publish(&slot, &track("old"), State::NotFound);
        assert!(matches!(slot.lock().unwrap().as_ref().unwrap().state, State::Loading));
        publish(&slot, &track("new"), State::NotFound);
        assert!(matches!(slot.lock().unwrap().as_ref().unwrap().state, State::NotFound));
        // two lookups for one song: a late failure does not take away the lyrics
        publish(&slot, &track("new"), State::Synced(vec![]));
        publish(&slot, &track("new"), State::Offline);
        assert!(matches!(slot.lock().unwrap().as_ref().unwrap().state, State::Synced(_)));
    }

    #[test]
    fn paints_with_an_empty_line() {
        let hwnd = unsafe { CreateWindowExW(WS_EX_LAYERED, w!("STATIC"), None, WS_POPUP, 0, 0, 1, 1, None, None, None, None) }.unwrap();
        for lines in [["a", "b"], ["♪", ""], ["", ""]] {
            let spot = Spot { r: RECT { left: 0, top: 0, right: 540, bottom: 72 }, dpi: 144, left: false, light: false };
            for (scroll, gone) in [(0.0, 0.0), (0.5, 0.0), (0.0, 0.5)] {
                paint(hwnd, spot, &lines.map(String::from), scroll, gone).unwrap();
            }
        }
    }

    #[test]
    fn text_goes_beside_the_tray_or_to_the_far_left() {
        let bar = RECT { left: 0, top: 2088, right: 3840, bottom: 2160 };
        assert_eq!(span(bar, 2994, 144, false), RECT { left: 2430, right: 2987, ..bar });
        assert_eq!(span(bar, 2994, 144, true), RECT { left: 0, right: 564, ..bar });
        // a short bar: never past its left end or over the tray
        let short = RECT { left: 100, right: 700, ..bar };
        assert_eq!(span(short, 400, 96, false), RECT { left: 100, right: 395, ..bar });
        assert_eq!(span(short, 400, 96, true), RECT { left: 100, right: 395, ..bar });
    }

    #[test]
    fn text_is_raised_just_above_the_bar_and_stays_under_what_covers_it() {
        let window = || unsafe { CreateWindowExW(WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None) }.unwrap();
        let (text, bar, game) = (window(), window(), window()); // each new one is on top
        let above = |h| {
            let ours = [text, bar, game];
            std::iter::successors(Some(h), |&h| unsafe { GetWindow(h, GW_HWNDPREV) }.ok()).skip(1).filter(|h| ours.contains(h)).collect::<Vec<_>>()
        };
        assert_eq!(above(text), [bar, game]);
        raise(text, bar);
        assert_eq!(above(bar), [text, game]);
        raise(text, bar);
        assert_eq!(above(bar), [text, game]);
        // the bar was put on top of everything, as it is when Start opens
        unsafe { SetWindowPos(bar, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) }.unwrap();
        assert_eq!(above(text), [game, bar]);
        raise(text, bar);
        assert_eq!(above(bar), [text]);
    }

    #[test]
    fn text_leaves_after_a_minute_of_pause() {
        let (start, s) = (Instant::now(), Duration::from_secs);
        let mut paused = None;
        assert!(!rested(&mut paused, false, start));
        assert!(!rested(&mut paused, false, start + s(59)));
        assert!(rested(&mut paused, false, start + s(60)));
        assert!(!rested(&mut paused, true, start + s(61)));
        assert!(!rested(&mut paused, false, start + s(62))); // counts from the new pause
        assert!(rested(&mut paused, false, start + s(122)));
    }

    #[test]
    fn lines_draw_back_and_then_leave_one_after_the_other() {
        for line in [0, 1] {
            assert_eq!((pull(0.0, line), pull(1.0, line)), (0.0, 1.0));
        }
        assert!(pull(0.3, 0) < 0.0 && pull(0.3, 0) > -0.05);
        assert!(pull(0.8, 0) > pull(0.8, 1));
    }

    #[test]
    fn a_line_is_measured_in_full_up_to_the_room_it_has() {
        let dc = unsafe { CreateCompatibleDC(None) };
        for side in [DT_LEFT, DT_RIGHT] {
            let measure = |s: &str, room| width(dc, &mut s.encode_utf16().collect::<Vec<_>>(), room, side | DT_SINGLELINE | DT_END_ELLIPSIS);
            let (short, long) = (measure("mmmmm", 1000), measure(&"m".repeat(50), 1000));
            assert!(short > 0 && long > 8 * short, "{short} {long}");
            assert!((50..=100).contains(&measure(&"m".repeat(50), 100)));
        }
        let _ = unsafe { DeleteDC(dc) };
    }

    #[test]
    fn new_lines_scroll_in_below_the_old_ones() {
        let two = |a: &str, b: &str| [a.to_string(), b.to_string()];
        // the next line becomes the current one: one row
        assert_eq!(strip(&two("a", "b"), &two("b", "c")), ["a", "b", "c"]);
        // anything else, like a new song: both rows
        assert_eq!(strip(&two("a", "b"), &two("x", "y")), ["a", "b", "x", "y"]);
    }

    #[test]
    fn a_line_brightens_on_its_way_up_and_fades_beyond_both_rows() {
        assert_eq!([-1.0, 0.0, 1.0, 2.0].map(light), [0, 255, NEXT_LINE_OPACITY, 0]);
        assert!(light(1.5) < light(1.0) && light(1.0) < light(0.5) && light(0.5) < light(0.0));
        assert!(light(-0.5) > 0 && light(-0.5) < light(0.0));
        assert_eq!((light(-3.0), light(3.0)), (0, 0));
    }

    #[test]
    fn settings_are_read_from_the_store_file() {
        let ini = "# side: right or left\n side = Left \nshow=on\n; language = de\n";
        let s = Settings::parse(ini).unwrap();
        assert_eq!((s.show, s.left, s.lang.as_str()), (true, true, ""));
        let s = Settings::parse(DEFAULTS).unwrap();
        assert_eq!((s.show, s.left, s.lang.as_str()), (true, false, "en"));
        assert!(!Settings::parse("show = OFF").unwrap().show);
        assert!(Settings::parse(" \n").is_none()); // an editor is just writing it: keep what we have
    }

    #[test]
    fn winrust_starts_the_program_from_wherever_it_is() {
        let text = start_mod(std::path::Path::new(r"C:\My Apps\rusty-lyrics.exe"));
        assert!(text.contains("\nstartup Rusty lyrics = \"C:\\My Apps\\rusty-lyrics.exe\"\n"), "{text}");
    }

    #[test]
    fn a_note_sways_as_the_current_line_only() {
        let swing: Vec<f32> = (0..=24).map(|i| sway(f64::from(i) / 24.0 * SWAY_SECS, 0.0)).collect();
        assert!(swing[0].abs() < 1e-3 && (swing[12] - 1.0).abs() < 1e-3 && swing[24].abs() < 1e-3);
        assert!(swing.windows(2).all(|w| (w[0] - w[1]).abs() < 0.14)); // no jumps
        assert_eq!(sway(SWAY_SECS / 2.0, 1.0), 0.0);
        assert!((sway(SWAY_SECS / 2.0, 0.5) - 0.5).abs() < 1e-3); // begins while it moves up
        assert!((sway(SWAY_SECS / 2.0, -0.5) - 1.0).abs() < 1e-3);
    }
}
