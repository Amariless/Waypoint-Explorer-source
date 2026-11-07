# Empaquetado

`PKGBUILD` es un paquete "-bin" para Arch/CachyOS (AUR): descarga el ejecutable de las releases
publicas y lo instala en `/usr/bin` con su `.desktop` y sus iconos. **Esta sin probar con `makepkg`.**

Para probarlo en local:

```bash
cd packaging
sed -i "s/BUILD_NUMBER/$(../target/release/waypoint-explorer --build-number)/" PKGBUILD
makepkg -si
```

Pendiente antes de subirlo al AUR:
- Probar `makepkg` de verdad y revisar con `namcap`.
- Decidir la licencia (hoy dice `custom`, sin archivo de licencia).
- Con la app instalada en `/usr/bin`, "Actualizar desde build" y el actualizador interno no pueden
  reemplazar el ejecutable (no hay permiso): habria que apagarlos cuando el binario no sea escribible.
- AppImage: no esta hecho.
