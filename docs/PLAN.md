# JG Reboots — Plan

*Formateas Windows, abres JG Reboots y en unos minutos tienes el PC listo.*

## Hoja de ruta

**Versión 1 — prioridad máxima**
- [x] Catálogo de aplicaciones (47 apps en 7 categorías, IDs de winget comprobados).
- [x] Selección múltiple e instalación en lote.
- [x] Perfiles guardados (y exportar/importar `.jgr`).
- [x] Barra de progreso y registro de errores.
- [x] Interfaz premium (la de la familia Astra: claro/oscuro, Mica, color de acento).
- [ ] Bienvenida de primer arranque (idioma, aspecto, comprobar winget).
- [ ] Actualizaciones firmadas (repo público `JG-Reboots-Updates`) y primera versión publicada.
- [ ] Probar en un Windows recién instalado (10 y 11).

**Versión 2**
- Tweaks de Windows.
- Scripts personalizados.
- Copias de seguridad de configuración.
- Drivers e inventario del equipo.
- Continuación de tareas después de reiniciar.

**Versión 3**
- Historial por ordenador.
- Informes antes/después.
- Caché local de paquetes.
- Editor de recetas.
- Modo portable y herramientas avanzadas de diagnóstico.

## Arquitectura

```
crates/jgrcore   el motor, sin ventana: catálogo, perfiles, winget, descargas firmadas, cola, registro
crates/jgrapp    la app Tauri 2: comandos, eventos, ajustes, Mica
ui/              Svelte 5 + TypeScript (shell y estilo de Astra Zip); npm run dev = navegador con datos de ejemplo
catalog/         catalog.json, el catálogo v1
docs/API.md      el contrato UI ↔ motor
```

## Decisiones

- **winget por línea de comandos**, no por su API COM: viene en Windows 10 (1809+) y 11, no necesita identidad de paquete y su salida se lee sin depender del idioma (código de salida de `AppInstallerErrors.h`, cifras de progreso y el JSON de `winget export`).
- **La app nunca se ejecuta como administrador.** Cada instalador pide permiso si lo necesita. Así funcionan también los que lo prohíben (Spotify) y los que solo se instalan para el usuario (Discord, Windows Terminal).
- **Una app cada vez.** Los instaladores MSI no admiten dos a la vez. Un fallo no para el resto; los interactivos (Battle.net) van al final.
- **Astra y Astra Zip** no están en winget: se descargan de su `latest.json` y solo se ejecutan si la firma minisign coincide con su clave pública (la misma que usa su actualizador). Hay un test que lo comprueba contra la versión real publicada.
- **Drivers de NVIDIA y AMD** no están en winget: en v1 abren la web oficial, que elige el driver correcto. La detección del hardware llega en v2.
- **Registro**: un `.log` de texto por instalación en `%LOCALAPPDATA%\JG Reboots\logs`, con el comando, el código de winget, el del instalador y la salida limpia. Se guardan los últimos 30 (ajustable).
- **Perfiles**: `profiles.json` versionado y escrito de forma atómica; si está dañado se aparta (`.corrupt-N`) y se avisa, nunca se borra.
