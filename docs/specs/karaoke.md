# Karaoke

Suena una canción del Catálogo sin su voz, la letra se marca al ritmo y el micrófono compara la voz de quien canta con la original. Todo pasa en el equipo. Lo hace **Karaoke**, un programa opcional que vive en su propio repo, [`ymd-karaoke`](https://github.com/Sakuori/ymd-karaoke), y su `PROTOCOL.md` describe cómo se habla con él.

Llega en tres partes:

| Parte | Qué trae                                                                   | Estado     |
| ----- | -------------------------------------------------------------------------- | ---------- |
| 1     | Preparar la canción, revisar la letra y cantar, sin micrófono y sin puntos | Este texto |
| 2     | Micrófono, puntos, turnos y marcas                                         | Este texto |
| 3     | El escenario, con personajes, racha y estrellas                            | Este texto |

La parte 1 salió en la 0.20.0, para Windows y Linux. La descarga del programa va en un solo sitio, `package()` de `deps/karaoke.rs`.

## Comportamiento

Conserva los números de la spec completa. Lo del escenario tiene los suyos, más abajo.

| #   | Requisito                                                                                                                                                                                                                                                                                                                                                                        | Prueba                                                                                                                                                                                                                                                                                                    |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| F1  | Si una persona escribió los subtítulos de la canción, se usan. Si no, ymd pregunta: **Buscar la letra** en LRCLIB, **Pegar la letra** o **Empezar con un borrador**                                                                                                                                                                                                              | `the_lyrics_come_from_the_best_source`                                                                                                                                                                                                                                                                    |
| F2  | La letra pegada o corregida se pone a tiempo sola, sin oír otra vez la canción. Las líneas que nadie tocó conservan sus tiempos, y la que recibe un comienzo empieza ahí                                                                                                                                                                                                         | `corrected_lyrics_keep_the_time`, `a_line_with_a_time_of_its_own_keeps_it`                                                                                                                                                                                                                                |
| F16 | **Buscar la letra** pregunta a [LRCLIB](https://lrclib.net) con el título y el artista, que se pueden corregir antes. Enseña hasta 5, con sus dos primeras líneas y cuánto dura cada una frente al archivo. Van primero las que llevan el título y el artista buscados, porque LRCLIB mira también el nombre del disco. Si la primera dura lo mismo, la propone; si no, no elige | `lyrics_are_looked_for_with_the_words_that_somebody_wrote`, `prepare.test.tsx`                                                                                                                                                                                                                            |
| F17 | La letra que se eligió se pone a tiempo como las demás, y cuenta como escrita por una persona: se canta sin revisarla                                                                                                                                                                                                                                                            | `the_lyrics_that_somebody_chose_get_the_times_of_the_song`                                                                                                                                                                                                                                                |
| F3  | 10 000 puntos: 9000 por las notas y 1000 por las frases completas. La octava no cuenta                                                                                                                                                                                                                                                                                           | `score/tests.rs`                                                                                                                                                                                                                                                                                          |
| F4  | **Fácil**, **Normal** y **Difícil** cambian cuánto se puede desafinar. Los puntos bajan poco a poco, no de golpe                                                                                                                                                                                                                                                                 | `the_points_fall_little_by_little`, `a_harder_song_asks_for_more`                                                                                                                                                                                                                                         |
| F5  | Una palabra sin una nota clara, como en el rap, solo pide que se oiga la voz en al menos la mitad de ella, y vale un tercio de lo que valdría con nota                                                                                                                                                                                                                           | `a_spoken_word_only_asks_for_time`, `a_spoken_word_is_worth_a_third`                                                                                                                                                                                                                                      |
| F6  | Al terminar cada frase dice cómo fue: **Perfecto**, **Bien**, **Casi** o **Se fue**                                                                                                                                                                                                                                                                                              | `each_line_says_how_it_went`, `turns.test.tsx`                                                                                                                                                                                                                                                            |
| F7  | De 1 a 4 personas cantan la misma canción por turnos, con un micrófono. Los nombres se recuerdan. Un turno se puede saltar. La mejor marca queda por canción y dificultad, si se cantó entera, y empieza de cero si cambia la letra o se prepara de nuevo                                                                                                                        | `turns.test.tsx`, `before.test.tsx`, `the_best_mark_stays_with_its_song`, `other_lyrics_start_the_marks_again`, `the_points_are_of_the_lyrics_that_were_sung`                                                                                                                                             |
| F8  | Espacio pausa y Esc sale. Al volver de una pausa hay cuenta atrás. Tras una pausa larga, la canción sigue donde iba y con sus puntos                                                                                                                                                                                                                                             | `sing.test.tsx`, `turns.test.tsx`, `a_long_pause_keeps_the_points`                                                                                                                                                                                                                                        |
| F9  | Sin micrófono se canta: letra y música, sin puntos                                                                                                                                                                                                                                                                                                                               | `the_window_gives_the_orders_and_only_it_says_that_it_is_there`                                                                                                                                                                                                                                           |
| F10 | El retraso se guarda por micrófono y salida de sonido. **Probar retraso** lo mide con unos tonos; con audífonos el micrófono no los oye, y se ajusta de oído con las flechas                                                                                                                                                                                                     | `singing.test.ts` («belongs to the devices»), `before.test.tsx`                                                                                                                                                                                                                                           |
| F18 | Si el micrófono falla o el sistema no lo permite, la canción se pausa y se elige: intentarlo otra vez, con los puntos que ya había, o seguir sin él y sin puntos. Si ya había 6 s de notas que cantar y no oyó a nadie, lo dice                                                                                                                                                  | `turns.test.tsx`, `a_microphone_that_fails_puts_the_song_in_pause`                                                                                                                                                                                                                                        |
| F19 | Una canción que ya venía sin la voz original, como una versión de karaoke, se reconoce al prepararla. Se canta con música y letra, sin puntos ni marcas y sin abrir el micrófono, y **Antes de cantar** lo dice. Su letra tiene que traer los tiempos: **Pegar la letra** y **Empezar con un borrador** acaban en `no_voice`                                                     | `a_karaoke_is_told_by_how_quiet_its_voice_is`, `a_song_without_a_voice_is_sung_without_points`, `without_a_voice_the_lyrics_have_to_say_when`, `a_song_without_a_voice_stays_so_until_it_is_prepared_again`, `before.test.tsx`, `sing.test.tsx`, `prepare.test.tsx`, `lyrics.test.tsx`, `karaoke.spec.ts` |
| F11 | **Quitar de Karaoke** borra lo preparado, no la canción. Sacarla del Catálogo también. Descargarla otra vez no la quita                                                                                                                                                                                                                                                          | `what_leaves_the_catalog_leaves_karaoke`, `a_song_is_of_its_entry_and_leaves_with_it`, `a_song_stays_when_its_file_is_downloaded_again`                                                                                                                                                                   |
| F12 | Una canción preparada se canta aunque su archivo ya no esté. Si se prepara de nuevo y falla, queda la que había                                                                                                                                                                                                                                                                  | `a_song_is_prepared_once_and_does_not_need_its_file_any_more`, `a_song_that_is_prepared_again_takes_the_place_of_the_other_one`                                                                                                                                                                           |
| F13 | Una línea en la que no se está seguro de cada palabra se marca entera. Si es así en casi toda la canción, se marca por líneas                                                                                                                                                                                                                                                    | `a_line_is_sure_when_most_of_it_was_heard`, `a_song_that_nobody_could_hear_is_marked_by_lines`                                                                                                                                                                                                            |
| F14 | Quitar el add-on borra solo el programa. Las canciones y su letra siguen ahí al instalarlo otra vez. Mientras se canta o se prepara una canción no se puede quitar, como los demás add-ons                                                                                                                                                                                       | `removing_karaoke_leaves_the_songs`, `the_songs_wait_for_the_program_to_come_back`, `a_song_that_is_over_does_not_hold_the_program`                                                                                                                                                                       |
| F15 | Karaoke y el Separador se instalan de una vez. El Transcriptor se pide después, y solo si el sitio no trae las palabras: pesa unos 750 MB                                                                                                                                                                                                                                        | `what_is_not_installed_is_said_all_together`                                                                                                                                                                                                                                                              |

**Fuera de alcance:** buscar la letra sin que nadie lo pida, enviar letras a LRCLIB, archivos de UltraStar y canciones de más de 20 minutos.

## Etapas

`queued → lyrics → audio → separating → melody → timing → done`, y `error` o `canceled` cuando toca.

| Etapa        | Qué hace                                                   | Con qué               |
| ------------ | ---------------------------------------------------------- | --------------------- |
| `lyrics`     | Busca la letra, antes de trabajar varios minutos para nada | yt-dlp                |
| `audio`      | Saca el sonido del archivo                                 | FFmpeg                |
| `separating` | Separa la voz, con la calidad **Rápida**                   | El Separador          |
| `melody`     | Encuentra las notas y el pulso, y comprime las dos pistas  | `ymd-karaoke prepare` |
| `timing`     | Oye la canción dos veces y pone cada palabra en su momento | El Transcriptor y ymd |

- **Turno:** el mismo de las separaciones y las transcripciones, de una en una.
- **Todo se hace en una carpeta de `tmp/`**, que pasa entera a su sitio al final, si el archivo y su entrada siguen como estaban.
- **Qué se guarda:** en `karaoke/<id>/` de la carpeta de datos, las dos pistas, `song.json` y lo que se oyó (`heard.json`), que es lo que permite corregir la letra sin repetir el trabajo. La letra y sus tiempos van en la base del Catálogo (migración 7), y si alguien canta en la original, también (migración 9). El tono que se le puso está en `songs.key`: lo cuenta [tono.md](tono.md).

## Una canción sin la voz original

Lo decide `core/src/karaoke/original.rs` al separar, con el volumen de las dos pistas. Hay voz si más del 5 % de la canción, de 0,2 s en 0,2 s, tiene la pista de la voz a menos de 15 dB del volumen medio de la música. Ni el título ni la melodía sirven: lo que queda de una guitarra también da notas, y quien rapea da pocas.

Con canciones de JamendoLyrics y de UltraStar, y la calidad **Rápida**:

| Sonido                                                              | Parte de la canción con voz     | Se toma como «con voz» |
| ------------------------------------------------------------------- | ------------------------------- | ---------------------- |
| 79 canciones enteras, también rap                                   | 34,9 % o más                    | 79                     |
| 52 trozos de 40 s mientras alguien canta                            | 17,0 % o más                    | 52                     |
| La música de esos 52 trozos, sin su voz, separada otra vez          | 9,0 % o menos                   | 1                      |
| La música de 12 canciones enteras, separada otra vez                | 3,7 % o menos, y una con 14,8 % | 1                      |
| 12 trozos sin lo que suena en el centro, como los karaokes antiguos | de 0 a 87 %                     | 10                     |

El límite se inclina hacia «con voz»: es peor quitar los puntos de una canción que los tiene. Por eso una versión de karaoke con coros puede contar como si tuviera voz, y también una hecha quitando el centro, que deja el eco de la voz.

Las canciones preparadas antes de que ymd lo mirara cuentan como si tuvieran voz, hasta que se preparen de nuevo.

## De dónde sale la letra

| Lo que se elige     | Texto                                                               | Quién dice cuándo se canta cada palabra                                                                                                                 |
| ------------------- | ------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Subtítulos escritos | El del sitio                                                        | El Transcriptor, cerca de donde dice cada subtítulo. Sin él, los subtítulos, por líneas                                                                 |
| Letra de LRCLIB     | El que eligió la persona                                            | El Transcriptor o lo que reconoció el sitio, con la ayuda de los tiempos que traiga. Sin ninguno, esos tiempos, por líneas, si la canción dura lo mismo |
| Letra pegada        | El pegado                                                           | El Transcriptor o, si no está, lo que reconoció el sitio                                                                                                |
| Borrador            | Lo que oye el Transcriptor o, si no está, lo que reconoció el sitio | Lo mismo                                                                                                                                                |

De una sección de un video no se piden subtítulos: los del sitio son del video entero.

Si la canción no trae la voz original, no hay nada que oír: los tiempos de los subtítulos o de LRCLIB se quedan como están, por líneas, aunque la canción dure otra cosa. Una letra sin tiempos o un borrador acaban ahí, en `no_voice`.

## Poner la letra a tiempo

La letra ya se conoce, así que no hay que adivinarla, solo encontrarla en la canción. Está en `core/src/karaoke/timing.rs`, sin modelos que descargar.

1. El Transcriptor oye la voz sola y la canción entera. Si la segunda falla, basta la primera.
2. Lo que oyó se busca en la letra **letra por letra** (Gotoh), porque «yano quier» y «ya no quiero» casi no se diferencian.
3. Una pasada por toda la canción da a cada palabra su comienzo y su final (Viterbi). Cuesta alejarse de donde se oyó, cantar donde no hay voz, dejar voz sin palabras y durar demasiado o muy poco.
4. La palabra que quedó donde se oyó toma ese momento exacto.

El tiempo de cada subtítulo escrito por una persona sirve de guía: un estribillo repetido no se confunde con otro.

Los tiempos de LRCLIB pueden ser de otra grabación, o de la misma con otro comienzo. Por eso la letra se coloca primero sin creerlos. Si al menos 6 de cada 10 líneas llevan el mismo adelanto o atraso, con medio segundo de margen, es la misma grabación: se corrige esa diferencia y los tiempos sirven de guía. Si no, se dejan.

### Mediciones

Con 40 canciones de JamendoLyrics, marcadas a mano. Los valores del método se eligieron con la mitad de ellas; esto es de la otra mitad:

| Palabras a menos de 0,3 s | Español | Inglés |
| ------------------------- | ------- | ------ |
| Meta                      | 95 %    | 95 %   |
| Con este método           | 98,0 %  | 96,0 % |

Con subtítulos simulados, que empiezan hasta 0,4 s antes o después, las 40 canciones pasan de 99,3 a 99,8 % de líneas que empiezan a menos de 0,5 s en español, y de 96,3 a 99,3 % en inglés.

Con los tiempos de LRCLIB simulados sobre las 40 canciones, con errores de hasta 0,4 s, las líneas que empiezan a menos de 0,5 s son:

| Líneas a tiempo                        | Español | Inglés |
| -------------------------------------- | ------- | ------ |
| Sin sus tiempos, como una letra pegada | 99,3 %  | 96,3 % |
| La misma grabación                     | 99,7 %  | 98,4 % |
| La misma, que empieza 2,3 s después    | 99,7 %  | 98,4 % |
| Otra versión, un 8 % más lenta         | 99,3 %  | 96,3 % |

Tarda medio segundo en una canción de 4 minutos. La más larga que se acepta, de 20 minutos y 5000 palabras, tardó 51 s; se puede cancelar en cualquier momento.

## Contrato IPC

```
KaraokeSong           itemId, title, thumbnail, ms, source, marks, reviewed, missing, best: SongMark[], hasVoice, key: de -6 a 6, albums: id[]
SongMark              difficulty, points, name
KaraokeOptions        written, draft, prepared
KaraokePrepRequest    itemId, lyrics: { kind: "written" } | { kind: "found", id } | { kind: "pasted", text } | { kind: "draft" }
KaraokeFound          id, title, artist, ms, longer, likely, preview: string[]
KaraokePrep           runId, itemId, title, stage, progress, eta, missing, error
KaraokeLyrics         itemId, source, marks: "words" | "lines", reviewed, lines: LyricLine[]
LyricLine             start, end, words: { text, start, end }[], sure
LyricLineEdit         text, start
KaraokeNote           start, end, pitch: number | null
KaraokePulse          beats: number[] | null, loudness: number[]
SoundDevices          microphones, outputs: { id, name, default }[]
SoundCheckRequest     kind: "level" | "delay", microphone, clean
SoundCheck            runId, kind, phase, level, heard, progress, delay, error
SingRequest           itemId, music, voice, turn: SingTurn | null, after: runId | null
SingTurn              name, difficulty: "easy" | "normal" | "hard", microphone, delay, clean
SingState             runId, itemId, phase, ms, at, why, microphone, score: SingScore | null, error
SingScore             points, hits, last: { line, verdict } | null, best, record
SingVoice             runId, ms, note, level, heard
SingOrder             do: "play" (microphone) | "pause" | "seek" (ms) | "volume" (music, voice) | "delay" (ms) | "alive" | "stop"
DepId                 + "karaoke"
ErrorCode             + "karaoke_missing" | "karaoke_failed" | "no_lyrics" | "no_voice" | "lyrics_too_long" | "song_too_long" | "song_damaged"
                      | "microphone_failed" | "microphone_blocked" | "speakers_failed" | "delay_unheard"

karaoke_songs()                       → KaraokeSong[]
karaoke_options(itemId)               → KaraokeOptions
karaoke_find(itemId, words)           → KaraokeFound[]
karaoke_prepare(request)              → KaraokePrep
karaoke_cancel(runId)
karaoke_preps()                       → KaraokePrep[]
karaoke_install(runId)                → DepsReport
karaoke_lyrics(itemId)                → KaraokeLyrics
karaoke_save_lyrics(itemId, lines)    → KaraokeLyrics
karaoke_paste_lyrics(itemId, text)    → KaraokeLyrics
karaoke_remove(itemId)
karaoke_set_key(itemId, key)
karaoke_notes(itemId)                 → KaraokeNote[]
karaoke_pulse(itemId)                 → KaraokePulse
karaoke_devices()                     → SoundDevices
karaoke_check(request)                → SoundCheck
karaoke_sing(request)                 → SingState
karaoke_order(runId, order)           → boolean
full_screen(on)
karaoke://prep                        KaraokePrep
karaoke://songs                       (sin datos: las canciones, o sus álbumes, son otros y hay que volver a pedir la lista)
karaoke://sing                        SingState
karaoke://voice                       SingVoice
karaoke://check                       SoundCheck
app://full-screen                     boolean
```

- La interfaz manda el id de la entrada, nunca una ruta. La carpeta de una canción se busca en Rust.
- `karaoke_options` y `karaoke_prepare` son las únicas que preguntan al sitio. A LRCLIB solo le preguntan `karaoke_find` y preparar una letra suya, que se pide por su número: ymd no guarda lo que se buscó.
- `karaoke_order` dice si la canción recibe la orden. No la recibe si ya terminó, ni para seguir sonando mientras nadie ve la ventana.
- `full_screen` es un comando propio, como `hide_window`: así la página no recibe el permiso de Tauri para cambiar la ventana. `app://full-screen` dice cómo quedó, también si lo hizo el sistema o la bandeja.
- `karaoke_check` prueba un micrófono antes de cantar. Ocupa el mismo sitio que la canción, así que nunca hay dos micrófonos abiertos. Recibe `alive` y `stop` con `karaoke_order`.
- `after` es la canción que se cerró sola en una pausa larga: la nueva sigue donde iba, con sus puntos. Si la letra cambió mientras tanto, los puntos eran de la otra y la canción empieza de nuevo. `seek` los empieza de cero.
- `last` da cada frase una vez, en orden. `best` y `last.line` son posiciones en `KaraokeLyrics.lines`.
- `at` es la hora en que sonaba `ms`: entre dos avisos, la ventana avanza sola.
- `KaraokePulse` es solo para el escenario. `beats` va en milisegundos y es `null` si el pulso no es claro; `loudness` es el volumen de la música, de 0 a 1, cada 100 ms. Sale de `song.json` con los límites de S6. Si no se puede leer, se canta igual.
- El Transcriptor hace el borrador sin preguntar al sitio, así que la ventana lo ofrece antes de que `karaoke_options` responda.

## Cantar

- Una canción a la vez. Abrir otra cierra la anterior, y su programa termina antes de que empiece el nuevo.
- **`alive` lo dice solo la ventana**, mientras se ve la pantalla de cantar. ymd lo reenvía y nunca lo dice por su cuenta. Sin él, el programa se pausa a los 2 s y se cierra a los 30.
- **Con la ventana escondida o minimizada no suena nada.** La página puede no enterarse, así que lo dice la ventana de Tauri: el núcleo manda `pause` y no deja pasar ni `play` ni `alive` hasta que se vuelva a ver. Además se mira en cada orden, por si un sistema no avisa.
- **La letra se puede adelantar o atrasar** hasta 1 s, de 50 en 50 ms. El programa cuenta el retraso que dice la salida de sonido, pero algunos audífonos Bluetooth y mejoradores de sonido no lo dicen entero. Lo recuerda la ventana, por salida de sonido. Mueve lo que se dibuja y, si nadie midió el retraso con ese micrófono, también corrige la voz.
- **Reducir ruido** (`clean`) quita del micrófono el ruido que no para, como el de un ventilador. Viene activado, y es el mismo en **Antes de cantar** y en una sala. ymd lo dice siempre: `--clean 1` o `--clean 0` en `sing` y en `listen`. La ventana recuerda los micrófonos donde se desactivó, hasta 24; con **El del sistema** cuenta el que el sistema usa en ese momento. Una canción sigue como empezó, también después de una pausa larga: el cambio cuenta desde la siguiente. **Probar retraso** mide siempre el sonido tal como entra, así que `delay` no lo recibe.
- **El micrófono se abre con `play`** y se cierra con cada pausa. Si falla a mitad de la canción, se pausa: nadie pierde puntos por un cable.
- La línea siguiente sube 200 ms antes de cantarse, sin quitar la actual hasta la mitad de su última palabra.
- Cerrar la ventana, salir de ymd o que ymd se corte termina el programa: ya nadie le puede dar órdenes.

## Pantalla completa

Para cantar frente a una televisión. Es la misma en la pantalla de cantar y en la de una sala.

| #   | Requisito                                                                                                                                                                                         | Prueba                                                                             |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| P1  | El botón del final de la barra, F y F11 ponen la ventana en pantalla completa, en el monitor donde está, y la devuelven. Una tecla que se deja pulsada cuenta una vez                             | `wholeScreen.test.tsx`                                                             |
| P2  | **Esc** sale primero de la pantalla completa y después de la canción o, en una sala, la pausa. «Esc» se lee junto al botón solo cuando hace lo que dice ese botón                                 | `wholeScreen.test.tsx`, el de cantar y el de las salas                             |
| P3  | Los botones de la ventana no están y la barra de arriba no la arrastra                                                                                                                            | `wholeScreen.test.tsx`, `singing.spec.ts`                                          |
| P4  | La letra crece al 4,1 % del ancho, y la siguiente al 2,3 %, sin pasar del 7,3 % del alto. Una línea de más de 40 caracteres va un cuarto más pequeña, para que quepa en dos                       | `singing.spec.ts`, a 1280×720, 1920×1080 y 3840×2160                               |
| P5  | La barra y el cursor se esconden a los 3 s sin mover el ratón ni usar el teclado. Vuelven con el ratón, con una tecla o si el foco llega a la barra, y se quedan mientras el teclado esté en ella | `wholeScreen.test.tsx`, `singing.spec.ts`                                          |
| P6  | La barra no se esconde en una pausa, al terminar ni si algo falló. En una sala, tampoco mientras alguien pide entrar, y vuelve un momento si puede que no te oigan                                | `wholeScreen.test.tsx`, el de cantar y el de las salas                             |
| P7  | La barra conserva su sitio: al esconderse o volver no mueve nada, y no tapa la letra ni las notas. Con movimiento reducido no hay transición                                                      | `singing.spec.ts`                                                                  |
| P8  | Sigue entre turnos, en los resultados y con **Otra vez**. Al dejar la pantalla de cantar, de la forma que sea, la ventana recupera su tamaño y su sitio                                           | `wholeScreen.test.tsx`, el de cantar y el de las salas                             |
| P9  | Al esconder la ventana en la bandeja deja antes la pantalla completa, porque en Windows devolverle el tamaño también la muestra                                                                   | `wholeScreen.test.tsx`; en la ventana real, a mano                                 |
| P10 | Si el sistema la saca de la pantalla completa, la página lo sabe. En Linux, Tauri solo recuerda lo que pidió, así que se compara el tamaño de la ventana con el del monitor                       | `a_window_smaller_than_the_screen_does_not_take_all_of_it`, `wholeScreen.test.tsx` |

## Puntos

Los cuenta `core/src/karaoke/score.rs`, con la melodía que `ymd-karaoke` sacó de la voz original. Es una cuenta pura, que se prueba sin nadie cantando. La ventana no cuenta nada: sus colores son una ayuda para los ojos.

- **Qué se pide:** cada palabra de la letra. Donde no se sabe cuándo se canta cada una, las notas que hay dentro de la línea.
- **Lo que se perdona:** hasta 1,25 semitonos en **Fácil**, 1 en **Normal** y 0,5 en **Difícil** cuentan como acierto. A 2,25, 2 y 1,25 ya no cuentan. Entre medias baja poco a poco.
- **Qué es una voz:** lo que suena cerca del volumen habitual de quien canta. Lo mucho más bajo es la sala, o la música que se cuela de los parlantes. Una voz baja cuenta si ya se la oyó 2 s en **Antes de cantar**, donde no suena música: durante la canción no se distinguiría de los parlantes. Ese volumen es de cada micrófono, con **Reducir ruido** o sin él, y se olvida al cerrar ymd. El núcleo dice en cada voz y en la prueba si cuenta (`heard`), y la ventana solo pinta eso.
- **Una frase es completa** con el 70 % de lo que pide.

Los puntos tienen que ser justos. Con sonido en vez de micrófono:

| Entrada                                 | Se acepta    | Con la letra por palabras | Con la letra por líneas |
| --------------------------------------- | ------------ | ------------------------- | ----------------------- |
| La voz original                         | 9500 o más   | 10 000 en las tres        | 10 000 en las tres      |
| La voz original, una octava abajo       | 9500 o más   | 10 000 en las tres        | 10 000 en las tres      |
| La voz original, 3 semitonos arriba     | 2500 o menos | 0                         | 0                       |
| La voz de otra canción                  | 3000 o menos | 2358, 1935 y 1475         | 2200, 1863 y 1313       |
| La música que se cuela de los parlantes | 500 o menos  | 0                         | 0                       |
| Silencio                                | 0            | 0                         | 0                       |

Las tres cifras son de **Fácil**, **Normal** y **Difícil**. Lo comprueba `the_points_are_fair`, con lo que el programa oyó de verdad en cada caso.

Las marcas son para divertirse: poner una grabación delante del micrófono también da puntos, y ymd no intenta impedirlo.

## Escenario

Hay varios, y todos se mueven igual: cuáles son y de dónde salen está en [`escenarios.md`](escenarios.md).

Un teatro de papel donde un personaje actúa con quien canta. Es para los ojos: todo lo que dice está también en texto, y nada de él vuelve al núcleo.

| #   | Requisito                                                                                                                                                                                                                                                                                                                | Prueba                                                                                                                                                                          |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| E1  | El personaje tiene su propio sitio, el 30 % de la izquierda, y nunca tapa la letra ni las notas. Si la ventana es pequeña o el texto está ampliado, se encoge él                                                                                                                                                         | `singing.spec.ts`, a 880×560, 1180×760 y 1920×1080, y con el texto al 150 %; `layout.test.ts`                                                                                   |
| E2  | Abre la boca según el volumen de quien canta y la cierra a los 150 ms de silencio, sin saltos. No imita vocales, porque ymd no sabe cuál suena                                                                                                                                                                           | `puppet.test.ts`                                                                                                                                                                |
| E3  | El cuerpo sigue el pulso de la canción, y la cabeza sube con las notas altas. Si el pulso no es claro, sigue el volumen de la música                                                                                                                                                                                     | `a_song_without_a_clear_beat_follows_its_volume`, `pulse.test.ts`                                                                                                               |
| E4  | Hace un gesto en cada momento: **Perfecto**, racha, cambio de turno, final y récord. Cada gesto tiene dos versiones que se alternan, y una celebración va antes que cualquier otro. Si una frase se fue, da ánimo y nunca se burla                                                                                       | `puppet.test.ts`, `stage.test.ts`                                                                                                                                               |
| E5  | **Racha:** frases seguidas en **Bien** o **Perfecto**. A las 4 se encienden las luces. A las 8 el escenario florece, hasta que la racha se corte. Los silencios de la canción no la cortan                                                                                                                               | `streak.test.ts`, `stage.test.ts`                                                                                                                                               |
| E6  | **Estrellas:** de 1 a 5, a los 2000, 4000, 6000, 8000 y 9500 puntos                                                                                                                                                                                                                                                      | `streak.test.ts`                                                                                                                                                                |
| E7  | Quienes esperan su turno se ven al fondo y solo se balancean. En el cambio, uno se despide, baja el telón y entra el otro                                                                                                                                                                                                | `singing.spec.ts`, `stage.test.ts`                                                                                                                                              |
| E8  | La carátula es el cartel del escenario, si cabe. El escenario no la espera. Las luces usan los colores de ymd                                                                                                                                                                                                            | Capturas en claro y oscuro                                                                                                                                                      |
| E9  | Con movimiento reducido el escenario es una imagen quieta, que solo cambia entre un momento y otro. Nunca hay más de 3 destellos por segundo                                                                                                                                                                             | `singing.spec.ts`, `pulse.test.ts`                                                                                                                                              |
| E10 | **Sin escenario**, en la ventana **Escenarios**, deja la letra, las notas y los puntos. Si la PC baja de 40 cuadros por segundo durante 3 s, o de tres cuartos de los que da una pantalla más lenta, ymd apaga primero el decorado y luego los personajes, lo dice y no los vuelve a encender hasta la siguiente canción | `stage.test.ts`, `theater.test.tsx`                                                                                                                                             |
| E11 | Nada del escenario cambia los puntos                                                                                                                                                                                                                                                                                     | `theater.test.tsx` («the show never changes the score»)                                                                                                                         |
| P3  | 55 cuadros por segundo o más a 1920×1080, con 4 personajes                                                                                                                                                                                                                                                               | 118 en una laptop con Radeon 780M y pantalla de 120 Hz, sin tope. Ahora se dibujan unos 60 en cualquier pantalla más rápida, porque la otra mitad no se nota y costaba lo mismo |
| P7  | 32 MB de memoria el personaje que canta y 2 MB cada uno de los que esperan                                                                                                                                                                                                                                               | 0,9 MB cada dibujo. Quienes esperan usan una copia más pequeña                                                                                                                  |
| P8  | El escenario y su galería suman 200 KB al instalador como mucho. Los dibujos de los escenarios y de los personajes van en el add-on, no en ymd                                                                                                                                                                           | 122 KB, todo código. Con los dibujos dentro serían 351. Todo Karaoke, desde su primera versión, son unos 1194                                                                   |

- El personaje se elige en **Antes de cantar** y se recuerda con el nombre. Vienen dos, Kiri y Amate, y ninguno da ventaja.
- **Un personaje es una imagen con sus piezas y un `.json`** que dice dónde está cada una y por dónde se une a las demás. No lleva código: los gestos son de ymd y los hacen todos. La cara la dibuja ymd encima.
- Las cuentas están en `src/screens/karaoke/stage/`, aparte del dibujo: `streak.ts`, `pulse.ts`, `puppet.ts`, `skeleton.ts`, `layout.ts`, `show.ts` y `pace.ts`. El dibujo es un lienzo 2D que usa los mismos cuadros que las notas, y no dibuja nada cuando nada se mueve.
- Los personajes y sus gestos son propios. Nada de otros juegos, y ningún símbolo sagrado de adorno.

## Errores

| Código                                                        | Cuándo                                                                                                                                       |
| ------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| `karaoke_missing`, `separator_missing`, `transcriber_missing` | Falta algo por instalar. `missing` dice cuánto pesa todo junto                                                                               |
| `network`, `rate_limited`                                     | LRCLIB no responde, o pide esperar                                                                                                           |
| `no_lyrics`                                                   | No hay subtítulos escritos, LRCLIB ya no tiene esa letra, o no hay ni una palabra                                                            |
| `no_voice`                                                    | La canción no trae la voz original y la letra no dice cuándo se canta                                                                        |
| `lyrics_too_long`                                             | Más de 20 000 caracteres o 5000 palabras                                                                                                     |
| `song_too_long`                                               | Dura más de 20 minutos                                                                                                                       |
| `song_damaged`                                                | Lo preparado falta, está dañado o es de otra versión: hay que preparar la canción de nuevo                                                   |
| `microphone_failed`, `microphone_blocked`                     | El micrófono no está o lo tiene otro programa, o el sistema no da permiso. Al cantar no son un error: la canción se pausa y lo dice en `why` |
| `speakers_failed`                                             | No hay salida de sonido para los tonos de **Probar retraso**                                                                                 |
| `delay_unheard`                                               | El micrófono no oyó los tonos                                                                                                                |
| `karaoke_failed`                                              | El programa falló, tardó demasiado o dijo algo que no encaja. También si no lo hay para el sistema                                           |

## Seguridad y rendimiento

| #   | Requisito                                                                                                                                                                                                                                                                                                                                           | Prueba                                                                                                                                                                                                                                                                                                                     |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| S1  | El micrófono solo se abre en **Antes de cantar** y mientras suena la canción. Se cierra al pausar, terminar o salir; si el programa no termina en 1 s, ymd lo cierra. Con la ventana escondida la canción se pausa y la prueba del micrófono se cierra, diga lo que diga la página. Si ymd se corta, el programa lo nota en 2 s y lo cierra él solo | `the_microphone_closes_with_the_song`, `a_hidden_window_does_not_keep_the_song_going`, `one_that_cannot_be_told_to_pause_is_closed`, `a_program_that_does_not_let_go_is_closed`, `a_window_that_says_nothing_is_not_in_view`                                                                                               |
| S2  | La voz no se guarda ni sale del programa: a ymd le llegan solo la nota y el volumen, y no van a ningún registro. Tampoco los nombres de quien canta ni los de sus micrófonos                                                                                                                                                                        | `only_numbers_come_out`, `nothing_of_who_sings_is_logged`                                                                                                                                                                                                                                                                  |
| S3  | El programa no usa la red                                                                                                                                                                                                                                                                                                                           | CI de `ymd-karaoke`                                                                                                                                                                                                                                                                                                        |
| S4  | El programa solo se instala si coincide con la suma que lleva ymd, y no se ejecuta uno que ymd no instaló                                                                                                                                                                                                                                           | `a_karaoke_program_ymd_did_not_install_is_not_run`                                                                                                                                                                                                                                                                         |
| S5  | Una letra es solo texto, con límite venga de donde venga, y sin caracteres invisibles. No llega a ningún programa ni a ningún registro                                                                                                                                                                                                              | `pasted_lyrics_are_only_text`, `what_cannot_be_seen_is_taken_out`                                                                                                                                                                                                                                                          |
| S6  | Lo que dice o deja el programa se trata como ajeno: tiene límite de tamaño y de tiempo. Si se cuelga, se cierra                                                                                                                                                                                                                                     | `a_program_that_misbehaves_ends_the_song`, `the_answer_to_one_order_is_not_that_of_the_next_one`, `a_program_that_misbehaves_does_not_prepare_a_song`, `what_is_not_a_song_says_why_without_quoting_it`                                                                                                                    |
| S8  | LRCLIB solo recibe lo que se escribe en el campo, al pulsar **Buscar**, y el número de la letra elegida. Como cualquier sitio, ve la dirección de red. Ni el título ni la letra llegan a un registro                                                                                                                                                | `lyrics_are_looked_for_with_the_words_that_somebody_wrote`, `an_lrclib_that_misbehaves_only_says_so`                                                                                                                                                                                                                       |
| S9  | Lo que contesta LRCLIB se trata como ajeno: 4 MB y 20 s como mucho, sin seguir redirecciones, y es solo texto con los límites de S5. Si está ocupado, no se insiste                                                                                                                                                                                 | `an_lrclib_that_misbehaves_only_says_so`, `what_has_no_times_or_makes_no_sense_is_not_timed_lyrics`, `a_song_is_canceled_while_its_lyrics_come`                                                                                                                                                                            |
| S7  | Sin `unsafe`, `unwrap` ni `expect` propios. Cada programa recibe una lista de argumentos                                                                                                                                                                                                                                                            | Clippy                                                                                                                                                                                                                                                                                                                     |
| P1  | Preparar una canción de 4 minutos en 2 minutos o menos                                                                                                                                                                                                                                                                                              | Pendiente de medir con el programa real                                                                                                                                                                                                                                                                                    |
| P2  | Mientras se canta, 5 % del procesador y 150 MB más, sumando ymd y el programa                                                                                                                                                                                                                                                                       | Medido en la app real con una canción de 4 minutos y un archivo en vez de micrófono: 2,5 % del procesador y 140 MB más sin escenario; con él, de 2,7 a 4 % y de 170 a 210 MB. **La memoria pasa del límite:** unos 60 MB son lo que el navegador reserva en la tarjeta gráfica para dibujarlo. No crece durante la canción |
| P4  | 100 ms del micrófono al trazo                                                                                                                                                                                                                                                                                                                       | Medido en la app real: 77 ms de media y 86 ms como mucho, con el aviso ya dibujado, a 120 cuadros por segundo. Con el tope de 60 pueden ser 8 ms más                                                                                                                                                                       |
| P5  | Sin cantar ni preparar nada no hay ningún proceso abierto                                                                                                                                                                                                                                                                                           | `a_song_that_is_over_does_not_hold_the_program`, `canceling_stops_the_program_that_is_at_work`                                                                                                                                                                                                                             |
| P6  | 12 MB en disco por canción                                                                                                                                                                                                                                                                                                                          | Pendiente de medir con el programa real                                                                                                                                                                                                                                                                                    |
| P9  | Poner la letra a tiempo se puede parar en cualquier momento, y no pasa de 60 MB de memoria, además de los 40 MB del sonido mientras se escucha                                                                                                                                                                                                      | `it_stops_when_it_is_no_longer_wanted`                                                                                                                                                                                                                                                                                     |
