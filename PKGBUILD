# Maintainer: canek565 <canek565@users.noreply.github.com>
pkgname=orbit-store-bin
pkgver=0.1.10
pkgrel=1
pkgdesc='Linux application catalog with Flatpak, AUR, AppImage and GitHub integration'
arch=('x86_64')
url='https://github.com/canek565/Orbit'
license=('GPL-3.0-only')
depends=('gtk4' 'glib2' 'glibc' 'libgcc' 'gdk-pixbuf2' 'curl' 'librsvg' 'libarchive' 'gzip')
optdepends=('flatpak: Browse the local Flathub catalog'
            'pacman-contrib: Preview system updates with checkupdates'
            '7zip: Read embedded AppImage icons'
            'sqlite: Read Lutris library'
            'clamav: Scan AUR recipe archives'
            'paru: Install AUR packages'
            'yay: Install AUR packages'
            'libjxl: Decode cached AppStream icons'
            'archlinux-appstream-data: Browse Arch applications')
provides=("orbit-store=$pkgver")
conflicts=('orbit-store')
options=('!strip' '!debug')
source=("$url/releases/download/v$pkgver/orbit-store-$pkgver-1-x86_64.pkg.tar.zst")
sha256sums=('b1086b935b810e9102a4f605ad3278552601b6257a96956d761c9d4edad1e16b')

package() {
  local id=io.github.canek565.Orbit
  install -Dm755 usr/bin/orbit-store "$pkgdir/usr/bin/orbit-store"
  install -Dm644 usr/share/icons/hicolor/scalable/apps/$id.svg "$pkgdir/usr/share/icons/hicolor/scalable/apps/$id.svg"
  install -Dm644 usr/share/applications/$id.desktop "$pkgdir/usr/share/applications/$id.desktop"
  install -d "$pkgdir/usr/share/plasma"
  cp -r usr/share/plasma/plasmoids "$pkgdir/usr/share/plasma/"
  sed -i 's/^Categories=.*/Categories=Utility;/' "$pkgdir/usr/share/applications/$id.desktop"
}
