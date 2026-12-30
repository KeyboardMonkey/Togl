//! Checks against a real Windows. They change settings for a moment and put
//! them back, so they only run when asked for:
//!
//! `cargo test --test windows -- --ignored --test-threads=1 --nocapture`
#![cfg(windows)]

use togl::proto::{Outcome, Request};
use togl::tiles::{Kind, State, Tile};
use togl::win::{
    audio, brightness, clock, devices, display, helper, language, net, power, radio, rates, shell, system, tray, util,
};
use windows::core::{GUID, PCWSTR};
use windows::Devices::Radios::RadioKind;

type Read = fn() -> State;
type Set = fn(bool) -> Result<(), String>;

#[test]
#[ignore = "changes Windows settings for a moment"]
fn switches_go_there_and_back() {
    let _com = util::Com::new();
    let performance: Set = |on| power::set_performance(on, None).map(|_| ());
    let list: [(&str, Read, Set); 8] = [
        ("Dark mode", system::dark, system::set_dark),
        ("Mouse accel.", system::mouse, system::set_mouse),
        ("Animations", system::animations, system::set_animations),
        ("Hidden files", shell::hidden, shell::set_hidden),
        ("File extensions", shell::extensions, shell::set_extensions),
        ("Auto-hide taskbar", shell::taskbar, shell::set_taskbar),
        ("Desktop icons", shell::icons, shell::set_icons),
        ("Best performance", power::performance, performance),
    ];
    let mut failed = Vec::new();
    for (name, read, set) in list {
        let before = read();
        println!("{name}: {before:?}");
        if !matches!(before.kind, Kind::On | Kind::Off) {
            continue;
        }
        let was = before.is_on();
        let there = set(!was).and_then(|_| wait(read, !was));
        let back = set(was).and_then(|_| wait(read, was));
        println!("  there {there:?}, back {back:?}");
        if there.is_err() || back.is_err() {
            failed.push(name);
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

/// Some switches take effect a moment after the call.
fn wait(read: Read, on: bool) -> Result<(), String> {
    for _ in 0..20 {
        if read().is_on() == on {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err(format!("stayed at {:?}", read()))
}

#[test]
#[ignore = "reads the hardware of this PC"]
fn every_state_can_be_read() {
    let _com = util::Com::new();
    println!("Windows build {}", util::build());
    let list: [(&str, State); 9] = [
        ("HDR", display::hdr()),
        ("Refresh rate", display::refresh()),
        ("Performance", power::performance()),
        ("Energy saver", power::saver()),
        ("Mute mic", audio::mics()),
        ("Bluetooth", radio::read(RadioKind::Bluetooth)),
        ("Wi-Fi", radio::read(RadioKind::WiFi)),
        ("Metered Wi-Fi", net::metered()),
        ("Do not disturb", system::dnd()),
    ];
    for (name, state) in list {
        println!("{name}: {state:?}");
        assert_ne!(state.kind, Kind::Unknown);
    }
    for tile in [Tile::Camera, Tile::MicDevice, Tile::SpeakerDevice, Tile::Ethernet] {
        println!("{tile:?}: {:?} {:?}", devices::state(tile), devices::devices(tile));
    }
    println!("Sound: {:?}", audio::endpoints());
    println!("Screens: {:?}", brightness::levels());
    println!("Wired: {:?}", net::wired());
}

#[test]
#[ignore = "tints the screen for a moment"]
fn tint_comes_and_goes() {
    system::set_tint(true).unwrap();
    system::set_tint(false).unwrap();
}

#[test]
#[ignore = "opens a named pipe"]
fn helper_answers_only_what_it_knows() {
    let start = || {
        let name = format!("{:032x}", GUID::new().unwrap().to_u128());
        let theirs = name.clone();
        let thread = std::thread::spawn(move || helper::serve(&theirs));
        (name, thread)
    };
    let (name, thread) = start();
    assert!(helper::connect_here(&name), "no connection");
    // Switching on touches only devices that Togl has switched off before.
    assert_eq!(helper::send(Request { tile: Tile::Camera, on: true }), Ok(Outcome::Nothing));
    assert_eq!(helper::send(Request { tile: Tile::Ethernet, on: true }), Ok(Outcome::Nothing));
    // One request that is not on the list ends it.
    assert!(helper::send(Request { tile: Tile::Dark, on: true }).is_err());
    thread.join().unwrap();
    assert!(!helper::unlocked());

    // A name that is not 32 hexadecimal digits opens nothing.
    helper::serve("..\\other");

    // Nobody can take the name of a running helper.
    let (name, thread) = start();
    assert!(helper::connect_here(&name));
    let path: Vec<u16> = format!(r"\\.\pipe\togl-{name}").encode_utf16().chain(Some(0)).collect();
    let second = unsafe {
        use windows::Win32::Storage::FileSystem::*;
        use windows::Win32::System::Pipes::*;
        CreateNamedPipeW(PCWSTR(path.as_ptr()), PIPE_ACCESS_DUPLEX, PIPE_TYPE_MESSAGE, 1, 8, 8, 0, None)
    };
    assert!(second.is_invalid());
    assert!(helper::send(Request { tile: Tile::Hdr, on: false }).is_err());
    thread.join().unwrap();
}

#[test]
#[ignore = "uses the internet"]
fn rates_arrive() {
    let rates = rates::fetch().expect("no answer");
    let (value, date) = rates.convert(100.0, "EUR", "PKR").expect("PKR is missing");
    println!("100 EUR = {value} PKR on {date}, {} currencies", rates.list.len());
    assert!(value > 100.0);
}

#[test]
#[ignore = "loads libraries"]
fn functions_come_from_system32_only() {
    assert!(util::system_fn("no-such-library.dll", windows::core::s!("Nothing")).is_none());
}

/// Windows applies these two in the background, so they are watched for longer.
#[test]
#[ignore = "changes Windows settings for some seconds"]
fn slow_switches_stay_where_they_are_put() {
    let _com = util::Com::new();
    let looks = || (system::dark(), system::contrast(), system::dnd());
    let before = looks();
    for (name, read, set) in [
        ("Contrast theme", system::contrast as Read, system::set_contrast as Set),
        ("Do not disturb", system::dnd, system::set_dnd),
    ] {
        for on in [true, false] {
            let start = std::time::Instant::now();
            let result = set(on);
            println!("{name} {on}: {result:?} after {:?}", start.elapsed());
            assert!(result.is_ok());
            for _ in 0..3 {
                std::thread::sleep(std::time::Duration::from_secs(1));
                assert_eq!(read().is_on(), on, "{:?}", looks());
            }
        }
    }
    assert_eq!(looks(), before);
}

#[test]
#[ignore = "announces a shutdown and cancels it at once"]
fn a_shutdown_can_be_cancelled() {
    assert!(!power::cancel_shutdown(), "a shutdown was already running");
    power::shut_down().unwrap();
    assert!(power::cancel_shutdown());
    assert!(!power::cancel_shutdown());
}

#[test]
#[ignore = "asks Windows who is signed in"]
fn the_session_belongs_to_this_user() {
    let user = helper::own_user();
    assert!(user.is_some());
    // Not printed, because it names an account.
    assert!(helper::session_user() == user);
}

#[test]
#[ignore = "needs a real Windows"]
fn only_a_lasting_copy_starts_with_windows() {
    assert!(shell::is_lasting(&std::env::current_exe().unwrap()));
    let temp = std::env::temp_dir().join(format!("togl-{}.exe", std::process::id()));
    std::fs::write(&temp, "").unwrap();
    let lasting = shell::is_lasting(&temp);
    std::fs::remove_file(&temp).unwrap();
    assert!(!lasting);
    assert!(!shell::is_lasting(std::path::Path::new(r"\\localhost\C$\Windows\explorer.exe")));
    assert!(!shell::is_lasting(std::path::Path::new(r"C:\no\such\togl.exe")));
}

#[test]
#[ignore = "needs a real Windows"]
fn icon_paths_are_read_in_full() {
    let programs = std::env::var("ProgramFiles").unwrap();
    let path = tray::full_path(r"{6D809377-6AF0-444B-8957-A3773F02200E}\Togl\togl.exe").unwrap();
    assert_eq!(path.to_lowercase(), format!(r"{programs}\Togl\togl.exe").to_lowercase());
    assert_eq!(tray::full_path(r"D:\Togl\togl.exe").unwrap(), r"D:\Togl\togl.exe");
    assert_eq!(tray::full_path(r"{00000000-0000-0000-0000-000000000001}\togl.exe"), None);
    assert_eq!(tray::full_path("{togl.exe}"), None);
}

#[test]
#[ignore = "needs a real Windows"]
fn every_city_has_its_time() {
    use windows::Win32::Foundation::SYSTEMTIME;
    let noon = |month| SYSTEMTIME { wYear: 2026, wMonth: month, wDay: 15, wHour: 12, ..Default::default() };
    for c in &togl::cities::CITIES {
        assert!(clock::local(c, &noon(1)).is_some(), "{} has no zone {}", c.name, c.zone);
    }
    // Minutes after UTC in January and in July.
    for (city, winter, summer) in [
        ("Berlin", 60, 120),
        ("New York", -300, -240),
        ("Karachi", 300, 300),
        ("Delhi", 330, 330),
        ("Sydney", 660, 600),
        ("Tokyo", 540, 540),
        ("UTC", 0, 0),
    ] {
        let c = togl::cities::find(city).unwrap();
        for (month, minutes) in [(1, winter), (7, summer)] {
            let t = clock::local(c, &noon(month)).unwrap();
            let shown = (t.wDay as i32 - 15) * 1440 + (t.wHour as i32 - 12) * 60 + t.wMinute as i32;
            assert_eq!(shown, minutes, "{city} in month {month}");
        }
        println!("{:?}", clock::there(c).unwrap());
    }
    println!("{:?}", clock::here());
}

/// The workflow adds a second language first.
#[test]
#[ignore = "changes Windows settings for a moment"]
fn the_language_goes_round() {
    let _com = util::Com::new();
    let first = language::state();
    println!("Language: {first:?}");
    if first.kind == Kind::Unavailable {
        return;
    }
    let mut seen = vec![first.text.clone()];
    for _ in 0..10 {
        language::next().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        let now = language::state().text;
        println!("then: {now}");
        if now == first.text {
            assert!(seen.len() > 1, "the language did not change");
            return;
        }
        seen.push(now);
    }
    panic!("never came back to {}", first.text);
}
