//! The updater, `rusty-lyrics --update`: asks GitHub for the latest release and lets its installer replace this program.

use crate::lyrics::request;
use windows::Data::Json::JsonObject;
use windows::Security::Cryptography::Core::{HashAlgorithmNames, HashAlgorithmProvider};
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, h, w};

const LATEST: &str = "https://api.github.com/repos/Mindus1/rusty-lyrics/releases/latest";
const SETUP: &str = "rusty-lyrics-setup.exe";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const ICON: usize = 2; // in app.rc

#[derive(Debug, PartialEq)]
struct Release {
    version: String,
    url: String,
    sha256: String,
}

/// "1.2.3" or "v1.2.3" as something that can be compared.
fn number(version: &str) -> Option<[u32; 3]> {
    let parts: Option<Vec<u32>> = version.trim_start_matches('v').split('.').map(|n| n.parse().ok()).collect();
    parts?.try_into().ok()
}

/// The release in GitHub's answer. None: there is none, or it has no installer.
fn release(json: &str) -> Option<Release> {
    let all = JsonObject::Parse(&json.into()).ok()?;
    let files = all.GetNamedArray(h!("assets")).ok()?;
    let setup = files.into_iter().filter_map(|f| f.GetObject().ok()).find(|f| f.GetNamedString(h!("name")).is_ok_and(|n| n == SETUP))?;
    Some(Release {
        version: all.GetNamedString(h!("tag_name")).ok()?.to_string().trim_start_matches('v').into(),
        url: setup.GetNamedString(h!("browser_download_url")).ok()?.to_string(),
        sha256: setup.GetNamedString(h!("digest")).ok()?.to_string().strip_prefix("sha256:")?.into(),
    })
}

fn latest() -> Option<Release> {
    release(&request(LATEST).ok()?.Content().ok()?.ReadAsStringAsync().ok()?.join().ok()?.to_string())
}

/// The installer, only if it is the very file GitHub lists.
fn download(new: &Release) -> Result<Vec<u8>> {
    let file = request(&new.url)?.Content()?.ReadAsBufferAsync()?.join()?;
    let hash = HashAlgorithmProvider::OpenAlgorithm(&HashAlgorithmNames::Sha256()?)?.HashData(&file)?;
    if CryptographicBuffer::EncodeToHexString(&hash)? != new.sha256.as_str() {
        return Err(E_FAIL.into());
    }
    let mut bytes = vec![0; file.Length()? as usize];
    DataReader::FromBuffer(&file)?.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

/// Starts the installer. It ends the running program, replaces it and starts the new one.
fn install(new: &Release) -> Result<()> {
    let setup = std::env::temp_dir().join(SETUP);
    std::fs::write(&setup, download(new)?)?;
    std::process::Command::new(setup).arg("/SILENT").spawn()?; // silent: it asks nothing and only shows its progress
    Ok(())
}

/// Up to date, a newer version, no success: in the language of the settings.
fn messages(lang: &str, new: &str) -> [String; 3] {
    match lang {
        "de" => [format!("Du hast die neueste Version ({VERSION})."), format!("Version {new} ist da, du hast {VERSION}.\n\nJetzt installieren?"), "Das Update hat nicht geklappt. Bist du online?".into()],
        "es" => [format!("Tienes la última versión ({VERSION})."), format!("Ya está la versión {new}; tienes la {VERSION}.\n\n¿Instalarla ahora?"), "No se pudo actualizar. ¿Tienes conexión?".into()],
        "fr" => [format!("Vous avez la dernière version ({VERSION})."), format!("La version {new} est disponible, vous avez la {VERSION}.\n\nL’installer maintenant ?"), "La mise à jour a échoué. Êtes-vous en ligne ?".into()],
        "zh" => [format!("已是最新版本（{VERSION}）。"), format!("新版本 {new} 已发布，当前版本为 {VERSION}。\n\n现在安装吗？"), "更新失败。请检查网络连接。".into()],
        _ => [format!("You have the latest version ({VERSION})."), format!("Version {new} is out, you have {VERSION}.\n\nInstall it now?"), "The update did not work. Are you online?".into()],
    }
}

/// A message box with the updater's icon.
fn say(text: &str, buttons: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let text = HSTRING::from(text);
    unsafe {
        MessageBoxIndirectW(&MSGBOXPARAMSW {
            cbSize: size_of::<MSGBOXPARAMSW>() as u32,
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            lpszText: PCWSTR(text.as_ptr()),
            lpszCaption: w!("Rusty lyrics"),
            dwStyle: buttons | MB_USERICON | MB_SETFOREGROUND,
            lpszIcon: PCWSTR(ICON as _),
            ..Default::default()
        })
    }
}

// ponytail: nothing on the screen while it downloads, the installer is about 2 MB
pub fn run(lang: &str) {
    let new = latest();
    let [newest, ask, failed] = messages(lang, new.as_ref().map_or("", |n| &n.version));
    match new {
        Some(new) if number(&new.version) > number(VERSION) => {
            if say(&ask, MB_YESNO) == IDYES && install(&new).is_err() {
                say(&failed, MB_OK);
            }
        }
        Some(_) => _ = say(&newest, MB_OK),
        None => _ = say(&failed, MB_OK),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(number("v0.10.0") > number("0.9.9") && number("1.0.0") > number("0.99.99"));
        assert_eq!(number("v1.2.3"), number("1.2.3"));
        assert!(number(VERSION).is_some());
        // a tag that is no version is never newer
        for odd in ["", "nightly", "1.2", "1.2.3.4", "1.2.3-beta"] {
            assert!(number(odd) < number("0.0.0"), "{odd}");
        }
    }

    #[test]
    fn the_installer_is_found_in_githubs_answer() {
        let json = |name: &str, digest: &str| {
            format!(r#"{{"tag_name":"v1.2.3","assets":[{{"name":"other.zip"}},{{"name":"{name}","browser_download_url":"https://x/setup","digest":{digest}}}]}}"#)
        };
        let found = Release { version: "1.2.3".into(), url: "https://x/setup".into(), sha256: "ab12".into() };
        assert_eq!(release(&json(SETUP, r#""sha256:ab12""#)), Some(found));
        assert_eq!(release(&json("rusty-lyrics.exe", r#""sha256:ab12""#)), None); // as in 0.1.1
        assert_eq!(release(&json(SETUP, "null")), None); // nothing to check the file against
        assert_eq!(release(r#"{"message":"Not Found"}"#), None);
        assert_eq!(release("<html>"), None);
    }

    #[test]
    fn messages_speak_the_chosen_language() {
        let all: std::collections::HashSet<_> = ["en", "de", "es", "fr", "zh"].iter().flat_map(|l| messages(l, "9.8.7")).collect();
        assert_eq!(all.len(), 15);
        assert_eq!(all.iter().filter(|m| m.contains("9.8.7") && m.contains(VERSION)).count(), 5);
        assert_eq!(messages("", "1.0.0"), messages("en", "1.0.0"));
    }

    #[test]
    #[ignore = "asks the real service"]
    fn the_real_installer_is_what_github_says() {
        let mut new = latest().unwrap();
        assert!(download(&new).unwrap().starts_with(b"MZ"));
        new.sha256 = "0".repeat(64);
        assert!(download(&new).is_err());
    }
}
