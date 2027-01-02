# Salas

Varias personas cantan por turnos, cada una en su casa. Quien canta manda su voz y sus puntos; los demás oyen esa voz sobre la música de su propia copia. El servidor es de quien crea la sala, en su cuenta gratis de Cloudflare, y lo monta ymd.

## Cómo se usa

1. **Karaoke → Cantar en línea → Crear sala.** La primera vez, **Conectar con Cloudflare** abre el navegador, y al aceptar ymd monta el servidor.
2. **Copiar invitación**, y se manda a los amigos.
3. Ellos pulsan **Entrar a una sala** y la pegan. Quien creó la sala ve «Ana quiere entrar» y pulsa **Dejar entrar**. No necesitan Cloudflare.
4. Quien creó la sala elige la canción. A quien no la tenga le sale **Descargar y preparar**.
5. Cantan por turnos: los demás oyen la voz, ven el trazo y los puntos, y al final sale la tabla.

En el código, quien creó la sala es el **anfitrión** (`host`) y los demás, **invitados** (`guest`).

## Comportamiento

| #   | Requisito                                                                                                                                                                                                                                                                                                                                                                                                                                                   | Prueba                                                                                                                                                                                                                                                                                                                                                                                                                   |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| F1  | ymd monta el servidor sin pasos a mano, y dice en cuál va                                                                                                                                                                                                                                                                                                                                                                                                   | `the_server_deploys_itself`                                                                                                                                                                                                                                                                                                                                                                                              |
| F2  | Hasta 8 personas, y el anfitrión deja entrar a cada una. La sala dura 4 horas como mucho. **Sacar** corta a esa persona en el acto y cambia la invitación. Quien ya no está para el anfitrión tampoco sigue en el servidor, aunque la conexión se cortara justo al sacarlo                                                                                                                                                                                  | `who_is_put_out_hears_nothing_more`, `who_the_host_does_not_know_is_put_out`, `who_was_put_out_without_a_connection_does_not_stay`                                                                                                                                                                                                                                                                                       |
| F3  | Cada quien descarga la canción con su propio ymd. El audio de la canción nunca pasa por la sala                                                                                                                                                                                                                                                                                                                                                             | `the_song_never_goes_through_the_room`                                                                                                                                                                                                                                                                                                                                                                                   |
| F4  | Todos juegan con la letra y las notas del anfitrión, para que los puntos se puedan comparar. Solo él elige canción y turnos                                                                                                                                                                                                                                                                                                                                 | `only_the_host_gives_orders`                                                                                                                                                                                                                                                                                                                                                                                             |
| F5  | Quien canta puede elegir **Que no me oigan**: comparte sus puntos y no su voz. Corta al instante y descarta lo que estaba por salir. Los demás lo saben, para que el silencio no parezca un fallo. La prueba del micrófono nunca se transmite                                                                                                                                                                                                               | `the_voice_stops_at_once`, `everybody_knows_who_is_not_heard`                                                                                                                                                                                                                                                                                                                                                            |
| F6  | Si alguien pierde la conexión, la sala sigue. Al volver en menos de 2 minutos conserva sus puntos, y si estaba cantando sigue donde iba cuando quiera. Cada corte tiene sus 2 minutos, y se intenta hasta el final. Si el servidor pierde la sala, la ronda sigue mientras a alguien le quede un turno, y se le espera lo mismo. Quien canta se entera en unos 6 s de que quizá no lo oyen, y la canción sigue: la conexión solo se da por perdida a los 20 | `a_cut_does_not_end_the_room`, `whoever_was_singing_goes_on`, `whoever_waited_for_their_turn_still_has_it`, `a_round_goes_on_while_somebody_has_to_sing`, `what_they_had_when_they_lost_the_connection_is_seen`, `each_cut_has_all_its_time`, `it_looks_until_the_end`, `whoever_sings_knows_soon_that_nobody_hears`, `a_network_that_stands_still_puts_nobody_out`, `whoever_comes_in_late_sees_how_long_a_place_waits` |
| F7  | Al llegar al tope gratis del día, lo dice con la hora en que se renueva                                                                                                                                                                                                                                                                                                                                                                                     | `the_daily_limit_is_told`                                                                                                                                                                                                                                                                                                                                                                                                |
| F8  | **Quitar mi servidor** lo borra de la cuenta, y **Actualizarlo** sale cuando ymd trae uno más nuevo. Los dos vuelven a pedir permiso. ymd solo toca el servidor que él creó. Si el montaje se corta, al volver a intentarlo sigue o empieza limpio. Nunca quedan dos: si ya hay uno, se actualiza ese, aunque se pida otra cuenta. Si el permiso es de otra y el de antes sigue ahí, lo dice y no monta nada                                                | `the_server_can_be_removed`, `a_half_made_server_is_mended`, `with_several_accounts_the_person_chooses`, `the_server_of_another_account_is_not_left_behind`                                                                                                                                                                                                                                                              |
| F9  | Antes de cantar, ymd comprueba que la copia de cada quien sea la misma canción: compara el volumen de la música a lo largo del tiempo con el del anfitrión. Si empieza antes o después, la ajusta. Si es otra versión, no deja jugar con ella                                                                                                                                                                                                               | `another_version_is_not_played`                                                                                                                                                                                                                                                                                                                                                                                          |
| F10 | Cada quien ve el personaje de los demás. Por la sala viaja su número y versión en la galería, nunca el dibujo. Si no se tiene, **Descargar los personajes**, y mientras sale uno incluido                                                                                                                                                                                                                                                                   | `a_character_never_goes_through_the_room`                                                                                                                                                                                                                                                                                                                                                                                |
| F11 | El anfitrión prepara los turnos y empieza cuando quiere, aunque alguien no tenga lista la canción: esa persona se queda y ve los puntos. Mientras se canta, el orden no cambia. Al terminar puede empezar otra vez con los mismos. Quien entra cuando ya empezaron recibe la canción y los turnos como van. Quien se fue sigue en la tabla con su nombre y su personaje                                                                                     | `they_sing_by_turns`, `nobody_sings_until_it_starts`, `whoever_cannot_hear_sees_the_points`, `whoever_comes_in_late_sees_the_same`, `whoever_leaves_keeps_their_character`, `nobody_sees_as_theirs_the_turn_of_who_left`, `whoever_comes_in_late_knows_who_left`, `whoever_came_back_sings_again`                                                                                                                        |
| F12 | **Solo escuchar**: quien lo elige no sale en el orden, y deja los turnos que tenía                                                                                                                                                                                                                                                                                                                                                                          | `whoever_only_listens_is_left_out`                                                                                                                                                                                                                                                                                                                                                                                       |
| F13 | Quien tiene el turno puede pasar (**Paso esta vez**), antes de cantar o mientras canta. El anfitrión puede **Saltar su turno**. Los demás dejan de oírlo en el momento                                                                                                                                                                                                                                                                                      | `a_turn_can_be_passed_or_skipped`, `a_turn_that_is_left_stops_sounding`                                                                                                                                                                                                                                                                                                                                                  |
| F14 | Si el anfitrión se va, la sala termina para todos, también si alguien canta. La ventana pregunta antes                                                                                                                                                                                                                                                                                                                                                      | `the_room_ends_when_the_host_leaves`                                                                                                                                                                                                                                                                                                                                                                                     |
| F15 | **Descargar y preparar** baja la canción con la cola de siempre y la prepara con la letra del anfitrión, sin el add-on de transcribir. Al terminar se compara. Si falla, dice por qué y se puede repetir. Si la copia cambia en el Catálogo, se mira otra vez                                                                                                                                                                                               | `the_song_is_downloaded_and_prepared_with_a_click`, `what_fails_can_be_tried_again`                                                                                                                                                                                                                                                                                                                                      |
| F16 | Lo que se oye de otra persona nunca le quita el sitio a lo que se abre en este equipo: una canción propia o la prueba del micrófono lo callan, y vuelve al cerrarlas. Quien oye elige el volumen o lo cierra, y no puede pausar a quien canta. Lo que cerró no se le abre otra vez en ese turno, aunque quien canta lo repita                                                                                                                               | `what_is_opened_here_goes_before_who_sings`, `whoever_hears_only_orders_what_they_hear`, `what_somebody_closed_does_not_open_again_in_that_turn`, `who_sings_does_not_open_the_song_again_and_again`                                                                                                                                                                                                                     |
| F17 | Una canción de una sala no deja marca: su letra es la del anfitrión, y una marca es de la letra propia                                                                                                                                                                                                                                                                                                                                                      | `everybody_hears_who_sings`                                                                                                                                                                                                                                                                                                                                                                                              |
| F18 | El anfitrión puede cambiar la invitación sin sacar a nadie: quien no fue admitido y sigue llamando, o llena la puerta para que nadie más llame, se queda sin ella. Los de dentro siguen, y a quien esperaba con la de antes se le dice que no entró                                                                                                                                                                                                         | `another_invitation_leaves_out_who_was_at_the_door`, `a_new_invitation_puts_nobody_out`, `who_keeps_the_door_busy_is_left_outside_it`                                                                                                                                                                                                                                                                                    |
| F19 | La **X** no deja abierta una sala propia sin que se sepa. Si ymd se va a quedar en la bandeja, pregunta antes: **Dejarla abierta** o **Cerrar la sala**; con Esc no pasa nada. A un invitado no le pregunta, porque no gasta su cuenta. Si la **X** cierra ymd, la sala termina con él                                                                                                                                                                      | `a_room_is_not_left_open_behind_without_asking`, `closingWithRoom.test.tsx` y `room.spec.ts`                                                                                                                                                                                                                                                                                                                             |

**Fuera de alcance:** salas públicas, chat de texto, video, dos voces a la vez y tablas mundiales.

## Seguridad

| #   | Requisito                                                                                                                                                                                                                                                                                                                                                                                  | Prueba                                                                                                                                                                                                                                                                                                                                                 |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| S1  | ymd no se conecta a nada hasta que se crea una sala o se entra en una. Al salir, corta                                                                                                                                                                                                                                                                                                     | `nothing_connects_by_itself`                                                                                                                                                                                                                                                                                                                           |
| S2  | El permiso de Cloudflare se usa una vez, se anula al terminar y no se guarda. Es amplio, y ymd lo avisa antes. Si no se pudo anular, lo dice y abre la página para quitarlo                                                                                                                                                                                                                | `the_permission_is_given_back`                                                                                                                                                                                                                                                                                                                         |
| S3  | Al conectar, ymd escucha la respuesta del navegador solo en `127.0.0.1`, una vez y durante 5 minutos, con PKCE (S256) y `state`                                                                                                                                                                                                                                                            | `a_foreign_answer_is_refused`                                                                                                                                                                                                                                                                                                                          |
| S4  | Voz, letra, nombres y puntos van cifrados de extremo a extremo. La clave viaja en la parte de la invitación que nunca llega al servidor. Cloudflare solo ve direcciones, horas y tamaños. Lo que ya se oyó no se vuelve a oír, aunque el servidor lo repita o diga que la sala es otra                                                                                                     | `the_server_reads_nothing`, `what_was_heard_is_never_heard_again`, `what_the_server_repeats_is_not_heard`                                                                                                                                                                                                                                              |
| S5  | Solo el dueño crea salas en su servidor, con una llave que queda en el llavero del sistema. El servidor marca de quién es cada mensaje, y solo acepta órdenes del anfitrión                                                                                                                                                                                                                | `a_stranger_opens_no_room`, `nobody_speaks_for_another`, `a_name_is_of_who_has_the_number`                                                                                                                                                                                                                                                             |
| S6  | Una invitación solo vale si apunta a `https://….workers.dev`, sin redirecciones, y ymd enseña el nombre del servidor antes de conectar. Una canción solo puede venir de un sitio que yt-dlp conoce por su nombre, y no se descarga nada sin un clic                                                                                                                                        | `an_invitation_cannot_lead_elsewhere`                                                                                                                                                                                                                                                                                                                  |
| S7  | Lo que llega de la sala se trata como ajeno, también lo del servidor: texto simple, mensajes de 4 KB como mucho, 20 por segundo por persona y puntos dentro de lo posible. A quien no da abasto se le corta sin frenar a los demás, y puede volver. Nadie de la sala retrasa a los demás diciendo muchas cosas, ni les abre la canción sin fin. ymd deja a un servidor que manda demasiado | `a_rude_guest_is_put_out`, `who_left_is_told_by_the_host_and_looked_at`, `the_longest_table_fits`, `a_slow_guest_delays_nobody`, `who_says_too_much_holds_nobody`, `a_server_that_says_too_much_is_left`, `a_message_without_an_end_is_left`, `a_stream_of_songs_is_not_all_read`, `a_turn_does_not_begin_without_end`, `only_some_can_be_at_the_door` |
| S8  | El servidor no guarda nada ni lleva registros. Es un solo archivo, `rooms/server.js`                                                                                                                                                                                                                                                                                                       | Revisión del código                                                                                                                                                                                                                                                                                                                                    |
| S9  | Los registros de ymd no llevan nombres, invitaciones, letras ni direcciones de servidor                                                                                                                                                                                                                                                                                                    | Revisión del código                                                                                                                                                                                                                                                                                                                                    |
| S10 | `ymd-karaoke` sigue sin red: la voz va y viene por ymd                                                                                                                                                                                                                                                                                                                                     | Su CI                                                                                                                                                                                                                                                                                                                                                  |

Dos avisos que ymd muestra al entrar: los de la sala oyen tu voz cuando cantas, y cualquiera de ellos podría grabarla.

## Rendimiento

| #   | Requisito                          | Límite                                                                       |
| --- | ---------------------------------- | ---------------------------------------------------------------------------- |
| P1  | Montar el servidor                 | 30 s                                                                         |
| P2  | De la voz a los oídos de los demás | 1 s                                                                          |
| P3  | Internet mientras se canta         | 45 kbps de subida: Opus a 24 kbps en 10 mensajes por segundo, más los puntos |
| P4  | Plan gratis                        | Unas 28 horas de sala al día por cuenta: 13 000 GB-s entre 0,128 por segundo |
| P5  | Sin sala                           | Ninguna conexión, ningún proceso                                             |

## La invitación

`https://ymd-rooms.<cuenta>.workers.dev/#<sala>.<puerta>.<clave>`

Todo en base64url sin relleno: la sala son 16 bytes al azar (22 letras), la puerta 16 (22) y la clave 32 (43). Lo que va tras `#` no lo manda ningún navegador. Si alguien la abre en uno, el servidor enseña una página simple que dice, en español e inglés, dónde se pega en ymd: **Karaoke → Cantar en línea → Entrar a una sala**, con los nombres que tienen en la aplicación.

La **puerta** es lo que cambia al sacar a alguien: sin la nueva nadie puede ni llamar. La **clave** no cambia, porque a quien se sacó el servidor ya no le manda nada.

## El servidor

Un Worker con un Durable Object por sala. No guarda nada: la sala vive en su memoria mientras haya alguien conectado (`accept()`, sin hibernación ni `storage`). No usa alarmas: necesitan `storage`, y solo servirían para despertar una sala que ya se olvidó. El reloj es un `setTimeout` de 5 s que se renueva, así que los plazos se cumplen con hasta 5 s de retraso.

`GET /` responde la página simple. `GET /v1` responde `{"ymd":"rooms","version":1}`. `GET /v1/rooms/<sala>` con `Upgrade: websocket` entra, con una de estas cabeceras `Authorization`:

| Cabecera         | Quién es                                | Si no vale                                             |
| ---------------- | --------------------------------------- | ------------------------------------------------------ |
| `Host <llave>`   | El dueño. Abre la sala, o vuelve a ella | 403                                                    |
| `Door <puerta>`  | Alguien que llama                       | 404, igual si la sala no existe que si la puerta no es |
| `Seat <asiento>` | Un invitado que ya estaba y volvió      | 404                                                    |

A quien llama y no cabe se le contesta **409**, sin aceptar la conexión: ya son 8, ya llaman 4 o llaman demasiado seguido. Una conexión aceptada solo para decirle que no queda abierta cuanto quiera quien la tiene. ymd lo entiende como `full`, y no insiste.

Además: 403 si la petición trae `Origin`, 405 si no es `GET`, 426 si no pide un WebSocket, 429 si la cuenta llegó al tope gratis del día (se renueva a las 00:00 UTC) y 503 si Cloudflare falla. Si se acaban las peticiones del Worker, el 429 lo pone Cloudflare con su propia página.

La llave del dueño está en el Worker como `secret_text`, `HOST_KEY` (32 bytes, base64url), y se compara en tiempo constante. Una petición con `Origin` se rechaza: ymd no es una página.

**Control:** mensajes de texto, JSON. El anfitrión es siempre el `0`, y los demás del 1 al 250, sin repetir un número en la misma sala. El número se da al entrar: quien llama tiene uno aparte, el de su llamada (`call`), que no se acaba. Si no, llamar 250 veces dejaría la sala sin números.

| Del servidor                                                                              | Cuándo                                                                                                                                                                                                                                                                                        |
| ----------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `{"t":"in","you":3,"seat":"…","left":14400,"people":[0,2,3],"away":[{"id":2,"left":92}]}` | Ya está dentro, o volvió. `left` son los segundos que le quedan a la sala. `people` incluye a todos, también a los de `away`, que dice cuántos segundos les queda a cada uno para volver: así quien entra tarde ve la misma cuenta atrás que los demás. ymd lo toma como ajeno: entre 0 y 120 |
| `{"t":"wait"}`                                                                            | Llamó, y espera                                                                                                                                                                                                                                                                               |
| `{"t":"knock","call":17,"card":"…"}`                                                      | Al anfitrión: alguien llama. `card` es base64url de algo cifrado. Si el anfitrión vuelve, se repite por cada quien espera                                                                                                                                                                     |
| `{"t":"unknock","call":17}`                                                               | Al anfitrión: esa llamada terminó sin entrar, por lo que sea                                                                                                                                                                                                                                  |
| `{"t":"joined","id":4,"call":17}`                                                         | A los demás: entró, y es quien llamó con ese `call`                                                                                                                                                                                                                                           |
| `{"t":"away","id":4}`                                                                     | A los demás: perdió la conexión. Se le guarda el sitio 2 minutos                                                                                                                                                                                                                              |
| `{"t":"back","id":4}`                                                                     | A los demás: volvió. También si nadie había notado el corte, porque hay que contarle otra vez cómo va todo                                                                                                                                                                                    |
| `{"t":"left","id":4}`                                                                     | A los demás: ya no está, y su asiento no vale                                                                                                                                                                                                                                                 |
| `{"t":"here"}`                                                                            | Contesta a `here`                                                                                                                                                                                                                                                                             |
| `{"t":"out","why":"…"}`                                                                   | La última                                                                                                                                                                                                                                                                                     |

| `why`      | Qué pasó                                                             | ¿Puede volver con su asiento?                 |
| ---------- | -------------------------------------------------------------------- | --------------------------------------------- |
| `refused`  | El anfitrión no lo dejó entrar, o cambió la puerta mientras esperaba | No tenía                                      |
| `full`     | El anfitrión lo dejó entrar y ya son 8, o no quedan números          | No tenía                                      |
| `put_out`  | El anfitrión lo sacó                                                 | No                                            |
| `over`     | Se acabó el tiempo, o el anfitrión se fue                            | No                                            |
| `rude`     | Se saltó el protocolo o un límite                                    | No. El anfitrión sí, con su llave             |
| `slow`     | No lee lo que le llega, o lleva 45 s sin decir nada                  | Sí, en 2 minutos: para los demás es un `away` |
| `replaced` | Entró otra vez desde otro lado con el mismo asiento                  | La conexión nueva es la que vale              |

| Al servidor                                           | Quién       | Qué hace                                                                    |
| ----------------------------------------------------- | ----------- | --------------------------------------------------------------------------- |
| `{"t":"open","door":"…"}`                             | Anfitrión   | Lo primero, al abrir y cada vez que vuelve. También cambia la puerta        |
| `{"t":"knock","card":"…"}`                            | Quien llama | Lo primero, y una sola vez. `card`, 1024 letras como mucho                  |
| `{"t":"admit","call":17}`, `{"t":"refuse","call":17}` | Anfitrión   | Deja entrar, o no                                                           |
| `{"t":"put_out","id":4,"door":"…"}`                   | Anfitrión   | Saca y cambia la puerta, todo a la vez. La cambia aunque ya se hubiera ido  |
| `{"t":"singer","id":4}`                               | Anfitrión   | De quién pasan los mensajes del canal 3. `null` para nadie                  |
| `{"t":"here"}`                                        | Todos       | Sigue ahí. Cada 15 s, también quien espera en la puerta. Y tras 15 mensajes |
| `{"t":"leave"}`                                       | Todos       | Se va. Si es el anfitrión, la sala termina                                  |

Un mensaje que no está aquí, o que no le toca a quien lo manda, es `rude`. Nombrar a alguien que se acaba de ir no lo es: se ignora.

Al cambiar la puerta, a quien estaba llamando con la anterior se le corta (`refused`): podría ser la persona que se sacó.

**Si se pierde la sala.** Cloudflare puede reiniciar el objeto, y si no queda nadie conectado puede olvidarlo antes de los 2 minutos (desde los 70 s). El anfitrión lo nota al volver: su `seat` en `in` es otro. La sala empieza entonces de cero, con la misma puerta que ymd manda en `open`, y ymd olvida los números de antes, pero no lo que ya oyó. A los demás su asiento les da 404, y vuelven a llamar con la invitación: mientras esperan están como quien llama por primera vez, sin número, gente, turnos ni canción a la vista, y la canción sigue ahí al entrar (`a_room_that_was_lost_while_they_sang_can_sing_again`). Hasta que el anfitrión dice cuál es, nadie la tiene lista (`nobody_is_ready_before_there_is_a_song`). Si la puerta cambió desde que entraron, esa ya no vale: necesitan la nueva.

**La ronda sigue mientras alguien tenga que cantar.** A quien le queda un turno se le espera como a quien se corta: 2 minutos, con la misma cuenta atrás para todos, y el anfitrión puede saltarlo o sacarlo. El servidor no sabe de esa persona, así que el tiempo lo lleva el ymd del anfitrión, desde que vuelve a entrar. Si no llega, su turno queda en `left` y la ronda sigue o termina como cualquiera, con sus puntos (`a_round_goes_on_while_somebody_has_to_sing`, `who_is_waited_for_can_be_skipped_or_put_out`). A quien ya no le toca nada no se le espera.

**Quien vuelve** es otra persona para el servidor. El anfitrión lo reconoce por lo mismo que ve en la puerta, su nombre y su personaje, y le devuelve lo que tenía en la tabla: sus puntos y los turnos que le quedan (`whoever_waited_for_their_turn_still_has_it`). Si estaba cantando, lo repite desde el principio y con otro número de turno, porque en la puerta ymd olvida lo que hizo; cuenta para el tope de 10 comienzos. Nadie canta dos veces por eso: el turno es el mismo, y hay uno (`nobody_sings_twice_after_the_room_was_lost`).

**El número de quien no está.** Tras perderse la sala, el que tenía es de otra persona. El anfitrión le pone uno que el servidor no da a nadie, desde 256, y no lo repite; también a quien se va y deja algo en la tabla. Quien entra después no conoció a esa persona, así que el anfitrión dice quién es con `gone` (`nobody_sees_as_theirs_the_turn_of_who_left`, `whoever_comes_in_late_knows_who_left`). «Otra vez» es con los que están (`whoever_came_back_sings_again`).

**Si el servidor y el anfitrión no están de acuerdo.** Lo que el anfitrión pide puede perderse con la conexión sin que nadie lo note. Cada vez que entra, después de `open`, manda `put_out` por cada quien esté en `people` y él no conozca, con la puerta de ahora. Lo mismo si llega un `joined` de una llamada que no dejó entrar.

**Si ya no hay servidor.** Según su documentación, Cloudflare contesta 404, con su error 1042, por una dirección de `workers.dev` sin servidor. El nuestro nunca le da 404 al dueño, así que para él es `room_server_missing`; para un invitado es `room_not_found`, porque no puede distinguirlo.

**Lo que se reparte:** mensajes binarios. De ymd al servidor, `[canal][destino][cifrado…]`; del servidor a ymd, `[canal][de quién][cifrado…]`.

| Canal | Qué lleva                          | Quién puede                  | `destino`                                    |
| ----- | ---------------------------------- | ---------------------------- | -------------------------------------------- |
| 1     | Lo que dice cualquiera             | Todos                        | 255 para todos los demás, o el número de uno |
| 2     | Órdenes                            | Solo el anfitrión            | Igual                                        |
| 3     | La voz y los puntos de quien canta | Solo a quien nombró `singer` | 255                                          |

Un mensaje para un número que no está, o para uno mismo, se ignora. El del canal 3 de quien ya no canta, también.

Límites:

- 4096 bytes por mensaje, y 20 por segundo por persona con 60 de margen. Los de control y `here` cuentan.
- Volver con el asiento gasta 15 de ese margen, y a la puerta se puede llamar unas 4 veces seguidas y luego 1,3 por segundo entre todos. Cada entrada le da trabajo al anfitrión.
- 8 dentro, contando a los que se les guarda el sitio, y 4 llamando a la vez.
- 30 s para decir quién se es, y para que el anfitrión mande `open`. 45 s sin decir nada.
- 256 KB esperando a alguien lento (`bufferedAmount`).

El anfitrión tiene el mismo límite que los demás: lo que manda a quien vuelve va a su paso, no de golpe.

`close()` solo pide que se cierre: a quien no contesta no se le manda ni se le escucha nada más, pero su conexión sigue abierta. Por eso la sala, 10 s después de terminar, se borra de la memoria con `abort()`, que las corta todas.

## El cifrado

Cada mensaje binario y cada `card` es `nonce (24 al azar) + XChaCha20-Poly1305`. La clave es SHA-256 de `"ymd room 1" + sala + clave`. Los datos asociados son `[canal][de quién]`; en una `card`, `[0][0]`. Así el servidor no puede cambiar de dueño un mensaje. Dentro, lo primero son 16 bytes: 8 de la **sesión**, un número al azar que cada ymd toma al entrar en la sala, y 8 de un **contador** que solo sube, por canal. En una `card` van a cero.

Quien oye guarda, por cada número de persona, hasta 16 sesiones y por dónde va cada una. No olvida ninguna mientras dure la sala: ni al volver, ni si el servidor da otro asiento o dice que la sala es otra. Así nada se oye dos veces. Una sesión nueva sí se oye, porque quien vuelve a entrar trae otra; pasadas 16 del mismo número, las nuevas se ignoran.

Los nombres tampoco los decide el servidor: cada quien dice su `card` al anfitrión al entrar, cifrada con su número, y el nombre es de quien la dijo.

**Lo que todavía puede hacer quien maneja el servidor:**

- Ver quién está conectado, cuándo y cuánto dice, por el tamaño.
- Guardar, retrasar o descartar mensajes, y cortar a quien quiera.
- Enseñar mensajes viejos de esa sala a quien acaba de entrar, que no los había oído: órdenes, nombres o voz.
- Enseñarle otra vez al anfitrión la `card` de alguien que ya llamó. Si lo deja entrar no pasa nada: sin la clave no puede decir ni oír nada.

No puede leer nada, inventar un mensaje, cambiarlo ni ponerlo a nombre de otro.

## Lo que se dicen

JSON en UTF-8 dentro de los canales 1 y 2. Uno que no cabe va en partes. Un mensaje que no se conoce se ignora, así que una versión nueva puede agregar otros.

| Canal 1                                                                            | Qué es                                                                                                                                                                                                          |
| ---------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `{"t":"card","name":"Ana","character":{"id":"xolo-1","version":1},"ymd":"0.22.0"}` | Quién soy. También es lo que lleva `card` al llamar, y se le dice otra vez al anfitrión al entrar, y al cambiar de nombre o de personaje. Una igual a la anterior se ignora. Un personaje propio va como `null` |
| `{"t":"copy","song":2,"state":"missing","progress":null}`                          | Cómo va mi copia: `missing`, `preparing` (con `progress`, de 0 a 1), `checking`, `other`, `ready`                                                                                                               |
| `{"t":"listens","listens":true}`                                                   | Solo escucho, o ya no                                                                                                                                                                                           |
| `{"t":"mutes","muted":true}`                                                       | No quiero que me oigan, o ya sí. Es solo para que se sepa: la voz ya no sale                                                                                                                                    |
| `{"t":"sung","turn":5,"points":8420,"hits":84,"best":3}`                           | Terminé. `best` es el número de la mejor línea, o `null`. Va detrás de la última voz                                                                                                                            |
| `{"t":"stopped","turn":5,"again":false}`                                           | Dejé el turno. Con `again` no fue a propósito (falló algo), y lo repito                                                                                                                                         |

| Canal 2                                                                                                        | Qué es                                                                                                                                                                                                                                                                                                                                                     |
| -------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `{"t":"people","people":[{"id":0,"name":"…","character":null}]}`                                               | Quiénes son, según el anfitrión, cuando cambia. A todos, una vez por segundo como mucho                                                                                                                                                                                                                                                                    |
| `{"t":"song","song":2,"is":{"extractor":"Youtube","id":"…","title":"…","ms":241300,"parts":9}}`                | La canción. `is` es `null` si no hay                                                                                                                                                                                                                                                                                                                       |
| `{"t":"part","song":2,"part":0,"data":"…"}`                                                                    | Letra, notas y volumen, comprimidos con deflate y en base64                                                                                                                                                                                                                                                                                                |
| `{"t":"gone","gone":[{"id":256,"name":"…","character":null,"left":92}]}`                                       | De los que salen en `turns`, quiénes no están para el servidor. `left` son los segundos que se les espera, si se les espera. Va justo antes de `turns`, y no va si están todos. Es otro mensaje porque la tabla y los nombres más largos no caben en uno. ymd acepta 14, solo desde el 256 y con `left` entre 0 y 120, y los mira como a cualquier tarjeta |
| `{"t":"turns","turns":[{"turn":5,"who":0,"state":"next","points":null}],"difficulty":"normal","playing":true}` | El orden, y cómo va. Entero cada vez. `state` es `next`, `singing`, `done` o `left`; `points`, `{"points":8420,"hits":84,"best":3}`. En `next` son los que tenía quien se cortó a la mitad. `who` es alguien de `people` o de `gone`                                                                                                                       |

El canal 3 no es JSON: va 10 veces por segundo, y su forma está en `rooms/beat.rs`: el turno y cuántas veces empezó, lugar de la canción, si está en pausa o terminó, puntos, racha, cómo fueron las últimas 4 líneas, hasta 4 notas con su volumen y, si se comparte la voz, 5 paquetes de Opus de 20 ms. Los puntos y las notas de un paso son los de su sonido.

**Los turnos.** `turns` solo prepara, con todos en `next`. `playing` pasa a `true` al empezar, y a `false` cuando todos están en `done` o `left`, sea lo que sea lo que cambió los turnos. El turno en curso es el primero que no terminó, y el anfitrión le dice al servidor quién es con `singer`. Si algo falla, quien repite el turno lo hace con otro número: así nada que venga en camino cuenta para el nuevo.

**Quien canta pierde la conexión.** El programa se cierra y guarda dónde iba con sus puntos, como en una pausa larga. El turno vuelve a `next` con el mismo número, y al volver `room_sing` lo sigue desde ahí. Nada viejo cuenta: el servidor suelta la conexión anterior antes de decir `back`, y ymd tira lo que estaba por salir. Lo que cantó sin que llegara no lo oyen los demás, que saltan a donde sigue; los puntos están completos. Probar el micrófono antes de seguir no pierde el sitio (`to_try_a_microphone_does_not_lose_the_place`); si entretanto abrió otra canción en ymd, el turno empieza desde el principio. Quien entra mientras tanto no lo oyó: `score` del turno tiene los puntos que llevaba, los últimos que oyó el anfitrión (`what_they_had_when_they_lost_the_connection_is_seen`). Si el servidor perdió la sala, quien no es el anfitrión llama otra vez a la puerta y repite su turno.

**Cuántas veces empieza un turno.** A cada comienzo se abre la canción en los equipos de todos. Dentro de un turno solo cuenta un comienzo más nuevo que el último, y son 10 como mucho por lugar de la tabla, sumando los de quien lo repite con otro número: sobra para quien pierde la conexión, que al seguir cuenta como otro comienzo, y no para abrir y cerrar sin fin. Además ymd no abre lo de otra persona más de una vez por segundo.

**Una pausa larga.** A los 30 s el programa se cierra y suelta el micrófono, como cuando se canta a solas. El turno sigue siendo de quien canta: `room_sing` abre la canción donde iba, con sus puntos y en pausa, y los demás siguen oyendo el mismo comienzo. Si no vuelve, el anfitrión tiene **Saltar su turno** (`a_long_pause_does_not_lose_the_turn`, `a_long_pause_can_be_skipped_or_cut`).

**Quien vuelve o entra tarde** recibe del anfitrión `people`, `song` con sus partes y `turns`, y de cada uno su `copy`, su `listens` y su `mutes`. Esos pueden llegar antes que lo del anfitrión: se guardan hasta saber de quién y de qué canción son.

**Todos juegan con lo que mandó el anfitrión,** también él: letra, notas y volumen salen de las mismas partes. Cada quien los mueve lo que su copia empieza antes o después, hasta 60 s.

**De dónde se descarga.** Por la sala viajan el sitio y el identificador, nunca una dirección. ymd la arma (`rooms/address.rs`) solo para los sitios donde basta con eso y con un identificador que tenga la forma de los de ahí: YouTube, SoundCloud, Vimeo, Dailymotion y BiliBili. De otro sitio, `gettable` es `false`, y hay que descargarla a mano.

**El ritmo.** ymd manda como mucho 16 mensajes por segundo con 30 de margen: menos de lo que el servidor admite. En este orden:

1. Lo que se le pide al servidor: sacar, no dejar entrar, quién canta.
2. La voz. La que esperó más de 1 s se descarta.
3. Lo que se dice y las partes de una canción, uno de cada. Una parte nunca sale antes que la orden `song` de la suya.

De cada cosa espera solo la última para cada quien: unos turnos nuevos ocupan el lugar de los que no habían salido. Así, quien cambia de nombre sin parar no retrasa a nadie. Si aun así esperan más de 256, la conexión no sirve y se deja. Sin conexión no se guarda nada: al volver se cuenta todo otra vez.

**Lo que va en camino.** Una red que se queda quieta unos segundos guarda lo que se dijo y lo entrega de golpe, y el servidor sacaría por `rude` a quien canta. Por eso ymd no deja más de 30 mensajes sin respuesta: pregunta con `here` tras cada 15, y cada respuesta dice que llegó todo lo anterior. Con 30 en camino espera, y la voz de más de 1 s se descarta (`rooms/flight.rs`, `a_network_that_stands_still_puts_nobody_out`).

**Una red que calla sin cerrarse.** ymd da por perdida la conexión a los 40 s sin oír nada del servidor, que contesta a cada `here`. Mientras alguien canta aquí para los demás son dos plazos:

- A los 6 s, `Room.unheard` pasa a `true`: quizá no lo oyen. No se toca nada más, y vuelve a `false` en cuanto llega algo. Un tropiezo corto de la wifi se queda aquí.
- A los 20 s, se da por perdida.

Preguntar tras cada 15 mensajes es cada segundo y medio de canto: en 4 horas, 8640 mensajes más si se cantara todo el tiempo. Cloudflare cuenta 20 como una petición, así que son 432, el 0,4 % de las 100 000 del día. Las respuestas no cuentan, y el tiempo del servidor no cambia.

**Lo que ymd acepta oír.** El servidor puede ser de cualquiera, así que ymd pone sus propios límites:

- **200 mensajes por segundo, con 2000 de margen.** Los otros 7 pueden decir 140 entre todos, y una red que se paró 10 s los da todos juntos.
- **Lo mismo en bytes,** a 4096 por mensaje: 800 KB por segundo y 8 MB de margen. Un mensaje que nunca termina también cuenta.
- **Una canción a la vez.** Solo se lee la última, y después se descansa 19 veces lo que tardó, 10 s como mucho: un 5 % de un procesador. Igual al comparar la copia propia.
- **4 llamando a la vez,** como en el servidor. A los demás se les dice que no.
- **La ventana se entera cada 50 ms** de lo que dicen otros, y al momento de lo que se hace aquí.

Pasados los dos primeros, ymd deja la sala como con un servidor roto (`lost`), y no insiste.

## La voz

`ymd-karaoke sing --share 1` además dice, 10 veces por segundo mientras el micrófono está abierto, `{"type":"sound","ms":12300,"opus":["…","…"]}`: paquetes de 20 ms, mono, 24 kbit/s, en base64, y el lugar de la canción donde empieza el primero, ya corregido con el retraso. La orden `{"do":"share","on":false}` corta al instante. Lo que se comparte ya no lleva lo que se cuela de los parlantes, hasta donde se puede: con quien calla, es silencio.

`ymd-karaoke hear --protocol 1 --song carpeta [--output ID] [--music 0.8] [--voice 1] [--shift 0]` hace sonar la música de la copia propia con la voz que le llega. Recibe `{"do":"sound","ms":12300,"opus":["…"]}`, `volume`, `pause`, `end`, `alive` y `stop`. Empieza a sonar cuando tiene 600 ms de voz por delante, y dice `playing`, `position`, `paused` y `done` como `sing`. Si la voz se corta, la música sigue 2 s y luego se pausa sola hasta que vuelva. Si se atrasa más de 1,5 s, salta. `--shift` es cuánto más tarde empieza la copia propia que la del anfitrión, hasta 60 s. Todos los lugares de los que habla son de la canción del anfitrión. Su `PROTOCOL.md` manda.

Un paso de voz sin sonido (**Que no me oigan**) va con `"opus":[]`: marca el lugar, y la música sigue igual.

## Montar el servidor

1. **Permiso.** Dos caminos detrás de una misma interfaz. Con la aplicación de ymd registrada en Cloudflare, OAuth con PKCE: `https://dash.cloudflare.com/oauth2/auth`, `/oauth2/token` y `/oauth2/revoke`. Mientras no lo esté, un enlace abre Cloudflare con el permiso ya rellenado (`https://dash.cloudflare.com/profile/api-tokens?permissionGroupKeys=[{"key":"workers_scripts","type":"edit"}]&accountId=*&zoneId=all&name=ymd`), la persona lo crea y lo copia, y ymd lo toma del portapapeles solo si tiene la forma de uno, como la clave de BotFather.
2. **Cuenta.** `GET /accounts`. Si hay varias, se pregunta. Si ymd ya tiene un servidor, va en la cuenta de ese. Si el permiso no es para ella, mira en `GET /v1` si el servidor sigue ahí: solo con un 404 monta uno en otra; si no, falla con `cloudflare_permission`.
3. **Dirección.** `GET /accounts/{id}/workers/subdomain`. Si no hay, `PUT` con uno al azar, `ymd-` y 8 letras.
4. **¿Hay uno ya?** `GET /accounts/{id}/workers/scripts`. `ymd-rooms` con la etiqueta `ymd` es suyo y se reemplaza. Sin ella no se toca, y se dice.
5. **Subir.** `PUT /accounts/{id}/workers/scripts/ymd-rooms`: `metadata` con `main_module`, `compatibility_date`, `tags: ["ymd"]`, `observability: {"enabled": false}`, los `bindings` `ROOMS` (`durable_object_namespace`, `Room`) y `HOST_KEY` (`secret_text`), y `migrations: {"new_tag":"v1","new_sqlite_classes":["Room"]}` solo si es nuevo.
6. **Encender.** `POST …/scripts/ymd-rooms/subdomain` con `{"enabled":true,"previews_enabled":false}`, y `GET /v1` hasta que conteste.
7. **Anular el permiso.** `/oauth2/revoke`. Con el enlace no puede hacerlo ymd: dice que se borre, y abre la página.

La llave del dueño y la dirección quedan en el llavero del sistema.

## El contrato con la ventana

```rust
pub enum RoomServerStep { Browser, Token, Account, Choice, Address, Upload, Starting, GivingBack }
pub enum RoomServerState { None, Making { step: RoomServerStep }, Ready { name: String, outdated: bool }, Failed { step: RoomServerStep, error: JobError } }
pub struct RoomAccount { pub id: String, pub name: String }
pub struct RoomServer {
    pub state: RoomServerState,
    pub signs_in: bool,               // hay OAuth; si no, solo se puede copiar un permiso
    pub by_hand: bool,                // el permiso de ahora, o el que quedó, es uno copiado
    pub accounts: Vec<RoomAccount>,   // para elegir, en Choice
    pub account: Option<RoomAccount>, // en cuál va, y qué dirección tendrá: en cuanto se
    pub address: Option<String>,      // saben, y también después de fallar
    pub page: Option<String>,         // lo que hay que abrir ahora en Cloudflare
    pub leftover: bool,               // queda un permiso que solo la persona puede borrar
}
pub struct RoomCharacter { pub id: String, pub version: u32 }
pub struct RoomMe { pub name: String, pub character: Option<RoomCharacter> }
pub enum RoomOut { Refused, PutOut, Over, Full, Rude, Replaced, Lost, Limit }
pub enum RoomPhase { Connecting, Waiting, In, Lost, Out { why: RoomOut, until: Option<i64> } } // until: con Limit, cuándo se renueva
pub enum RoomCopy { Missing, Preparing { progress: Option<f64> }, Checking, Other, Ready }
pub struct RoomPerson {
    pub id: u16,                      // el anfitrión es el 0; desde 256, a quien se espera y el servidor no conoce
    pub name: String,
    pub character: Option<RoomCharacter>,
    pub away_until: Option<i64>,      // sin conexión, y hasta cuándo se le guarda el sitio
    pub listens: bool,
    pub muted: bool, // eligió que no lo oigan: llegan sus puntos y no su voz
    pub copy: RoomCopy,
}
pub struct RoomKnock { pub call: u32, pub name: String, pub character: Option<RoomCharacter> }
pub struct RoomSong {
    pub item_id: Option<i64>,         // la copia propia en el catálogo, preparada o no
    pub title: String,
    pub ms: u64,
    pub site: String,
    pub gettable: bool,               // ymd sabe descargarla
    pub error: Option<JobError>,      // por qué no se pudo descargar o preparar
}
pub enum RoomTurnState { Next, Singing, Done, Left }
pub struct RoomTurn { pub turn: u32, pub who: u16 /* desde 256, de quien no está para el servidor */, pub name: String, pub character: Option<RoomCharacter>, pub state: RoomTurnState, pub score: Option<SingScore> /* en Next, lo que llevaba al cortarse */ }
pub struct Room {
    pub room_id: JobId,               // la de este equipo: cambia cada vez que se entra
    pub phase: RoomPhase,
    pub server: String,
    pub me: u8,
    pub host: bool,
    pub ends_at: i64,
    pub invitation: Option<String>,   // solo el anfitrión
    pub people: Vec<RoomPerson>,      // hasta 8, y a quien se espera: la ventana decide a quién muestra el escenario
    pub knocks: Vec<RoomKnock>,
    pub song: Option<RoomSong>,
    pub difficulty: SingDifficulty,
    pub turns: Vec<RoomTurn>,
    pub playing: bool,
    pub muted: bool,
    pub unheard: bool,               // canta, y desde hace unos segundos no llega nada del servidor
}
pub struct RoomSheet { pub ms: u64, pub marks: LyricsMarks, pub lines: Vec<LyricLine>, pub notes: Vec<KaraokeNote> }
pub struct RoomSingRequest { pub music: f64, pub voice: f64, pub microphone: Option<String>, pub delay: i32, pub clean: bool }
```

| Comando                                                              | Qué hace                                                                                                                                                                                                                                                               |
| -------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `room_server`                                                        | `RoomServer`                                                                                                                                                                                                                                                           |
| `room_server_make { account?, byHand? }`                             | Monta o actualiza. Con `account` contesta en `choice`, o elige desde el principio si no hay ninguno. Con `byHand`, con un permiso copiado aunque haya OAuth                                                                                                            |
| `room_server_paste { text }`                                         | El permiso, pegado a mano, en `token`                                                                                                                                                                                                                                  |
| `room_server_remove { byHand? }`                                     | Lo quita                                                                                                                                                                                                                                                               |
| `room_server_cancel`                                                 | Cancela. Si no hay nada en marcha, olvida el fallo                                                                                                                                                                                                                     |
| `room_server_forget_permission`                                      | La persona ya borró el permiso que quedaba                                                                                                                                                                                                                             |
| `room`                                                               | La sala que hay, o la que terminó y nadie dejó aún                                                                                                                                                                                                                     |
| `room_open { me }`                                                   | Crea la sala y contesta cuando ya está abierta. `me` es nombre y personaje: se piden antes                                                                                                                                                                             |
| `room_read { invitation }`                                           | Dice el servidor de una invitación, o que no vale. No se conecta                                                                                                                                                                                                       |
| `room_join { invitation, me }`                                       | Llama a la puerta, y contesta cuando ya espera                                                                                                                                                                                                                         |
| `room_leave`                                                         | Se va. Si es el anfitrión, la termina. También quita la que terminó sola                                                                                                                                                                                               |
| `hide_window`                                                        | Esconde la ventana como su **X**, después de preguntar por la sala propia. La pregunta llega con el evento `app://closing-with-room`                                                                                                                                   |
| `room_me { me }`                                                     | Cambia nombre y personaje dentro de la sala                                                                                                                                                                                                                            |
| `room_listen { listens }`                                            | **Solo escuchar**                                                                                                                                                                                                                                                      |
| `room_admit { call }`, `room_refuse { call }`, `room_put_out { id }` | Anfitrión. Al sacar a alguien, `invitation` cambia                                                                                                                                                                                                                     |
| `room_renew`                                                         | Anfitrión. Otra invitación, sin sacar a nadie. En la ventana, `renewRoom`                                                                                                                                                                                              |
| `room_song { itemId }`                                               | Anfitrión. Una canción preparada y con voz, o `null`                                                                                                                                                                                                                   |
| `room_turns { who, difficulty }`                                     | Anfitrión. Prepara el orden. Alguien puede salir más de una vez                                                                                                                                                                                                        |
| `room_start`, `room_stop`                                            | Anfitrión. Empieza, también otra vez con los mismos, o termina antes                                                                                                                                                                                                   |
| `room_skip { turn }`                                                 | Anfitrión. **Saltar su turno**                                                                                                                                                                                                                                         |
| `room_pass`                                                          | **Paso esta vez**                                                                                                                                                                                                                                                      |
| `room_get_song`                                                      | **Descargar y preparar**. Cómo va llega en `copy` y `song.error`                                                                                                                                                                                                       |
| `room_sheet`                                                         | `RoomSheet`: la letra y las notas para el escenario, en los lugares de la copia propia. Es la misma para todos, así que no se usan `karaoke_lyrics` ni `karaoke_notes`                                                                                                 |
| `room_sing { request }`                                              | Abre el turno propio, en pausa. Desde ahí es un `karaoke_sing` normal, con sus órdenes, su `SingState` y sus eventos, pero sin `seek`. Cerrarlo (`stop`) deja el turno; si falla, se repite. Si se cerró por una pausa larga o por perder la conexión, sigue donde iba |
| `room_mute { muted }`                                                | **Que no me oigan**                                                                                                                                                                                                                                                    |

Eventos: `room://update` con `Room`, `room://server` con `RoomServer`. Lo que se oye de otra persona llega por `karaoke://sing` y `karaoke://voice`, los mismos de cuando se canta aquí, con `SingState.remote` en `true`: así el escenario no distingue. Llega cuando se oye, no cuando se recibe. A eso que se oye solo se le puede cambiar el volumen o cerrarlo. Hasta que suena algo de quien canta está en `loading`: va el «3, 2, 1», y no falta nada (`a_voice_that_did_not_begin_is_not_a_lost_one`). Desde ahí, `paused` con `waiting` es una voz que dejó de llegar.

Errores nuevos: `room_invitation`, `room_not_found`, `room_unreachable`, `room_limit` (`detail` es cuándo se renueva, RFC 3339), `room_server_missing` (no se ha montado, o alguien lo quitó en Cloudflare), `room_other_version` y los de Cloudflare.

**Montar el servidor.** Los estados van con `kind` (`none`, `making`, `ready`, `failed`), y los pasos y los errores, como en estas tablas. Las órdenes no devuelven nada: cómo va llega por `room://server`.

| `step`                          | Qué pasa                                                                                                                |
| ------------------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| `browser`                       | Espera a que se acepte en el navegador, que ymd ya abrió. `page` lo abre otra vez                                       |
| `token`                         | Espera a que se copie un permiso. ymd no abre nada: `page` es donde se crea, y la ventana la abre después de explicarlo |
| `account`                       | Mira para qué cuentas vale                                                                                              |
| `choice`                        | Espera a que se elija una de `accounts`                                                                                 |
| `address`, `upload`, `starting` | Reserva la dirección, sube el servidor y espera a que conteste                                                          |
| `giving_back`                   | Devuelve el permiso. Pasa siempre, también si algo falló o se canceló, y antes de decirlo                               |

| Error                    | Qué pasó                                                        |
| ------------------------ | --------------------------------------------------------------- |
| `cloudflare_denied`      | La persona dijo que no, cerró la página o dejó pasar el tiempo  |
| `cloudflare_permission`  | El permiso no sirve: no alcanza, es de otra cuenta o ya no vale |
| `cloudflare_email`       | Falta confirmar el correo de la cuenta                          |
| `cloudflare_name_taken`  | Hay un `ymd-rooms` que ymd no creó                              |
| `cloudflare_unreachable` | No hay conexión con Cloudflare                                  |
| `cloudflare_failed`      | Lo demás, con el motivo en `detail`                             |

Si ymd no pudo anular el permiso, o era uno copiado, `leftover` queda en `true` hasta `room_server_forget_permission`, aunque se cancele o se intente otra vez, y `page` es la lista donde se borra. Se olvida al cerrar ymd. Cada intento pide un permiso nuevo.
