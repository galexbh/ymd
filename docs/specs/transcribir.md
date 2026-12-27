# Transcribir desde el Catálogo

Subtítulos y texto de un archivo ya descargado, con un botón. Se entrega en dos partes:

1. **Subtítulos del sitio.** Hecho: es lo que describe esta spec, salvo lo marcado **parte 2**.
2. **Transcriptor**, un programa opcional que transcribe en el equipo lo que no trae subtítulos. Vivirá en su propio repo. Depende de las mediciones de modelos y motores.

## Comportamiento

| #   | Requisito                                                                                                                            | Prueba                                                                             |
| --- | ------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------- |
| F1  | Botón **Transcribir** en cada fila del **Catálogo** con archivo presente                                                             | `transcribe.test.tsx`                                                              |
| F2  | Diálogo con **Idioma hablado**, en **Detectar** de inicio. Dos clics de principio a fin                                              | `transcribe.test.tsx`                                                              |
| F3  | Orden: subtítulos hechos a mano en el idioma hablado; automáticos originales. **Parte 2:** transcripción en el equipo                | `captions/tests.rs`                                                                |
| F4  | Un **Tramo** nunca usa los del sitio. Los demás, solo si la duración difiere 1 s o menos                                             | `captions_that_do_not_fit_the_file_are_not_used`                                   |
| F5  | Video: `.srt` y `.txt`. Audio: solo `.txt`. Se llaman `nombre.es.srt`, o `nombre.srt` si no se sabe el idioma                        | `the_captions_of_the_site_end_up_next_to_the_video`, `a_song_only_gets_the_text_…` |
| F6  | La fila muestra la etapa, con **Cancelar**. El proceso termina en 4 s como mucho y no deja archivos. **Parte 2:** porcentaje         | `canceling_frees_the_turn_and_leaves_nothing`                                      |
| F7  | Al terminar, **Abrir texto** en la fila, aviso en la ventana y aviso del sistema con las reglas de las descargas                     | `transcriptNotice.test.tsx`, `the_text_of_a_download_counts_only_while_…`          |
| F8  | Si ya existe un archivo con ese nombre, pregunta al final: **Reemplazar** o **Descartar**. Nunca reemplaza sin ese clic              | `a_file_of_the_person_is_only_replaced_when_they_say_so`                           |
| F9  | **Parte 2.** Sin subtítulos y sin Transcriptor: muestra el tamaño y **Instalar y seguir**. Hoy dice que el sitio no tiene subtítulos |                                                                                    |
| F10 | **Parte 2.** **Transcriptor** en **Dependencias**, opcional                                                                          |                                                                                    |

**Fuera de alcance:** transcribir al descargar, buscar frases, traducir, distinguir quién habla, letras de canciones, varios idiomas en un mismo video.

## Etapas y choques

`queued → captions → saving → done`. Salidas: `conflict` (espera la respuesta sin frenar la cola), `error`, `canceled`. **Parte 2:** `audio` y `transcribing`.

- Una a la vez, y sin ocupar el turno de una descarga. Pedir dos veces el mismo archivo devuelve la que ya existe.
- Quitar la entrada del Catálogo, vaciarlo, limpiar o volver a descargar sobre el mismo archivo cancela su transcripción.
- Al volver a descargar, la fila nueva empieza sin transcripción. Los `.srt` y `.txt` anteriores no se borran.
- Al empezar se anotan tamaño y fecha del archivo. Si cambiaron al guardar, no se escribe nada y sale `file_changed`.
- Ocultar ymd en la bandeja no la detiene. **Salir** la cancela, y espera si está reemplazando archivos. No se reanuda.

## Contrato IPC

```
TranscribeRequest  { itemId, language? }
TranscriptJob      { runId, itemId, title, stage, source?, language?, conflicts: string[], error? }
TranscriptSource   "captions" | "auto_captions"

transcript_start(req) → TranscriptJob        transcript_resolve(runId, replace)
transcript_cancel(runId)                     transcripts_list() → TranscriptJob[]
evento transcript://update → TranscriptJob
HistoryItem.transcript: bool                 OpenTarget { kind: "transcript", id }
```

`conflicts` lleva nombres, no rutas. `runId` distingue un reintento de los avisos atrasados del anterior. **Parte 2:** `useCaptions`, `progress` y la fuente `local`.

## Datos

- Migración v6 del Catálogo: columna `transcript`, con la ruta del último `.txt`. `HistoryItem.transcript` es verdadero solo si ese archivo existe. Una versión anterior de ymd ya no abre ese Catálogo.
- Temporal en `tmp/<runId>/`. La limpieza del arranque respeta la activa.

## Subtítulos del sitio

1. Primera ejecución de yt-dlp: `-J`. Segunda: `--load-info-json`, solo la pista elegida. Sin reintentos en ninguna.
2. Se acepta una pista de `subtitles` en el idioma hablado o una de `automatic_captions` terminada en `-orig`. Ninguna otra: podría ser traducción.
3. La salida de `-J` puede llevar cookies de sesión. No toca el disco: `info.json` solo lleva la pista elegida.

## Escritura

- `json3`: se quita el texto repetido y se agrupa por palabras, en 2 líneas de 42 caracteres (20 en chino, japonés y coreano) y 7 s como mucho. VTT y SRT: se respetan sus bloques y solo se limpian.
- Los subtítulos nunca se solapan ni pasan del final. Sin etiquetas ni caracteres de control. Máximo 20 MB, y se corta la descarga al pasarlos.
- **Archivo nuevo:** creación exclusiva; si alguien lo creó antes, `conflict`. Si falla el segundo, se borra el primero.
- **Reemplazo:** los dos se preparan al lado y se renombran.
- El Catálogo se actualiza al final. Si eso falla, los archivos se conservan.

## Errores

| Código                                                                 | Cuándo                                                     | Botones                           |
| ---------------------------------------------------------------------- | ---------------------------------------------------------- | --------------------------------- |
| `no_captions`                                                          | Ninguna pista sirve, es un Tramo o no coincide la duración | **Elegir el idioma**              |
| `file_changed`                                                         | El archivo o su entrada cambiaron o ya no están            | Ninguno                           |
| `folder_not_writable`                                                  | No se puede escribir junto al archivo                      | **Abrir carpeta**, **Reintentar** |
| `transcribe_failed`                                                    | Cualquier otro fallo                                       | **Reintentar**                    |
| Los del sitio y las herramientas (`rate_limited`, `ffmpeg_missing`, …) | Los mismos que en una descarga                             | Los mismos que en una descarga    |

## Seguridad y rendimiento

| #   | Requisito                                                                                       | Prueba                                                       |
| --- | ----------------------------------------------------------------------------------------------- | ------------------------------------------------------------ |
| S3  | Argumentos en lista, nunca por shell. El nombre de una pista no se interpreta como patrón       | `captions_ask_once_for_one_track`                            |
| S4  | Fuera de las carpetas de ymd, solo se escribe junto al archivo del Catálogo                     | `files/tests.rs`                                             |
| S5  | Lo que devuelve el sitio se trata como ajeno: etiquetas, tiempos desordenados, archivos enormes | `cues/tests.rs`, `captions/tests.rs`                         |
| S6  | Los registros guardan etapa y código, no texto, título ni ruta                                  | Revisión del código                                          |
| S8  | Las cookies de la sesión no llegan al disco                                                     | `yt_dlp_runs_twice_without_retries_and_with_its_own_cookies` |
| P5  | Dos ejecuciones de yt-dlp como mucho, sin reintentos                                            | `yt_dlp_runs_twice_…`, `captions_ask_once_for_one_track`     |
