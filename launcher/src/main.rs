//! Sub Culture Enhanced. The first time: finds or asks for the player's CD image and installs the game from it into `game`
//! beside this program. Then, and every time after: starts the game.

#![windows_subsystem = "windows"]

mod install;
mod patches;
mod window;

use std::path::PathBuf;

/// If this program is stopped, the game is as well.
fn tie(child: &std::process::Child) {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::JobObjects::*;
    unsafe {
        let Ok(job) = CreateJobObjectW(None, None) else { return };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let _ = SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32);
        // (the handle stays open until this program ends)
        let _ = AssignProcessToJobObject(job, HANDLE(child.as_raw_handle()));
    }
}

fn main() {
    let here = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_path_buf())).unwrap_or_default();
    let game = here.join("game");
    if !install::installed(&game) {
        let given = std::env::args_os().nth(1).map(PathBuf::from);
        let (image, note) = match given.map(|p| install::check(&p).map(|_| Some(p))).unwrap_or_else(|| install::find(std::slice::from_ref(&here))) {
            Ok(image) => (image, None),
            Err(e) => (None, Some(e)),
        };
        if !window::run(game.clone(), image, note) {
            return;
        }
    }
    let started = install::prepare(&game).and_then(|()| {
        let program = game.join(install::PROGRAM);
        std::process::Command::new(&program).current_dir(&game).spawn().map_err(|e| format!("{}: {e}", program.display()))
    });
    match started {
        // (Steam takes the game for running as long as this program does)
        Ok(mut child) => {
            tie(&child);
            let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(0);
            std::process::exit(code);
        }
        Err(e) => window::error(&e),
    }
}
