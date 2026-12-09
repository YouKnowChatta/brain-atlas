// Release builds on Windows are GUI-subsystem so a double-click opens no console window.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use brain_atlas::app::{self, Start, StartOptions};
use brain_atlas::settings::{self, VaultChoice};
use brain_atlas::vault::{Slots, Vault};

const USAGE: &str = "\
usage: brain-atlas [VAULT_DIR] [--select <page>] [--query <text>] [--check] [--screenshot <png>]

  VAULT_DIR            vault to open; without it, BRAIN_ATLAS_VAULT, then the folder
                       chosen on the setup screen
  --select <page>      open with this page selected (rel_path or slug)
  --query <text>       open with this search active
  --check              print link statistics and broken links, open no window
  --screenshot <png>   render a 1600x1000 window once the layout settles, save it, exit
  -h, --help           show this help

With no vault to open, the window shows a setup screen that asks for one.";

struct Args {
    vault: Option<PathBuf>,
    select: Option<String>,
    query: Option<String>,
    check: bool,
    screenshot: Option<PathBuf>,
}

enum Command {
    Run(Args),
    Help,
}

fn parse_args(raw: impl IntoIterator<Item = OsString>) -> Result<Command, String> {
    let mut raw = raw.into_iter();
    let mut args = Args {
        vault: None,
        select: None,
        query: None,
        check: false,
        screenshot: None,
    };
    while let Some(arg) = raw.next() {
        let mut value = |flag: &str| -> Result<OsString, String> {
            raw.next().ok_or_else(|| format!("{flag} needs a value"))
        };
        match arg.to_str() {
            Some("-h" | "--help") => return Ok(Command::Help),
            Some("--check") => args.check = true,
            Some("--select") => {
                args.select = Some(value("--select")?.to_string_lossy().into_owned())
            }
            Some("--query") => args.query = Some(value("--query")?.to_string_lossy().into_owned()),
            Some("--screenshot") => args.screenshot = Some(value("--screenshot")?.into()),
            Some(flag) if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            _ if args.vault.is_none() => args.vault = Some(PathBuf::from(arg)),
            _ => return Err(format!("unexpected argument {}", arg.to_string_lossy())),
        }
    }
    Ok(Command::Run(args))
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args_os().skip(1)) {
        Ok(Command::Run(args)) => args,
        Ok(Command::Help) => {
            attach_parent_console();
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(message) => return usage_error(&message),
    };

    let settings_file = settings::file_location(cfg!(windows), |name| std::env::var_os(name));
    let (saved, settings_error) = match settings_file.as_deref().map(settings::read_saved) {
        Some(Ok(saved)) => (saved, None),
        Some(Err(err)) => (None, Some(err)),
        None => (None, None),
    };
    let choice = settings::resolve_vault(args.vault, std::env::var_os("BRAIN_ATLAS_VAULT"), saved);

    if args.check {
        attach_parent_console();
        return match choice {
            VaultChoice::Given(path) | VaultChoice::Saved(path) => {
                match Vault::load(&path, &Slots::new()) {
                    Ok(vault) => print_check(&vault),
                    Err(err) => cannot_read(&path, &err),
                }
            }
            VaultChoice::None => {
                if let Some(err) = settings_error {
                    eprintln!("brain-atlas: {err}");
                }
                usage_error("no vault given; pass VAULT_DIR or set BRAIN_ATLAS_VAULT")
            }
        };
    }

    // A screenshot shows the vault as it is, not as it was last left.
    let views = settings_file
        .as_ref()
        .filter(|_| args.screenshot.is_none())
        .map(|file| file.with_file_name("views"));
    let start = match choice {
        VaultChoice::Given(path) => match app::open(&path, views.as_deref()) {
            Ok(opened) => Start::Atlas(Box::new(opened)),
            Err(err) => return cannot_read(&path, &err),
        },
        VaultChoice::Saved(path) => Start::Saved(path),
        VaultChoice::None => Start::Setup {
            error: settings_error,
        },
    };
    let options = StartOptions {
        select: args.select,
        query: args.query,
        screenshot: args.screenshot,
    };
    match app::run(start, options, settings_file, views) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            attach_parent_console();
            eprintln!("brain-atlas: {message}");
            ExitCode::FAILURE
        }
    }
}

fn usage_error(message: &str) -> ExitCode {
    attach_parent_console();
    eprintln!("brain-atlas: {message}\n{USAGE}");
    ExitCode::from(2)
}

fn cannot_read(path: &Path, err: &io::Error) -> ExitCode {
    attach_parent_console();
    eprintln!("brain-atlas: cannot read vault {}: {err}", path.display());
    ExitCode::FAILURE
}

fn print_check(vault: &Vault) -> ExitCode {
    let stats = vault.stats();
    let mut report = format!(
        "pages={} links={} index_links={} unresolved={} orphans={}\n",
        stats.pages, stats.links, stats.index_links, stats.unresolved, stats.orphans
    );
    for (from, target) in vault.unresolved() {
        report.push_str(&format!("unresolved: {} -> {target}\n", from.rel_path));
    }
    let mut stdout = std::io::stdout().lock();
    match stdout
        .write_all(report.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// A GUI-subsystem process starts without a console. When stdout is not already redirected
/// (a pipe or file), attach to the console of the terminal that started us so CLI output shows.
#[cfg(windows)]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
        fn GetStdHandle(std_handle: u32) -> *mut std::ffi::c_void;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    // SAFETY: both calls take plain integers and only change this process's console state.
    unsafe {
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

#[cfg(not(windows))]
fn attach_parent_console() {}
