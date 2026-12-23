# AppImage de Waypoint Explorer con GTK4 incluido.
# Base vieja a proposito (Ubuntu 22.04, glibc 2.35): lo que se compila ahi corre en cualquier sistema
# con glibc 2.35 o mas nuevo. GTK 4.12 (el minimo que pide la app) no existe en esa base, asi que
# se compila aqui junto con la GLib que necesita.
FROM ubuntu:22.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential ca-certificates curl git xz-utils file patchelf pkg-config gettext \
    python3 python3-pip ninja-build cmake \
    libffi-dev libpcre2-dev libmount-dev libselinux1-dev zlib1g-dev \
    libpango1.0-dev libcairo2-dev libgdk-pixbuf-2.0-dev libgraphene-1.0-dev libepoxy-dev \
    libwayland-dev wayland-protocols libxkbcommon-dev libfribidi-dev libharfbuzz-dev \
    libx11-dev libxi-dev libxrandr-dev libxcursor-dev libxdamage-dev libxfixes-dev libxext-dev \
    libxinerama-dev libxcomposite-dev libjpeg-dev libpng-dev libtiff-dev libfontconfig1-dev \
    libxml2-dev libssl-dev libexpat1-dev librsvg2-common shared-mime-info \
 && rm -rf /var/lib/apt/lists/*
RUN pip3 install --no-cache-dir 'meson==1.3.2' packaging

ARG GLIB_VERSION=2.78.6
ARG GTK_VERSION=4.12.5
ENV PREFIX=/opt/gtk
ENV PKG_CONFIG_PATH=/opt/gtk/lib/x86_64-linux-gnu/pkgconfig:/opt/gtk/lib/pkgconfig:/opt/gtk/share/pkgconfig
ENV LD_LIBRARY_PATH=/opt/gtk/lib/x86_64-linux-gnu
ENV PATH=/opt/gtk/bin:/root/.cargo/bin:$PATH

RUN cd /tmp && curl -fsSL https://download.gnome.org/sources/glib/${GLIB_VERSION%.*}/glib-${GLIB_VERSION}.tar.xz | tar xJ \
 && meson setup glib-build glib-${GLIB_VERSION} --prefix=$PREFIX --buildtype=release -Dtests=false -Dglib_debug=disabled \
 && ninja -C glib-build install && rm -rf glib-build glib-${GLIB_VERSION}

# Modulo de GSettings que lee la configuracion del escritorio (tema, iconos, letra, botones de ventana).
# Sin el, una GLib propia no ve dconf y GTK vuelve a Adwaita, tipografia y botones por defecto.
RUN apt-get update && apt-get install -y --no-install-recommends libdbus-1-dev && rm -rf /var/lib/apt/lists/*
RUN cd /tmp && curl -fsSL https://download.gnome.org/sources/dconf/0.40/dconf-0.40.0.tar.xz | tar xJ \
 && meson setup dconf-build dconf-0.40.0 --prefix=$PREFIX --buildtype=release -Dbash_completion=false -Dman=false -Dgtk_doc=false -Dvapi=false \
 && ninja -C dconf-build install && rm -rf dconf-build dconf-0.40.0

# GTK 4.12 pide wayland >= 1.21 y wayland-protocols >= 1.31 (la base trae 1.20 y 1.25). Solo para compilar:
# en el AppImage NO va libwayland-client, se usa la del sistema que lo ejecute.
RUN cd /tmp && curl -fsSL https://gitlab.freedesktop.org/wayland/wayland/-/releases/1.22.0/downloads/wayland-1.22.0.tar.xz | tar xJ \
 && meson setup wl-build wayland-1.22.0 --prefix=$PREFIX --buildtype=release -Ddocumentation=false -Dtests=false -Ddtd_validation=false \
 && ninja -C wl-build install && rm -rf wl-build wayland-1.22.0
RUN cd /tmp && curl -fsSL https://gitlab.freedesktop.org/wayland/wayland-protocols/-/releases/1.32/downloads/wayland-protocols-1.32.tar.xz | tar xJ \
 && meson setup wp-build wayland-protocols-1.32 --prefix=$PREFIX -Dtests=false \
 && ninja -C wp-build install && rm -rf wp-build wayland-protocols-1.32

RUN cd /tmp && curl -fsSL https://download.gnome.org/sources/gtk/${GTK_VERSION%.*}/gtk-${GTK_VERSION}.tar.xz | tar xJ \
 && meson setup gtk-build gtk-${GTK_VERSION} --prefix=$PREFIX --buildtype=release \
      -Dintrospection=disabled -Dbuild-demos=false -Dbuild-examples=false -Dbuild-tests=false -Dbuild-testsuite=false \
      -Dmedia-gstreamer=disabled -Dprint-cups=disabled -Dvulkan=disabled -Dcloudproviders=disabled -Dtracker=disabled \
      -Dsysprof=disabled -Dx11-backend=true -Dwayland-backend=true \
 && ninja -C gtk-build install && rm -rf gtk-build gtk-${GTK_VERSION}

# libxml2 SIN ICU (lo usa librsvg para los iconos SVG): el de Ubuntu arrastra 30 MB de datos de ICU
# (libicudata) que el AppImage no necesita. Va aparte en /opt/xml2 y solo se copia al paquete.
RUN cd /tmp && curl -fsSL https://download.gnome.org/sources/libxml2/2.9/libxml2-2.9.14.tar.xz | tar xJ \
 && cd libxml2-2.9.14 && ./configure --prefix=/opt/xml2 --without-python --without-icu --without-lzma --disable-static >/dev/null \
 && make -j4 >/dev/null && make install >/dev/null && cd /tmp && rm -rf libxml2-2.9.14

RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
WORKDIR /work
