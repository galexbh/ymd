# Botones en el chat de Telegram

Cada archivo que llega al chat trae botones para pedir el mismo video en otro formato, como música o en otra calidad. Reemplazan al comando `/formato`, que ya no existe. La descarga empieza sin preguntar nada, en el formato de siempre, y los botones llegan con el archivo.

```
Archivo que llega        Video                            Música
[ Video ] [ Música ]     [ 1080p · 96 MB ] [ 720p · 48 MB ]   [ MP3 320 kbps ] [ M4A (AAC) ]
                         [ 480p · 27 MB ]                 [ Audio original ]
                         [ ‹ Volver ]                     [ ‹ Volver ]
```

## Comportamiento

| #   | Requisito                                                                                                                                                                                                                                                              | Prueba                                                                                                                                     |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| F1  | Todo archivo del Catálogo que llega al chat trae **Video** y **Música**, también los enviados desde la PC. Si va en partes, solo la última. Un tramo no los trae, porque el Catálogo no guarda cuál era                                                                | `a_file_arrives_with_its_buttons`, `a_long_audio_arrives_in_parts`, `a_section_has_no_other_formats`                                       |
| F2  | El menú cambia los botones de ese mensaje. No escribe mensajes nuevos, y **Volver** deja los primeros. Si se tocan varios seguidos, queda el último                                                                                                                    | `the_menu_stays_in_its_message`, `the_last_buttons_are_the_ones_that_stay`                                                                 |
| F3  | **Video** enseña las calidades que el sitio tiene de verdad, de 2160p a 360p, con su altura real y su peso aproximado. Si el sitio no dice el peso, sale sin él. No salen las que no caben por Telegram. Si solo hay menores de 360p, sale la mejor                    | `the_qualities_are_the_ones_there_are`, `fit.rs`                                                                                           |
| F4  | **Música** enseña los preajustes de audio, los de ymd y los de la persona                                                                                                                                                                                              | `another_format_is_another_file`                                                                                                           |
| F5  | Cada formato es un archivo aparte, con el formato en el nombre: `canción (MP3 320k).mp3`, `video (480p).mp4`. Nunca llega el anterior creyendo que es el nuevo, tampoco con **Saltar lo ya descargado** ni con dos MP3 de distinta calidad                             | `another_format_is_another_file`, `each_format_has_a_name_of_its_own` y, con yt-dlp real, `real_ytdlp_makes_a_file_of_each_format`         |
| F6  | Si ese formato ya está en la PC, se envía sin descargarlo otra vez. Con un preajuste propio sí se descarga, porque pudo cambiar desde entonces. El mismo botón dos veces es un solo pedido                                                                             | `the_same_format_is_not_downloaded_twice`, `the_same_button_twice_is_one_request`                                                          |
| F7  | Lo que se pidió con un botón llega con otro más, **Pedir siempre así**, que lo deja como el formato de siempre del chat. Si ese preajuste se borra, vuelve a M4A. Con **Saltar lo ya descargado**, un video que solo está en otro formato se descarga en el de siempre | `a_button_sets_the_usual_format`, `a_usual_format_that_is_gone_is_the_first_one`, `a_skipped_video_comes_in_the_format_that_was_asked_for` |
| F8  | El bot no tiene comandos. Los que dejó una versión anterior se borran al conectar                                                                                                                                                                                      | `there_are_no_commands`                                                                                                                    |
| F9  | Los botones sirven también al reabrir ymd, en los últimos 200 archivos. En uno más viejo, o que ya no está en el Catálogo, dice «Mándame el enlace otra vez». Al desvincular la cuenta se olvidan todos                                                                | `the_buttons_outlive_ymd`, `only_the_last_files_are_kept`                                                                                  |
| F10 | Si el sitio no contesta, dice por qué, con las palabras de la ventana, y se puede volver a intentar                                                                                                                                                                    | `a_site_that_does_not_answer_is_told`                                                                                                      |

**Fuera de alcance:** elegir el formato antes de descargar, códecs y contenedores sueltos (para eso están los preajustes) y listas enteras.

**Límite conocido:** si la plantilla de nombres lleva `%(id)s`, dos preajustes propios con la misma calidad y un nombre que solo cambia en los signos (`Carro!` y `Carro?`) comparten archivo, y llega el primero. Lo mismo pasa al cambiar solo el posprocesado de un preajuste propio. Con la plantilla de ymd no ocurre.

## Seguridad

| #   | Requisito                                                                                                                                                                                                                                | Prueba                                                                           |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| S1  | Un botón lleva un número que ymd apuntó y qué hacer. Nunca una ruta, un enlace ni el número del Catálogo. Un número inventado no hace nada. Quien altere el suyo solo puede pedir otro formato de ese mismo archivo, dentro de los topes | `a_made_up_button_does_nothing`                                                  |
| S2  | Solo obedece a la cuenta vinculada                                                                                                                                                                                                       | `it_obeys_only_the_linked_account`                                               |
| S3  | Lo único que el chat guarda es su formato de siempre. No cambia los ajustes de ymd                                                                                                                                                       | `a_button_sets_the_usual_format`                                                 |
| S4  | El nombre de un preajuste se limpia antes de ir al nombre del archivo                                                                                                                                                                    | `another_format_has_a_mark`                                                      |
| S5  | Lo pedido con botones cuenta para el tope de 50. A un sitio se le pregunta una vez por archivo cada 10 minutos si contestó, y de a dos como mucho                                                                                        | `there_is_a_limit_of_unfinished_requests`, `a_site_is_asked_once_for_each_video` |

## Rendimiento

| #   | Requisito                        | Límite                                              |
| --- | -------------------------------- | --------------------------------------------------- |
| P1  | Respuesta a un botón             | 1 s. Si hay que preguntar al sitio, avisa enseguida |
| P2  | En espera                        | Ni una conexión, proceso ni consulta más            |
| P3  | `telegram.json` con 200 archivos | 20 KB (`what_is_written_down_is_small`)             |

## Cómo está hecho

- **`telegram/chat/menu.rs`**: los archivos con botones, sus menús y las calidades, que se recuerdan 10 minutos.
- **`telegram/chat/fit.rs`**: calcula las calidades y el peso de cada una, con las mismas reglas con que yt-dlp elige (`fit_format` en `ytdlp/args.rs`). Las dos tienen que cambiar juntas.
- **`settings.rs`**: un formato pedido con un botón es un preajuste con otro identificador, que no sale en **Ajustes**. `other-<id>` es una copia de un preajuste de audio, y `fit-<altura>`, un MP4 de esa altura como mucho. Su marca va en el nombre del archivo, y con ella la descarga no mira el registro de yt-dlp.
- **`history.rs`**: `made_as` busca el mismo video, del mismo sitio, en ese formato y con su archivo en el disco.
- **Las dos vías de envío** llevan los botones: `reply_markup` por el bot y `ReplyInlineMarkup` por la API.

El contrato con la ventana no cambia. La ventana muestra esos formatos con el nombre de su preajuste, o `MP4 480p`.
