mod config;
mod icon;
#[cfg(target_os = "macos")]
mod menubar;
#[cfg(target_os = "linux")]
mod sni;
mod usage;

use config::Config;
use core::time::Duration;

type BoxError = Box<dyn core::error::Error + Send + Sync>;

fn main() -> Result<(), BoxError> {
    if std::env::args().any(|it| it == "--version") {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let config = config::load()?;
    if std::env::args().any(|it| it == "--once") {
        let now = usage::now();
        for usage in usage::Poller::default().poll(&config) {
            usage.lines(now).iter().for_each(|it| println!("{it}"));
        }
        return Ok(());
    }
    run(config)
}

fn interval(config: &Config) -> Duration {
    Duration::from_secs(config.refresh_seconds.max(10))
}

/// AppKit owns the main thread, so polling runs on another.
#[cfg(target_os = "macos")]
fn run(config: Config) -> Result<(), BoxError> {
    let poller = config.clone();
    menubar::run(config, move |proxy| {
        std::thread::spawn(move || {
            let mut usages = usage::Poller::default();
            loop {
                // Fails only once the event loop has exited, i.e. while quitting.
                let _ = proxy.send_event(usages.poll(&poller));
                std::thread::sleep(interval(&poller));
            }
        });
    })
}

#[cfg(target_os = "linux")]
fn run(config: Config) -> Result<(), BoxError> {
    use std::sync::mpsc;

    let (host_started, host_starts) = mpsc::channel();
    sni::watch_host(host_started)?;
    let mut tray = sni::Tray::default();
    let mut usages = usage::Poller::default();
    loop {
        if let Err(e) = tray.update(&config, &usages.poll(&config)) {
            eprintln!("tray: {e}");
        }
        if host_starts.recv_timeout(interval(&config)).is_ok() {
            tray.register_with_host();
        }
    }
}
