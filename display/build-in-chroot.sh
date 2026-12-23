set -e
cd /src
meson setup build --prefix=/usr --buildtype=release -Dxwayland=disabled -Dman-pages=disabled -Dnls=disabled
ninja -C build
DESTDIR=/out ninja -C build install
echo "== links"; ldd /out/usr/bin/labwc | grep -iE 'x11|xcb|not found|avahi|curl' || echo "no X11/xcb"
/out/usr/bin/labwc --version
