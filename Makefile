SHELL := /bin/bash
.SHELLFLAGS := -eo pipefail -c
.ONESHELL:
dist := $(abspath dist)
work := $(abspath target/packaging)
release := $(abspath target/release)

.PHONY: all arch debian fedora stage
all: arch debian fedora

$(dist):
	mkdir -p "$@"

arch: | $(dist)
	mkdir -p "$(work)"
	export LC_ALL=C
	tar --format=gnu --mtime=@0 --owner=0 --group=0 --mode=0644 \
		-cf "$(work)/libredraw-sources.tar" Cargo.toml Cargo.lock LICENSE locales/*.json src/*.rs src/devices/*.rs
	cd packaging
	export BUILDDIR="$(work)/arch"
	export CARGO_TARGET_DIR="$(work)/arch-target"
	bash update-checksums.sh
	PKGDEST="$(dist)" makepkg -Cf

# Use the same install layout as makepkg, including the systemd wants links.
stage: | $(dist)
	cd packaging
	@test "$$(uname -m)" = x86_64 || { echo "Only x86_64 is supported" >&2; exit 1; }
	cargo build --manifest-path ../Cargo.toml --target-dir ../target --release --locked
	mkdir -p "$(work)"
	rustc --edition 2024 -O ../src/usb_mode.rs -o "$(work)/usb-mode"
	rm -rf "$(work)/root"
	startdir="$$PWD"
	source PKGBUILD; pkgdir="$(work)/root"; \
		install_libredraw "$(release)/libredraw" "$(work)/usb-mode" ../LICENSE
	strip "$(work)/root/usr/bin/libredraw" "$(work)/root/usr/lib/libredraw/usb-mode"

debian: stage
	cd packaging
	rm -rf "$(work)/deb"
	cp -a "$(work)/root" "$(work)/deb"
	mkdir -p "$(work)/deb/usr/share/doc/libredraw"
	mv "$(work)/deb/usr/share/licenses/libredraw/LICENSE" "$(work)/deb/usr/share/doc/libredraw/copyright"
	rmdir "$(work)/deb/usr/share/licenses/libredraw" "$(work)/deb/usr/share/licenses"
	mkdir "$(work)/deb/DEBIAN"
	{ echo '#!/bin/sh'; cat libredraw.install; \
	  echo 'if [ "$$1" = configure ]; then if [ -n "$$2" ]; then post_upgrade; else post_install; fi; fi'; \
	} > "$(work)/deb/DEBIAN/postinst"
	{ echo '#!/bin/sh'; cat libredraw.install; \
	  echo 'if [ "$$1" = remove ]; then pre_remove; fi'; \
	} > "$(work)/deb/DEBIAN/prerm"
	chmod 755 "$(work)/deb/DEBIAN/"{postinst,prerm}
	startdir="$$PWD"
	source PKGBUILD; \
	glibc=$$(readelf --version-info "$(work)/deb/usr/bin/libredraw" "$(work)/deb/usr/lib/libredraw/usb-mode" \
		| grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -1); \
	sed -e "s/@VERSION@/$$pkgver-$$pkgrel/" -e "s/@GLIBC@/$${glibc#GLIBC_}/" \
		debian.control > "$(work)/deb/DEBIAN/control"
	dpkg-deb --root-owner-group --build "$(work)/deb" "$(dist)/"

fedora: stage
	cd packaging
	startdir="$$PWD"
	source PKGBUILD; \
	rpmbuild -bb --define "_dbpath $(work)/rpmdb" \
		--define "_topdir $(work)/rpm" --define "_rpmdir $(dist)" \
		--define '_rpmfilename %{NAME}-%{VERSION}-%{RELEASE}.%{ARCH}.rpm' \
		--define "payload $(work)/root" --define "hooks $(CURDIR)/packaging/libredraw.install" \
		--define "pkgver $$pkgver" --define "pkgrel $$pkgrel" libredraw.spec
