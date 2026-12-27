# Intangbo S F7 USB mode

On the tested Arch Linux system, USB ID `0483:a014` selected its coordinate mode before LibreDraw opened hidraw. The same vendor initialization report (`02 b0 04` padded to eight bytes) worked in both modes.

| Mode | Interface 1 HID report descriptor length | Logical X × Y |
| --- | ---: | ---: |
| PC | 107 | 17306 × 10045 |
| Android | 116 | 24000 × 10800 |

The Linux USB core normally asks for a nine-byte configuration header. The [r quirk](https://github.com/torvalds/linux/blob/master/drivers/usb/core/quirks.c) requests [255 bytes like Windows](https://github.com/torvalds/linux/blob/master/drivers/usb/core/config.c). With that change the F7 presented its native PC descriptor. A normal USB reset alone did not reproduce this.

## Packaging and lifecycle

Build from the repository root with `make arch` and install with pacman. The package starts `libredraw-usb.service` on installation and boot. Its small Rust helper merges `0483:a014:r` into the runtime USB quirks list, preserving other entries. It may briefly disconnect and reconnect a matching F7 already enumerated in mobile mode. It never writes firmware. Stopping the service restores the previous parameter if its value has not subsequently changed.

The separate user service handles pen input. LibreDraw only opens the F7 when the pen descriptor confirms the native PC coordinate range. A kernel supporting the r quirk is required for automatic switching. Replug the device after the system service starts to retry enumeration.

## Native pen in KDE and other libinput desktops

After installing or upgrading, unplug and reconnect the F7. The desktop should
list one tablet, `Parblo Intangbo S (LibreDraw)`. The udev rule hides the
physical pen on USB interface 01 from libinput. LibreDraw still reads hidraw
on interface 02. The physical pen remains visible in kernel device listings.

The rule stays active even if the user service stops. To use the native pen
without LibreDraw, run the following commands and reconnect the tablet.

```sh
sudo mkdir -p /etc/libredraw
sudo touch /etc/libredraw/keep-native-pen
systemctl --user stop libredraw.service
```

To switch back, remove the marker with `sudo rm /etc/libredraw/keep-native-pen`,
start `systemctl --user start libredraw.service` and reconnect the tablet.
After uninstalling LibreDraw, reconnect the tablet to resume native input.

## Adding a tablet profile

1. Create `src/devices/model_example.rs` with a `pub const PROFILE: Profile`. See
   [the Intangbo S implementation](../src/devices/model_intangbo_s.rs) and the synthetic test profile
   in [profiles.rs](../src/profiles.rs). Cargo automatically registers
   `src/devices/model_*.rs` files in filename order at build time. Use lowercase
   ASCII letters, digits and underscores. Rebuild after adding or removing a
   model. No edits to `mod.rs` are required.
2. Give the profile a unique, permanent `key`. Use the USB vendor and product
   IDs, a distinctive substring of the whitespace-normalized HID name and
   the vendor hidraw interface number. When IDs overlap the longest matching
   product name wins. Set the logical X, Y and pressure maxima, X/Y units
   per millimetre, optional tilt limit in degrees, eraser capability and
   maximum read size from the device reports.
3. List the numbered controls and default bindings. Each dial needs both
   directions with the same number. Its center is optional. Use `artwork: None`
   for the automatic layout. A custom renderer only affects the device tab.
4. Implement `decode` using recorded packets. Reject unrelated or truncated
   reports before changing state. Use `State::pen` with a raw `Sample`,
   `State::leave` for proximity loss and `State::press` for control transitions.
   Pressure is `None` while hovering. Rotation events are released automatically.
   Use `init: &[]` and `check_mode: None` unless the device needs them.
5. Set `native_pen: None` unless a duplicate physical pen is confirmed. To
   hide a duplicate, specify its interface and a narrow input name glob.
   The keep-native-pen marker applies to all profiles. Only devices with
   a confirmed need for the Windows configuration request should be listed
   in `src/usb_profiles.rs`. The kernel quirk applies to the whole VID/PID.
   Port cycling also requires an exact product and mobile descriptor match.
6. Add packet tests beside the decoder. Run `cargo test --locked` and inspect
   `cargo run --locked -- --print-profile-rules`. All package formats use
   these generated rules. From the repository root, run `make arch` to refresh checksums and test the Arch package.

The daemon reads each connected tablet separately. With multiple tablets
connected, use the device menu in the window header after saving or cancelling
pending edits. Tablets of the same model share settings. Language and display
preferences are global. The original F7 settings stay at the top level of
`settings.json`, including the existing action order. Other models use
`devices[profile.key]`, with bindings identified by control kind and number.

## Verification

Run `systemctl status libredraw-usb.service` and `systemctl --user status libredraw.service`. The system unit should be active (exited). The package supplies the dependency directly under `multi-user.target.wants`, so verify it with `systemctl list-dependencies multi-user.target | grep libredraw` even if `is-enabled` reports disabled. Inspect `/sys/module/usbcore/parameters/quirks` for `0483:a014:r`. For the actual device, check the interface 1 descriptor length with `lsusb -vd 0483:a014`. A 107-byte report descriptor confirms PC mode independently of cursor motion. The quirk bit alone does not confirm the device chose PC mode.
