# JG Reboots — Plan

*Formateas Windows, abres JG Reboots y en unos minutos tienes el PC listo.*

## Hoja de ruta

**Versión 1 — prioridad máxima**
- [x] Catálogo de aplicaciones (47 apps en 7 categorías, IDs de winget comprobados, cada una con su icono).
- [x] Selección múltiple e instalación en lote.
- [x] Perfiles guardados (y exportar/importar `.jgr`).
- [x] Barra de progreso y registro de errores.
- [x] Interfaz premium (la de la familia Astra: claro/oscuro, Mica, color de acento).
- [x] Bienvenida de primer arranque (idioma, aspecto, comprobar winget) y «Novedades» tras actualizar.
- [x] Actualizaciones firmadas (repo público `JG-Reboots-Updates`, scripts en `tools/release`).
- [ ] Crear la clave de actualizaciones en el PC de JoseGR y publicar la 1.0.0.
- [ ] Probar en un Windows recién instalado (10 y 11).

**Versión 2**
- [x] Tweaks de Windows: 24 ajustes con su valor anterior guardado para deshacerlos, punto de restauración, quitar apps preinstaladas.
- [x] Scripts personalizados (PowerShell o CMD, con o sin administrador, tiempo límite).
- [x] Copias de seguridad de configuración (`.jgrbackup`): 14 apps, perfiles, recetas y scripts, lista de apps y ajustes.
- [x] Drivers e inventario del equipo (gráfica, chipset, dispositivos sin driver).
- [x] Continuación de tareas después de reiniciar (paso «Reiniciar» en recetas; `RunOnce` + `--resume`).

**Versión 3**
- [x] Historial por ordenador (por `MachineGuid`, viaja en modo portable).
- [x] Informes antes/después (HTML: apps, ajustes, espacio libre).
- [x] Caché local de paquetes (`winget download` o descarga firmada; SHA-256 antes de instalar).
- [x] Editor de recetas.
- [x] Modo portable y herramientas avanzadas de diagnóstico (comprobaciones, reparar winget, paquete de diagnóstico).

**1.1 — Limpiar Windows**
- [x] Pantalla «Limpiar Windows» con limpieza recomendada (se revisa antes de aplicar).
- [x] 107 apps de la Store con categoría, recomendadas u opcionales, también para cuentas nuevas.
- [x] Programas de escritorio: lista, basura marcada (`bloat.json`), desinstalar con su propio desinstalador.
- [x] Antivirus: estado (Seguridad de Windows y Defender), desinstalar pruebas, herramientas oficiales.
- [x] 30 ajustes nuevos: anuncios y sugerencias, IA de Windows (Recall, Click to Do, Paint, Bloc de notas), tareas de telemetría programadas (CEIP, Appraiser, feedback), lista de idiomas, P2P de actualizaciones.
- [x] OneDrive se quita del todo (proceso, desinstalador oficial, entrada del Explorador, tareas, arranque, caché), respetando la carpeta del usuario si tiene archivos.
- [x] Recetas que desinstalan programas basura si están.
- [ ] Probar en un portátil nuevo de HP, Dell, Lenovo y Acer (los nombres de su software vienen de fuentes públicas).

**1.2 — Optimizar y salud del equipo**
- [x] Catálogo de 172 apps en 12 categorías (productividad, comunicación, seguridad, diseño, runtimes nuevas) y 9 packs; cada ID comprobado en `winget-pkgs`. `installerType` para paquetes con varios instaladores (DirectX).
- [x] Pantalla «Optimizar»: 17 tareas de mantenimiento (temporales, Windows Update, Optimización de entrega, miniaturas, informes de errores, papelera, sombreadores, WinSxS normal y /ResetBase, Windows.old, DISM + SFC, chkdsk /scan, TRIM o desfragmentar según el disco, DNS, red, Store), con el espacio que liberaría cada una.
- [x] Inicio de Windows: apagar y encender programas como el Administrador de tareas (`StartupApproved`), también los de todos los usuarios.
- [x] Energía: elegir plan, activar Alto y Máximo rendimiento sin duplicarlos, hibernación.
- [x] 8 ajustes con efecto medido: transparencias, animaciones, submenús, repetición de teclas, Sensor de almacenamiento, apps de la Store en segundo plano, frenado de programas en segundo plano, Integridad de memoria (opcional, con aviso).
- [x] Equipo y drivers: salud de cada disco (vida útil, temperatura, horas, TB escritos, SMART, registro de salud NVMe) con veredicto Bueno / Atención / Mal, análisis completo como administrador, TPM, Secure Boot, BitLocker, activación, RAM por ranura con aviso de XMP, pantallas y su frecuencia máxima, red, batería, última actualización.
- [x] Las recetas pueden incluir mantenimiento (solo lo que no borra para siempre ni corta la red).
- [x] Al terminar de instalar, cada app dice dónde quedó y se abre, se muestra su carpeta o se le crea un acceso directo en el escritorio; «Instaladas» en el catálogo.
**1.2.1 — arreglos de optimización, OneDrive y más utilidades**
- [x] OneDrive en 24H2: desinstalar sin elevar (winget; el paquete per-usuario rechaza la elevación), bloquear reinstalación (DisableFileSyncNGSC + Run del perfil Default), entrada del Explorador en las dos vistas CLSID, OneSyncSvc off, y copiar Escritorio/Documentos/Imágenes de vuelta al perfil arreglando `User Shell Folders`.
- [x] Ajustes de aspecto (animaciones, ratón, menús, transparencias) se aplican en caliente con SystemParametersInfo, no al cerrar sesión.
- [x] Limpiar Windows reinicia el Explorador para que los anuncios y la barra de tareas se actualicen.
- [x] 12 utilidades nuevas verificadas (QuickLook, Snipaste, Files, Open-Shell, Process Explorer, Autoruns, Czkawka, gsudo, Flameshot, Espanso, WinDirStat, Nextcloud) → 184 apps.
- Nota UCPD (24H2): la app escribe el registro con su propia API nativa (no `reg.exe`/`powershell.exe`), así que no la frena el denylist por nombre de proceso del driver UCPD; los widgets usan la directiva `Dsh\AllowNewsAndInterests` (no bloqueada).

**1.3 — IA, apps de GitHub, Personalizar y Windows optimizados**
- [x] Origen `githubRelease`: última versión estable (sin drafts, prereleases ni nightly) de un repo, URL limitada a `github.com/{repo}/releases/download/`, tamaño y SHA-256 (`digest` de la API) comprobados; MSI con `msiexec`, EXE con sus argumentos silenciosos o en modo interactivo.
- [x] Apps de GitHub: RustyFiles (aviso de la web falsa rustyfiles.org), Spotifast (Premium + app propia de Spotify), YapFast (beta, riesgo con los Términos de Discord), PCPanel Community Edition, Millennium (temas para Steam, interactivo). Snapt (capturas en Rust, MIT). Más Helium y qView → 203 apps.
- [x] Categoría y pack IA: Claude, ChatGPT, Copilot, Gemini, Comet, Ollama, LM Studio, Jan, GPT4All, Claude Code, Codex CLI, Copilot CLI y AnythingLLM (enlace).
- [x] Personalizar: «Tus cursores»: busca packs con install.inf en una carpeta del usuario, los copia y los aplica (deshacer compartido con los cursores macOS). Nunca se reparten packs de terceros.
- [x] Personalizar: el tema macOS del usuario (sonidos, cursores, iconos de Equipo y Papelera en HKCU sin elevar; icono de carpetas en HKLM con UAC), copia del estado previo y deshacer; vista previa de sonidos (Opus) e imágenes.
- [x] Windows optimizados (`windows-mods.json`): AtlasOS, ReviOS, tiny11 Builder, Win11 Creator, Win11Debloat; solo fichas e enlaces oficiales (lista blanca en `open_app_url`), nunca ISOs.
- [x] 39 ajustes nuevos (Explorador, barra de tareas, Edge y Chrome en segundo plano, Windows Update, privacidad…); test que impide que dos ajustes escriban el mismo valor.
- [x] 13 tareas de mantenimiento nuevas y grupo «Sistema y copias»: punto de restauración y copia de drivers primero, winget upgrade --all, DNS (exclusivos entre sí), reparar Windows Update y la búsqueda, cachés de navegadores e iconos, renovar IP, informe de batería.
- Descartado: Steam «en Rust» (no hay cliente legítimo y bien valorado); clientes con piratería o DRM (SteamTools, GreenLuma, CreamAPI…); quitar Defender a la fuerza; ISOs modificados de terceros; cursores Golden Gate (sin licencia para redistribuir).

- [ ] Probar los scripts de salud en PCs reales: NVMe, SATA, HDD, USB, RAID Intel RST y portátil.
- [ ] Juntar las tareas de administrador de un mismo mantenimiento en un solo aviso de UAC (hoy, uno por tarea) y poder cancelarlas.

## Arquitectura

```
crates/jgrcore   el motor, sin ventana: catálogo, perfiles, winget, descargas firmadas, cola de pasos,
                 ajustes del registro, copias, caché, historial, informes, inventario, diagnóstico
crates/jgrapp    la app Tauri 2: comandos, eventos, ajustes, elevación, actualizaciones, Mica
ui/              Svelte 5 + TypeScript; npm run dev = navegador con un PC de ejemplo
catalog/         catalog.json, tweaks.json, bloat.json, maintenance.json, configs.json
tools/release    clave de actualizaciones y publicación
docs/API.md      el contrato UI ↔ motor
```

## Decisiones

- **winget por línea de comandos**, no por su API COM: viene en Windows 10 (1809+) y 11, no necesita identidad de paquete y su salida se lee sin depender del idioma (código de salida de `AppInstallerErrors.h`, cifras de progreso y el JSON de `winget export`).
- **La app nunca se ejecuta como administrador.** Cada instalador pide permiso si lo necesita, y así funcionan también los que lo prohíben (Spotify) y los que solo se instalan para el usuario (Discord, Windows Terminal). Lo que de verdad necesita administrador (ajustes de `HKLM` o de directivas, quitar apps para todos, scripts marcados) se escribe en un archivo de trabajo y lo ejecuta `jg-reboots.exe --elevated` con **un único** aviso de UAC por vez. Si el usuario dice que no, solo se salta ese paso.
- **Una app cada vez.** Los instaladores MSI no admiten dos a la vez. Un fallo no para el resto; los interactivos (Battle.net) van al final.
- **Todo es un paso** (`Step`): instalar, descargar, ajuste, quitar app de Windows, script, restaurar copia, reiniciar. Una instalación normal es una lista de pasos `app`; una receta, cualquier mezcla. La cola se para en «Reiniciar», guarda lo que falta en `pending.json` y deja `RunOnce` apuntando a `--resume`.
- **Ajustes que se deshacen de verdad**: antes de cambiar un valor se guarda el que había (o que no existía) en `tweaks-state.json`; al desactivarlo se devuelve ese, no un «valor por defecto» supuesto. Solo hay ajustes con documentación oficial o ampliamente comprobados.
- **Copias sin secretos**: `configs.json` dice qué archivos copiar de cada app y cuáles nunca (claves de stream de OBS, cuentas de subida de ShareX…). Al restaurar, lo que ya había se guarda como `.jgr-bak`.
- **Astra y Astra Zip** no están en winget: se descargan de su `latest.json` y solo se ejecutan si la firma minisign coincide con su clave pública (la misma que usa su actualizador). Hay un test que lo comprueba contra la versión real publicada.
- **Desinstalar programas sin ser administrador**: cada programa se quita con su propio desinstalador lanzado con `Start-Process`, que pide permiso (UAC) él mismo si lo necesita; los MSI van con `msiexec /x {GUID} /passive` para que Windows Installer pueda pedirlo. Se da por desinstalado cuando su clave de `Uninstall` desaparece, no por el código de salida (muchos desinstaladores se copian y salen al momento).
- **Nunca tocar lo que Windows necesita**: un test impide que la Store, winget, la identidad de Xbox, los códecs o los frameworks entren en la lista de apps; los drivers y utilidades de hardware coinciden con `protect` en `bloat.json` y nunca se marcan como basura.
- **Defender, con honestidad**: no se puede desinstalar ni apagar desde un programa (protección contra alteraciones). JG Reboots lo explica, quita el antivirus de prueba y Windows reactiva Defender solo.
- **Optimizar sin placebo**: solo ajustes con efecto documentado o medido. Se descartan, con su motivo en la investigación, `SystemResponsiveness` (Windows lo recorta), `NetworkThrottlingIndex`, «GPU Priority», `disablelastaccess` (ya viene así), Nagle/`TcpAckFrequency`, `LargeSystemCache` y `DisablePagingExecutive`. El mantenimiento nunca sigue uniones ni enlaces simbólicos al borrar, se salta lo que está en uso, nunca desfragmenta un SSD y lo irreversible (papelera, /ResetBase, Windows.old) se pide aparte.
- **Salud de los discos como CrystalDiskInfo**, sin instalar nada: `MSFT_PhysicalDisk`, `Get-StorageReliabilityCounter`, los SMART de `MSStorageDriver_FailurePredictData` y el registro de salud NVMe con `IOCTL_STORAGE_QUERY_PROPERTY`. Los umbrales de «Atención» y «Mal» son los de CrystalDiskInfo (los sectores reasignados solo cuentan en discos duros; la temperatura sola nunca da «Mal»). Los números de serie salen enmascarados.
- **El trabajo de administrador no se puede cambiar por el camino**: el proceso elevado recibe el SHA-256 del archivo de trabajo en su línea de comandos y no ejecuta nada si el archivo ya no coincide. La limpieza como administrador en carpetas donde un usuario puede escribir (`C:\Windows\Temp`, informes de errores) la hace el Liberador de espacio de Windows, no un recorrido propio que un enlace plantado podría desviar.
- **Scripts largos**: Windows limita la línea de comandos a 32 767 caracteres; los scripts que no caben van en variables de entorno del proceso hijo (nunca en un archivo que otro proceso pudiera cambiar antes de ejecutarse como administrador).
- **Drivers de NVIDIA y AMD** no están en winget: abren la web oficial, que elige el driver correcto. El inventario dice cuál hace falta.
- **Iconos**: se descargan una vez de la web oficial de cada app (o de su repositorio) y se guardan en el PC; los que vienen con mucho margen (iconos de tienda) se recortan. Si no se pueden bajar, se ve un monograma.
- **Registro**: un `.log` de texto por instalación, con el comando, el código de winget, el del instalador y la salida limpia. Se guardan los últimos 30 (ajustable).
- **Datos**: `%LOCALAPPDATA%\JG Reboots`, o «JG Reboots Data» junto al programa en modo portable (archivo `portable` al lado del exe o `--portable`).
- **Perfiles, recetas y scripts**: JSON versionado y escrito de forma atómica; si está dañado se aparta (`.corrupt-N`), nunca se borra (con los perfiles, además, se avisa).
- **Actualizaciones**: como Astra Zip, firmadas con una clave que solo está en el PC de JoseGR; el código sigue privado y solo los instaladores van al repo público `JG-Reboots-Updates`.
