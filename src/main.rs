// Togl: one-click switches for Windows that show their live status.
// Syed Ishaq B. | ishaqzafar.com
//
// This file is only the entry point. The portable logic lives in the library
// crate next to it, and everything that talks to Windows lives in `togl::win`.

// A windowed program: no console window opens when Togl starts.
#![windows_subsystem = "windows"]

#[cfg(windows)]
fn main() {
    togl::win::run();
}

/// Togl is built for Windows. On other systems the library still compiles so
/// its unit tests can run.
#[cfg(not(windows))]
fn main() {
    eprintln!("Togl runs on Windows 10 and Windows 11 only.");
    eprintln!("On this system you can still run its unit tests with `cargo test`.");
    std::process::exit(1);
}
