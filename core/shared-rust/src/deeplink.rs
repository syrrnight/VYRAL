use std::sync::Mutex;

use crate::jam::normalize_code as normalize;

static PENDING: Mutex<Vec<Link>> = Mutex::new(Vec::new());
static SHOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg_attr(not(windows), allow(dead_code))]
const SHOW_MSG: &str = "show";
pub const RELAUNCH_FLAG: &str = "--relaunch";
pub const SHOW_FLAG: &str = "--show";
pub const NO_TRAY_FLAG: &str = "--no-tray";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    Party(String),
    Track(String),
    Album(String),
    Playlist(String),
    Artist(String),
    Replay,
}

impl Link {
    pub fn uri(&self) -> String {
        match self {
            Self::Party(code) => format!("aveu://party/{code}"),
            Self::Track(id) => format!("aveu://music/track/{id}"),
            Self::Album(id) => format!("aveu://music/album/{id}"),
            Self::Playlist(id) => format!("aveu://music/playlist/{id}"),
            Self::Artist(id) => format!("aveu://music/artist/{id}"),
            Self::Replay => "aveu://replay".to_owned(),
        }
    }
}

pub fn parse(arg: &str) -> Option<Link> {
    let arg = arg.trim().trim_matches('"');
    let (scheme, rest) = arg.split_once("://")?;
    let rest = rest.split('#').next().unwrap_or("");
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let path = path.trim_end_matches('/');
    let (host, path) = path.split_once('/').unwrap_or((path, ""));
    if scheme.eq_ignore_ascii_case("aveu") {
        if host.eq_ignore_ascii_case("replay") && path.is_empty() {
            return Some(Link::Replay);
        }
        if host.eq_ignore_ascii_case("party") {
            return party(if path.is_empty() {
                query_param(query, "code")?
            } else {
                path
            });
        }
        if host.eq_ignore_ascii_case("music") {
            return music(path);
        }
        return None;
    }
    if !(scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        || !host.eq_ignore_ascii_case("aveu.syrrnight.workers.dev")
    {
        return None;
    }
    if let Some(code) = path.strip_prefix("invite/") {
        return party(code);
    }
    if path == "replay" {
        return Some(Link::Replay);
    }
    music(path.strip_prefix("music/")?)
}

fn party(code: &str) -> Option<Link> {
    (code.len() == crate::jam::CODE_LEN && code.chars().all(|c| c.is_ascii_alphanumeric()))
        .then_some(())?;
    normalize(code).map(Link::Party)
}

fn music(path: &str) -> Option<Link> {
    let (kind, id) = path.split_once('/')?;
    if id.is_empty()
        || id.contains('/')
        || id.len() > 128
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
    {
        return None;
    }
    Some(match kind {
        "track" => Link::Track(id.to_owned()),
        "album" => Link::Album(id.to_owned()),
        "playlist" => Link::Playlist(id.to_owned()),
        "artist" => Link::Artist(id.to_owned()),
        _ => return None,
    })
}

fn query_param<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    query.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        (k == name).then_some(v)
    })
}

pub fn from_args() -> Option<Link> {
    std::env::args_os()
        .skip(1)
        .find_map(|a| parse(&a.to_string_lossy()))
}

pub fn push(link: Link) {
    PENDING.lock().unwrap().push(link);
}

pub fn take() -> Vec<Link> {
    std::mem::take(&mut *PENDING.lock().unwrap())
}

pub fn take_show() -> bool {
    SHOW.swap(false, std::sync::atomic::Ordering::Relaxed)
}

pub fn forward_show() -> bool {
    if std::env::args_os().any(|a| a == RELAUNCH_FLAG) {
        return false;
    }
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    forward_to_running(SHOW_MSG)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn pipe_name() -> String {
    let user: String = std::env::var("USERNAME")
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut name = format!(r"\\.\pipe\aveu-party-{user}");
    if let Some(dir) = std::env::var_os("AVEU_DATA_DIR") {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        dir.hash(&mut h);
        name.push_str(&format!("-{:016x}", h.finish()));
    }
    name
}

#[cfg(windows)]
pub use win::{forward_to_running, listen, register_protocol};

#[cfg(not(windows))]
pub fn forward_to_running(_code: &str) -> bool {
    false
}

#[cfg(all(not(windows), not(target_os = "macos")))]
pub fn listen(_wake: impl Fn() + Send + 'static) {}

#[cfg(target_os = "macos")]
pub fn listen(wake: impl Fn() + Send + 'static) {
    macos::listen(wake);
}

#[cfg(not(windows))]
pub fn register_protocol() {}

#[cfg(target_os = "macos")]
mod macos {
    use std::sync::{Mutex, OnceLock};

    use objc2::rc::Retained;
    use objc2::runtime::ProtocolObject;
    use objc2::{ClassType, DeclaredClass, declare_class, msg_send_id, mutability};
    use objc2_app_kit::{NSApplication, NSApplicationDelegate};
    use objc2_foundation::{MainThreadMarker, NSArray, NSObject, NSObjectProtocol, NSURL};

    use super::{Link, parse, push};

    static WAKE: OnceLock<Mutex<Box<dyn Fn() + Send>>> = OnceLock::new();

    declare_class!(
        struct OpenUrlDelegate;

        unsafe impl ClassType for OpenUrlDelegate {
            type Super = NSObject;
            type Mutability = mutability::MainThreadOnly;
            const NAME: &'static str = "AveuOpenUrlDelegate";
        }

        impl DeclaredClass for OpenUrlDelegate {}

        unsafe impl NSObjectProtocol for OpenUrlDelegate {}

        unsafe impl NSApplicationDelegate for OpenUrlDelegate {
            #[method(application:openURLs:)]
            fn application_openURLs(&self, _application: &NSApplication, urls: &NSArray<NSURL>) {
                let mut received = false;
                for index in 0..urls.count() {
                    let url = urls.objectAtIndex(index);
                    if let Some(raw) = url.absoluteString()
                        && let Some(link) = parse(&raw.to_string())
                    {
                        push(link);
                        received = true;
                    }
                }
                if received && let Some(wake) = WAKE.get() {
                    (wake.lock().unwrap())();
                }
            }
        }
    );

    impl OpenUrlDelegate {
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            unsafe { msg_send_id![super(mtm.alloc().set_ivars(())), init] }
        }
    }

    pub fn listen(wake: impl Fn() + Send + 'static) {
        let _ = WAKE.set(Mutex::new(Box::new(wake)));
        let mtm = MainThreadMarker::new()
            .expect("macOS URL delegate must be installed on the main thread");
        let delegate = OpenUrlDelegate::new(mtm);
        let app = NSApplication::sharedApplication(mtm);
        app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        std::mem::forget(delegate);
    }
}

#[cfg(windows)]
mod win {
    use std::io::Write;

    use windows::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND, ReadFile,
    };
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
    };
    use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
    use windows::core::HSTRING;

    use super::{pipe_name, push};

    pub fn forward_to_running(code: &str) -> bool {
        let name = pipe_name();
        for _ in 0..20 {
            match std::fs::OpenOptions::new().write(true).open(&name) {
                Ok(mut pipe) => {
                    return pipe
                        .write_all(format!("{code}\n").as_bytes())
                        .and_then(|_| pipe.flush())
                        .is_ok();
                }
                Err(e) if e.raw_os_error() == Some(231) => {
                    std::thread::sleep(std::time::Duration::from_millis(50))
                }
                Err(_) => return false,
            }
        }
        false
    }

    struct Pipe(HANDLE);
    unsafe impl Send for Pipe {}
    impl Drop for Pipe {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    pub fn listen(wake: impl Fn() + Send + 'static) {
        let name = pipe_name();
        let handle = unsafe {
            CreateNamedPipeW(
                &HSTRING::from(name.as_str()),
                PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                0,
                512,
                0,
                None,
            )
        };
        if handle.is_invalid() {
            log::info!(
                "invite link pipe not served by this instance: {}",
                windows::core::Error::from_thread()
            );
            return;
        }
        let pipe = Pipe(handle);
        let spawned = std::thread::Builder::new()
            .name("deeplink".into())
            .spawn(move || serve(pipe, wake));
        if let Err(e) = spawned {
            log::warn!("invite link listener: {e}");
        }
    }

    fn serve(pipe: Pipe, wake: impl Fn()) {
        loop {
            let connected = unsafe { ConnectNamedPipe(pipe.0, None) };
            if let Err(e) = connected {
                if e.code() != ERROR_PIPE_CONNECTED.to_hresult() {
                    log::warn!("invite link pipe: {e}");
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    continue;
                }
            }
            let mut msg = Vec::new();
            let mut buf = [0u8; 64];
            loop {
                let mut n = 0u32;
                let ok = unsafe { ReadFile(pipe.0, Some(&mut buf), Some(&mut n), None) };
                if ok.is_err() || n == 0 {
                    break;
                }
                msg.extend_from_slice(&buf[..n as usize]);
                if msg.len() > 256 {
                    break;
                }
            }
            unsafe {
                let _ = DisconnectNamedPipe(pipe.0);
            }
            if String::from_utf8_lossy(&msg).trim() == super::SHOW_MSG {
                log::info!("another launch asked for the window");
                super::SHOW.store(true, std::sync::atomic::Ordering::Relaxed);
                wake();
                continue;
            }
            match super::parse(String::from_utf8_lossy(&msg).trim()) {
                Some(link) => {
                    log::info!("link received from another launch: {}", link.uri());
                    push(link);
                    wake();
                }
                None => log::warn!("invite link pipe: ignored an invalid message"),
            }
        }
    }

    pub fn register_protocol() {
        match std::env::current_exe() {
            Ok(exe) => {
                if let Err(e) = register_at(
                    HKEY_CURRENT_USER,
                    r"Software\Classes\aveu",
                    &exe.to_string_lossy(),
                ) {
                    log::warn!("registering the aveu: protocol: {e}");
                }
            }
            Err(e) => log::warn!("registering the aveu: protocol: {e}"),
        }
    }

    pub(super) fn register_at(root: HKEY, key: &str, exe: &str) -> windows::core::Result<()> {
        let set = |sub: &str, name: &str, value: &str| -> windows::core::Result<()> {
            let path = if sub.is_empty() {
                key.to_string()
            } else {
                format!(r"{key}\{sub}")
            };
            let data: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
            let name = HSTRING::from(name);
            unsafe {
                RegSetKeyValueW(
                    root,
                    &HSTRING::from(path),
                    if name.is_empty() {
                        windows::core::PCWSTR::null()
                    } else {
                        windows::core::PCWSTR(name.as_ptr())
                    },
                    REG_SZ.0,
                    Some(data.as_ptr().cast()),
                    (data.len() * 2) as u32,
                )
            }
            .ok()
        };
        set("", "", "URL:aveu Protocol")?;
        set("", "URL Protocol", "")?;
        set("DefaultIcon", "", &format!("\"{exe}\",0"))?;
        set(r"shell\open\command", "", &format!("\"{exe}\" \"%1\""))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_protocol() {
        assert_eq!(
            parse("aveu://party/ABC234"),
            Some(Link::Party("ABC234".into()))
        );
        assert_eq!(
            parse("aveu://party/abc234/"),
            Some(Link::Party("ABC234".into()))
        );
        assert_eq!(
            parse("AVEU://PARTY/aBc234"),
            Some(Link::Party("ABC234".into()))
        );
        assert_eq!(
            parse("\"aveu://party/ABC234\""),
            Some(Link::Party("ABC234".into()))
        );
        assert_eq!(
            parse("aveu://party?code=xyz789"),
            Some(Link::Party("XYZ789".into()))
        );
        assert_eq!(
            parse("aveu://party/ABC234?server=https://x.example"),
            Some(Link::Party("ABC234".into()))
        );
    }

    #[test]
    fn share_link() {
        assert_eq!(
            parse("https://aveu.syrrnight.workers.dev/invite/ABC234"),
            Some(Link::Party("ABC234".into()))
        );
        assert_eq!(
            parse("https://aveu.syrrnight.workers.dev/invite/abc234/"),
            Some(Link::Party("ABC234".into()))
        );
        assert_eq!(
            parse("https://aveu.syrrnight.workers.dev/invite/ABC234?server=x#top"),
            Some(Link::Party("ABC234".into()))
        );
        assert_eq!(
            parse(&crate::jam::share_link(crate::jam::SERVER, "ABC234")),
            Some(Link::Party("ABC234".into()))
        );
    }

    #[test]
    fn music_links_open_each_supported_target() {
        for (path, link) in [
            ("track/abc_123", Link::Track("abc_123".into())),
            ("album/MPRE123", Link::Album("MPRE123".into())),
            ("playlist/PL123", Link::Playlist("PL123".into())),
            ("artist/UC123", Link::Artist("UC123".into())),
        ] {
            assert_eq!(parse(&format!("aveu://music/{path}")), Some(link.clone()));
            assert_eq!(
                parse(&format!("https://aveu.syrrnight.workers.dev/music/{path}")),
                Some(link)
            );
        }
        assert_eq!(
            Link::Track("abc123".into()).uri(),
            "aveu://music/track/abc123"
        );
    }

    #[test]
    fn replay_link_opens_the_replay_page() {
        assert_eq!(parse("aveu://replay"), Some(Link::Replay));
        assert_eq!(
            parse("https://aveu.syrrnight.workers.dev/replay"),
            Some(Link::Replay)
        );
        assert_eq!(Link::Replay.uri(), "aveu://replay");
    }

    #[test]
    fn rejects() {
        for bad in [
            "",
            "%1",
            "ABC234",
            "aveu://party/",
            "aveu://party/ABC23",
            "aveu://party/ABC2345",
            "aveu://party/ABC234/xyz",
            "aveu://room/ABC234",
            "https://example.com/invite/ABC234",
            "https://aveu.syrrnight.workers.dev/ABC234",
            "https://aveu.syrrnight.workers.dev/invite/",
            "aveu://music/track/a/b",
            "aveu://music/unknown/abc123",
            "https://aveu.syrrnight.workers.dev/music/track/%3Cscript%3E",
            "--login",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn queue() {
        push(Link::Party("ABC234".into()));
        push(Link::Track("xyz789".into()));
        assert_eq!(
            take(),
            [Link::Party("ABC234".into()), Link::Track("xyz789".into())]
        );
        assert!(take().is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn register_under_scratch_key() {
        use windows::Win32::System::Registry::{
            HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegDeleteTreeW, RegGetValueW,
        };
        use windows::core::HSTRING;
        let key = format!(r"Software\aveu-deeplink-test-{}", std::process::id());
        win::register_at(HKEY_CURRENT_USER, &key, r"C:\x\aveu.exe").unwrap();
        let read = |sub: &str, name: &str| -> String {
            let mut buf = [0u16; 256];
            let mut len = (buf.len() * 2) as u32;
            let path = if sub.is_empty() {
                key.clone()
            } else {
                format!(r"{key}\{sub}")
            };
            let r = unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    &HSTRING::from(path),
                    &HSTRING::from(name),
                    RRF_RT_REG_SZ,
                    None,
                    Some(buf.as_mut_ptr().cast()),
                    Some(&mut len),
                )
            };
            assert!(r.is_ok(), "{sub}\\{name}: {r:?}");
            String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)])
        };
        let results = (
            read("", ""),
            read("", "URL Protocol"),
            read("DefaultIcon", ""),
            read(r"shell\open\command", ""),
        );
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key.as_str()));
            let _ = windows::Win32::System::Registry::RegDeleteKeyW(
                HKEY_CURRENT_USER,
                &HSTRING::from(key.as_str()),
            );
        }
        assert_eq!(results.0, "URL:aveu Protocol");
        assert_eq!(results.1, "");
        assert_eq!(results.2, r#""C:\x\aveu.exe",0"#);
        assert_eq!(results.3, r#""C:\x\aveu.exe" "%1""#);
    }
}
