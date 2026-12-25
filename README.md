# JG Reboots

*Formateas Windows, abres JG Reboots y en unos minutos tienes el PC listo.*

App de la familia Astra, hecha por **JoseGR**, para dejar a punto un Windows recién instalado: instala de una vez navegadores, ofimática, comunicación, gaming, diseño, desarrollo, seguridad, drivers, runtimes y utilidades; limpia y optimiza Windows; te dice cómo están tus discos; y te devuelve la configuración de tus apps. Eliges, pulsas **Instalar** y se hace todo solo, con progreso en vivo y un registro de errores claro.

![Inicio](docs/screenshots/home.png)

| | |
|---|---|
| **Catálogo** | 203 apps en 13 categorías y 10 packs (Oficina, Estudiante, Seguridad, Diseño, IA, Runtimes para juegos…), cada una con su icono. Cada ID de winget está comprobado en el repositorio oficial; las apps que solo publican en GitHub (RustyFiles, Spotifast, YapFast, Snapt…) se bajan de su release oficial comprobando tamaño y SHA-256. |
| **Instalar en lote** | Selección múltiple, una app cada vez, sin parar si una falla; los instaladores que abren ventanas van al final. |
| **Perfiles** | Guardar, editar, cargar, exportar e importar (`.jgr`). Un perfil se convierte en receta con un clic. |
| **Tus apps, a mano** | Al terminar ves dónde se instaló cada app y la abres, vas a su carpeta o le pones un acceso directo en el escritorio con un clic. «Instaladas» reúne las que ya tienes. |
| **Progreso y errores** | Progreso por paso y total, cada error explicado en palabras con su código, y un registro por instalación. |
| **Limpiar Windows** | Limpieza recomendada con un clic que revisas antes: 107 apps preinstaladas de la Store (publicidad, juegos patrocinados, extras de Microsoft), programas de prueba y del fabricante (McAfee, Norton, WildTangent, ExpressVPN…), **OneDrive del todo** (sin borrar tu carpeta con archivos), tareas de telemetría, anuncios e IA de Windows 11. Los drivers nunca se marcan. |
| **Antivirus** | Ves qué antivirus tienes y si está activo, quitas los de prueba con su desinstalador y tienes a mano la herramienta oficial de cada marca. Microsoft Defender no se puede desinstalar (lo explica) y vuelve solo. |
| **Optimizar** | Mantenimiento con el espacio que libera cada tarea (temporales, Windows Update, cachés, WinSxS, Windows.old), reparar Windows (DISM + SFC), revisar el disco, TRIM o desfragmentar según el disco, reparar la red y Windows Update, DNS (Cloudflare, Google o automático), punto de restauración, copia de los drivers antes de formatear y actualizar todas las apps. Programas que se abren al iniciar (como el Administrador de tareas), plan de energía e hibernación. |
| **Ajustes de Windows** | 101 ajustes documentados (Explorador, aspecto, privacidad, anuncios, IA de Windows, gaming, rendimiento, sistema), solo con efecto real, que siempre se pueden deshacer, incluidas las tareas de telemetría programadas. Punto de restauración antes de los que tocan todo el equipo. |
| **Personalizar** | Tu tema macOS (24 sonidos, 17 cursores en alta resolución e iconos de Equipo, Papelera y carpetas) con un clic, escuchando cada sonido antes. Guarda cómo estaba todo y lo devuelve al quitarlo. |
| **Windows optimizados** | AtlasOS, ReviOS, tiny11 Builder, Win11 Creator y Win11Debloat explicados con sus riesgos, abriendo solo su web oficial. JG Reboots no descarga ni aloja imágenes de Windows. |
| **Recetas** | Apps, ajustes, scripts, reinicios y restaurar copias, en el orden que quieras. Tras un reinicio, JG Reboots se abre solo y sigue. |
| **Scripts** | Tus comandos de PowerShell o CMD, con o sin administrador y con tiempo límite. |
| **Copias de seguridad** | La configuración de 14 apps (VS Code con sus extensiones, Terminal, OBS, Git…), tus perfiles, recetas y scripts en un `.jgrbackup`. Nunca copia contraseñas ni claves. |
| **Equipo y drivers** | Salud de cada disco como CrystalDiskInfo (vida útil, temperatura, horas, TB escritos, SMART y NVMe) con un veredicto claro; TPM, Secure Boot, BitLocker y activación; RAM por ranura (avisa si XMP está apagado), pantallas a menos Hz de los que admiten, red, batería; y qué driver falta. |
| **Sin internet** | Descarga los instaladores antes y úsalos después, comprobando su SHA-256. |
| **Historial e informes** | Lo que se hizo en cada PC, y un informe antes/después de cada instalación. |
| **Portable y diagnóstico** | Lleva JG Reboots en un USB con todo lo tuyo; comprueba winget, red, disco y reinicios pendientes. |
| **Astra y Astra Zip** | Se descargan de las Releases de sus repositorios y solo se instalan si su tamaño y SHA-256 coinciden. |
| **Aspecto** | Claro/oscuro, Mica en Windows 11, color de acento; español e inglés. Se actualiza solo desde las Releases de este repositorio. |

| | |
|---|---|
| ![Receta](docs/screenshots/recipe.png) | ![Reinicio a mitad de receta](docs/screenshots/install-reboot.png) |
| ![Ajustes de Windows](docs/screenshots/tweaks.png) | ![Equipo y drivers](docs/screenshots/inventory.png) |
| ![Copias de seguridad](docs/screenshots/backups.png) | ![Instalación terminada](docs/screenshots/install-done.png) |
| ![Limpiar Windows](docs/screenshots/cleanup.png) | ![Antivirus](docs/screenshots/cleanup-antivirus.png) |
| ![Optimizar](docs/screenshots/optimize.png) | ![Inicio de Windows](docs/screenshots/optimize-startup.png) |

Sin cuentas, sin servidor, sin telemetría. Usa el Gestor de paquetes de Windows (winget), que viene con Windows 10 y 11. La app se ejecuta como usuario normal y pide permiso de administrador (una vez) solo para lo que lo necesita.

## Compilar

Requisitos: [Rust](https://rustup.rs) 1.85+, [Node.js](https://nodejs.org) 22 y, en Windows, *Visual Studio Build Tools* con "Desarrollo para el escritorio con C++".

```sh
npm ci
npm run dev                 # solo la interfaz, en el navegador, con un PC de ejemplo
npx tauri dev               # la app (Windows)
npx tauri build             # instalador (target/release/bundle/nsis)
cargo test --workspace      # pruebas del motor
npm run check && npm test   # comprobaciones de la interfaz
```

La interfaz en el navegador abre cualquier pantalla desde la URL, por ejemplo `#view=catalog&cat=gaming&select=steam,discord`, `#view=recipe&recipe=r1`, `#run=r1` (una receta que se para en el reinicio), `#setup=1` o `#install=chrome,vlc,steam&theme=dark`.

Publicar versiones y actualizaciones: [tools/release/README.md](tools/release/README.md).

## Estructura

```
crates/jgrcore   el motor: catálogo, perfiles, winget, cola de pasos, ajustes, copias, caché, historial…
crates/jgrapp    la app de escritorio (Tauri 2): comandos, elevación, actualizaciones
ui/              la interfaz (Svelte 5 + TypeScript)
catalog/         catalog.json (apps), tweaks.json (ajustes y apps de la Store), bloat.json (programas basura y antivirus),
                 maintenance.json (tareas de mantenimiento), configs.json (qué copiar de cada app),
                 windows-mods.json (Windows optimizados: solo enlaces oficiales)
assets/themes    el tema macOS (sonidos e iconos propios; cursores de apple_cursor, GPL-3.0)
tools/release    crear la clave de actualizaciones y publicar una versión
docs/            PLAN.md (hoja de ruta y decisiones) y API.md (contrato UI ↔ motor)
```

© 2026 JoseGR. [LICENSE](LICENSE).
