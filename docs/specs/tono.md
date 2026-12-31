# Cambiar el tono de una canción

Aprobado el 31 de diciembre de 2026, con la maqueta. Sale en dos entregas: primero al cantar en la propia PC, y después en las salas.

Una canción que queda muy alta o muy baja se sube o se baja hasta que sea cómoda. No cambia la velocidad, la letra ni los puntos que se pueden sacar.

## Qué hace

|     |                                                                                                                                                        |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| F1  | En **Antes de cantar**, el control **Tono** va de −6 a +6 semitonos, de uno en uno. En cero dice «Original». También en las canciones sin voz original |
| F2  | Al cantar está en la barra de abajo. Se cambia sin pausar: la canción sigue donde iba, con el micrófono abierto                                        |
| F3  | Se mueven la música y la voz original                                                                                                                  |
| F4  | ymd recuerda el tono de cada canción. Prepararla otra vez, o corregir su letra, no lo cambia                                                           |
| F5  | Los puntos siguen el tono que suena. Cantar en el tono original una canción movida es desafinar                                                        |
| F6  | La mejor marca es una por dificultad, en cualquier tono                                                                                                |
| F7  | En los turnos de varias personas, el tono es de la canción y no de quien canta                                                                         |
| F8  | En una sala no hay control, y la canción suena en su tono original aunque tenga otro guardado                                                          |
| F9  | Las barras no se mueven al cambiar el tono: enseñan la melodía, no nombres de notas                                                                    |

## Cómo

**Quién cambia el sonido.** `ymd-karaoke` 0.3.0, mientras suena, entre lo que decodifica y lo que mira para restarlo del micrófono (`player.rs`, antes de `Looker`). No se guarda ninguna copia.

**Dónde se corrige la nota.** Solo en `ymd-karaoke`: a la nota que oye le resta los semitonos antes de decirla. Así `song.json`, `score.rs`, las barras y lo que viaja a las salas quedan igual, y no hay un rato con notas de un tono y sonido de otro.

**Contrato con el programa.** Es un agregado al protocolo 1.

|                               |                                                                                                                             |
| ----------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| `sing --key -2`               | Entero de −6 a 6. Sin él, 0. Fuera de ahí, `internal`                                                                       |
| `{"do":"key","semitones":-2}` | Lo cambia. Si sonaba, sigue en el mismo lugar y dice otra vez `playing`; en pausa no dice nada. Si ya era ese, no hace nada |

ymd lo manda con `--key` solo si no es 0. Con `--share`, nunca.

**Contrato con la ventana.**

|                                |                                                                                                                            |
| ------------------------------ | -------------------------------------------------------------------------------------------------------------------------- |
| `KaraokeSong.key`              | Entero de −6 a 6                                                                                                           |
| `karaoke_set_key(itemId, key)` | Lo guarda. Si esa canción suena ahora y no es en una sala, también se lo dice al programa. Fuera de rango, error `unknown` |

La ventana enseña el valor nuevo al momento, y vuelve al anterior si no se pudo guardar.

**Catálogo.** `songs.key INTEGER NOT NULL DEFAULT 0`, en una migración que va después de la de los álbumes.

## Seguridad

|     |                                                                                                                       |
| --- | --------------------------------------------------------------------------------------------------------------------- |
| S1  | El tono se comprueba en ymd y en el programa. En ymd es un tipo propio que no puede tener otro valor                  |
| S2  | Cambiar el tono no abre ni cierra el micrófono, y al pausar se cierra igual que ahora: en 1 s como mucho              |
| S3  | Una canción dañada o un tono extremo no hacen caer al programa: ni un acceso fuera de una lista ni una espera sin fin |
| S4  | Sin `unsafe` y sin dependencias nuevas                                                                                |

## Rendimiento

|     |                                                                                                                               |
| --- | ----------------------------------------------------------------------------------------------------------------------------- |
| P1  | Con el tono original, el sonido sale **idéntico** al de hoy, muestra a muestra, y no cuesta nada más                          |
| P2  | Cada pista gasta como mucho el 6 % de un hilo                                                                                 |
| P3  | Desde que se pulsa hasta que suena el tono nuevo pasan 300 ms como mucho. Con varios toques seguidos se aplica solo el último |
| P4  | Empezar una canción movida tarda como mucho 100 ms más                                                                        |
| P5  | La memoria no crece con la canción                                                                                            |

## Calidad del sonido

|     |                                                                            |
| --- | -------------------------------------------------------------------------- |
| Q1  | Cada nota queda a menos de 3 cents de la que toca, de −6 a +6, desde 55 Hz |
| Q2  | Los golpes caen a menos de 5 ms de su sitio, y no se atrasan con el tiempo |
| Q3  | La música y la voz siguen juntas, y los dos lados del estéreo también      |
| Q4  | No se corta por pasarse de volumen más que la original                     |

## Cómo se comprueba

- **En el programa:** Q1 a Q4 con sonidos generados; P1 comparando muestras; el tono al empezar, a mitad y después de un `seek`; en pausa; y varias órdenes seguidas.
- **De punta a punta:** con `--output silent` y un archivo por micrófono. Quien canta en el tono nuevo saca los mismos puntos que en el original, en las tres dificultades; quien se queda en el tono viejo, 0.
- **En ymd:** la migración con un catálogo de verdad, prepararla otra vez, el rango, la canción que suena, y que en una sala no se mande.
- **En la ventana:** teclado, lector de pantalla, los dos temas, y la barra en una línea a 1180 px y en dos a 880 px.
- **A mano:** una canción de verdad con micrófono.

## Orden de trabajo

1. `ymd-karaoke`: el tono, el protocolo y sus pruebas. Se publica la 0.3.0.
2. ymd: el contrato, la migración, los dos controles y la versión nueva del programa.
3. `ymd-web`: la guía en español e inglés, que se integra al publicar.
4. **Segunda entrega, las salas.** Todos ponen su copia en el tono de quien canta. Hacen falta el tono en `hear`, un mensaje nuevo y que el control salga solo si todos en la sala lo entienden.
