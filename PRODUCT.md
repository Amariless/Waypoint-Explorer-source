# Product

<!-- impeccable:product-schema 1 -->

## Platform

desktop

<!-- Aplicación de escritorio nativa (GTK4 + relm4, Rust). No es web ni móvil: no hay HTML/CSS de navegador; el CSS es el de GTK. Impeccable no tiene una plataforma "desktop"; esto es una aproximación. -->

## Users

Usuarios de escritorio Linux en general (no solo KDE), que conocen lo básico del sistema pero no necesariamente son técnicos. Lo usan todo el día para mover, ordenar, buscar y limpiar archivos: descargas, proyectos, medios, carpetas con miles de elementos. Entorno confirmado del autor: KDE Plasma sobre Wayland (CachyOS).

## Product Purpose

Explorador de archivos de escritorio para Linux, rápido y con memoria: reemplaza a Dolphin/Nautilus como explorador predeterminado (Meta+E, `inode/directory`). Éxito: el usuario organiza sus archivos sin miedo a equivocarse, porque casi todo se puede deshacer y nada se pierde en silencio.

## Positioning

Tres cosas que un explorador convencional no hace junto:
- Agrupa archivos relacionados (un `.blend` con sus copias, las texturas de un mismo material) y los muestra como uno solo.
- Permite anotar y marcar sin tocar el contenido: notas por archivo, etiquetas de color, colores de carpeta, ocultar.
- Se mantiene fluido con carpetas enormes (100.000 archivos) y su búsqueda por nombre perdona errores de escritura sin traer resultados sin relación.

## Operating Context

- Se abre con Meta+E y por D-Bus (`org.freedesktop.FileManager1`) desde otras apps; una sola instancia con varias ventanas.
- Trabajo con varias carpetas a la vez: pestañas, pantalla dividida, arrastrar y soltar entre paneles y desde/hacia otras apps.
- Datos propios en `~/.local/share/waypoint-explorer` (JSON por ruta absoluta); no modifica los archivos del usuario para guardar notas/etiquetas (salvo xattr de etiquetas).
- Distribución: releases en `Amariless/waypoint-explorer-releases` y actualizador interno; paquete AUR "-bin" sin probar.

## Capabilities and Constraints

- Mínimos reales: GTK 4.12 y glibc 2.39. Sin dependencia de WebKit.
- Casi toda operación sobre archivos entra en Ctrl+Z/rehacer (mover, renombrar, pegar, comprimir, extraer, borrar a la papelera). Excepciones documentadas: pegar con «Reemplazar» no se puede rehacer; operaciones dentro de comprimidos no se deshacen.
- La papelera usa la especificación XDG; un elemento se identifica por su ficha, nunca por nombre y carpeta.
- Limitación aceptada: si se mueve algo desde fuera de la app, se pierde el vínculo con sus notas/etiquetas.
- Idiomas: español base (neutro, tú), con inglés, portugués, francés y alemán.
- Sin ayudas que expliquen lo obvio: nada de avisos que repiten lo que ya se ve ni recordatorios de atajos básicos. Una tarjeta flotante solo si es la única respuesta a algo pedido, un error o una actualización.
- Mandar a la papelera no pregunta; cambiar la extensión de un archivo sí, con casilla para no repetirlo en la sesión.

## Brand Commitments

Nombre: Waypoint Explorer (antes «Explorador»). Licencia MIT con condición de dar crédito en forks (`CREDITOS.md`). Ícono propio en `icons/`. El README público va en inglés, sin menciones a IA, sin guiones largos ni emojis. Los textos de la interfaz van en español neutro (tú), sin voseo.

## Evidence on Hand

- Capturas del banco de pruebas aislado (`docs/banco-de-pruebas/`, 41 escenarios con clics y arrastres reales).
- Informes de auditorías de diseño anteriores: `auditoria-ui-ux-rediseno.md`, `.impeccable/critique/`.
- Mediciones de rendimiento con 100.000 archivos (listado ~0,24 s). No inventar otras cifras.
- No hay usuarios externos medidos ni testimonios.

## Product Principles

1. Nada se pierde en silencio: lo reversible se deshace, lo irreversible pregunta una vez y corto.
2. Se respeta al usuario: sin avisos obvios, sin tutoriales dentro de la app, sin tono de advertencia innecesario.
3. Lo que se ve es lo que hay: el listado, los íconos y los estados reflejan el disco real, también en carpetas gigantes.
4. Funciona con el teclado y con el mouse por igual; los atajos son personalizables.
5. Se adapta al sistema: tema claro/oscuro, tamaño de letra y preferencias del usuario antes que decisiones propias.

## Accessibility & Inclusion

- Manejo completo con teclado (requisito).
- Tema claro y oscuro bien resueltos, independientes del tema de KDE/GTK del usuario.
- Opciones de accesibilidad opcionales (por ejemplo, más contraste, menos movimiento) y respeto por lo que ya esté activo a nivel de sistema (animaciones, contraste alto, tamaño de letra).
- Varios idiomas con texto externalizado.
- Nombres accesibles para botones de solo ícono (`a11y.rs`).
