# Packs the files that build.sh already made.
Name: solene
Version: %{version}
Release: 1
Summary: Web browser with its own look and the Ladybird engine
License: MPL-2.0
URL: https://github.com/WavestormSoftware/Solene
ExclusiveArch: x86_64
# The libraries in /opt are for Solene alone.
AutoReqProv: no
Requires: libc.so.6(GLIBC_2.38)(64bit)
Requires: libstdc++.so.6(GLIBCXX_3.4.32)(64bit)
Requires: libvulkan.so.1()(64bit)
Requires: libpulse.so.0()(64bit)
Requires: libdrm.so.2()(64bit)
Requires: libpipewire-0.3.so.0()(64bit)
# Loaded while it runs: these draw the window on Wayland or X11.
Requires: libwayland-client.so.0()(64bit)
Requires: libxkbcommon.so.0()(64bit)
Requires: libxkbcommon-x11.so.0()(64bit)
Requires: libX11.so.6()(64bit)
Requires: libxcb.so.1()(64bit)
Recommends: mesa-vulkan-drivers
Recommends: xdg-utils
%global debug_package %{nil}
%global __os_install_post %{nil}
%global _build_id_links none

%description
Solene has tabs in a sidebar, a start page that follows the sun, a blocker for
ads and trackers, and runs extensions. It sends nothing about you to anyone.

%install
cp -a %{tree}/. %{buildroot}/

%files
%defattr(-,root,root,-)
/opt/solene
/usr/bin/solene
/usr/share/applications/solene.desktop
/usr/share/metainfo/solene.metainfo.xml
/usr/share/icons/hicolor/*/apps/solene.*
/usr/share/doc/solene
