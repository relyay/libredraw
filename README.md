<p align="center">
  <img src="packaging/libredraw.svg" width="96" alt="LibreDraw logo">
</p>

<h1 align="center">LibreDraw</h1>
<p align="center">A Linux driver and settings app for Parblo graphics tablets.</p>

Drag the pressure curve to adjust pen sensitivity, resize the active area, and map tablet keys, pen buttons and the dial to your favorite shortcuts.

[Download packages](https://github.com/relyay/libredraw/releases) · [Supported tablets](docs/SUPPORTED_TABLETS.md)

<p align="center">
  <img src="docs/screenshots/device.png" alt="LibreDraw main window showing tablet and pen shortcuts">
</p>

### Build packages

From the repository root, run these commands as a regular user on x86_64 Linux with GNU Make, Bash,
a Rust toolchain supporting edition 2024, a C linker and binutils.

```sh
make arch    # Arch Linux (.pkg.tar.zst), requires GNU tar, makepkg and fakeroot
make debian  # Debian (.deb), requires dpkg-deb
make fedora  # Fedora (.rpm), requires rpmbuild
make all     # Build all three without installing them
```

Use `make arch` or `make all` for Arch builds. The Makefile creates a source
archive from the root Cargo files and Rust modules under `target/packaging/`,
refreshes the SHA-256 checksums in `packaging/PKGBUILD` and runs `makepkg`.
Running `makepkg` directly requires an existing source archive.

Packages go into `dist/` at the repository root. On Arch, install
`base-devel`, `cargo`, `dpkg` and `rpm-tools` for `make all`, along with
the runtime dependencies listed in `packaging/PKGBUILD`.

The builds link against the host's glibc. For older distributions, run the
individual target on the oldest release you intend to support.

### Arch Linux

From the repository root, run `make arch`. Install the newly built
package with `sudo pacman -U` followed by its path in `dist/`. Then start the driver
and open settings.

```sh
systemctl --user enable --now libredraw.service
libredraw
```

[USB mode notes](docs/USB.md)

### Tagged releases

Pushing a tag starts the [release workflow](.github/workflows/release.yml).
After all three builds succeed, GitHub Actions attaches the packages and
`SHA256SUMS` to the release for that tag. Package versions come from
`packaging/PKGBUILD`. Update them before tagging a new version.

### License

LibreDraw is licensed under the [MIT License](LICENSE).
