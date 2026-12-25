# Contrato UI ↔ motor

La interfaz (`ui/`) habla con `crates/jgrapp` por comandos de Tauri y unos pocos eventos. Los tipos están en `ui/src/lib/api/types.ts` y en los `struct` de `jgrcore` (serializados en camelCase). En el navegador (`npm run dev`) la interfaz usa `ui/src/lib/api/mock.ts`: el catálogo, los ajustes y las rutas reales, con un PC de ejemplo e instalaciones simuladas.

Los comandos se llaman en camelCase desde la UI y se registran en snake_case en Rust (`getCatalog` → `get_catalog`). Los errores llegan como `{ kind, message }` (`jgrcore::Error`); los de actualizaciones, como un texto corto (`network`, `server`, `signature`…).

## Eventos

| Evento | Carga | Cuándo |
|---|---|---|
| `batch://update` | `Batch` | Tras cada cambio de estado y, como mucho cada 120 ms, con el progreso. |
| `icons://update` | `{ id, url }` | Cada icono que termina de descargarse (`url` es un `data:`). |
| `app://update-available` | `{ version, notes, date, auto }` | La comprobación automática encontró una versión nueva (una vez por versión). `auto`: se instalará sola. |
| `app://update-progress` | `{ kind: 'downloading', done, total } \| { kind: 'installing' }` | Mientras se instala una actualización. |

## Catálogo y equipo

| Comando | Devuelve | Notas |
|---|---|---|
| `getCatalog()` | `Catalog` | El catálogo incluido en la app (`catalog/catalog.json`), ya validado. |
| `detectInstalled()` | `Detection` | `winget export` + lista de programas de Windows. Tarda unos segundos. |
| `wingetInfo()` | `WingetInfo` | `{ available, version }`. |
| `systemInfo()` | `SystemInfo` | SO, versión, compilación de Windows, Mica, idioma, carpetas, portable, `resume` (abierta con `--resume`). |
| `appIcons()` | `Record<id, dataUrl>` | Los iconos ya guardados; los que faltan llegan con `icons://update`. Los de JoseGR (`icon: "builtin:…"`) van con la app. |
| `getInventory(refresh)` | `{ inventory, hints }` | Hardware por WMI/CIM; `hints`: driver de gráfica, chipset o dispositivos sin driver. |
| `getHealth(refresh)` | `Health` | `{ disks, user, admin }`: salud de cada disco ya juzgada (`verdict: { level, reasons, partial, temperatureLimitC }`) y lo que leyó el script de usuario (`system`, `platform`, `cpuRamGpu`, `monitors`, `network`, `battery`, `temperatures`). Unos segundos. |
| `getHealthAdmin()` | `Health` | El análisis completo como administrador (un UAC): contadores de fiabilidad, SMART, TPM, BitLocker y batería en `admin`; sus discos sustituyen a los del usuario. |
| `locateApps(ids)` | `AppLocation[]` | `{ id, folder, exe, appId, shortcut }` de apps del catálogo instaladas: menú Inicio (`Get-StartApps` y sus accesos directos), la lista de programas (`InstallLocation`, `DisplayIcon`) y la carpeta de paquetes portables de winget. |
| `openApp(id)` / `revealApp(id)` / `appDesktopShortcut(id)` | — / — / ruta | Abrir como desde el menú Inicio, mostrar su carpeta con el programa seleccionado, acceso directo en el escritorio. Solo apps que `locateApps` ya encontró. |
| `openSystemPage(page)` | — | `deviceManager`, `windowsUpdate`, `updates`, `appInstaller`, `restore`, `storage`, `security` (Seguridad de Windows), `deviceSecurity`, `apps` (Aplicaciones instaladas), `display`, `activation`, `power` o `store:<id>` (la ficha de una app en la Store). |

## Perfiles y recetas

| Comando | Devuelve | Notas |
|---|---|---|
| `listProfiles()` | `{ profiles, warning }` | `warning` avisa (una vez) si `profiles.json` estaba dañado y se apartó. |
| `saveProfile(id \| null, name, apps)` | `Profile` | Crea o actualiza. Quita duplicados, apps desconocidas y enlaces. |
| `deleteProfile(id)` / `exportProfile(id, path)` | — | La UI pide la ruta con el diálogo de guardar. |
| `importFile(path)` | `{ kind: 'profile', profile, unknown } \| { kind: 'recipe', recipe, dropped }` | Un `.jgr` puede ser un perfil o una receta. |
| `listRecipes()` / `saveRecipe(recipe)` / `deleteRecipe(id)` / `exportRecipe(id, path)` | | `id: ""` crea una nueva. Se descartan los pasos que este PC no puede hacer. |
| `listScripts()` / `saveScript(script)` / `deleteScript(id)` | | `shell`: `powerShell` o `cmd`; `admin`; `timeoutSecs` (0 = sin límite). |

## Instalar y ejecutar pasos

Todo lo que hace la cola es un `Step`:

```ts
{ type: 'app', id } | { type: 'download', id } | { type: 'tweak', id, enable } | { type: 'removeAppx', name }
| { type: 'removeProvisioned', names } | { type: 'uninstall', id, name }
| { type: 'maintenance', id } | { type: 'script', id } | { type: 'restore', path } | { type: 'reboot' }
```

| Comando | Devuelve | Notas |
|---|---|---|
| `startBatch(appIds, title?)` | `Batch` | Instalar apps. Error `busy` si ya hay algo en marcha. Los instaladores interactivos van al final. |
| `startSteps(steps, title?)` | `Batch` | Cualquier lista de pasos, en su orden. |
| `startRecipe(id)` | `Batch` | |
| `cancelBatch()` | — | Mata el proceso actual y marca el resto como cancelado. |
| `currentBatch()` | `Batch \| null` | La ejecución en curso o la última. |
| `pendingInfo()` | `Pending \| null` | Lo que quedó por hacer tras un paso «Reiniciar». |
| `resumePending()` / `discardPending()` | `Batch` / — | Seguir (la UI lo hace sola al abrirse con `--resume`) o descartar. |
| `rebootNow()` | — | Reinicia Windows. |

`uninstall`: `id` es la clave del programa (`HKLM\SOFTWARE\...\Uninstall\X`) o `bloat:<id>` (todo lo instalado que coincida con esa entrada de `bloat.json`; si no hay nada, queda como «ya no estaba»). `removeProvisioned` quita esas apps para las cuentas que se creen después (administrador).

`Batch.state`: `running`, `finished`, `cancelled`, `awaitingReboot`. Al terminar, `reportPath` apunta al informe antes/después (si está activado) y `logPath` al registro.

`BatchItem`: `{ step, kind, refId, name, status, phase, progress, error, code, installerCode, startedMs, finishedMs, note }`.
`status`: `queued`, `running`, `installed`, `rebootPending`, `alreadyInstalled`, `failed`, `cancelled`, `awaitingReboot`.
`phase`: `preparing`, `downloading`, `verifying`, `installing`.
`error` (`ErrorKind`): `wingetMissing`, `notFound`, `noApplicableInstaller`, `network`, `integrityCheck`, `diskFull`, `inUse`, `blocked`, `cancelled`, `dependency`, `rebootRequiredFirst`, `installerFailed`, `unknown`. La UI traduce cada uno; el código de winget (`0x8A150014`) y el del instalador van aparte.

## Ajustes de Windows

| Comando | Devuelve | Notas |
|---|---|---|
| `getTweaks()` | `TweaksInfo` | Grupos, ajustes con su estado actual (`on`) y si piden administrador; apps de Windows que se pueden quitar y cuáles están instaladas. |
| `applyTweaks(changes, removeAppx)` | `{ results, restart, declined }` | `changes: { id, enable }[]`. Lo del usuario se escribe directo; lo de administrador, con un solo UAC. `restart`: `none`, `explorer`, `signout`, `reboot`. |
| `restartExplorer()` | — | |
| `themeStatus()` | `{ sounds, cursors, icons, folderIcons }` | Qué partes del tema macOS están puestas. |
| `applyTheme(parts, enable)` | lo mismo | `parts`: `sounds`, `cursors`, `icons`, `folderIcons`. Las tres primeras se escriben en HKCU sin elevar; `folderIcons` pide administrador. Guarda el estado previo y lo devuelve al quitar. |

## Limpiar Windows

| Comando | Devuelve | Notas |
|---|---|---|
| `cleanupInfo()` | `{ programs, security, bloat }` | Programas de escritorio (de las tres claves `Uninstall`, sin componentes del sistema ni actualizaciones) con `bloat`, `antivirus` y `hardware` marcados; antivirus de Seguridad de Windows y estado de Defender; la lista `bloat.json`. Tarda unos segundos. |
| `getBloat()` | `bloat.json` | Para el selector de las recetas. |

Las apps de la Store salen de `getTweaks()` (`appx`, con `category`, `recommended`, `optIn` y `note`). Un `Tweak` puede llevar `tasks` (tareas programadas de telemetría que apaga; reversibles). Para limpiar, la UI aplica los ajustes con `applyTweaks` (un solo aviso de administrador) y lanza el resto como pasos.

## Optimizar

| Comando | Devuelve | Notas |
|---|---|---|
| `getMaintenance()` | `maintenance.json` | Grupos y tareas (`admin`, `reboot`, `recommended`, `minutes`, `note`, `recipe`). Se ejecutan como pasos `maintenance`; las que tienen `recipe: false` (papelera, /ResetBase, Windows.old, reparar la red) no se aceptan en recetas, tampoco importadas. |
| `measureMaintenance()` | `Record<id, bytes>` | Lo que liberaría cada tarea de limpieza que se puede medir (como usuario; las carpetas de administrador pueden salir por debajo). |
| `getPower()` | `{ plans, hibernation, laptop, hiberfileBytes }` | Planes de energía (`guid`, `name`, `active`). |
| `setPowerPlan(guid)` / `addPowerPlan('high' \| 'ultimate')` / `setHibernation(enable)` | — | `addPowerPlan` reutiliza la copia que ya hubiera; la hibernación pide administrador. |
| `listStartup()` / `setStartup(location, name, enable)` | `StartupItem[]` | `location`: `userRun`, `machineRun`, `machineRun32`, `userFolder`, `commonFolder` (las de todos los usuarios piden administrador). Mismo formato que el Administrador de tareas. |

Una tarea de mantenimiento termina con `freed=<bytes>` o `result=<ok|fixed|partial|reboot|nothing|pendingReboot|needsRepair|busy>` en su última línea: es la `note` del `BatchItem` y la UI la traduce.

## Copias de seguridad

| Comando | Devuelve | Notas |
|---|---|---|
| `backupInfo()` | `BackupApp[]` | Por cada app de `configs.json`: archivos y tamaño en este PC. |
| `createBackup(path, apps)` | `BackupManifest` | Siempre incluye perfiles, recetas, scripts, apps instaladas y ajustes activos. |
| `readBackup(path)` | `BackupManifest` | |
| `restoreBackup(path, apps, own)` | `RestoreResult` | Lo que ya había se guarda como `.jgr-bak`. `own`: añadir perfiles, recetas y scripts. |

## Historial, caché y diagnóstico

| Comando | Devuelve | Notas |
|---|---|---|
| `listHistory()` / `forgetComputer(id)` | `{ computers, current }` | Hasta 200 ejecuciones por PC. |
| `openDataFile(path)` | — | Abre un informe o registro (solo dentro de la carpeta de datos). |
| `cacheInfo()` / `cacheRemove(id)` / `cacheClear()` | `{ dir, entries, total }` | Instaladores guardados para instalar sin internet. |
| `runDiagnostics()` | `Check[]` | `winget`, `wingetDownload`, `sources`, `network`, `disk`, `pendingReboot`, `admin`, `webview2`, `windows`; `level`: `ok`, `warn`, `fail`, `info`. |
| `repairWingetSources()` | — | `winget source reset --force` (pide administrador). |
| `exportDiagnostics(path)` | — | ZIP con las comprobaciones, el inventario, los ajustes y los 5 últimos registros. |
| `portableInfo()` / `makePortable(dir)` | | Copia el programa a `dir` con su archivo `portable` y tus datos: perfiles, recetas, scripts, ajustes, historial, iconos e instaladores guardados (no los registros ni lo propio de este PC). Lo que ya hubiera allí se respeta. |

## Registro, carpetas y enlaces

| Comando | Notas |
|---|---|
| `listLogs()` / `readLog(path)` | Solo archivos `.log` de la carpeta de registros. |
| `openFolder(which)` | `logs`, `reports`, `cache`, `data`. |
| `openAppUrl(url)` | Solo URLs `https` que estén en el catálogo (web de una app o enlace de drivers). |

## Ajustes y actualizaciones

`getSettings()` / `setSettings(settings)`: `{ theme, language, accent, showInstalled, keepLogs, setupDone, loadIcons, useCache, reports, restorePoint, checkUpdates, autoUpdate, seenVersion }`. El motor corrige valores fuera de rango.

`updateInfo()` → `{ current, supported, automatic }` (`automatic`: esta copia puede instalar sus actualizaciones sola; una portable no); `updateCheck()` → `{ version, notes, date } | null`; `updateInstall()` descarga, comprueba tamaño y SHA-256, instala y reinicia la app; `updateHold(hold)` dice al motor si reiniciar ahora haría perder algo (apps elegidas, un diálogo abierto, una orden en marcha…).
