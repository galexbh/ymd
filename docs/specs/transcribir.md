# Transcribir desde el Catálogo

Subtítulos y texto de un archivo ya descargado, con un botón. Salen de dos sitios:

1. **Subtítulos del sitio**, si los tiene y sirven.
2. **Transcriptor**, un programa opcional que convierte la voz en texto en el equipo. Vive en su propio repo, [`ymd-transcribe`](https://github.com/Sakuori/ymd-transcribe), y su `PROTOCOL.md` describe cómo se habla con él.

## Comportamiento

| #   | Requisito                                                                                                                                                                                                                                       | Prueba                                                                                                           |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- |
| F1  | Botón **Transcribir** en cada fila del **Catálogo** con archivo presente                                                                                                                                                                        | `transcribe.test.tsx`                                                                                            |
| F2  | Diálogo con **Idioma hablado**, en **Detectar** de inicio, y **Usar los subtítulos del sitio si los hay**, marcada. Dos clics de principio a fin                                                                                                | `transcribe.test.tsx`                                                                                            |
| F3  | Orden: subtítulos hechos a mano en el idioma hablado; automáticos originales; transcripción en el equipo. Con subtítulos que sirven no arranca el Transcriptor                                                                                  | `captions/tests.rs`, `without_captions_the_transcriber_does_it`, `the_transcriber_only_starts_when_it_is_needed` |
| F4  | Un **Tramo** nunca usa los del sitio. Los demás, solo si la duración difiere 1 s o menos                                                                                                                                                        | `captions_that_do_not_fit_the_file_are_not_used`                                                                 |
| F5  | Video: `.srt` y `.txt`. Audio: solo `.txt`. Se llaman `nombre.es.srt`, o `nombre.srt` si no se sabe el idioma                                                                                                                                   | `the_captions_of_the_site_end_up_next_to_the_video`, `a_song_only_gets_the_text_…`                               |
| F6  | La fila muestra la etapa y el porcentaje, con **Cancelar**. El proceso termina en 4 s como mucho y no deja archivos                                                                                                                             | `canceling_frees_the_turn_and_leaves_nothing`, `canceling_closes_the_transcriber`                                |
| F7  | Al terminar, **Abrir texto** en la fila, aviso en la ventana y aviso del sistema con las reglas de las descargas                                                                                                                                | `transcriptNotice.test.tsx`, `the_text_of_a_download_counts_only_while_…`                                        |
| F8  | Si ya existe un archivo con ese nombre, pregunta al final: **Reemplazar** o **Descartar**. Nunca reemplaza sin ese clic                                                                                                                         | `a_file_of_the_person_is_only_replaced_when_they_say_so`                                                         |
| F9  | Sin subtítulos y sin Transcriptor: muestra el tamaño y **Instalar y seguir**. No descarga nada sin ese clic, y sigue sola al terminar                                                                                                           | `transcribe.test.tsx`, `what_is_missing_is_told_apart`                                                           |
| F10 | **Transcriptor** en **Add-ons**, opcional. Quitarlo borra también su modelo, y antes dice cuánto espacio libera                                                                                                                                 | `addons.test.tsx`, `installs_the_transcriber_with_its_model_and_removes_both`                                    |
| F11 | En un video, casilla **Guardar también el video con los subtítulos puestos**, sin marcar. Guarda otro video al lado, con los subtítulos en la imagen: los traducidos si se eligió **Traducir a**; si no, los originales. El original no se toca | `captioned.test.tsx`, `a_video_gets_its_captions_in_the_picture`, `the_video_has_the_translation`                |
| F12 | Si el archivo ya tiene su texto y no se traduce, el botón dice **Hacer el video** y sale de ese texto, con lo que la persona corrigió. No se escucha otra vez ni se pregunta al sitio                                                           | `captioned.test.tsx`, `a_file_with_its_text_only_gets_the_video`                                                 |
| F13 | El texto se guarda antes. Cancelar el video, o que falle, deja el texto y nada del video, y **Reintentar** solo hace el video                                                                                                                   | `canceling_the_video_leaves_the_text_and_nothing_else`, `a_video_that_fails_leaves_the_text_and_is_tried_alone`  |
| F14 | Se llama `nombre (subtítulos es).mp4`, o `nombre (captions en).mp4` con ymd en inglés, y sin idioma si no se sabe. Si ya existe, pregunta como en F8, y antes de empezar siempre que se sepa el nombre                                          | `picture/tests.rs`, `a_video_in_the_way_is_asked_about_before_working`, `a_video_and_its_text_are_one_question`  |
| F15 | Mismo tamaño y mismos cuadros por segundo, con sus capítulos y etiquetas. El aviso final tiene **Abrir video** y **Abrir carpeta**                                                                                                              | `transcriptNotice.test.tsx` y, con FFmpeg real, `real_ffmpeg_keeps_the_picture_the_sound_and_the_chapters`       |

La traducción tiene su propia spec: [traducir.md](traducir.md).

**Fuera de alcance:** transcribir al descargar, buscar frases, distinguir quién habla, letras de canciones, varios idiomas en un mismo video.

## Etapas y choques

`queued → captions → audio → transcribing → saving → done`. Con subtítulos del sitio, `audio` y `transcribing` se saltan; si no se quieren, se salta `captions`. Con el video, `saving → burning → done`, y si el archivo ya tiene su texto, `queued → burning → done`. Salidas: `conflict` (espera la respuesta sin frenar la cola), `error`, `canceled`.

- Una a la vez, y sin ocupar el turno de una descarga. Pedir dos veces el mismo archivo devuelve la que ya existe.
- Quitar la entrada del Catálogo, vaciarlo, limpiar o volver a descargar sobre el mismo archivo cancela su transcripción.
- Al volver a descargar, la fila nueva empieza sin transcripción. Los `.srt` y `.txt` anteriores no se borran.
- Al empezar se anotan tamaño y fecha del archivo. Si cambiaron al guardar, no se escribe nada y sale `file_changed`.
- Ocultar ymd en la bandeja no la detiene. **Salir** la cancela; si está escribiendo, espera hasta 5 s. No se reanuda.

## Contrato IPC

```
TranscribeRequest  { itemId, language?, useCaptions, video }
TranscriptJob      { runId, itemId, title, stage, progress?, source?, skipped?, language?,
                     video, onlyVideo, conflicts: string[], error? }
TranscriptSource   "captions" | "auto_captions" | "local"

transcript_start(req) → TranscriptJob        transcript_resolve(runId, replace)
transcript_cancel(runId)                     transcripts_list() → TranscriptJob[]
evento transcript://update → TranscriptJob
HistoryItem.transcript: bool                 OpenTarget { kind: "transcript", id }
                                             OpenTarget { kind: "captionedVideo", id, language?, folder }
```

- `conflicts` lleva nombres, no rutas. `runId` distingue un reintento de los avisos atrasados del anterior.
- `onlyVideo` es verdadero cuando el texto ya está guardado y solo falta el video. Desde ahí, cancelar, los errores y los avisos hablan del video, y el Transcriptor y el Traductor ya no están en uso.
- `captionedVideo` lleva el idioma de los subtítulos, no una ruta. ymd arma el nombre y comprueba que el archivo exista.
- `progress` va de 0 a 1 en `transcribing` y en `burning`, y solo se envía cuando cambia el porcentaje entero.
- `skipped` es el código de por qué no se usan los subtítulos del sitio.
- Un reintento de algo que ya iba por el Transcriptor (`source: "local"`) no vuelve a preguntar al sitio.

## Datos

- Migración v6 del Catálogo: columna `transcript`, con la ruta del `.txt` original. `HistoryItem.transcript` es verdadero solo si ese archivo existe. Una versión anterior de ymd ya no abre ese Catálogo.
- Temporal en `tmp/<runId>/`. La limpieza del arranque respeta la activa.

## Subtítulos del sitio

1. Primera ejecución de yt-dlp: `-J`. Segunda: `--load-info-json`, solo la pista elegida. Sin reintentos en ninguna.
2. Se acepta una pista de `subtitles` en el idioma hablado o una de `automatic_captions` terminada en `-orig`. Ninguna otra: podría ser traducción.
3. La salida de `-J` puede llevar cookies de sesión. No toca el disco: `info.json` solo lleva la pista elegida.

4. Si no sirven, si el sitio limita la conexión o si pide iniciar sesión, sigue el Transcriptor cuando está instalado y conoce el idioma. Sin él, un fallo del sitio se muestra tal cual; que no haya subtítulos, como `transcriber_missing`.

## Transcriptor

- **Instalación:** `DepId` `transcriber`. Son dos archivos, programa y modelo, y solo cuenta como instalado con los dos y si los puso ymd. ymd lleva su versión, tamaño y SHA-256 en `deps/transcriber.rs`: no pregunta a GitHub ni acepta una copia del sistema. Una versión nueva llega con una de ymd, y si el modelo es el mismo no se vuelve a descargar.
- **Descarga:** solo HTTPS, se corta si llegan más bytes de los previstos, reserva el espacio antes de empezar y se puede cancelar (`deps_cancel`). No se cambia ni se quita con transcripciones en curso o en cola. Cambiar la carpeta de herramientas cancela la instalación.
- **Modelo:** Parakeet Ultra Q8, de Moondream, hecho a partir de un modelo de NVIDIA, CC BY 4.0. Conoce 25 idiomas europeos y no dice cuál oyó. Está en la carpeta de herramientas, junto al programa.
- **Audio:** ffmpeg lo saca en PCM mono de 16 bits a 16 kHz, unos 115 MB por hora, en `tmp/<runId>/`. Pone silencio donde el archivo no tiene audio, para no perder los tiempos.
- **Ejecución:** prioridad baja. 2 minutos como mucho hasta `ready` y 5 sin que avance, sin contar el tiempo que el equipo está suspendido. Hay éxito solo con `done` y código 0.
- **Fallo de la gráfica:** ante un error `gpu`, o si muere o se cuelga mientras la usaba, repite una vez con `--backend cpu`.

### Qué cambió frente a la propuesta

| Propuesta                           | Hecho                              | Motivo                                                                         |
| ----------------------------------- | ---------------------------------- | ------------------------------------------------------------------------------ |
| Whisper opcional para otros idiomas | No está                            | Se decidió empezar sin él; fuera de los 25 idiomas sale `language_unsupported` |
| `--vad` con un modelo aparte        | `wavo` parte el audio por sí mismo | En las mediciones no inventó texto en los silencios                            |
| `--backend gpu\|cpu`                | `auto\|cpu`                        | Elegir la gráfica es asunto del programa                                       |
| Modelos en `models/`                | Junto al programa                  | La carpeta de herramientas puede ser una que ya usabas                         |
| Palabras opcionales en cada frase   | Obligatorias                       | El modelo siempre las da, y con ellas se cortan las líneas                     |
| Un cuelgue no se repite             | Se repite en el procesador         | Si se cuelga la gráfica, reintentar volvería a ella                            |

### Mediciones

En un Ryzen 7 8845HS, con 1 hora de audio en español: 92 s con su gráfica integrada (Radeon 780M) y 183 s con el procesador, con 3,1 errores por cada 100 palabras y un pico de 953 MB de memoria.

## Video con los subtítulos puestos

- **Con qué:** solo FFmpeg. Usa el mismo código que el bot de Telegram (`transcribe/picture.rs`), con otras medidas: el bot tiene un tamaño máximo por archivo y el Catálogo no.
- **Imagen:** H.264 con `veryfast`, `crf 20` y `yuv420p`. Si un lado es impar pierde un píxel, porque ese formato guarda el color por parejas. La letra se ajusta al lado corto, también en un video girado por el teléfono.
- **Sonido:** se copia si es AAC o MP3. El resto pasa a AAC de 192 kb/s: un MP4 puede llevar Opus, pero muchas teles no lo entienden.
- **Preguntas:** si se conocen todos los nombres, pregunta una vez y antes de tomar su turno. Si el idioma no se sabe hasta tener el texto, pregunta al guardarlo: una sola vez si también hay textos con esos nombres, y si no, con el texto ya guardado. **Descartar** deja el texto. Un archivo que aparece durante el trabajo se pregunta al final, y con un sí el video se hace otra vez.
- **Espacio:** antes de empezar pide el doble de lo que pesa el original, en el disco de los temporales y en el del video. Es una estimación: si hace falta más, FFmpeg se detiene y sale `disk_full`.
- **Traducir a** el idioma que el texto ya tiene no es un error si se pidió el video: se hace con ese texto.
- **Límites conocidos:** la portada dentro del archivo no pasa al nuevo, y un video HDR queda en 8 bits.

Por cada hora de video, en un Ryzen 7 8845HS: 3,5 min en 1280×720 a 25 cuadros por segundo, 5 en 1920×800 a 24, 13 en 1920×1080 a 60 y 16 en 3840×2160 a 24.

## Escritura

- `json3`: se quita el texto repetido y se agrupa por palabras, en 2 líneas de 42 caracteres (20 en chino, japonés y coreano) y 7 s como mucho. VTT y SRT: se respetan sus bloques y solo se limpian. Las palabras del Transcriptor se agrupan igual que las de `json3`.
- Los subtítulos nunca se solapan ni pasan del final. Sin etiquetas ni caracteres de control. Máximo 20 MB, y se corta la descarga al pasarlos.
- **Archivo nuevo:** creación exclusiva; si alguien lo creó antes, `conflict`. Si falla el segundo, se borra el primero.
- **Reemplazo:** los dos se preparan al lado y se renombran.
- El Catálogo se actualiza al final. Si eso falla, los archivos se conservan.

## Errores

| Código                                                                 | Cuándo                                                                                              | Botones                                     |
| ---------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- | ------------------------------------------- |
| `no_captions`                                                          | Ninguna pista sirve, es un Tramo o no coincide la duración, y no hay Transcriptor para este sistema | **Elegir el idioma**                        |
| `transcriber_missing`                                                  | Hace falta el Transcriptor y no está instalado                                                      | **Instalar y seguir**, **Elegir el idioma** |
| `language_unsupported`                                                 | El modelo no conoce el idioma                                                                       | **Elegir el idioma**                        |
| `no_speech`                                                            | El Transcriptor no oyó palabras                                                                     | Ninguno                                     |
| `file_changed`                                                         | El archivo o su entrada cambiaron o ya no están                                                     | Ninguno                                     |
| `folder_not_writable`                                                  | No se puede escribir junto al archivo                                                               | **Abrir carpeta**, **Reintentar**           |
| `transcribe_failed`                                                    | Cualquier otro fallo                                                                                | **Reintentar**                              |
| `video_failed`                                                         | El texto está guardado y el video no se pudo hacer, por algo sin código propio                      | **Reintentar**, que solo hace el video      |
| Los del sitio y las herramientas (`rate_limited`, `ffmpeg_missing`, …) | Los mismos que en una descarga                                                                      | Los mismos que en una descarga              |

## Seguridad y rendimiento

| #   | Requisito                                                                                                                           | Prueba                                                                                                                                                         |
| --- | ----------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| S1  | El programa y el modelo solo se instalan si coinciden con la suma que lleva ymd                                                     | `a_file_that_is_not_the_pinned_one_is_refused`, `a_download_that_does_not_end_is_cut`, `a_transcriber_ymd_did_not_install_is_not_run`, `plain_http_is_refused` |
| S2  | El Transcriptor no usa la red                                                                                                       | CI de `ymd-transcribe`: transcribe con la red cortada y revisa sus dependencias                                                                                |
| S3  | Argumentos en lista, nunca por shell. El nombre de una pista no se interpreta como patrón                                           | `captions_ask_once_for_one_track`                                                                                                                              |
| S4  | Fuera de las carpetas de ymd, solo se escribe junto al archivo del Catálogo                                                         | `files/tests.rs`                                                                                                                                               |
| S5  | Lo que devuelven el sitio y el Transcriptor se trata como ajeno: etiquetas, tiempos desordenados, archivos y líneas enormes         | `cues/tests.rs`, `captions/tests.rs`, `a_transcriber_that_misbehaves_is_closed`                                                                                |
| S7  | Si el Transcriptor falla o se cuelga, ymd sigue                                                                                     | `a_transcriber_that_misbehaves_is_closed`, `when_the_graphics_card_fails_the_processor_does_it`, `quitting_closes_the_transcriber`                             |
| S6  | Los registros guardan etapa y código, no texto, título ni ruta                                                                      | Revisión del código                                                                                                                                            |
| S8  | Las cookies de la sesión no llegan al disco                                                                                         | `yt_dlp_runs_twice_without_retries_and_with_its_own_cookies`                                                                                                   |
| S9  | Ni el título ni el texto llegan como órdenes al filtro de FFmpeg, ni a sus argumentos: lee un `.srt` de nombre fijo que escribe ymd | `nothing_of_the_video_is_in_the_filter`, `a_video_gets_its_captions_in_the_picture`                                                                            |
| P5  | Dos ejecuciones de yt-dlp como mucho, sin reintentos. Al traducir, una más si alguien hizo los subtítulos en ese idioma             | `yt_dlp_runs_twice_…`, `captions_ask_once_for_one_track`                                                                                                       |
| P6  | El video espera el mismo turno que los demás trabajos pesados, y al cancelarlo FFmpeg termina y su carpeta se borra                 | `a_video_gets_its_captions_in_the_picture`, `canceling_the_video_leaves_the_text_and_nothing_else`                                                             |
