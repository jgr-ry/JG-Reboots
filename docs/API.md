# Contrato UI ↔ motor

La interfaz (`ui/`) habla con `crates/jgrapp` por comandos de Tauri y un evento. Los tipos están en `ui/src/lib/api/types.ts` y en los `struct` de `jgrcore` (serializados en camelCase). En el navegador (`npm run dev`) la interfaz usa `ui/src/lib/api/mock.ts`, con el catálogo real y instalaciones simuladas.

Los comandos se llaman en camelCase desde la UI y se registran en snake_case en Rust (`getCatalog` → `get_catalog`). Los errores llegan como `{ kind, message }` (`jgrcore::Error`).

## Catálogo y equipo

| Comando | Devuelve | Notas |
|---|---|---|
| `getCatalog()` | `Catalog` | El catálogo incluido en la app (`catalog/catalog.json`), ya validado. |
| `detectInstalled()` | `Detection` | `winget export` + lista de programas de Windows. Tarda unos segundos. |
| `wingetInfo()` | `WingetInfo` | `{ available, version }`. |
| `systemInfo()` | `SystemInfo` | SO, versión, Mica, idioma del sistema, carpeta de registros. |

## Perfiles

| Comando | Devuelve | Notas |
|---|---|---|
| `listProfiles()` | `{ profiles, warning }` | `warning` avisa (una vez) si `profiles.json` estaba dañado y se apartó. |
| `saveProfile(id \| null, name, apps)` | `Profile` | Crea o actualiza. Quita duplicados, apps desconocidas y enlaces. |
| `deleteProfile(id)` | — | |
| `exportProfile(id, path)` | — | La UI pide la ruta con el diálogo de guardar. |
| `importProfile(path)` | `{ profile, unknown }` | `unknown`: ids del archivo que este catálogo no tiene (se omiten). |

## Instalar

| Comando | Devuelve | Notas |
|---|---|---|
| `startBatch(appIds)` | `Batch` | Estado inicial. Error `busy` si ya hay una en marcha. Los instaladores interactivos van al final. |
| `cancelBatch()` | — | Mata el proceso actual y marca el resto como canceladas. |
| `currentBatch()` | `Batch \| null` | La instalación en curso o la última (para recuperar la vista). |

**Evento `batch://update`** (`Batch`): tras cada cambio de estado y, como mucho cada 120 ms, con el progreso.

`BatchItem.status`: `queued`, `running`, `installed`, `rebootPending`, `alreadyInstalled`, `failed`, `cancelled`.
`BatchItem.phase`: `preparing`, `downloading`, `verifying`, `installing`.
`BatchItem.error` (`ErrorKind`): `wingetMissing`, `notFound`, `noApplicableInstaller`, `network`, `integrityCheck`, `diskFull`, `inUse`, `blocked`, `cancelled`, `dependency`, `rebootRequiredFirst`, `installerFailed`, `unknown`. La UI traduce cada uno; el código de winget (`0x8A150014`) y el del instalador van aparte.

## Registro y enlaces

| Comando | Notas |
|---|---|
| `readLog(path)` | Solo archivos `.log` dentro de la carpeta de registros. |
| `openLogsFolder()` | |
| `openAppUrl(url)` | Solo URLs `https` que estén en el catálogo (web de una app o enlace de drivers). |

## Ajustes

`getSettings()` / `setSettings(settings)`: `{ theme, language, accent, showInstalled, keepLogs, setupDone }`. El motor corrige valores fuera de rango.
