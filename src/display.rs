//! A user service can start before the desktop imports its display variables.
use std::{
    env, fs, io,
    os::unix::{fs::FileTypeExt, process::CommandExt},
    path::Path,
    process::Command,
};

fn wayland_socket(dir: &Path) -> Option<String> {
    let mut sockets = fs::read_dir(dir).ok()?.flatten().filter_map(|entry| {
        let name = entry.file_name().into_string().ok()?;
        name.strip_prefix("wayland-")?.parse::<u32>().ok()?;
        entry.file_type().ok()?.is_socket().then_some(name)
    });
    let socket = sockets.next()?;
    sockets.next().is_none().then_some(socket)
}

pub fn ensure_display() -> io::Result<()> {
    if ["WAYLAND_DISPLAY", "DISPLAY", "WAYLAND_SOCKET"]
        .iter()
        .any(|key| env::var_os(key).is_some_and(|v| !v.is_empty()))
    {
        return Ok(());
    }

    let session = Command::new("systemctl")
        .args(["--user", "show-environment", "--output=json"])
        .output()
        .ok()
        .filter(|v| v.status.success())
        .and_then(|v| serde_json::from_slice::<serde_json::Value>(&v.stdout).ok())
        .unwrap_or_default();
    let mut gui = Command::new(env::current_exe()?);
    gui.args(env::args_os().skip(1));
    let mut found = false;
    for key in ["DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY"] {
        if let Some(value) = session[key].as_str().filter(|v| !v.is_empty()) {
            gui.env(key, value);
            found |= key != "XAUTHORITY";
        }
    }
    if !found {
        let socket = env::var_os("XDG_RUNTIME_DIR")
            .and_then(|dir| wayland_socket(Path::new(&dir)))
            .ok_or_else(|| {
                io::Error::other("No graphical session found. Open LibreDraw from your desktop.")
            })?;
        gui.env("WAYLAND_DISPLAY", socket);
    }
    // Re-exec only the GUI, without mutating the daemon's environment.
    Err(gui.exec())
}

#[test]
fn only_select_an_unambiguous_wayland_socket() {
    use std::os::unix::net::UnixListener;
    let dir = env::temp_dir().join(format!("libredraw-display-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("wayland-0"), "").unwrap();
    assert_eq!(wayland_socket(&dir), None);
    let _one = UnixListener::bind(dir.join("wayland-1")).unwrap();
    assert_eq!(wayland_socket(&dir).as_deref(), Some("wayland-1"));
    let _two = UnixListener::bind(dir.join("wayland-2")).unwrap();
    assert_eq!(wayland_socket(&dir), None);
    fs::remove_dir_all(dir).unwrap();
}
