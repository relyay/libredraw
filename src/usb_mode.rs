//! One-shot host configuration. No vendor writes, no persistent device changes.
use std::{fs, io, path::Path, thread, time::Duration};

const PARAM: &str = "/sys/module/usbcore/parameters/quirks";
const SAVED: &str = "/run/libredraw-usb/original";
mod usb_profiles;
use usb_profiles::{WINDOWS_REQUESTS, WindowsRequest};

// USB_QUIRK_WINDOWS_CONFIG_REQ_SIZE requests 255 bytes
// (GET_DESCRIPTOR, type CONFIGURATION) during enumeration, before hidraw exists.
fn with_pc_mode(current: &str) -> String {
    WINDOWS_REQUESTS
        .iter()
        .fold(current.to_owned(), |list, mode| {
            add_quirk(&list, &format!("{:04x}:{:04x}", mode.id.0, mode.id.1))
        })
}
fn add_quirk(current: &str, target: &str) -> String {
    let mut entries: Vec<String> = current
        .split(',')
        .filter(|e| !e.is_empty())
        .map(str::to_owned)
        .collect();
    for entry in &mut entries {
        if let Some((id, flags)) = entry.rsplit_once(':')
            && id.eq_ignore_ascii_case(target)
        {
            if flags.contains('r') {
                return current.to_owned();
            }
            entry.push('r');
            return entries.join(",");
        }
    }
    entries.push(format!("{target}:r"));
    entries.join(",")
}

fn write_param(value: &str) -> io::Result<()> {
    // An empty write is a no-op on sysfs. A newline clears the list.
    fs::write(PARAM, if value.is_empty() { "\n" } else { value })
}

fn mobile_device(path: &Path, mode: &WindowsRequest) -> bool {
    let id =
        |key: &str| u16::from_str_radix(fs::read_to_string(path.join(key)).ok()?.trim(), 16).ok();
    id("idVendor") == Some(mode.id.0)
        && id("idProduct") == Some(mode.id.1)
        && fs::read_to_string(path.join("product"))
            .is_ok_and(|s| s.split_whitespace().eq(mode.product.split_whitespace()))
        && fs::read(path.join("descriptors")).is_ok_and(|d| needs_reconnect(&d, mode))
}
fn needs_reconnect(descriptors: &[u8], mode: &WindowsRequest) -> bool {
    let signature = mode.mobile_descriptor;
    !signature.is_empty() && descriptors.windows(signature.len()).any(|w| w == signature)
}

// A tablet already enumerated at boot needs a fresh connection. Only cycle
// its own port once, never a hub or an already working PC-mode device.
fn reconnect(path: &Path, mode: &WindowsRequest) -> io::Result<()> {
    let switch = path.join("port/disable").canonicalize()?;
    if fs::read_to_string(&switch)?.trim() != "0" || !mobile_device(path, mode) {
        return Ok(());
    }
    let mut enable = fs::OpenOptions::new().write(true).open(&switch)?;
    fs::write(&switch, "1")?;
    thread::sleep(Duration::from_millis(800));
    use std::io::Write;
    enable
        .write_all(b"0")
        .or_else(|_| fs::write(&switch, "0"))?;
    eprintln!("Reconnected {} at {}", mode.product, path.display());
    Ok(())
}

fn main() -> io::Result<()> {
    let raw = fs::read_to_string(PARAM)?;
    let current = raw.trim_end();
    if std::env::args().nth(1).as_deref() == Some("restore") {
        if let Ok(original) = fs::read_to_string(SAVED)
            && current == with_pc_mode(&original)
        {
            write_param(&original)?;
        }
        return Ok(());
    }
    let next = with_pc_mode(current);
    if current != next {
        fs::write(SAVED, current)?;
        write_param(&next)?;
        if fs::read_to_string(PARAM)?.trim_end() != next {
            return Err(io::Error::other(
                "USB configuration request quirk was not applied",
            ));
        }
    }
    for entry in fs::read_dir("/sys/bus/usb/devices")?.flatten() {
        let path = entry.path();
        if let Some(mode) = WINDOWS_REQUESTS
            .iter()
            .find(|mode| mobile_device(&path, mode))
            && let Err(e) = reconnect(&path, mode)
        {
            eprintln!("Reconnect the tablet manually: {e}");
        }
    }
    Ok(())
}

#[test]
fn keep_other_quirks() {
    assert_eq!(add_quirk("", "0483:a014"), "0483:a014:r");
    assert_eq!(
        add_quirk("1234:abcd:a", "0483:a014"),
        "1234:abcd:a,0483:a014:r"
    );
    let existing = "0483:A014:ar,1111:2222:b";
    assert_eq!(add_quirk("0483:A014:a,1111:2222:b", "0483:a014"), existing);
    assert_eq!(add_quirk(existing, "0483:a014"), existing);
}

#[test]
fn reconnect_only_non_native_pen_interface() {
    let mode = WINDOWS_REQUESTS
        .iter()
        .find(|m| m.id == usb_profiles::F7_ID)
        .unwrap();
    let mut interface = [9, 4, 1, 0, 1, 3, 1, 2, 0, 9, 0x21, 0, 1, 0, 1, 0x22, 107, 0];
    assert!(!needs_reconnect(&interface, mode));
    interface[16] = 116;
    assert!(needs_reconnect(&interface, mode));
    interface[2] = 2;
    assert!(!needs_reconnect(&interface, mode));
    assert!(!needs_reconnect(&interface[..16], mode));
}
