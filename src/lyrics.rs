//! Lyrics: fetching them, reading their timestamps, and picking the two lines to show.

use windows::Data::Json::JsonObject;
use windows::Foundation::Uri;
use windows::Web::Http::{HttpClient, HttpStatusCode};
use windows::core::{HSTRING, Result, h};

/// Shown as the current line while nobody sings.
pub const NOTE: &str = "♪";
const MAX_OFF_MS: f64 = 10_000.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub at_ms: i64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub artist: String,
    pub title: String,
    pub len_ms: i64,
}

#[derive(Debug)]
pub enum State {
    Loading,
    Synced(Vec<Line>),
    NotFound,
    Offline,
}

/// An instrumental gap (a line without words) shows as a note.
fn line(at_ms: i64, text: &str) -> Line {
    let text = text.trim();
    Line { at_ms, text: if text.is_empty() { NOTE } else { text }.into() }
}

/// "01:23.45" in ms. The fraction may have any number of digits.
fn stamp(s: &str) -> Option<i64> {
    let (min, rest) = s.split_once(':')?;
    let (sec, frac) = rest.split_once('.').unwrap_or((rest, "0"));
    let ms = format!("{frac:0<3}").get(..3)?.parse::<u32>().ok()?;
    Some((i64::from(min.parse::<u32>().ok()?) * 60 + i64::from(sec.parse::<u32>().ok()?)) * 1000 + i64::from(ms))
}

pub fn parse_lrc(text: &str) -> Vec<Line> {
    let mut out = Vec::new();
    for mut rest in text.lines() {
        let mut stamps = Vec::new(); // a repeated line carries several
        while let Some((at, tail)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')).and_then(|(s, tail)| Some((stamp(s)?, tail))) {
            stamps.push(at);
            rest = tail;
        }
        out.extend(stamps.into_iter().map(|at| line(at, rest)));
    }
    out.sort_by_key(|l| l.at_ms);
    out
}

/// Lyrics for a song of this length (0 or none given: unknown). Both services also have previews and live recordings, whose lines come
/// at other times; Spotify's own cut can still be a few seconds off.
fn fits(song: &JsonObject, len_ms: i64) -> bool {
    len_ms == 0 || song.GetNamedNumber(h!("duration")).ok().is_none_or(|s| (s * 1000.0 - len_ms as f64).abs() <= MAX_OFF_MS)
}

pub fn parse_lyrica(json: &str, len_ms: i64) -> Vec<Line> {
    let read = || -> Result<Vec<Line>> {
        let song = JsonObject::Parse(&json.into())?.GetNamedObject(h!("data"))?;
        if !fits(&song, len_ms) {
            return Ok(Vec::new());
        }
        let lines = song.GetNamedArray(h!("timed_lyrics"))?;
        (0..lines.Size()?)
            .map(|i| {
                let l = lines.GetObjectAt(i)?;
                Ok(line(l.GetNamedNumber(h!("start_time"))? as i64, &l.GetNamedString(h!("text"))?.to_string()))
            })
            .collect()
    };
    let mut out = read().unwrap_or_default();
    out.sort_by_key(|l| l.at_ms);
    out
}

/// The artist names to look for: all of them as Spotify gives them, then only the first one.
pub fn artists(artist: &str) -> Vec<&str> {
    std::iter::once(artist).chain(artist.split_once(", ").map(|(first, _)| first)).collect()
}

/// Where the song is now, when the player said `pos_ms` `age_ms` ago.
pub fn position(pos_ms: i64, age_ms: i64, playing: bool) -> i64 {
    if playing { pos_ms + age_ms.max(0) } else { pos_ms }
}

/// (no lyrics, no connection), each with its two lines, in the language of the settings: en, de, es, fr or zh.
fn messages(lang: &str) -> [(&'static str, &'static str); 2] {
    match lang {
        "de" => [("(◕︿◕✿) Oh nein, keine Lyrics!", "Dann summen wir eben mit ♪"), ("(◕︿◕✿) Kein Netz, keine Lyrics", "Ich versuch's gleich nochmal")],
        "es" => [("(◕︿◕✿) ¡Ay, no hay letra!", "Pues la tarareamos ♪"), ("(◕︿◕✿) Sin conexión no hay letra", "Enseguida lo intento otra vez")],
        "fr" => [("(◕︿◕✿) Oh non, pas de paroles !", "Alors on fredonne ♪"), ("(◕︿◕✿) Pas de réseau, pas de paroles", "Je réessaie dans un instant")],
        "zh" => [("(◕︿◕✿) 呜呜，没有歌词！", "那就一起哼吧 ♪"), ("(◕︿◕✿) 没有网络，没有歌词", "我马上再试一次")],
        _ => [("(◕︿◕✿) Oh no, no lyrics!", "Let's just hum along ♪"), ("(◕︿◕✿) No internet, no lyrics", "I'll try again in a moment")],
    }
}

/// The two lines on the bar.
pub fn show(state: &State, pos_ms: i64, lang: &str) -> (String, String) {
    let [missing, offline] = messages(lang);
    let (one, two) = match state {
        State::Loading => (NOTE, ""),
        State::NotFound => missing,
        State::Offline => offline,
        State::Synced(lines) => {
            let next = lines.partition_point(|l| l.at_ms <= pos_ms);
            let at = |i: usize| lines.get(i).map(|l| l.text.as_str());
            (next.checked_sub(1).and_then(at).unwrap_or(NOTE), at(next).unwrap_or(""))
        }
    };
    (one.into(), two.into())
}

fn get(url: &str) -> Result<(HttpStatusCode, String)> {
    let client = HttpClient::new()?;
    client.DefaultRequestHeaders()?.UserAgent()?.TryParseAdd(h!("rusty-lyrics/0.1"))?;
    let answer = client.GetAsync(&Uri::CreateUri(&url.into())?)?.join()?;
    Ok((answer.StatusCode()?, answer.Content()?.ReadAsStringAsync()?.join()?.to_string()))
}

fn escape(s: &str) -> String {
    Uri::EscapeComponent(&HSTRING::from(s)).unwrap_or_default().to_string()
}

pub fn lrclib(track: &Track) -> State {
    // the exact length first, then any that is close
    let exact = format!("&duration={}", (track.len_ms + 500) / 1000);
    for (len, artist) in [exact.as_str(), ""].into_iter().flat_map(|len| artists(&track.artist).into_iter().map(move |a| (len, a))) {
        match get(&format!("https://lrclib.net/api/get?artist_name={}&track_name={}{len}", escape(artist), escape(&track.title))) {
            Ok((HttpStatusCode::Ok, body)) => {
                let Ok(song) = JsonObject::Parse(&body.into()) else { continue };
                let lines = parse_lrc(&song.GetNamedString(h!("syncedLyrics")).unwrap_or_default().to_string()); // null: only plain lyrics
                if !lines.is_empty() && fits(&song, track.len_ms) {
                    return State::Synced(lines);
                }
            }
            // the service does not know the song (404) or cannot look for it (400: no artist)
            Ok((s, _)) if s.0 / 100 == 4 && s != HttpStatusCode::TooManyRequests => {}
            _ => return State::Offline,
        }
    }
    State::NotFound
}

/// Equicord's source. Slow when it finds nothing (12 s), so it is only asked when LRCLIB has no answer.
pub fn lyrica(track: &Track) -> State {
    let artist = artists(&track.artist).pop().unwrap_or_default();
    let url = format!("https://lyrica.thororen.com/lyrics/?artist={}&song={}&timestamps=true", escape(artist), escape(&track.title));
    match get(&url) {
        Ok((HttpStatusCode::Ok, body)) => Some(parse_lyrica(&body, track.len_ms)).filter(|l| !l.is_empty()).map_or(State::NotFound, State::Synced),
        _ => State::NotFound,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(at_ms: i64, text: &str) -> Line {
        Line { at_ms, text: text.into() }
    }

    #[test]
    fn parses_lrc() {
        let s = "[ar:Test]\n[00:01.50] Hi\n[00:03.5][00:10.050]Yo\n[00:05.00]\n[xx:yy]broken\n";
        assert_eq!(parse_lrc(s), [l(1500, "Hi"), l(3500, "Yo"), l(5000, "♪"), l(10050, "Yo")]);
    }

    #[test]
    fn lrc_text_may_contain_brackets_and_long_minutes() {
        assert_eq!(parse_lrc("[100:00.00][Chorus] Hey\r\n"), [l(6_000_000, "[Chorus] Hey")]);
        assert!(parse_lrc("[-1:00.00]a\n[00:-5.00]b\n[999999999999999999:00.00]c\n[00:01.ä]d").is_empty());
    }

    #[test]
    fn parses_lyrica() {
        let ok = r#"{"status":"success","data":{"timed_lyrics":[{"text":" a ","start_time":1330},{"text":"","start_time":3000}]}}"#;
        assert_eq!(parse_lyrica(ok, 0), [l(1330, "a"), l(3000, "♪")]);
        assert!(parse_lyrica(r#"{"status":"error","error":{}}"#, 0).is_empty());
        assert!(parse_lyrica(r#"{"status":"success","data":{"timed_lyrics":null}}"#, 0).is_empty());
        assert!(parse_lyrica("not json", 0).is_empty());
        // a live recording: its lines come at other times
        let other = r#"{"data":{"duration":216.0,"timed_lyrics":[{"text":"a","start_time":1330}]}}"#;
        assert!(parse_lyrica(other, 275_000).is_empty());
        assert_eq!(parse_lyrica(other, 220_000).len(), 1);
        assert_eq!(parse_lyrica(ok, 275_000).len(), 2); // no length given: nothing speaks against it
    }

    #[test]
    fn artists_falls_back_to_first() {
        assert_eq!(artists("Queen"), ["Queen"]);
        assert_eq!(artists("Tyler, The Creator"), ["Tyler, The Creator", "Tyler"]);
    }

    #[test]
    fn position_runs_only_while_playing() {
        assert_eq!(position(1000, 500, true), 1500);
        assert_eq!(position(1000, 500, false), 1000);
        assert_eq!(position(1000, -50, true), 1000);
    }

    #[test]
    fn two_lines_follow_position() {
        let s = State::Synced(vec![l(1000, "a"), l(3000, "b"), l(5000, "c")]);
        for (pos, one, two) in [(0, "♪", "a"), (1000, "a", "b"), (5000, "c", ""), (2999, "a", "b")] {
            assert_eq!(show(&s, pos, "de"), (one.to_string(), two.to_string()));
        }
    }

    #[test]
    fn messages_speak_the_chosen_language() {
        assert_eq!(show(&State::NotFound, 0, "de").0, "(◕︿◕✿) Oh nein, keine Lyrics!");
        assert_eq!(show(&State::NotFound, 0, "en").0, "(◕︿◕✿) Oh no, no lyrics!");
        assert_eq!(show(&State::NotFound, 0, ""), show(&State::NotFound, 0, "en")); // nothing chosen yet
        for state in [State::NotFound, State::Offline] {
            let all: std::collections::HashSet<_> = ["en", "de", "es", "fr", "zh"].iter().map(|l| show(&state, 0, l)).collect();
            assert_eq!(all.len(), 5);
        }
    }

    #[test]
    #[ignore = "asks the real services"]
    fn real_services_answer() {
        let t = |artist: &str, title: &str, len_ms| Track { artist: artist.into(), title: title.into(), len_ms };
        let queen = t("Queen", "Bohemian Rhapsody", 354_000);
        for state in [lrclib(&queen), lyrica(&queen), lrclib(&t("Queen, Nobody", "Bohemian Rhapsody", 354_000)), lrclib(&t("Peter Fox", "Haus am See", 225_000))] {
            assert!(matches!(&state, State::Synced(l) if l.len() > 10), "{state:?}");
        }
        // LRCLIB has this song at 216 s: 9 s off is another cut, 59 s off another recording
        for unknown in [t("Peter Fox", "Haus am See", 275_000), t("zzqqxx", "nonexistent zzqq", 100_000), t("", "nonexistent & zzqq", 0)] {
            let state = lrclib(&unknown);
            assert!(matches!(state, State::NotFound), "{state:?}");
        }
    }
}
