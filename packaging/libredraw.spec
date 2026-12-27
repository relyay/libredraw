%global debug_package %{nil}

Name: libredraw
Version: %{pkgver}
Release: %{pkgrel}
Summary: USB tablet driver and interactive settings
License: MIT
ExclusiveArch: x86_64
Requires: systemd, systemd-udev, libglvnd-glx, libglvnd-egl, libxkbcommon, libxkbcommon-x11, libwayland-client, libwayland-cursor, libwayland-egl, libX11, libXcursor, libXi, libXrandr

%description
Linux driver and graphical configuration tool for Parblo graphics tablets.

%install
mkdir -p "%{buildroot}"
cp -a "%{payload}/usr" "%{buildroot}/"

%post
%include %{hooks}
if [ "$1" -eq 1 ]; then post_install; else post_upgrade; fi

%preun
%include %{hooks}
if [ "$1" -eq 0 ]; then pre_remove; fi

%files
%license /usr/share/licenses/libredraw/LICENSE
/usr/bin/libredraw
/usr/lib/libredraw
/usr/lib/systemd/system/libredraw-usb.service
/usr/lib/systemd/system/multi-user.target.wants/libredraw-usb.service
/usr/lib/systemd/user/libredraw.service
/usr/lib/systemd/user/default.target.wants/libredraw.service
/usr/lib/udev/rules.d/70-libredraw.rules
/usr/share/applications/libredraw.desktop
/usr/share/icons/hicolor/scalable/apps/libredraw.svg
