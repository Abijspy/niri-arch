//! The lock screen. Three processes, so that a crash never opens the computer or locks you out:
//! the one you start returns as soon as the screen is locked, a guard stays, and the guard starts
//! the one with the windows. If that one ends without the right password, the guard starts swaylock.
//! The compositor keeps everything covered in between.
mod look;
mod pam;
mod screen;

use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4_session_lock::Instance;
use screen::{Screen, Shared, SCREENS};
use std::cell::Cell;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::rc::Rc;
use studio::settings;

const LOCKED: &str = "locked";

fn myself(part: &str) -> Command {
    let mut c = Command::new(std::env::current_exe().unwrap_or("desktop-lock".into()));
    c.arg(part).stdin(Stdio::null()).stdout(Stdio::piped());
    c
}
/// Wait until the process says that the screen is locked. False: it ended first.
fn wait_for_lock(out: Option<std::process::ChildStdout>) -> bool {
    out.is_some_and(|out| BufReader::new(out).lines().map_while(Result::ok).any(|l| l == LOCKED))
}
fn say_locked() {
    let mut out = std::io::stdout();
    let _ = writeln!(out, "{LOCKED}").and_then(|_| out.flush());
}

/// What `desktop-lock` does: like `swaylock -f`, it returns once the screen is locked.
fn lock() -> ExitCode {
    let mut guard = myself("--guard");
    // SAFETY: setsid is safe to call between fork and exec.
    unsafe { guard.pre_exec(|| { libc::setsid(); Ok(()) }) };
    if guard.spawn().is_ok_and(|child| wait_for_lock(child.stdout)) {
        return ExitCode::SUCCESS;
    }
    eprintln!("desktop-lock: the screen could not be locked");
    ExitCode::FAILURE
}

fn guard() -> ExitCode {
    // `loginctl unlock-session` sends this signal to all of us. Only the windows act on it.
    // SAFETY: ignoring a signal has no handler that could misbehave.
    unsafe { libc::signal(libc::SIGUSR1, libc::SIG_IGN) };
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    // Held until the guard ends, so that a second start does nothing
    let once = File::create(folder.join("desktop-lock.lock"));
    if let Ok(file) = &once {
        if matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock)) {
            say_locked();
            return ExitCode::SUCCESS;
        }
    }
    let mut told = false;
    if let Ok(mut child) = myself("--windows").spawn() {
        if wait_for_lock(child.stdout.take()) {
            say_locked();
            told = true;
        }
        if child.wait().is_ok_and(|s| s.success()) {
            return ExitCode::SUCCESS;
        }
        eprintln!("desktop-lock: the lock screen stopped, so swaylock takes over");
    }
    if Command::new("swaylock").arg("-f").status().is_ok_and(|s| s.success()) {
        if !told {
            say_locked();
        }
        return ExitCode::SUCCESS;
    }
    ExitCode::FAILURE
}

fn shared(unlock: impl Fn() + 'static) -> Option<Rc<Shared>> {
    let (user, real) = pam::me()?;
    let data = settings::load();
    let layouts = data.get("layouts").split(',').map(|l| l.trim().to_uppercase()).filter(|l| !l.is_empty()).collect();
    Some(Rc::new(Shared { style: look::Style::load(&data), user, real, layouts, unlock: Box::new(unlock) }))
}

fn windows() -> ExitCode {
    if gtk::init().is_err() || !gtk4_session_lock::is_supported() {
        eprintln!("desktop-lock: this needs a Wayland desktop with session lock, such as niri");
        return ExitCode::FAILURE;
    }
    let main = glib::MainLoop::new(None, false);
    let instance = Instance::new();
    // Only the right password, or a signal from the same user, changes this
    let free = Rc::new(Cell::new(false));
    let unlock = {
        let (instance, free, main) = (instance.clone(), free.clone(), main.clone());
        move || {
            instance.unlock();
            if let Some(display) = gdk::Display::default() {
                display.sync();
            }
            free.set(true);
            main.quit();
        }
    };
    let Some(shared) = shared(unlock.clone()) else { return ExitCode::FAILURE };
    let count = Cell::new(0);
    instance.connect_monitor(move |instance, monitor| {
        let number = count.replace(count.get() + 1);
        let window = gtk::Window::new();
        let screen = Screen::new(window.clone(), number, monitor, &shared);
        SCREENS.with_borrow_mut(|all| all.push(screen));
        instance.assign_window_to_monitor(&window, monitor);
        // Another resolution or scale needs other sizes
        let (shared, gone) = (shared.clone(), window.clone());
        monitor.connect_geometry_notify(move |monitor| {
            let old = SCREENS.with_borrow(|all| all.iter().position(|s| s.window == window));
            if let Some(at) = old {
                let screen = Screen::new(window.clone(), number, monitor, &shared);
                SCREENS.with_borrow_mut(|all| all[at] = screen);
            }
        });
        monitor.connect_invalidate(move |_| SCREENS.with_borrow_mut(|all| all.retain(|s| s.window != gone)));
    });
    instance.connect_locked(|_| say_locked());
    let stop = main.clone();
    instance.connect_failed(move |_| stop.quit());
    glib::unix_signal_add_local(libc::SIGUSR1, move || {
        unlock();
        glib::ControlFlow::Break
    });
    if instance.lock() {
        main.run();
    }
    if free.get() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// The same in an ordinary window, to look at it
fn preview() -> ExitCode {
    let Some(display) = gtk::init().ok().and_then(|_| gdk::Display::default()) else { return ExitCode::FAILURE };
    let Some(monitor) = display.monitors().item(0).and_downcast::<gdk::Monitor>() else { return ExitCode::FAILURE };
    let main = glib::MainLoop::new(None, false);
    let stop = main.clone();
    let Some(shared) = shared(move || stop.quit()) else { return ExitCode::FAILURE };
    let window = gtk::Window::builder().title("Lock screen").build();
    let stop = main.clone();
    window.connect_close_request(move |_| {
        stop.quit();
        glib::Propagation::Proceed
    });
    let screen = Screen::new(window.clone(), 0, &monitor, &shared);
    SCREENS.with_borrow_mut(|all| all.push(screen));
    window.fullscreen();
    window.present();
    main.run();
    ExitCode::SUCCESS
}

/// Reads a password from the input and says if it would unlock the screen.
fn test() -> ExitCode {
    let Some((user, _)) = pam::me() else { return ExitCode::FAILURE };
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    match pam::check(&user, line.trim_end_matches('\n').to_owned()) {
        Ok(()) => {
            println!("This password unlocks the screen.");
            ExitCode::SUCCESS
        }
        Err(why) => {
            println!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        None | Some("-f") => lock(),
        Some("--guard") => guard(),
        Some("--windows") => windows(),
        Some("--preview") => preview(),
        Some("--test-password") => test(),
        Some("--version") => {
            println!("desktop-lock {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => {
            println!("desktop-lock: locks the screen\n  --preview         show it in a window, without locking\n  --test-password   read a password and say if it would unlock\nIts look comes from SDDM Studio, or see Desktop Studio > Power.");
            ExitCode::SUCCESS
        }
    }
}
