#!/usr/bin/env bash
set -euo pipefail

# Keep PKGBUILD readable by concurrent package targets until generation succeeds.
tmp=$(mktemp .PKGBUILD.XXXXXX)
trap 'rm -f "$tmp"' EXIT
if command -v updpkgsums >/dev/null; then
    cp PKGBUILD "$tmp"
    updpkgsums "$tmp"
else
    # Minimal Arch installations may only have makepkg.
    sums=$(makepkg -g)
    [[ $sums == sha256sums=* ]]
    awk -v sums="$sums" '
        /^sha256sums=\(/ { print sums; replacing = 1; found++ }
        replacing { if (/\)$/) replacing = 0; next }
        { print }
        END { if (found != 1 || replacing) exit 1 }
    ' PKGBUILD > "$tmp"
fi
if ! cmp -s PKGBUILD "$tmp"; then
    chmod --reference=PKGBUILD "$tmp"
    mv "$tmp" PKGBUILD
fi
