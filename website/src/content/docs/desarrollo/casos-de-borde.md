---
title: Casos de borde
description: Problemas reales resueltos durante el desarrollo de ymd, con su causa, su solución y la ubicación del código.
---

Fallos reales encontrados durante el desarrollo de ymd, su causa y dónde está la solución. Cada caso sigue el orden **Síntoma → Causa → Solución → Dónde está**.

## Edge aparecía «abierto» sin ninguna ventana

- **Síntoma:** al leer las cookies de Edge, ymd pedía cerrarlo aunque no hubiera ninguna ventana abierta.
- **Causa:** el «Inicio rápido» de Edge deja el navegador en segundo plano, y la base de cookies sigue bloqueada mientras tanto.
- **Solución:** ymd no lee directamente los navegadores Chromium: sus cookies llegan a través de la extensión (**Extensión** en **Origen de las cookies**).
- **Dónde está:** `src/screens/settings/AccountsSettings.tsx`.

## yt-dlp no descifra las cookies de Chrome en Windows

- **Síntoma:** con Chrome, Brave o Edge en Windows, yt-dlp falla al descifrar las cookies («Failed to decrypt with DPAPI»).
- **Causa:** el cifrado app-bound de Chromium solo deja descifrar las cookies al propio navegador.
- **Solución:** la extensión ymd Cookies lee las cookies desde dentro del navegador y se las pasa a ymd por Native Messaging, sin red. Ver [Protocolo del puente de cookies](/ymd/desarrollo/puente-de-cookies/).
- **Dónde está:** `src-tauri/src/auth/native_host.rs`, `extension/src/lib/sync.ts`.

## yt-dlp sobrescribía las cookies recién sincronizadas

- **Síntoma:** después de una descarga, las cookies que la extensión acababa de enviar volvían a una versión vieja.
- **Causa:** yt-dlp reescribe al salir el archivo que recibe en `--cookies`, con lo que tenía en memoria al empezar.
- **Solución:** cada descarga recibe una copia propia del archivo de cookies dentro de su carpeta temporal, que se borra con ella.
- **Dónde está:** `ephemeral_copy` y `ephemeral_args` en `src-tauri/src/auth/cookies.rs`, usados desde `src-tauri/src/jobs/run.rs`.

## Cookies guardadas en texto plano

- **Síntoma:** el archivo de cookies que llega por la extensión quedaba legible para cualquier programa del usuario.
- **Causa:** guardarlo tal cual deshacía la protección que Chromium da a sus propias cookies.
- **Solución:** el archivo se sella con ChaCha20-Poly1305 y una clave aleatoria guardada en el llavero del sistema. Si no hay llavero (Linux sin Secret Service), queda como archivo legible solo por su dueño y el registro lo avisa.
- **Dónde está:** `src-tauri/src/auth/jar.rs`.

## Un fallo del llavero dejaba las cookies sin cifrar

- **Síntoma:** si el llavero fallaba un momento (bloqueado, aviso descartado), la siguiente sincronización reemplazaba el archivo cifrado por uno en texto plano.
- **Causa:** no poder leer la clave se trataba igual que no tener llavero.
- **Solución:** un archivo ya cifrado nunca se reemplaza por uno plano: la sincronización falla, la extensión muestra el error y la siguiente vuelve a intentarlo. Borrar las cookies en **Ajustes** empieza de cero.
- **Dónde está:** `write_jar_with` en `src-tauri/src/auth/cookies.rs`.

## ymd borraba archivos ajenos en la carpeta de herramientas

- **Síntoma:** con una carpeta ya en uso (por ejemplo, Descargas) como **Carpeta de herramientas**, desaparecían los `.old` y `.part` de otros programas.
- **Causa:** la limpieza de restos de instalación borraba por extensión, sin mirar de quién era cada archivo.
- **Solución:** solo se borran los nombres que deja ymd: `<herramienta>.old`, `<herramienta>.<uuid>.old` y `<herramienta>.part`.
- **Dónde está:** `leftover_of` en `src-tauri/src/deps/manager.rs`.

## Una actualización fallida podía dejar ymd sin la herramienta

- **Síntoma:** ninguno conocido; se encontró en una revisión del código.
- **Causa:** para reemplazar una herramienta, la anterior pasa a `.old`. Si fallaban el reemplazo y la vuelta atrás, no quedaba aviso, y el siguiente arranque borraba el `.old`, que era la única copia.
- **Solución:** el error dice dónde quedó la copia. Al arrancar, si el manifiesto todavía lista la herramienta y su archivo no está, se recupera el `.old` más reciente.
- **Dónde está:** `restore` y `restore_replaced` en `src-tauri/src/deps/manager.rs`.

## Guardar una cuenta podía borrar las demás de la lista

- **Síntoma:** ninguno conocido; se encontró en una revisión del código.
- **Causa:** si `accounts.json` no se podía leer, se tomaba como vacío y se guardaba encima. Las contraseñas de las demás cuentas seguían en el llavero, pero ymd ya no las veía.
- **Solución:** la lista se lee antes de tocar el llavero. Si no se puede leer, el cambio falla entero; si está dañada, se aparta como `accounts.json.bak-<fecha>` y se empieza otra.
- **Dónde está:** `index_to_change` y `OsKeychain::change` en `src-tauri/src/auth/keychain.rs`.

## ymd podía no abrir, sin decir por qué

- **Síntoma:** ninguno conocido; se encontró en una revisión del código.
- **Causa:** un error en `setup` cierra Tauri con un `panic`, y la versión publicada no tiene consola. Bastaba con que la **Carpeta de herramientas** estuviera en un disco desconectado o con un Catálogo dañado. Además, unos ajustes que no se podían leer se daban por vacíos y se guardaban encima.
- **Solución:** sin la carpeta, las herramientas aparecen como no instaladas y ymd abre. Un Catálogo o unos ajustes dañados se apartan como `history.sqlite3.bak-<fecha>` o `settings.json.bak-<fecha>`. Lo que aun así impide arrancar se explica en un diálogo.
- **Dónde está:** `start` y `tell_and_quit` en `src-tauri/src/lib.rs`, `open_or_begin_again` en `history.rs`, `set_aside` en `paths.rs`.

## Una descarga terminada podía quedarse en curso

- **Síntoma:** yt-dlp ya había salido, pero la descarga no terminaba hasta cancelarla.
- **Causa:** ymd esperaba a que se cerrara la salida de yt-dlp, y un proceso que yt-dlp había iniciado (FFmpeg, aria2c) podía seguir vivo y mantenerla abierta.
- **Solución:** cuando yt-dlp sale, ymd espera el resto de la salida como mucho `PIPE_GRACE` (5 s), igual que al revisar un enlace o probar las cookies.
- **Dónde está:** `execute` en `src-tauri/src/jobs/run.rs`; escenario `orphan` del yt-dlp falso.

## Un llavero bloqueado podía frenar las descargas

- **Síntoma:** ninguno conocido; se encontró en una revisión del código.
- **Causa:** el llavero, SQLite y el disco se usaban dentro de tareas `async`. Si el sistema pedía desbloquear el llavero, la espera ocupaba un hilo de los que mueven las descargas.
- **Solución:** ese trabajo va a `spawn_blocking` a través de la función `blocking` (hay una para los comandos y otra para la cola). Úsala en cualquier comando nuevo que toque el llavero, la base de datos o el disco.
- **Dónde está:** `src-tauri/src/commands/mod.rs`, `src-tauri/src/jobs.rs`.

## Un título podía hacerse pasar por una línea de ymd

- **Síntoma:** ninguno conocido; se encontró en una revisión de seguridad.
- **Causa:** yt-dlp imprimía el título tal cual, y un salto de línea seguido de `YMD_FILE|…` se leía como la ruta del archivo final.
- **Solución:** el título y los datos del archivo se piden como JSON (`%(title)j`, `%(.{filepath,id,…})j`), que escapa los saltos de línea.
- **Dónde está:** `src-tauri/src/ytdlp/args.rs`, `src-tauri/src/ytdlp/progress.rs`.

## El navegador nunca cerraba el canal con ymd

- **Síntoma:** tras **Descargar con ymd**, el navegador se quedaba esperando a que el puente cerrara un canal que nunca se cerraba.
- **Causa:** en Windows, el ymd que abre el puente heredaba la entrada y salida estándar del puente (los canales del navegador), así que el navegador nunca veía cerrarse el canal.
- **Solución:** antes de lanzar ymd, el puente marca esos handles como no heredables con `SetHandleInformation`.
- **Dónde está:** `src-tauri/src/open_url.rs`.

## Se perdía el enlace al abrir ymd desde el navegador

- **Síntoma:** con ymd cerrado, **Descargar con ymd** abría la app pero **Recibir** quedaba vacío (en desarrollo).
- **Causa:** el enlace se toma del backend una sola vez, y en desarrollo React StrictMode monta, desmonta y vuelve a montar los efectos: el primer montaje lo tomaba y lo perdía al desmontarse.
- **Solución:** el enlace tomado espera a nivel de módulo y lo entrega el montaje que siga vivo, cuando la configuración inicial ya terminó.
- **Dónde está:** `src/store/clipboard.ts`.

## El menú contextual no aparecía sobre el video de YouTube

- **Síntoma:** **Descargar con ymd** salía en enlaces y en la página, pero no al hacer clic derecho sobre el reproductor de YouTube.
- **Causa:** Chrome compara `targetUrlPatterns` con el `srcUrl` del video, que en YouTube es una URL `blob:`, y la entrada desaparecía.
- **Solución:** la entrada solo usa `documentUrlPatterns`, y `clickedLink` elige el enlace correcto: el del enlace pulsado, la selección o la página, descartando lo que no sea web.
- **Dónde está:** `extension/src/lib/sync.ts`, `extension/src/lib/links.ts`.

## Las extensiones desempaquetadas no se actualizan automáticamente

- **Síntoma:** al actualizar ymd, la extensión cargada en el navegador seguía en su versión anterior.
- **Causa:** una extensión cargada como desempaquetada no recibe actualizaciones automáticas; hay que recargarla a mano.
- **Solución:** la extensión envía su versión en cada sincronización. Si la que trae ymd es más nueva, la tarjeta de la extensión pide abrir las extensiones del navegador y pulsar recargar en ymd Cookies.
- **Dónde está:** `src/screens/settings/ExtensionCard.tsx`, `extensionOutdated` en `src/screens/settings/extension.ts`.

## YouTube pide «confirmar que no eres un bot» en CI

- **Síntoma:** la prueba nocturna con YouTube real fallaba en los runners de GitHub sin que nada hubiera cambiado en ymd.
- **Causa:** YouTube a veces marca las IP de los runners y responde «Sign in to confirm you're not a bot».
- **Solución:** esa respuesta se reporta como aviso (`::warning`) y se saltan las comprobaciones de descarga; cualquier otro fallo sigue rompiendo el job.
- **Dónde está:** `.github/workflows/nightly-smoke.yml`.

## Un límite del sitio parecía un fallo desconocido

- **Síntoma:** YouTube limitó la conexión (HTTP 429) y al revisar un enlace salía «La descarga falló por un motivo inesperado», con **Reintentar** a la vista.
- **Causa:** yt-dlp solo mencionaba el 429 en un aviso, y su error era «No player URL available». ymd revisaba los enlaces con `--no-warnings`, así que el aviso no le llegaba.
- **Solución:** la revisión de enlaces y la prueba de cookies dejan pasar los avisos. El código `rate_limited` reconoce el 429 y el límite por hora de YouTube, que empieza por «Video unavailable». Si la línea `ERROR` dice algo más preciso, gana ella.
- **Dónde está:** `src-tauri/src/ytdlp/errors.rs`, `probe_args` en `src-tauri/src/ytdlp/args.rs`, `test_argv` en `src-tauri/src/auth/cookies.rs`.

## La prueba de cookies aprobaba lo que YouTube rechazaba

- **Síntoma:** **Probar cookies** decía «Las cookies funcionan» aunque YouTube pidiera confirmar que no eres un bot, limitara la conexión o hubiera cerrado la sesión.
- **Causa:** la prueba usa `--ignore-no-formats-error` para no culpar a las cookies cuando falta Node.js. Con esa opción, yt-dlp convierte el rechazo en un aviso y sale con código 0; la sesión caducada nunca pasa de aviso, porque el video de prueba es público. ymd solo miraba el código de salida.
- **Solución:** cuando yt-dlp sale con 0, `refusal` lee sus avisos. Es un rechazo si la sesión caducó, o si no quedó ningún formato y un aviso explica por qué. Un 429 suelto no cuenta si el video se puede reproducir.
- **Dónde está:** `test_url` y `refusal` en `src-tauri/src/auth/cookies.rs`; muestras en `src-tauri/tests/fixtures/stderr/cookie_test/`.

## Los subtítulos de un video podían ser una traducción

- **Síntoma:** ninguno; se evitó al diseñar **Transcribir**.
- **Causa:** YouTube ofrece más de cien idiomas en `automatic_captions`, y casi todos son traducciones automáticas de los demás. Pedir `es` en un video en inglés devuelve texto que nadie dijo. Además, un video doblado tiene una pista original por cada doblaje.
- **Solución:** solo cuentan las pistas de `subtitles` en el idioma hablado y las automáticas que terminan en `-orig`. Con varias `-orig` y sin saber el idioma, ymd pide elegirlo.
- **Dónde está:** `choose` en `src-tauri/src/transcribe/captions.rs`.

## Los datos de un video podían llevar las cookies al disco

- **Síntoma:** ninguno; se evitó al diseñar **Transcribir**.
- **Causa:** yt-dlp puede partir de los datos de una consulta anterior (`--load-info-json`), y así no pregunta dos veces al sitio. Pero la salida de `-J` incluye las cookies de la sesión y las cabeceras de cada formato, en texto plano.
- **Solución:** la salida completa se queda en memoria. El `info.json` temporal solo lleva la pista elegida, sin `cookies` ni cabeceras de sesión, y se borra al terminar.
- **Dónde está:** `only` y `anonymous` en `src-tauri/src/transcribe/captions.rs`.

## La tarjeta gráfica puede fallar a mitad de una transcripción

- **Síntoma:** ninguno; se evitó al diseñar el **Transcriptor**.
- **Causa:** un controlador gráfico puede fallar, quedarse sin memoria, colgarse o cerrar el programa sin aviso. Con el mismo archivo, el procesador sí termina.
- **Solución:** si el programa dice que falló la gráfica, o muere o se cuelga mientras la usaba, ymd descarta lo recibido y lo intenta una vez más con `--backend cpu`. Se da por colgado si pasa 2 minutos sin cargar el modelo o 5 sin avanzar; el tiempo que el equipo está suspendido no cuenta. No lo repite si ya estaba en el procesador ni si lo cancelaste.
- **Dónde está:** `transcribe` y `attempt` en `src-tauri/src/transcribe/engine.rs`, y `Patience` en `src-tauri/src/addon/program.rs`.

## Los subtítulos salían antes que la voz

- **Síntoma:** en un video cuyo audio empieza 2,7 s después de la imagen, el `.srt` iba 2,7 s adelantado. Lo encontró una revisión, antes de publicarlo.
- **Causa:** el Transcriptor recibe muestras sin tiempos, y FFmpeg no pone silencio donde el archivo no tiene audio, ni al principio ni en un corte.
- **Solución:** el filtro `aresample=async=1:first_pts=0` rellena esos huecos.
- **Dónde está:** `samples` en `src-tauri/src/addon/media.rs`. La prueba `real_ffmpeg_keeps_the_times` usa el FFmpeg real y se ejecuta a mano.

## Cancelar no detenía una instalación si cambiaba la carpeta

- **Síntoma:** al cambiar la carpeta de herramientas mientras se instalaba una, **Cancelar** no hacía nada y la descarga seguía hacia la carpeta anterior. Lo encontró una revisión.
- **Causa:** cada carpeta tiene su propio `DepsManager`, y el aviso de cancelar iba al nuevo.
- **Solución:** cambiar la carpeta cancela lo que se instalaba en la anterior, y el informe se pide siempre a la actual.
- **Dónde está:** `settings_set` en `src-tauri/src/commands/settings.rs` y `announce` en `src-tauri/src/commands/deps.rs`.

## El nombre del archivo no llevaba el idioma

- **Síntoma:** `Conferencia.srt` en lugar de `Conferencia.es.srt` al transcribir en el equipo con **Detectar**.
- **Causa:** el modelo entiende 25 idiomas, pero no dice cuál oyó. Preguntárselo a otro modelo de voz acierta menos de nueve veces de cada diez.
- **Solución:** no se adivina. El idioma solo se escribe si lo dice el sitio, lo eliges tú o lo reconoce el Traductor, que lo ve en el texto.
- **Dónde está:** `speaks` en `src-tauri/src/deps/transcriber.rs` y `listen` en `src-tauri/src/transcribe/mod.rs`.

## Traducir subtítulos uno a uno rompía las frases

- **Síntoma:** ninguno; se evitó al diseñar el **Traductor**.
- **Causa:** un subtítulo suele ser media frase. Traducido suelto pierde el sentido, y el orden de las palabras cambia de un idioma a otro. Además, los automáticos de YouTube a veces llegan sin puntos ni mayúsculas.
- **Solución:** se juntan hasta completar la frase, se traduce entera y se reparte en su mismo tramo. Si el texto no tiene puntuación y el Transcriptor está instalado, se escucha el audio, porque él sí la pone.
- **Dónde está:** `src-tauri/src/transcribe/sentences.rs` y `hears_better` en `src-tauri/src/transcribe/mod.rs`.

## Una traducción pasaba por ser el original

- **Síntoma:** con un video ya traducido, pedir su propio idioma ofrecía reemplazar el original por la traducción de su traducción. Y si volvías a transcribirlo, la siguiente traducción salía de otra traducción. Lo encontraron la prueba real y una revisión, antes de publicarlo.
- **Causa:** el Catálogo recordaba el último texto, y ymd deducía el original por la fecha de los archivos. Reemplazar uno le da fecha nueva.
- **Solución:** el Catálogo recuerda el original, y una traducción no lo cambia. La fecha solo decide qué abre **Abrir texto**.
- **Dónde está:** `earlier` y `last` en `src-tauri/src/transcribe/files.rs`, y `text` de `Ready` en `src-tauri/src/transcribe/mod.rs`.

## TikTok mezcla traducciones automáticas con los subtítulos

- **Síntoma:** ninguno; lo encontró una revisión.
- **Causa:** yt-dlp los pone todos en `subtitles`, donde los demás sitios solo tienen los que hizo una persona, y no dice cuáles son.
- **Solución:** en TikTok y Douyin no se usan como traducción. Traduce el Traductor.
- **Dónde está:** `mixes_machines` en `src-tauri/src/transcribe/captions.rs`.

## Reemplazar los dos idiomas a la vez fallaba

- **Síntoma:** al pulsar **Reemplazar** con el original y la traducción, `Este archivo ya existe`. Lo encontró una prueba, antes de publicarlo.
- **Causa:** cada archivo se escribe primero con un nombre temporal, que solo llevaba la extensión. Con dos idiomas hay dos `.srt`.
- **Solución:** el nombre temporal lleva el número del archivo.
- **Dónde está:** `replace` en `src-tauri/src/addon/files.rs`.

## Cerrar el Separador dejaba trabajando a la tarjeta gráfica

- **Síntoma:** si algo terminaba `ymd-separate` a la fuerza, su motor gráfico seguía solo unos minutos, con la carpeta temporal abierta. Lo encontró una revisión, antes de publicarlo.
- **Causa:** **Mejor** usa un segundo programa, hijo del primero, y al morir el padre un hijo no se entera.
- **Solución:** el motor escucha una tubería que solo el padre mantiene abierta; cuando se cierra, termina. Al cancelar, ymd cierra además el árbol de procesos.
- **Dónde está:** `engine/leash.cpp` en [ymd-separate](https://github.com/galexbh/ymd-separate) y `run` en `src-tauri/src/addon/program.rs`.

## La carátula se perdía en Opus y se duplicaba en MKV

- **Síntoma:** ninguno en una versión publicada. Lo de Opus se evitó al diseñar el **Separador**; lo de MKV lo encontró una revisión.
- **Causa:** cada formato la lleva a su manera. Ogg, dentro de una etiqueta que FFmpeg no escribe. Matroska, como un archivo adjunto, y al copiarla FFmpeg la convierte en una segunda pista de video.
- **Solución:** ymd saca la imagen. Para Opus arma la etiqueta `METADATA_BLOCK_PICTURE` y se la pasa a FFmpeg en un archivo, porque en los argumentos no cabría. Para MKV la adjunta otra vez con `-attach`.
- **Dónde está:** `picture`, `block` y `karaoke` en `src-tauri/src/separate/media.rs`. La prueba `real_ffmpeg_keeps_everything_but_the_sound` usa el FFmpeg real y se ejecuta a mano.

## Una pregunta al final podía costar media hora

- **Síntoma:** ninguno; se evitó al diseñar **Separar voz**.
- **Causa:** Transcribir pregunta por los archivos que ya existen cuando ya tiene el resultado. Separar tarda minutos, y descartarlo entonces sería tirar ese trabajo.
- **Solución:** los nombres se conocen antes de empezar, así que se pregunta antes. Si un archivo aparece mientras tanto, se vuelve a preguntar al final: nunca se reemplaza sin ese clic.
- **Dónde está:** `Separations::run` y `resolve` en `src-tauri/src/separate/mod.rs`.

## Reemplazar valía para archivos que la pregunta no nombró

- **Síntoma:** ymd preguntaba por un archivo y, si otro aparecía antes de guardar, los reemplazaba a los dos. Lo encontró una revisión. En **Transcribir** estaba desde la 0.13.0, mientras la pregunta seguía sin responder.
- **Causa:** la respuesta se guardaba como un sí para toda la ejecución.
- **Solución:** el sí guarda los nombres de la pregunta. Si al guardar hay otro archivo en medio, no se toca ninguno y se vuelve a preguntar. Y una separación cancelada en el último momento tampoco reemplaza nada.
- **Dónde está:** `put` en `src-tauri/src/addon/files.rs`.

## Dos videos con el mismo título se quedaban en uno

- **Síntoma:** ninguno; se evitó al quitar el identificador del nombre predeterminado.
- **Causa:** sin `%(id)s` en la plantilla, yt-dlp ve el archivo del primer video y da el segundo por descargado, sin error. A la vez, los dos escriben en el mismo sitio.
- **Solución:** yt-dlp siempre trabaja con ` [%(id)s]` en el nombre. Al terminar, ymd lo quita solo si el nombre limpio está libre; si no, el archivo conserva el identificador. El nombre se reserva creándolo en exclusiva, así dos descargas no pueden tomar el mismo.
- **Dónde está:** `marks_id` en `src-tauri/src/ytdlp/args.rs`, `settle_name` en `src-tauri/src/jobs/run.rs` y `src-tauri/src/jobs/names.rs`.

## Reanudar descargas sin guardar secretos

- **Síntoma:** al cerrar ymd con descargas a medias, se perdían; guardarlas tal cual habría dejado contraseñas de video o códigos 2FA en disco.
- **Causa:** el trabajo vivía solo en memoria, y su archivo parcial dependía de una carpeta temporal por trabajo.
- **Solución:** la tabla `pending_jobs` guarda cada trabajo sin terminar con su mismo id, así **Reanudar** reutiliza `tmp/<id>` y yt-dlp sigue desde sus `.part`. Las que usaron un secreto solo guardan `needs_secret` y no se reanudan automáticamente.
- **Dónde está:** `src-tauri/src/jobs.rs`, `src-tauri/src/history.rs`.

## Reanudar podía dar por terminado un archivo a medias

- **Síntoma:** al detener yt-dlp en mal momento y reanudar, la descarga acababa como **Archivado** con una canción cortada o un video dañado. Comprobado con yt-dlp 2026.12.22.
- **Causa:** yt-dlp toma por terminado cualquier archivo que ya exista con el nombre final, y hay tres que deja a medias:
  - **Audio convertido:** FFmpeg escribe directamente en `X.mp3`, y su original `X.webm` solo se borra al final.
  - **Copia entre discos:** si la carpeta de salida está en otro disco, mover es copiar. En Windows la copia a medias ya tiene el tamaño completo, con ceros en lo que falta, así que comparar tamaños no la detecta.
  - **`.part` de aria2c:** se llena por varios sitios a la vez. Si después sigue el descargador de yt-dlp, continúa desde el final y deja los huecos.
- **Solución:** antes de volver a lanzar yt-dlp, `prepare` borra el audio que aún tiene su original al lado, la copia a medias y el `.part` con su `.aria2` cuando ya no se usa aria2c. Una copia solo cuenta como a medias si cada byte es igual al del original o es cero: un archivo distinto no se toca. La copia a medias también se borra al cancelar y cuando la descarga falla.
- **Lo que no hace falta tocar:** al unir video y audio, FFmpeg escribe en un archivo temporal, y una miniatura cortada se vuelve a bajar.
- **Dónde está:** `src-tauri/src/jobs/tmp.rs`.

## Una lista reanudada volvía a procesar lo que ya tenía

- **Síntoma:** al reanudar una lista, yt-dlp analizaba y etiquetaba otra vez cada elemento guardado.
- **Causa:** sin **Saltar lo ya descargado**, yt-dlp no sabe qué elementos terminó.
- **Solución:** ymd anota cada elemento en `tmp/<id>/saved.txt` después de registrarlo en el Catálogo, y al reanudar entrega una copia (`skip.txt`) como `--download-archive`. Es una copia porque yt-dlp añade líneas antes de que ymd registre el archivo: si se detuviera en ese instante, el elemento quedaría fuera del Catálogo. Por lo mismo, al detener una descarga se leen los `YMD_FILE` que yt-dlp ya había impreso.
- **Dónde está:** `note_saved` en `src-tauri/src/jobs/tmp.rs`, `save_last_files` en `src-tauri/src/jobs/run.rs`.

## Una descarga en pausa no está terminada

- **Síntoma:** ninguno; se evitó al diseñar la pausa.
- **Causa:** `RunGuard` marcaba como fallida cualquier descarga cuya ejecución acabara sin un estado final, y una pausa acaba así. Mirar el estado tampoco sirve: al soltarse el guardián, la descarga puede estar reanudada y en marcha.
- **Solución:** cada ejecución anota en `settled` que cerró bien su descarga. Pausar y cancelar se deciden bajo el mismo bloqueo (`park`), y cancelar gana.
- **Dónde está:** `src-tauri/src/jobs/run.rs`.

## El minificador de producción rechazaba un selector CSS

- **Síntoma:** la animación de apertura de las listas desplegables funcionaba en desarrollo, pero no pasaba por el minificador de CSS de producción.
- **Causa:** el minificador de CSS no acepta `::picker(select):popover-open`.
- **Solución:** el estado abierto se escribe con `:open` sobre el `select` (`.select:open::picker(select)`).
- **Dónde está:** `src/ui/Field.module.css`.

## La ventana perdía su tamaño al cambiar una opción en un solo sistema

- **Síntoma:** al poner `decorations: false` solo en Windows, la ventana dejaría de tener título, tamaño y tamaño mínimo.
- **Causa:** Tauri combina `tauri.windows.conf.json` con `tauri.conf.json` como un JSON Merge Patch, y un merge patch reemplaza las listas enteras: `app.windows` es una lista.
- **Solución:** cada archivo de plataforma repite el objeto completo de la ventana, y un test comprueba que solo difieren en lo que toca a ese sistema.
- **Dónde está:** `src-tauri/tauri.windows.conf.json`, `src-tauri/tauri.macos.conf.json`, `src/app/__tests__/windowConfig.test.ts`.

## Las capturas de la extensión hablaban con el ymd instalado

- **Síntoma:** `pnpm ext:shots` dejaba avisos `cookie sync finished` en el registro del ymd del propio equipo.
- **Causa:** la extensión sincroniza al instalarse. Con la `key` del manifiesto conserva su ID fijo, que el puente instalado acepta aunque el navegador sea un Chromium de pruebas. ymd rechazó los envíos porque iban vacíos.
- **Solución:** el script quita la `key` de su copia: con otro ID, el puente la rechaza. Haz lo mismo en cualquier script que cargue `extension/dist`. Los e2e registran su propio puente falso y restauran el anterior al terminar.
- **Dónde está:** `extension/scripts/store-shots.mjs`, `extension/e2e/extension.spec.ts`.
