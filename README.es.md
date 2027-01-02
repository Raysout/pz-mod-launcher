# PZ Mod Manager (fork para Windows / Build 42 / Co-op)

[Русский](README.md) | [English](README.en.md) | **Español**

Gestor de mods para **Project Zomboid (Build 42)** hecho con Rust + Slint 1.19.1, adaptado para partidas cooperativas alojadas desde el juego, **Project Viewpoint** y **ZombieBuddy**.

Este es un fork personal de [Ledezma28-1/pz-mod-launcher](https://github.com/Ledezma28-1/pz-mod-launcher) (MIT) con tema oscuro **Knox Bunker**, traducción completa al ruso (`ru` / `en` / `es`), copias de mundos host multijugador, Workshop por categorías, comprobación antes de jugar con amigos y Biblioteca renovada. Las actualizaciones automáticas desde GitHub están desactivadas de forma permanente.

![Inicio: perfil activo, estado, copia del mundo y selección de Workshop](screenshots/home.png)

## Novedades de este fork

- **Tema Knox Bunker e interfaz en ruso, inglés y español** (el tema oscuro Zomboid viene activo por defecto; se conservan todas las paletas originales).
- **Inicio y Perfil reorganizados**: tarjeta principal del perfil activo en Inicio y 5 pestañas en el perfil (**Mods**, **Mapas**, **Servidor**, **Comprobación**, **Rendimiento**) más botón `⚙` para los ajustes del perfil.
- **Copias de mundos host multijugador y «Qué cambió»**: respalda mundos locales (`Saves/Multiplayer/<nombre>`, `<nombre>_player`, `db/<nombre>.db`, `Server/<nombre>*`) omitiendo cachés de servidores ajenos; restaurar siempre crea un mundo nuevo. Registra instantáneas tras sesiones normales para mostrar qué cambió antes del siguiente inicio.
- **Workshop mejorado**: panel lateral de categorías por temas (indicando el comportamiento `Y` de Steam), filtros `Build` / `Multiplayer` / `ZombieBuddy`, favoritos locales (`★`) y colecciones propias, insignias de estado y ocultado de elementos bloqueados.
- **Viewpoint + Multiplayer y Jugar con amigos**: catálogo editable en JSON (`viewpoint-catalog.json`), paquetes preconfigurados, comprobación previa («Con amigos»), comparación con el `.pzprofile` de un amigo y guía lista para copiar.
- **Biblioteca renovada**: vista de tarjetas o tabla, panel lateral de detalles, progreso agregado de la cola de descargas y modo «Qué borrar» para mods sin uso (los locales van a la Papelera de Windows).

## Descarga y compilación

Descarga el instalador desde [Releases](https://github.com/Raysout/pz-mod-launcher/releases/latest) o compílalo localmente con Rust estable, Visual Studio C++ Build Tools, JDK 25 y Node.js:

```powershell
sh meter/build.sh
cargo test
cd native && cargo build --release
cd .. && npm ci && sh native/tools/pack.sh
```

> **Antes de abrirlo por primera vez:** haz copia de `%USERPROFILE%\PZModManager` y `%APPDATA%\PZModManager`, ya que este fork comparte carpetas con la versión original.

## Créditos y licencia

- Proyecto original: [Ledezma28-1/pz-mod-launcher](https://github.com/Ledezma28-1/pz-mod-launcher).
- ZombieBuddy: [zed-0xff/ZombieBuddy](https://github.com/zed-0xff/ZombieBuddy).
- Licencia **MIT**, ver [LICENSE](LICENSE) (salvo `native/vendor` y `native/ui/icons`).
