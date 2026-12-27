#!/bin/sh
# Makes the Debian and Ubuntu package from a finished build:
#
#   cargo build --release -p tenfoot-ui -p launcherd
#   sh installer/linux/build-deb.sh [folder with the three programs] [folder for the package]
#
# It installs nothing and is not signed; signing and publishing are the maintainer's.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
built=${1:-$root/target/release}
out=${2:-$root/dist}
command -v dpkg-deb >/dev/null || {
    echo "MISSING: dpkg-deb  How to fix: run this on Debian or Ubuntu" >&2
    exit 1
}

version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/launcher/slint/Cargo.toml" | head -n 1)
arch=$(dpkg --print-architecture)
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
chmod 755 "$stage"
app=$stage/usr/lib/tenfoot

for program in tenfoot launcherd launcherctl install-update; do
    [ -f "$built/$program" ] || {
        echo "MISSING: $built/$program  How to fix: cargo build --release -p tenfoot-ui -p launcherd" >&2
        exit 1
    }
    install -Ds -m 755 "$built/$program" "$app/$program"
done
install -m 755 "$root/installer/linux/tenfoot-session" "$app/tenfoot-session"
install -m 644 "$root/installer/linux/openbox.xml" "$app/openbox.xml"

# A build left over from another version would never count as updated.
said=$("$built/launcherd" --version)
case " $said " in *" $version "*) ;; *)
    echo "MISSING: launcherd $version (this one says: $said)  How to fix: build again, then make the package" >&2
    exit 1
    ;;
esac

# The same files as on Windows, next to the programs.
mkdir -p "$app/resources" "$app/themes/default/wallpapers" "$app/licenses"
cp -r "$root/resources/icons" "$root/resources/logos" "$root/resources/catalog.json" "$app/resources/"
cp "$root"/themes/default/wallpapers/*.jpg "$app/themes/default/wallpapers/"
cp "$root/themes/default/LICENSES.md" "$app/themes/default/"
cp "$root"/launcher/slint/ui/fonts/OFL-*.txt "$root/resources/licenses/THIRD-PARTY-NOTICES.html" "$app/licenses/"

install -Dm 644 "$root/installer/linux/tenfoot.desktop" "$stage/usr/share/applications/tenfoot.desktop"
install -Dm 644 "$root/installer/linux/tenfoot-session.desktop" "$stage/usr/share/xsessions/tenfoot.desktop"
install -Dm 644 "$root/installer/linux/tenfoot-update.policy" \
    "$stage/usr/share/polkit-1/actions/io.github.tenfoot-tv.install-update.policy"
install -Dm 644 "$root/assets/logo/tenfoot-256.png" "$stage/usr/share/icons/hicolor/256x256/apps/tenfoot.png"
install -Dm 644 "$root/LICENSE" "$stage/usr/share/doc/tenfoot/copyright"
mkdir -p "$stage/usr/bin" "$stage/var/lib/tenfoot/versions"
ln -s ../lib/tenfoot/launcherctl "$stage/usr/bin/launcherctl"
chmod -R u=rwX,go=rX "$stage"

# The oldest C library the programs run with: it decides which systems can use this package.
glibc=$(grep -aohE 'GLIBC_2\.[0-9]+' "$app/tenfoot" "$app/launcherd" "$app/launcherctl" "$app/install-update" | sort -Vu | tail -n 1 | cut -d_ -f2)
mkdir -p "$stage/DEBIAN"
cat >"$stage/DEBIAN/control" <<EOF
Package: tenfoot
Version: $version
Architecture: $arch
Maintainer: Tenfoot <https://github.com/tenfoot-tv/tenfoot>
Installed-Size: $(du -sk "$stage/usr" | cut -f1)
Depends: libc6 (>= $glibc), libgcc-s1, libfontconfig1, libx11-6, libx11-xcb1, libxcb1, libxcursor1, libxi6, libxkbcommon-x11-0, libxrandr2, ca-certificates, pkexec
Recommends: openbox, mpv, network-manager, pulseaudio-utils, x11-xserver-utils, xdg-utils
Section: video
Priority: optional
Homepage: https://github.com/tenfoot-tv/tenfoot
Description: Launcher for a computer under a TV
 Big tiles for your apps, films, music and websites, made for a remote.
 Start it like any app, or choose the Tenfoot session on the sign-in screen.
EOF
cat >"$stage/DEBIAN/postrm" <<'EOF'
#!/bin/sh
# The packages kept for going back a version are not dpkg's, so it leaves them behind.
set -e
case "$1" in remove | purge) rm -rf /var/lib/tenfoot ;; esac
EOF
chmod 755 "$stage/DEBIAN/postrm"
mkdir -p "$out"
dpkg-deb --root-owner-group --build "$stage" "$out/tenfoot_${version}_$arch.deb"
echo "Runs with C library $glibc or newer (Debian 13 has 2.41, Debian 12 has 2.36, Ubuntu 24.04 has 2.39)."
