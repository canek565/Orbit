pkgname=orbit-store-bin
pkgver=0.1.0
pkgrel=1
pkgdesc="Linux application catalog built with Rust and GTK 4"
arch=('x86_64')
url="https://github.com/canek565/Orbit"
depends=('gtk4' 'curl' 'librsvg')
provides=("orbit-store=$pkgver")
conflicts=('orbit-store')
source=("$url/releases/download/v$pkgver/orbit-store-$pkgver-1-x86_64.pkg.tar.zst")
sha256sums=('be4242ece5160bc92f5dc311f224efbaef318dcfaa11c2511c4ac8d0fe779b07')
package() {
  cp -a "$srcdir/usr" "$pkgdir/"
}
