# Maintainer: canek565 <canek565@users.noreply.github.com>
pkgname=orbit-store-bin
pkgver=1.3.4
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
sha256sums=('b742d7920cb556196e8f08cb79a61e52d6c82c9d00655c60120bc2db1fba2f94')

package() {
  local id=io.github.canek565.Orbit
  install -Dm755 usr/bin/orbit-store "$pkgdir/usr/bin/orbit-store"
  install -Dm644 usr/share/icons/hicolor/scalable/apps/$id.svg "$pkgdir/usr/share/icons/hicolor/scalable/apps/$id.svg"
  install -Dm644 usr/share/applications/$id.desktop "$pkgdir/usr/share/applications/$id.desktop"
  install -d "$pkgdir/usr/share/plasma"
  cp -r usr/share/plasma/plasmoids "$pkgdir/usr/share/plasma/"
  sed -i 's/^Categories=.*/Categories=Utility;/' "$pkgdir/usr/share/applications/$id.desktop"
}
