#!/usr/bin/env bash
# Adapted from JacaPlan's Debian packaging. See NOTICE.
set -euo pipefail
version=${1:?Pass a stable release version}
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
test "$(dpkg --print-architecture)" = amd64
binary="dist/cydervis-$version-linux-x86_64"
desktop=com.cyborgdynamics.CyderVis.desktop
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root="$work/package"

desktop-file-validate "packaging/$desktop"
install -Dm755 "$binary" "$root/usr/bin/cydervis"
install -Dm644 assets/icon.png "$root/usr/share/pixmaps/cydervis.png"
install -Dm644 "packaging/$desktop" "$root/usr/share/applications/$desktop"
install -Dm644 packaging/cydervis.xml "$root/usr/share/mime/packages/cydervis.xml"
mkdir -p "$root/usr/share/doc/cydervis" "$work/debian" "$root/DEBIAN"
cat LICENSE-MIT LICENSE-APACHE NOTICE > "$root/usr/share/doc/cydervis/copyright"
install -m644 ATTRIBUTION.md CHANGELOG.md "$root/usr/share/doc/cydervis/"

# Resolve linked libraries on the Ubuntu baseline and include dynamically loaded libraries.
printf 'Source: cydervis\n\nPackage: cydervis\nArchitecture: amd64\n' > "$work/debian/control"
deps=$(cd "$work" && dpkg-shlibdeps -O package/usr/bin/cydervis | sed -n 's/^shlibs:Depends=//p')
test -n "$deps"
cat > "$root/DEBIAN/control" <<CONTROL
Package: cydervis
Version: $version
Architecture: amd64
Maintainer: Cyborg Dynamics Engineering <cyborg-dynamics-engineering@users.noreply.github.com>
Section: electronics
Priority: optional
Homepage: https://github.com/cyborg-dynamics-engineering/cyder-vis
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: $deps, libegl1, libgl1, libwayland-client0, libwayland-cursor0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxrandr2, libxinerama1, libxkbcommon-x11-0, shared-mime-info, hicolor-icon-theme
Recommends: xdg-desktop-portal, desktop-file-utils, can-utils, iproute2
Description: CAN bus visualizer, recorder and DBC editor
 Inspect live and recorded CAN traffic, build dashboards, decode signals
 and record data with SocketCAN. Includes an offline sample dashboard.
CONTROL
dpkg-deb --build --root-owner-group "$root" "$binary.deb"
test "$(dpkg-deb -f "$binary.deb" Version)" = "$version"
test "$(dpkg-deb -f "$binary.deb" Architecture)" = amd64
dpkg-deb --extract "$binary.deb" "$work/check"
share="$work/check/usr/share"
diff -r "$root/usr" "$work/check/usr"
test "$("$work/check/usr/bin/cydervis" --version)" = "CyderVis $version"
XDG_DATA_HOME="$share" update-mime-database "$share/mime"
update-desktop-database "$share/applications"
grep -Fx 'application/x-cydervis-project:*.cydervis' "$share/mime/globs"
grep -Fx 'application/x-cydervis-workspace:*.cyderworkspace' "$share/mime/globs"
for type in project workspace; do
  grep -Fx "application/x-cydervis-$type=$desktop;" "$share/applications/mimeinfo.cache"
done
