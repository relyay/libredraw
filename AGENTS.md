# Repository Guidelines

## Project Structure

LibreDraw is a Rust 2024 Linux graphics tablet driver. The GUI and daemon share one binary. Rust sources live in `src/`.

- `src/main.rs` contains the eframe settings window, configuration loading, and Unix socket communication.
- `src/driver.rs` handles USB discovery, action bindings, and virtual input through evdev and uinput.
- `src/profiles.rs` defines device identifiers, initialization reports, coordinate transforms, and packet decoding.
- `src/artwork.rs` draws the interactive tablet and pen and handles working-area gestures.
- `src/language.rs` handles localization.
- `src/usb_mode.rs` is the standalone USB helper built by the Arch package.

Keep new modules in `src/`. Arch packaging uses `packaging/src/` and `packaging/pkg/` as disposable build directories. The desktop entry, SVG icon, systemd user unit, and udev rules live alongside `packaging/PKGBUILD`. USB notes and screenshots live in `docs/`.

## Build and Development

Run commands from the repository root.

- `cargo build --locked` builds the debug binary using `Cargo.lock`.
- `cargo run --locked -- --daemon` starts the foreground driver. Stop any running LibreDraw service first.
- `cargo run --locked` opens the settings window in a second terminal.
- `cargo fmt --check` checks formatting. Run `cargo fmt` to apply fixes.
- `cargo test --locked` runs the Rust test suite without a tablet.

Run the daemon as a regular user with access to the matching hidraw interface and `/dev/uinput`. Preserve compatibility with existing `~/.config/libredraw/settings.json` files.

## Coding and Testing

Use four-space indentation, `snake_case` for functions and variables, `UpperCamelCase` for types, and `SCREAMING_SNAKE_CASE` for constants.

Place `#[test]` functions beside the code they exercise. Use descriptive names such as `resize_and_move`. Cover protocol changes with recorded USB packets and interaction changes with simulated egui pointer events.

## Arch Packaging

Keep version `0.1.0` until MVP. Run packaging commands from `packaging/`. Use `PKGBUILD` for installation. Add new build inputs to `source`, refresh `sha256sums` with `updpkgsums` from `pacman-contrib`, then run `makepkg -f` to build and test without installing.

## Commits and Pull Requests

This checkout has no Git history to establish a commit convention. Use short imperative subjects such as `Clamp tablet area during resize`. Describe the change, link relevant issues, and report test results. Include screenshots for UI changes and identify any hardware tested.
