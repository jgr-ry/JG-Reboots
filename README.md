# JG Reboots

*Formateas Windows, abres JG Reboots y en unos minutos tienes el PC listo.*

App de la familia Astra, hecha por **JoseGR**, para instalar de una vez lo que necesitas después de instalar Windows: navegadores, compresores, gaming, desarrollo, drivers, vídeo y audio y utilidades. Eliges, pulsas **Instalar** y se instalan una a una, en silencio, con progreso en vivo y un registro de errores claro. Tu selección se guarda como perfil para el próximo formateo, y se puede exportar a un archivo `.jgr`.

| | |
|---|---|
| **Catálogo** | 47 apps en 7 categorías y 4 packs (Esenciales, Gamer, Desarrollador, Multimedia). Cada ID de winget está comprobado en el repositorio oficial. |
| **Instalar en lote** | Selección múltiple, una app cada vez, sin parar si una falla; los instaladores que abren ventanas van al final. |
| **Perfiles** | Guardar, editar, cargar, exportar e importar (`.jgr`). |
| **Progreso y errores** | Progreso por app y total, cada error explicado en palabras con su código, y un registro por instalación. |
| **Astra y Astra Zip** | Se descargan de sus repos de actualizaciones y solo se instalan si su firma es válida. |
| **Aspecto** | Claro/oscuro, Mica en Windows 11, color de acento; español e inglés. |

![Instalación terminada](docs/screenshots/install-done.png)

Sin cuentas, sin servidor, sin telemetría. Usa el Gestor de paquetes de Windows (winget), que viene con Windows 10 y 11.

## Compilar

Requisitos: [Rust](https://rustup.rs) 1.85+, [Node.js](https://nodejs.org) 22 y, en Windows, *Visual Studio Build Tools* con "Desarrollo para el escritorio con C++".

```sh
npm ci
npm run dev                 # solo la interfaz, en el navegador, con datos de ejemplo
npx tauri dev               # la app (Windows)
npx tauri build             # instalador (target/release/bundle/nsis)
cargo test -p jgrcore       # pruebas del motor
npm run check && npm test   # comprobaciones de la interfaz
```

La interfaz en el navegador abre cualquier pantalla desde la URL, por ejemplo `#view=catalog&cat=gaming&select=steam,discord` o `#install=chrome,vlc,steam&theme=dark`.

## Estructura

```
crates/jgrcore   el motor: catálogo, perfiles, winget, descargas firmadas, cola y registro
crates/jgrapp    la app de escritorio (Tauri 2)
ui/              la interfaz (Svelte 5 + TypeScript)
catalog/         el catálogo (catalog.json)
docs/            PLAN.md (hoja de ruta y decisiones) y API.md (contrato UI ↔ motor)
```
