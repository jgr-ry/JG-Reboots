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

## Arquitectura

```
crates/jgrcore   el motor, sin ventana: catálogo, perfiles, winget, descargas firmadas, cola de pasos,
                 ajustes del registro, copias, caché, historial, informes, inventario, diagnóstico
crates/jgrapp    la app Tauri 2: comandos, eventos, ajustes, elevación, actualizaciones, Mica
ui/              Svelte 5 + TypeScript; npm run dev = navegador con un PC de ejemplo
catalog/         catalog.json, tweaks.json, bloat.json, configs.json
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
- **Drivers de NVIDIA y AMD** no están en winget: abren la web oficial, que elige el driver correcto. El inventario dice cuál hace falta.
- **Iconos**: se descargan una vez de la web oficial de cada app (o de su repositorio) y se guardan en el PC; los que vienen con mucho margen (iconos de tienda) se recortan. Si no se pueden bajar, se ve un monograma.
- **Registro**: un `.log` de texto por instalación, con el comando, el código de winget, el del instalador y la salida limpia. Se guardan los últimos 30 (ajustable).
- **Datos**: `%LOCALAPPDATA%\JG Reboots`, o «JG Reboots Data» junto al programa en modo portable (archivo `portable` al lado del exe o `--portable`).
- **Perfiles, recetas y scripts**: JSON versionado y escrito de forma atómica; si está dañado se aparta (`.corrupt-N`), nunca se borra (con los perfiles, además, se avisa).
- **Actualizaciones**: como Astra Zip, firmadas con una clave que solo está en el PC de JoseGR; el código sigue privado y solo los instaladores van al repo público `JG-Reboots-Updates`.
