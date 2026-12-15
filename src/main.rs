#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
mod win;

#[cfg(target_os = "windows")]
fn main() {
    use std::ffi::OsStr;
    let mut args = std::env::args_os().skip(1);
    match args.next() {
        None => win::run(),
        Some(arg) if arg == OsStr::new("--self-test-window") => {
            let path = args.next().unwrap_or_else(|| std::process::exit(2));
            match win::check_window() {
                Ok(report) => {
                    if std::fs::write(path, report).is_err() {
                        std::process::exit(3);
                    }
                }
                Err(detail) => {
                    let _ = std::fs::write(path, detail);
                    std::process::exit(1);
                }
            }
        }
        _ => std::process::exit(2),
    }
}

#[cfg(not(target_os = "windows"))]
fn main() {
    eprintln!("This preview uses the native Windows desktop APIs.");
}
