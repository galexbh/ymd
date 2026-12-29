# Botones en el chat de Telegram

Cada archivo que llega al chat trae botones para pedir el mismo video en otro formato, como música o en otra calidad, y lo que hacen con él los add-ons: sin voz, con su letra o con subtítulos. Reemplazan al comando `/formato`, que ya no existe. La descarga empieza sin preguntar nada, en el formato de siempre, y los botones llegan con el archivo.

```
Archivo que llega        Video                            Música
[ Video ] [ Música ]     [ 1080p · 96 MB ] [ 720p · 48 MB ]   [ MP3 320 kbps ] [ M4A (AAC) ]
[  Otros formatos  ]     [ 480p · 27 MB ]                 [ Audio original ]
                         [ ‹ Volver ]                     [ ‹ Volver ]

Otros formatos de una canción     De un video                    La letra, o el video con subtítulos
[ Sin voz ] [ Letra ]             [ Sin voz ] [ Subtítulos ]     [ Traducir ]
[ ‹ Volver ]                      [ ‹ Volver ]
```

## Otro formato

| #   | Requisito                                                                                                                                                                                                                                                              | Prueba                                                                                                                                     |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| F1  | Todo archivo del Catálogo que llega al chat trae **Video**, **Música** y **Otros formatos**, también los enviados desde la PC. Si va en partes, solo la última. Un tramo no los trae, porque el Catálogo no guarda cuál era                                            | `a_file_arrives_with_its_buttons`, `a_long_audio_arrives_in_parts`, `a_section_has_no_other_formats`                                       |
| F2  | El menú cambia los botones de ese mensaje. No escribe mensajes nuevos, y **Volver** deja los primeros. Si se tocan varios seguidos, queda el último                                                                                                                    | `the_menu_stays_in_its_message`, `the_last_buttons_are_the_ones_that_stay`                                                                 |
| F3  | **Video** enseña las calidades que el sitio tiene de verdad, de 2160p a 360p, con su altura real y su peso aproximado. Si el sitio no dice el peso, sale sin él. No salen las que no caben por Telegram. Si solo hay menores de 360p, sale la mejor                    | `the_qualities_are_the_ones_there_are`, `fit.rs`                                                                                           |
| F4  | **Música** enseña los preajustes de audio, los de ymd y los de la persona                                                                                                                                                                                              | `another_format_is_another_file`                                                                                                           |
| F5  | Cada formato es un archivo aparte, con el formato en el nombre: `canción (MP3 320k).mp3`, `video (480p).mp4`. Nunca llega el anterior creyendo que es el nuevo, tampoco con **Saltar lo ya descargado** ni con dos MP3 de distinta calidad                             | `another_format_is_another_file`, `each_format_has_a_name_of_its_own` y, con yt-dlp real, `real_ytdlp_makes_a_file_of_each_format`         |
| F6  | Si ese formato ya está en la PC, se envía sin descargarlo otra vez. Con un preajuste propio sí se descarga, porque pudo cambiar desde entonces. El mismo botón dos veces es un solo pedido                                                                             | `the_same_format_is_not_downloaded_twice`, `the_same_button_twice_is_one_request`                                                          |
| F7  | Lo que se pidió con un botón llega con otro más, **Pedir siempre así**, que lo deja como el formato de siempre del chat. Si ese preajuste se borra, vuelve a M4A. Con **Saltar lo ya descargado**, un video que solo está en otro formato se descarga en el de siempre | `a_button_sets_the_usual_format`, `a_usual_format_that_is_gone_is_the_first_one`, `a_skipped_video_comes_in_the_format_that_was_asked_for` |
| F8  | El bot no tiene comandos. Los que dejó una versión anterior se borran al conectar                                                                                                                                                                                      | `there_are_no_commands`                                                                                                                    |
| F9  | Los botones sirven también al reabrir ymd, en los últimos 200 archivos. En uno más viejo, o que ya no está en el Catálogo, dice «Mándame el enlace otra vez». Al desvincular la cuenta se olvidan todos                                                                | `the_buttons_outlive_ymd`, `only_the_last_files_are_kept`                                                                                  |
| F10 | Si el sitio no contesta, dice por qué, con las palabras de la ventana, y se puede volver a intentar                                                                                                                                                                    | `a_site_that_does_not_answer_is_told`                                                                                                      |

## Otros formatos

| #   | Requisito                                                                                                                                                                                                                             | Prueba                                                                                                                                                |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| F11 | Solo sale lo que esta PC puede hacer: **Sin voz** pide el Separador, y **Traducir**, el Traductor. **Letra** y **Subtítulos** salen siempre, porque muchos videos ya traen subtítulos. Si no los hay y falta el Transcriptor, lo dice | `only_what_can_be_done_is_offered`                                                                                                                    |
| F12 | **Sin voz**: de una canción llega la instrumental; de un video, el mismo video sin la voz. Siempre con la calidad **Rápida**                                                                                                          | `a_song_comes_back_without_its_voice`                                                                                                                 |
| F13 | **Letra**: escrita en el chat, siempre la original y nunca una traducción. Si no cabe en un mensaje (4096 caracteres), llega el `.txt`                                                                                                | `the_lyrics_are_a_message`                                                                                                                            |
| F14 | **Subtítulos**: el video con ellos en la imagen, en 720p como mucho, o en 480p si así cabe. Si dura más de 2 horas, no cabe o FFmpeg no puede, llega el `.srt` y el mensaje dice por qué                                              | `a_video_comes_back_with_its_captions`, `captions_that_do_not_fit_in_the_video_come_apart` y, con FFmpeg real, `real_ffmpeg_puts_them_in_the_picture` |
| F15 | **Traducir**: un solo botón, debajo del texto original. Va al idioma de ymd. Si el texto ya está en él, pasa del español al inglés o del inglés al español. La traducción no trae botones                                             | `one_button_translates`                                                                                                                               |
| F16 | Lo que ya está hecho en la PC solo se envía. Dos botones distintos son dos trabajos, uno detrás de otro. El mismo dos veces es uno                                                                                                    | `what_is_already_made_is_only_sent`, `two_buttons_are_two_jobs`                                                                                       |
| F17 | Un mensaje dice la etapa y el porcentaje, con **Cancelar**, y se borra cuando llega el resultado. Si la ventana pidió lo mismo hay un solo trabajo, que se cancela desde los dos lados                                                | `it_can_be_canceled_from_the_chat`                                                                                                                    |
| F18 | Lo que quedó a medias empieza otra vez al abrir ymd, en el mismo mensaje. Si ymd se cierra justo al terminar un envío, puede llegar dos veces                                                                                         | `what_was_being_made_goes_on_when_ymd_opens`                                                                                                          |

**Fuera de alcance:** elegir el formato antes de descargar, códecs y contenedores sueltos (para eso están los preajustes), listas enteras, notas de voz a texto, archivos mandados al bot, la calidad **Mejor** y otros idiomas.

**Límites conocidos:** si desde la ventana se pidió una traducción, el sitio solo tenía los subtítulos traducidos y falta el Transcriptor, lo que el Catálogo guarda es esa traducción. **Letra** y **Subtítulos** envían ese mismo texto.

Si la plantilla de nombres lleva `%(id)s`, dos preajustes propios con la misma calidad y un nombre que solo cambia en los signos (`Carro!` y `Carro?`) comparten archivo, y llega el primero. Lo mismo pasa al cambiar solo el posprocesado de un preajuste propio. Con la plantilla de ymd no ocurre.

## Seguridad

| #   | Requisito                                                                                                                                                                                                                                | Prueba                                                                           |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| S1  | Un botón lleva un número que ymd apuntó y qué hacer. Nunca una ruta, un enlace ni el número del Catálogo. Un número inventado no hace nada. Quien altere el suyo solo puede pedir otro formato de ese mismo archivo, dentro de los topes | `a_made_up_button_does_nothing`                                                  |
| S2  | Solo obedece a la cuenta vinculada                                                                                                                                                                                                       | `it_obeys_only_the_linked_account`                                               |
| S3  | Lo único que el chat guarda es su formato de siempre. No cambia los ajustes de ymd                                                                                                                                                       | `a_button_sets_the_usual_format`                                                 |
| S4  | El nombre de un preajuste se limpia antes de ir al nombre del archivo                                                                                                                                                                    | `another_format_has_a_mark`                                                      |
| S5  | Lo pedido con botones cuenta para el tope de 50. A un sitio se le pregunta una vez por archivo cada 10 minutos si contestó, y de a dos como mucho                                                                                        | `there_is_a_limit_of_unfinished_requests`, `a_site_is_asked_once_for_each_video` |
| S6  | Desde el chat no se instala, borra ni cambia nada. Si falta algo, dice qué instalar en la PC. Si hay un archivo con ese nombre, espera a que la persona conteste en ymd                                                                  | `the_chat_installs_nothing`, `only_what_belongs_to_it_is_sent`                   |
| S7  | Solo se envía el archivo del Catálogo y lo que ymd hace con él: los nombres que le da en su misma carpeta. Una ruta de otra carpeta apuntada en el Catálogo no sirve                                                                     | `only_what_belongs_to_it_is_sent`                                                |
| S8  | FFmpeg trabaja en una carpeta temporal propia y lee los subtítulos de un `.srt` con nombre fijo, que ymd escribe con lo que `cues.rs` entendió. Ni el título ni el texto llegan al filtro como órdenes                                   | `nothing_of_the_video_is_in_the_filter`, `a_video_comes_back_with_its_captions`  |
| S9  | Los registros solo guardan qué se pidió, cómo terminó y su código: sin títulos, letras ni enlaces                                                                                                                                        | Revisión                                                                         |

## Rendimiento

| #   | Requisito                        | Límite                                              |
| --- | -------------------------------- | --------------------------------------------------- |
| P1  | Respuesta a un botón             | 1 s. Si hay que preguntar al sitio, avisa enseguida |
| P2  | En espera                        | Ni una conexión, proceso ni consulta más            |
| P3  | `telegram.json` con 200 archivos | 20 KB (`what_is_written_down_is_small`)             |
| P4  | Poner los subtítulos             | Meta de 8 min por hora de video, límite de 15       |

P4 se midió con el FFmpeg de ymd y tres videos reales, en un equipo de 16 hilos con otros programas en uso:

| Video                                     | 720p, sin tope de peso   | 480p, para que quepa en 50 MB |
| ----------------------------------------- | ------------------------ | ----------------------------- |
| Animación, 1080p a 60 cuadros, 10,6 min   | 6,6 min por hora, 119 MB | 5,4 min por hora, 45 MB       |
| Película, 1920x800 a 24 cuadros, 12,2 min | 6,5 min por hora, 196 MB | 5,5 min por hora, 47 MB       |
| Charla, 720p a 25 cuadros, 12,3 min       | 4,3 min por hora, 109 MB |                               |

Un video de más de 30 cuadros por segundo baja a 30: sin eso, la animación tardaba 9,1 min por hora. Solo por el bot, a 50 MB, caben en 720p unos 7 minutos y en 480p unos 22. Con la API, las 2 horas caben en 720p.

## Cómo está hecho

- **`telegram/chat/menu.rs`**: los archivos con botones, sus menús y las calidades, que se recuerdan 10 minutos.
- **`telegram/chat/errands.rs`**: lo que hay en **Otros formatos**. Usa los trabajos del Separador y del Transcriptor, los mismos de la ventana, y los sigue hasta el final.
- **`telegram/captions.rs`**: elige el tamaño según lo que dura el video y lo que cabe, y pone los subtítulos con FFmpeg. Espera el mismo turno que los add-ons.
- **`telegram/sends.rs`**: lo que se hizo con un archivo (`Piece`) va en la misma fila de envíos. La ventana no lo ve.
- **`telegram/chat/fit.rs`**: calcula las calidades y el peso de cada una, con las mismas reglas con que yt-dlp elige (`fit_format` en `ytdlp/args.rs`). Las dos tienen que cambiar juntas.
- **`settings.rs`**: un formato pedido con un botón es un preajuste con otro identificador, que no sale en **Ajustes**. `other-<id>` es una copia de un preajuste de audio, y `fit-<altura>`, un MP4 de esa altura como mucho. Su marca va en el nombre del archivo, y con ella la descarga no mira el registro de yt-dlp.
- **`history.rs`**: `made_as` busca el mismo video, del mismo sitio, en ese formato y con su archivo en el disco.
- **Las dos vías de envío** llevan los botones: `reply_markup` por el bot y `ReplyInlineMarkup` por la API.

El contrato con la ventana no cambia. La ventana muestra esos formatos con el nombre de su preajuste, o `MP4 480p`.
