# Usar tus propios archivos

Agrega al Catálogo un audio o un video que ya está en la PC, sin haberlo descargado con ymd, y usa con él lo mismo que con los demás: **Transcribir**, traducir, **Separar voz**, **Cantar** y **Enviar a Telegram**. ymd solo lo anota: no lo mueve, copia, renombra ni borra.

Aprobada el 2026-12-31. Lo que lleva archivo y línea se leyó en `fa873e5`. Lo que dice «probado» se ejecutó con FFmpeg 9.1 o Rust en Windows. Lo que dice «(supuesto)» no se comprobó. Las pruebas de las tablas son las que hay que escribir, salvo las marcadas «ya existe».

## La decisión: una entrada del Catálogo

|               | a) Entrada del Catálogo, sin enlace                                                                           | b) Abrirlo una sola vez                                                     |
| ------------- | ------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------- |
| Lo que ya hay | Sirve tal cual: todo recibe un `item_id`, y con él se siguen los trabajos, se cancelan y se avisan en la fila | Hace falta una segunda vía en los cuatro trabajos, sus avisos y sus pruebas |
| Karaoke       | La canción es de su entrada (`history.rs`, v7)                                                                | No tiene dónde quedarse: se prepararía cada vez                             |
| Telegram      | Los botones del chat buscan la entrada (`telegram/chat/menu.rs:288`)                                          | Sin botones                                                                 |
| Reabrir ymd   | El archivo y lo que se hizo con él siguen ahí                                                                 | Se pierde                                                                   |
| En contra     | El Catálogo mezcla lo descargado con lo propio                                                                | —                                                                           |

**Se hace la a).** Es menos código y es lo que se espera de un catálogo: anotar no toca el archivo. Ya ocurre así con las descargas: `delete`, `clear` y `clear_missing` (`history.rs:591`, `597`, `609`) solo borran filas, y ninguna función de ymd borra el archivo de una entrada. Lo único que se va con ella es la carpeta de su canción de Karaoke, que es de ymd (`karaoke/mod.rs:666`).

## Comportamiento

| #   | Requisito                                                                                                                                                                                                                                                                                                                                      | Prueba                                                                                                   |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| F1  | **Agregar archivos**, arriba en el Catálogo y también cuando está vacío, abre el diálogo del sistema. Se pueden elegir varios. Cerrarlo no cambia nada                                                                                                                                                                                         | `ownFiles.test.tsx`, `own-files.spec.ts`                                                                 |
| F2  | Cada archivo queda como una entrada, la primera de la lista. El título sale de sus etiquetas («Artista - Título», o solo el título) y, si no las tiene, de su nombre. Es video si tiene imagen y no es la carátula; uno sin sonido también entra                                                                                               | `the_title_comes_from_the_tags_or_the_name`, `a_cover_is_not_a_video`                                    |
| F3  | El original no se toca nunca: ni al agregarlo, ni al trabajar con él, ni con **Borrar del catálogo**, **Vaciar catálogo** o **Limpiar faltantes**                                                                                                                                                                                              | `the_original_is_never_touched`: mismos bytes y misma fecha después de todo                              |
| F4  | La misma ruta dos veces es una sola entrada, también si se agrega dos veces a la vez: se busca y se anota en una transacción. Si ya estaba, también como descarga, no cambia: ymd dice «Ya estaba en el Catálogo» y lo busca                                                                                                                   | `the_same_file_is_one_entry`                                                                             |
| F5  | Lo que no se puede agregar sale en un solo aviso, con cada motivo una vez y los nombres de sus archivos, hasta cinco («… y 12 más»). Se queda hasta que se cierra. Los demás se agregan                                                                                                                                                        | `what_is_refused_does_not_stop_the_rest`                                                                 |
| F6  | El menú ⋯ no tiene **Volver a descargar**. En la columna **Preajuste** dice «Archivo tuyo», y en **N.º**, «—»                                                                                                                                                                                                                                  | `ownFiles.test.tsx`                                                                                      |
| F7  | **Transcribir** no ofrece **Usar los subtítulos del sitio si los hay** ni habla del sitio: va directo al Transcriptor. Traducir funciona igual que hoy. En un sistema sin Transcriptor, **Transcribir** solo sale si ya hay un texto que traducir o que poner en el video                                                                      | `ownFiles.test.tsx`, `an_own_file_asks_no_site`                                                          |
| F8  | **Cantar** ofrece **Buscar la letra** (en LRCLIB), **Pegar la letra** y el borrador. Si dura más de 20 minutos lo dice al abrir el diálogo, antes de elegir la letra o descargar algo                                                                                                                                                          | `a_long_song_is_told_before_anything`                                                                    |
| F9  | **Enviar a Telegram** funciona igual. En el chat, debajo del archivo solo sale **Otros formatos**: **Video** y **Música** necesitan el enlace                                                                                                                                                                                                  | `an_own_file_has_only_other_formats`                                                                     |
| F10 | Los resultados van junto al original, con los nombres de siempre. Si la carpeta no acepta archivos, lo dice antes de trabajar. Es un aviso temprano, no una garantía: la carpeta puede llenarse o desconectarse después, y los errores de hoy al guardar siguen ahí                                                                            | `a_folder_that_takes_no_files_is_told_first`                                                             |
| F11 | Si ya hay archivos con esos nombres, la pregunta de siempre: nada se reemplaza sin un sí. **Un archivo que está en el Catálogo no se reemplaza nunca**, ni con un sí: ymd dice cuál es y no hace el trabajo. Sin esto, separar `tema.mp3` podría borrar un `tema (voz).mp3` tuyo                                                               | Ya existe: `files_in_the_way_are_asked_about_first`. Nueva: `a_result_never_takes_the_place_of_an_entry` |
| F12 | Sin FFmpeg no se abre el diálogo: el aviso ofrece **Instalar ffmpeg**                                                                                                                                                                                                                                                                          | `without_ffmpeg_nothing_is_picked`                                                                       |
| F13 | Soltar archivos sobre la ventana hace lo mismo que el botón y lleva al Catálogo, y una señal lo dice al arrastrarlos. Con un diálogo abierto, en los primeros pasos o mientras se canta no hace nada, y lo soltado se olvida. Un enlace se ignora. Con un álbum abierto en pantalla van también a él, y la señal dice cuál (`albumes.md`, F11) | `ownFiles.test.tsx`, `what_is_dropped_waits_for_the_window`                                              |

**Fuera de alcance:** carpetas enteras, vigilar una carpeta, la carátula en la lista (sale el icono de audio o video), editar el título, cantarla en una sala en línea (los demás no podrían encontrarla; ymd ya lo explica, `rooms/copies.rs:55`), abrir un archivo desde el Explorador con ymd y mandarle archivos al bot.

**Límites conocidos:**

- Lo que ya está separado se reconoce por el nombre (`separate/names.rs:103`). Si ya tenías un `canción (voz).mp3` hecho con otro programa, ymd lo da por suyo. Con archivos propios pasará más.
- Si mueves el archivo, la entrada queda como **Archivo movido o borrado**. Al agregarlo otra vez es una entrada nueva, y la canción de Karaoke se queda en la vieja.
- Un `.webm` grabado por un navegador puede no decir cuánto dura (supuesto). Hoy ya fallaría en todos los add-ons (`addon/media.rs:103`), así que se rechaza al agregarlo.
- Si descargas después un video que cae en la misma ruta, su entrada reemplaza a la tuya: se pierden la canción de Karaoke y el aviso de que ya tiene texto, aunque los archivos siguen ahí (`history/songs.rs:329`). Con la plantilla de ymd solo pasa si tu archivo ya se llama `Título [id].ext`.
- Una versión anterior de ymd abre el Catálogo y ve tus archivos como descargas. Le sale **Volver a descargar**, que responde que falta el enlace (`jobs.rs:330`), y **Transcribir** intenta primero los subtítulos del sitio y luego sigue. No se pierde nada. Subir la versión del Catálogo sería peor: la anterior no podría abrirlo.
- Dos rutas al mismo archivo, por ejemplo con un enlace simbólico, son dos entradas.
- Los textos no acortan el nombre como lo hace el Separador (`transcribe/files.rs:36`): con uno de unos 250 caracteres no se pueden guardar.

## Seguridad

| #   | Requisito                                                                                                                                                                                                                                                                                                                                                  | Prueba                                                                            |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| S1  | Para agregar archivos, la ventana nunca dice una ruta. El diálogo lo abre Rust, y lo que se suelta lo recibe Rust. Los comandos nuevos solo reciben el número del álbum abierto, y `capabilities/` no cambia                                                                                                                                               | `windowConfig.test.ts`, `commands_take_no_path`                                   |
| S2  | Un archivo que por dentro es una lista no se abre: `-protocol_whitelist file` y una lista cerrada de formatos en cada lectura de un original, también de las descargas. Las opciones van justo antes del `-i` del original y de ninguno más, porque el Separador lee tres entradas en una misma orden (`separate/media.rs:270`) y las otras dos son de ymd | `a_list_in_disguise_is_not_opened` (FFmpeg real), `every_read_says_what_it_takes` |
| S3  | La extensión y el contenido tienen que ser de audio o video, los dos. Un `.exe` llamado `.mp3` es, para FFprobe, un MP3 de un segundo: solo lo cree por el nombre, y lo dice (`probe_score` de 1; uno de verdad tiene 25 o más). Eso se rechaza. Así **Abrir archivo** nunca ejecuta un `.bat` o un `.exe` que por dentro parezca un MP3                   | `only_sound_and_video_get_in`                                                     |
| S4  | Solo un archivo normal con ruta absoluta y que se pueda escribir como texto. Ni carpetas, ni `NUL`, ni `\\.\…`, ni tuberías                                                                                                                                                                                                                                | `a_device_is_not_a_file`                                                          |
| S5  | Lista de argumentos, nunca una consola, y `file:` delante del nombre. Uno que empiece por `-` o lleve `:` o `%03d` es solo un nombre                                                                                                                                                                                                                       | Ya existe: `names_are_only_names`. Se amplía con esos                             |
| S6  | Sin enlace, nada pregunta a un sitio: ni yt-dlp ni las cookies se usan. `url` pasa a ser opcional en Rust y en TypeScript, y el compilador obliga a decidir en cada sitio                                                                                                                                                                                  | `an_own_file_asks_no_site`: el yt-dlp falso no arranca                            |
| S7  | Un archivo que solo está en la nube (OneDrive) no se lee, porque leerlo lo descarga. ymd lo dice y no lo agrega                                                                                                                                                                                                                                            | `a_file_in_the_cloud_is_not_read`                                                 |
| S8  | 50 archivos por vez y 30 s cada uno. Si uno no responde, los que siguen no se intentan. Del archivo solo se piden título, artista, duración y pistas; el título se limpia y se corta a 256 caracteres                                                                                                                                                      | `there_is_a_limit_of_files`, `a_disk_that_does_not_answer_stops_there`            |
| S9  | Los registros guardan cuántos se agregaron y el código de cada rechazo, sin nombre ni ruta                                                                                                                                                                                                                                                                 | Revisión                                                                          |
| S10 | **Un resultado sin permiso no reemplaza nada, ni aunque el archivo aparezca en el último momento.** Hoy se mira y después se renombra (`addon/files.rs:142` y `148`), y en medio puede llegar otro. Lo que nadie aprobó reemplazar se publica con una operación que falla si ya hay algo                                                                   | `what_arrives_at_the_last_moment_stays`                                           |
| S11 | Un enlace simbólico se sigue, porque lo eligió la persona, y el resultado va junto al enlace. Un `.lnk` se rechaza por S3. Un enlace puesto donde iría un resultado no se sigue                                                                                                                                                                            | Lo último ya existe, en `addon/files/tests.rs`                                    |

### Por qué hace falta S2

Probado con archivos hechos a propósito y los mismos argumentos que usa ymd:

| Archivo                                                                                                                             | Hoy                                             | Con las dos listas        |
| ----------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------- | ------------------------- |
| `.mp3` que por dentro es una lista `ffconcat` con el nombre de otro archivo de su carpeta, o de una de dentro                       | **FFmpeg abre el otro archivo** y saca su audio | «Format not on whitelist» |
| Esa lista con una ruta completa, con `..` o con una dirección `http://`                                                             | La rechaza: «Unsafe file name»                  | «Format not on whitelist» |
| `.mp3` que por dentro es una lista HLS                                                                                              | La rechaza por la extensión                     | Igual                     |
| Un `.m3u8` con el nombre de otro archivo                                                                                            | Abre la lista y falla al leer el tramo          | «Format not on whitelist» |
| Una imagen PNG llamada `.mp4`                                                                                                       | La abre como imagen, sin duración               | «Format not on whitelist» |
| MP4, M4A, M4B, MOV, 3GP, MKV, MKA, WebM, MP3, FLAC, OGG, Opus, WAV, AAC, AVI, WMV, WMA, TS, MPG, FLV, AIFF, AC-3, E-AC-3, AMR y CAF | Se leen                                         | Se leen los 25            |

El daño posible hoy es pequeño: en las pruebas, FFmpeg no dejó salir de esa carpeta. Las listas no limitan rutas ni enlaces simbólicos; lo que impiden es que un archivo elija a otro. Pero es una puerta que ya está abierta para las descargas, y con archivos de cualquier origen se usa más. No basta con mirar al agregar: el archivo puede cambiar después, y por eso las listas van en cada lectura.

La lista es la constante `FORMATS` de `addon/media.rs`: además de esos, lleva los que yt-dlp puede guardar (MP2, DTS, AU, APE, WavPack, TTA, Shorten, RealMedia, MXF y SWF). MOV puede apuntar a archivos de fuera; FFmpeg lo trae apagado (`enable_drefs`, `false`).

### Rutas que hoy da la ventana

| Quién                                        | Cómo se comprueba                                                                      | Qué permite                      |
| -------------------------------------------- | -------------------------------------------------------------------------------------- | -------------------------------- |
| `enqueue.outputDir`, carpetas de **Ajustes** | Que no esté vacía (`jobs.rs:341`)                                                      | Escribir descargas ahí           |
| `binDir`                                     | Absoluta y en este equipo (`settings.rs:437`)                                          | Ejecutar las herramientas de ahí |
| `revealItemInDir`, del complemento           | Nada                                                                                   | Mostrarla en el Explorador       |
| `diagnostics_export`, personajes de Karaoke  | Rust abre el diálogo (`commands/karaoke.rs:231`): «The window never says where one is» | Solo lo que elige la persona     |

Ninguna deja a la ventana leer un archivo. **Agregar archivos** sigue el último modelo, no el de `dialog:allow-open`: con ese permiso la ruta pasaría por la ventana y habría que creerle.

## Rendimiento

P1 a P3 se midieron con `real_ffmpeg_tells_the_files_apart`, el FFmpeg que instala ymd y un SSD NVMe.

Todo lo que toca el disco va fuera del hilo de la ventana, también mirar si existe y probar la carpeta. Una red que no contesta puede tardar más de 30 s: ymd deja de esperar, aunque el sistema siga intentándolo.

| #   | Requisito                                                                  | Meta, a medir                                                                |
| --- | -------------------------------------------------------------------------- | ---------------------------------------------------------------------------- |
| P1  | Agregar un archivo de un disco local                                       | 1 s. **Medido: 90 ms**                                                       |
| P2  | Agregar 50                                                                 | 10 s, sin congelar la ventana. **Medido: 3,4 s**                             |
| P3  | El tamaño no cuenta: no se copia, ni se lee entero, ni se calcula una suma | 10 GB tardan como 10 MB. **Medido: 99 y 114 ms en MP4, 106 y 105 ms en MP3** |
| P4  | En espera                                                                  | Nada nuevo: ni vigilar carpetas, ni procesos, ni conexiones                  |
| P5  | Dependencias e instalador                                                  | Ninguna dependencia nueva, 30 KB como mucho                                  |
| P6  | Las dos listas de S2                                                       | Sin diferencia apreciable en los tiempos de cada add-on                      |

## Dónde quedan los resultados

Junto al original, como hoy. **No** hay carpeta de reserva: ymd encuentra lo que hizo por su nombre y en esa misma carpeta (`transcribe/files.rs:88`, `separate/names.rs:103`), y el chat de Telegram solo envía lo que está ahí.

| Caso                                                | Qué pasa                                                                                                                                                                                                                                             |
| --------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Carpeta de solo lectura, un CD, una red sin permiso | Hoy se sabe al guardar, tras minutos de trabajo. Se comprueba al empezar **Transcribir** y **Separar voz**, creando y borrando un archivo vacío. **Cantar** y **Enviar a Telegram** no escriben ahí y siguen funcionando                             |
| Memoria USB                                         | Los temporales van en `tmp/` de ymd. Si se desconecta, termina en «El archivo cambió o ya no está». Sin conectar, **Limpiar faltantes** conserva la entrada (`history.rs:622`). En FAT, que no admite enlaces duros, se copia (`addon/files.rs:172`) |
| Red                                                 | Lo mismo. A cada unidad se le pregunta una vez por página                                                                                                                                                                                            |
| OneDrive, en la PC                                  | Normal. OneDrive subirá los resultados, como todo lo de esa carpeta                                                                                                                                                                                  |
| OneDrive, solo en la nube                           | S7. Si Windows lo libera después de agregarlo, FFmpeg espera la descarga y puede pasar de los 30 s (supuesto)                                                                                                                                        |
| `clase.mp3` y `clase.mp4` en la misma carpeta       | Los dos quieren `clase.es.txt`: sale la pregunta                                                                                                                                                                                                     |
| Una película con su `película.es.srt`               | Igual. Es tuyo y solo se reemplaza con un sí                                                                                                                                                                                                         |
| Rutas de más de 260 caracteres                      | Probado con 341: FFprobe la lee. Ese equipo tiene activadas las rutas largas de Windows; sin ellas, no se probó                                                                                                                                      |

## Cómo está hecho

### Lo que necesita una entrada y lo que no hay

De las columnas obligatorias (`history.rs:33`), faltan dos: `url` y `preset_name`. Se guardan vacías. **No hay migración**, por dos razones: un ymd anterior no abre un Catálogo con una versión mayor (`history.rs:116`), y un `url` vacío ya solo puede ser un archivo propio, porque ninguna descarga entra sin enlace (`jobs.rs:330`) y uno vacío de yt-dlp se descarta (`ytdlp/progress.rs:78`).

`seq`, `preset_id`, `extractor`, `video_id` y `thumbnail` quedan en `NULL`, que ya se admite. Con eso, `origin`, `songs_from` y `made_as` no lo encuentran, como debe ser.

| Lugar que hoy supone un enlace                             | Cambio                                                                                                                        |
| ---------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| `transcribe/mod.rs:316`                                    | `use_captions` solo vale si hay enlace. Cubre también al chat, que siempre lo pide (`errands.rs:401`)                         |
| `karaoke/prepare.rs:501` y `526`                           | Como un tramo: no se pregunta al sitio                                                                                        |
| `karaoke/mod.rs:228`                                       | `options` mira la duración antes que nada (F8)                                                                                |
| `telegram/chat/menu.rs:226`, `307` y `441`                 | Solo **Otros formatos**. Pedir otra cosa con un botón alterado responde «Eso ya terminó.»                                     |
| `history.rs:556` y `655`                                   | Hay dos lectores, `Recording` y `HistoryItem`. Los dos convierten el vacío en «sin enlace» con la misma función               |
| `src/ipc/mock/backend.ts:1799`, `TranscribeDialog.tsx:63`  | Buscar y transcribir sin enlace                                                                                               |
| `history.rs:439`, `owned`                                  | Los deja fuera. Si no, `Tema [dQw4w9WgXcQ].mp4` haría creer en **Recibir** que ese video ya se descargó (`history.rs:458`)    |
| `history.rs:759`, `haystack`                               | Sin número. Si no, buscar «0» los encontraría a todos                                                                         |
| `CatalogScreen.tsx:620` y `683`                            | Sin **Volver a descargar**                                                                                                    |
| `CatalogScreen.tsx:438` y `842`, `SeparationNotice.tsx:78` | El aviso de un error no ofrece **Abrir en el navegador**. Es lo único que hoy abre el enlace: el menú no tiene «Abrir página» |

### Módulos

- **`addon/media.rs`**: `source(file)` da los argumentos para leer un original, con las dos listas y `file:`. Lo usan todas las lecturas: aquí, en `separate/media.rs`, `telegram/media.rs` y `telegram/captions.rs`. También `look(file)`, que dice título, artista, duración, imagen y si hay sonido, o por qué no se puede leer. Las etiquetas de la pista solo cuentan en Ogg, que las guarda ahí: en los demás son el nombre de la pista. Telegram lo usa, y sigue sin esos datos si falla. `EXTENSIONS` son las 47 extensiones que entran.
- **`addon/files.rs`**: `accepts(dir)`, si la carpeta admite archivos, y la publicación que no reemplaza (S10). `Transcripts` y `Separations` lo miran antes de su turno.
- **`app/own.rs`**: `App::add_picked(ask)` mira que haya FFmpeg antes de abrir el diálogo, y `App::add_files(paths)` comprueba (S3, S4, S7), pregunta a FFprobe de uno en uno y anota.
- **`history.rs`**: `History::add_own`, que busca antes la misma ruta, sin distinguir mayúsculas en Windows.
- **`src-tauri/src/commands/history.rs`**: abre el diálogo, con el filtro de extensiones, y llama a `add_files`.
- **`src-tauri/src/shell.rs`**: `WindowEvent::DragDrop` da las rutas a `App::files_over` y `App::files_dropped`, que las guarda y avisa, igual que un enlace del navegador espera en `PendingUrl`. En Linux un enlace llega como si fuera una ruta, y por eso solo cuentan las completas. En Windows, Tauri rechaza todo lo que no sea un archivo.
- **`src/app/DropFiles.tsx`**: pinta la señal, decide si se puede agregar y pide lo soltado o lo olvida. Lo que se suelta mientras se agrega otra cosa también se agrega, y los avisos de una no quitan los de la otra.

La nube se reconoce en Windows por el atributo `FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS`, que la biblioteca estándar da sin leer el archivo ni `unsafe`. `RECALL_ON_OPEN` no sirve: solo sale al listar una carpeta, y al preguntar por un archivo su número es el de `FILE_ATTRIBUTE_EA`, que lleva cualquiera con atributos extendidos. Falta probarlo con un archivo real de OneDrive. En macOS, iCloud queda fuera.

### Contrato IPC

```
HistoryItem.url       string | null     null: archivo propio
KaraokeOptions.site   boolean           si hay un sitio al que preguntar: tampoco lo hay para un tramo
FilesAdded            items: HistoryItem[], already: HistoryItem[],
                      refused: { name: string, error: JobError }[]
ErrorCode             + "in_catalog" | "not_media" | "file_damaged" | "file_in_cloud"
                      | "too_many_files" | "disk_unreachable"

files_add(album)          → FilesAdded | null   null: cerró el diálogo
files_add_dropped(album)  → FilesAdded          lo último que se soltó, una vez
files_forget_dropped()                      lo soltado no se va a agregar
files://over          boolean               hay archivos encima de la ventana
files://dropped       sin datos
```

| Código                           | Título                                            | Qué hacer                                                                          |
| -------------------------------- | ------------------------------------------------- | ---------------------------------------------------------------------------------- |
| `in_catalog`, con los nombres    | El resultado reemplazaría un archivo del catálogo | Si ya no lo quieres, bórralo del catálogo y vuelve a intentarlo                    |
| `not_media`                      | No es un audio ni un video que ymd pueda leer     | Elige un archivo de audio o de video                                               |
| `file_damaged`                   | El archivo está dañado o incompleto               | Ábrelo en otro programa para comprobarlo                                           |
| `file_in_cloud`                  | El archivo solo está en la nube                   | En el Explorador, elige «Mantener siempre en este dispositivo» y agrégalo otra vez |
| `too_many_files`                 | Se agregan hasta 50 archivos por vez              | Agrega después los que faltan                                                      |
| `disk_unreachable`               | El disco del archivo no responde                  | Comprueba que esté conectado y vuelve a intentarlo                                 |
| `folder_not_writable`, ya existe | No se puede guardar en la carpeta del archivo     | Se añade: «o copia el archivo a otra carpeta y agrégalo desde ahí»                 |

El aviso de lo rechazado tiene una frase propia para cada código (`catalog.add.why`), con los nombres dentro: «vacaciones.jpg no es un audio ni un video». Uno que no está, o que no se puede leer por permisos, usa `file_changed` y `permission_denied`.

Otros textos que cambian: la descripción del Catálogo («Lo que ymd descargó y lo que tú agregaste»), **¿Vaciar el catálogo?** («Los archivos se quedan en tus carpetas») y **¿Limpiar los faltantes?** («ya no está donde estaba»). **Transcribir** y **Preparar la canción** ganan una versión sin «el sitio».

### Backend de prueba

`src/ipc/mock/backend.ts` gana `setPicked(files | null)`, para lo que elige la persona o si cierra el diálogo, `dragFiles(over)`, `dropFiles(files)` y `setFolderReadOnly(on)`. Cada archivo dice si es audio o video, su duración y si se rechaza. La lista de ejemplo no cambia, y con ella tampoco las capturas de Playwright. En Rust, FFprobe se falsea como en `separations.rs`, y el yt-dlp falso comprueba S6.

## Orden de trabajo

Van en orden: cada uno necesita el anterior, y con cada uno ymd queda completo y se puede publicar. La página del Catálogo en `ymd-web`, en español y en inglés, va enlazada con el 3 y se une al publicar.

| PR                                | Qué lleva                                                                                                                                    | Cómo comprobarlo                                                                                                                                          |
| --------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1. **FFmpeg lee solo su archivo** | S2 y S5, en todas las lecturas. Mejora lo que ya hay, aunque lo demás no se haga                                                             | `pnpm test:rust` y, con `YMD_TEST_FFMPEG`, los 25 formatos y la lista disfrazada. A mano: transcribir, separar, cantar y enviar una descarga de cada tipo |
| 2. **Entradas sin enlace**        | S6, S10, F6 a F11, `url` opcional, la carpeta que se mira antes. Nadie puede crear una todavía: en las descargas solo se notan F8, F10 y F11 | Pruebas con la fila puesta a mano en SQLite. `pnpm check`, `pnpm e2e`                                                                                     |
| 3. **Agregar archivos**           | F1 a F5, F12, S1, S3, S4, S7 a S9, textos y CHANGELOG. Quita «archivos que no estén en el Catálogo» de `separar.md` y `karaoke.md`           | `own-files.spec.ts`, claro y oscuro. A mano, con carpetas de prueba propias: un MP3, un video, uno en OneDrive, una USB y una carpeta de solo lectura     |
| 4. **Soltar en la ventana**       | F13                                                                                                                                          | A mano en Windows y Linux: Playwright no puede soltar archivos del sistema                                                                                |

El 1 es el de más riesgo, porque toca todos los add-ons: un formato raro que hoy funciona y no esté en la lista dejaría de hacerlo. Por eso va primero y solo.

## Decisiones

1. **Los resultados van junto al original**, también en las carpetas de la persona: es lo que ymd ya hace, se encuentran al lado y así reconoce lo hecho.
2. **Los archivos propios van mezclados con las descargas**, con «Archivo tuyo» en **Preajuste**. Si con el uso molesta, un filtro se añade después sin cambiar nada guardado.
3. **Soltar archivos en la ventana va después del botón**: el botón ya lo resuelve todo y soltar es lo único que no se puede probar solo.
