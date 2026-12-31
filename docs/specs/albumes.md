# Álbumes en el Catálogo

Agrupa lo que hay en el Catálogo en álbumes con nombre: «Familia», «Para cantar», «Curso de cocina». Un álbum es una anotación de ymd. **Ningún archivo se mueve, copia, renombra ni borra**, y el mismo archivo puede estar en varios.

Aprobada el 2026-12-31. El código se leyó en `3510105`. Lo que dice «medido» se ejecutó. Las pruebas de las tablas son las que hay que escribir.

## Por qué no son carpetas

|                            | a) Álbumes dentro de ymd | b) Carpetas reales                                                                                                                        |
| -------------------------- | ------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------- |
| El archivo                 | No se toca               | Se mueve, y con él el `.srt`, el `.txt`, el video con subtítulos y las voces separadas: ymd los reconoce por estar al lado, con su nombre |
| Si algo falla a la mitad   | Nada que deshacer        | Unos archivos aquí y otros allá                                                                                                           |
| En varios sitios           | Sí                       | Solo con copias                                                                                                                           |
| Archivos de otras carpetas | Igual que los demás      | ymd reordenaría carpetas que no creó                                                                                                      |
| Fuera de ymd               | No se ve                 | Se ve                                                                                                                                     |

**Se elige a).** Quien quiera carpetas ya puede dar una a cada preajuste, o usar `%(uploader)s/…` en el nombre de archivo.

## Requisitos

| #   | Requisito                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | Prueba                                                                                                                                                                                                  |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| F1  | Encima de la lista del Catálogo hay una tira con los álbumes: portada, nombre y cuántos archivos tiene. Van por orden alfabético, y al final **Nuevo álbum**. Sin ningún álbum no hay tira: el botón va en la fila del buscador, junto a **Seleccionar**                                                                                                                                                                                                                                   | `albums.test.tsx`, `albums.spec.ts`                                                                                                                                                                     |
| F2  | Al elegir uno, la lista enseña solo lo suyo. **Tipo** y **Buscar** siguen funcionando, dentro del álbum. Al pulsarlo otra vez, o en **Todo el catálogo**, se vuelve                                                                                                                                                                                                                                                                                                                        | `an_album_filters_with_the_rest`                                                                                                                                                                        |
| F3  | El menú ⋯ de una fila tiene **Agregar a un álbum**: un diálogo con una casilla por álbum y un campo para crear otro ahí mismo. Dentro de un álbum tiene también **Quitar de este álbum**                                                                                                                                                                                                                                                                                                   | `albums.test.tsx`                                                                                                                                                                                       |
| F4  | **Seleccionar** pone casillas en las filas y una barra abajo: «3 seleccionados», **Agregar a un álbum**, **Quitar de este álbum** (solo con un álbum abierto) y **Cancelar**. La selección se conserva al cambiar de página, búsqueda, tipo, álbum o sección, y **Esc** la cierra. Lo que se borra o se vuelve a descargar sale de ella. Termina al guardar un cambio o al quitar. Caben 500: al llegar, las demás casillas se apagan y la barra lo dice. En esta entrega no hace nada más | `selection.test.tsx`, `albums.spec.ts`, `only_what_is_there_has_albums`                                                                                                                                 |
| F5  | El álbum elegido tiene **Cambiar nombre** y **Borrar álbum**. Borrar pregunta y dice que los archivos y sus anotaciones se quedan. Con un álbum abierto no salen **Vaciar catálogo** ni **Limpiar faltantes**, para que nadie crea que vacían el álbum                                                                                                                                                                                                                                     | `deleting_an_album_keeps_its_entries`                                                                                                                                                                   |
| F6  | El nombre tiene de 1 a 60 caracteres. No puede haber dos iguales, sin contar mayúsculas ni espacios de los lados. Si ya existe, lo dice junto al campo                                                                                                                                                                                                                                                                                                                                     | `a_name_is_one_short_line`, `two_albums_never_share_a_name`                                                                                                                                             |
| F7  | En **Recibir**, la ficha del enlace tiene un selector **Álbum**: **Ninguno**, los que hay y **Nuevo álbum…**. Vuelve a **Ninguno** en cada enlace, para que no se cuele en la siguiente descarga. Lo archivado entra solo en el álbum. **Nuevo álbum…** pide el nombre y no crea nada todavía: el álbum aparece con el primer archivo, como en F8. Si el nombre ya existe, queda elegido ese. Varios enlaces a la vez, y lo que se pide desde Telegram o una sala, van sin álbum           | `a_download_goes_in_its_album`, `album.test.tsx`                                                                                                                                                        |
| F8  | En una lista de reproducción, el selector ofrece también **Nuevo:** con el nombre de la lista. El nombre se toma al pulsar **Descargar** y ya no cambia. El álbum se crea en el mismo paso que se anota el primer archivo, para no dejar álbumes vacíos si se cancela. Si ya hay uno con ese nombre, se usa ese, y el selector lo ofrece como a los demás, sin **Nuevo:**. Si el nombre no tiene nada que leer, no se ofrece                                                               | `a_list_makes_its_album_with_the_first_file`, `lists_with_the_same_name_share_an_album`, `a_download_makes_its_album_with_its_file_or_not_at_all`, `an_album_is_made_with_the_first_file_that_is_noted` |
| F9  | Desde ese primer archivo, la descarga recuerda **el álbum y no su nombre**: cambiarle el nombre no crea otro, y borrarlo no lo hace volver; lo que falte se archiva sin álbum. Una descarga que falló sin archivar nada conserva el nombre al reintentar. Se conserva al pausar, reintentar y cerrar ymd, igual que la descarga. Si ymd no pudo anotar la descarga pendiente, se pierden las dos, como hoy                                                                                 | `the_album_waits_with_the_download`, `a_deleted_album_does_not_come_back`, `a_retry_goes_on_in_the_same_album`                                                                                          |
| F10 | Descargar otra vez en la misma ruta conserva los álbumes, también si es un tramo                                                                                                                                                                                                                                                                                                                                                                                                           | `downloading_again_keeps_the_albums`, `a_clip_keeps_its_albums`                                                                                                                                         |
| F11 | **Agregar archivos** con un álbum abierto los pone también en ese álbum, y lo mismo lo que se suelta en la ventana con ese álbum en pantalla: la señal dice su nombre. Entra también lo que ya estaba en el Catálogo. Si el álbum se borró mientras tanto, los archivos quedan en el Catálogo y se dice. Lo que se suelta en otra sección va al Catálogo entero                                                                                                                            | `own_files_go_in_the_open_album`, `a_file_is_noted_with_its_album_or_not_at_all`                                                                                                                        |
| F12 | **Karaoke** tiene un selector **Álbum** cuando alguna canción está en uno, y enseña solo las de ese. Al terminar una canción con un álbum elegido, **Resultados** ofrece **Siguiente: …**: la que sigue en esa misma lista, si está lista para cantar. Abre **Antes de cantar** y nunca empieza sola. Después de la última no ofrece nada                                                                                                                                                  | `the_next_song_is_only_offered`, `after_the_last_there_is_no_next`                                                                                                                                      |
| F13 | Borrar una entrada, **Vaciar catálogo** y **Limpiar faltantes** la quitan de sus álbumes. Los álbumes se quedan, aunque estén vacíos: el nombre lo escribió la persona                                                                                                                                                                                                                                                                                                                     | `an_entry_leaves_its_albums`                                                                                                                                                                            |

**Fuera de alcance:** ordenar un álbum a mano, álbumes dentro de álbumes, elegir la portada, reglas automáticas, compartirlos, exportarlos, elegir álbum desde Telegram, y que un álbum tenga su propia carpeta. Lo último se puede añadir después, solo para descargas nuevas.

**Límites conocidos:** los álbumes están en el Catálogo de ese equipo. Un ymd anterior no abre un Catálogo que ya pasó por esta versión, como en cada migración (`history.rs`, `Newer`).

## Seguridad

| #   | Riesgo                                           | Qué se hace                                                                                                                                                                                                                                                                                                                                                                      | Prueba                                                                                                                      |
| --- | ------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| S1  | El nombre de una lista lo escribe un desconocido | Se limpia igual que el que escribe la persona: sin caracteres de control ni de dirección de texto, en una línea y cortado a 60. La ventana lo enseña como texto                                                                                                                                                                                                                  | `the_name_of_a_list_is_cleaned`, `the_queue_cleans_the_name_of_an_album`, `albumName.test.ts`                               |
| S2  | Un nombre termina siendo una ruta o un argumento | No llega nunca a yt-dlp, a FFmpeg ni a un nombre de archivo: vive en SQLite y en la ventana. Se comprueba con un nombre como `..\..\x --exec`                                                                                                                                                                                                                                    | `a_name_is_never_a_path_nor_an_argument`                                                                                    |
| S3  | La ventana pide cosas absurdas                   | Los `id` se comprueban en la base, y repetirlos no cambia nada. Hasta 500 archivos por petición, 500 álbumes y 60 caracteres. Lo que no existe se ignora o se dice, sin escribir a medias. Si ya hay 500 álbumes y una descarga iba a crear otro, sus archivos quedan en el Catálogo sin álbum, también los que falten, y se dice una vez al terminar y en su ficha del Registro | `a_change_is_whole_or_nothing`, `only_what_is_there_has_albums`, `without_room_for_its_album_a_list_is_only_in_the_catalog` |
| S4  | Los nombres cuentan cosas de la persona          | No van a los registros ni al informe de diagnóstico, que solo dice cuántos hay                                                                                                                                                                                                                                                                                                   | `the_diagnosis_does_not_name_albums`, `downloads_log_stages_and_outcomes_without_secrets`                                   |
| S5  | Pedir portadas al sitio                          | La tira pide **una por álbum a la vista**, a la misma dirección que ya usa su fila, y puede ser la de un archivo de otra página. No aparece ningún servidor nuevo. Las que están en **Ver todos** no se piden hasta abrirlo, y sin conexión sale el icono                                                                                                                        | `only_the_albums_on_show_ask_for_a_cover`                                                                                   |

No lanza programas y no añade dependencias. La única red es la de esas portadas.

## Rendimiento

Medido con SQLite 3.50.4 en este equipo: 20 000 archivos, 300 álbumes y unas 45 000 pertenencias. Es la mediana de 15 veces, y **solo la consulta**. Al abrir una página, ymd mira además si cada archivo sigue en el disco y cuántos faltan en todo el Catálogo. Eso no cambia con los álbumes.

| Consulta                             | Tiempo |
| ------------------------------------ | ------ |
| Una página de un álbum de 5000       | 0,8 ms |
| Contar un álbum de 5000              | 2,4 ms |
| Buscar dentro de él                  | 4,3 ms |
| La lista de 300 álbumes, con cuántos | 1,7 ms |
| La misma, con la portada de cada uno | 21 ms  |
| Agregar 500 archivos a un álbum      | 1,3 ms |
| Borrar el álbum de 5000              | 2,1 ms |

**Tope:** 50 ms para la consulta de los álbumes y 10 ms para la de una página, con esos mismos datos. La medida es una prueba aparte (`albums_answer_in_time`, con `--ignored`), para poder repetirla. Con ella, ya dentro de ymd y con la base en el disco, compilado como se publica, y con 7 intentos de 15 veces cada uno:

| Consulta                                          | El mejor | El peor |
| ------------------------------------------------- | -------- | ------- |
| La lista de 300 álbumes, con cuántos y su portada | 1,9 ms   | 3,8 ms  |
| La misma, si ningún archivo tiene miniatura       | 17 ms    | 26 ms   |
| Una página de un álbum de 5000, con cuántos son   | 2,0 ms   | 3,0 ms  |
| Buscar dentro de él                               | 3,9 ms   | 8,9 ms  |
| Una página de un álbum de 2                       | 0,3 ms   | 0,4 ms  |
| Una página de todo el Catálogo                    | 1,2 ms   | 2,3 ms  |
| Agregar 500 archivos a un álbum y quitarlos       | 3,1 ms   | 4,7 ms  |
| Borrar el álbum de 5000                           | 6,0 ms   | 13 ms   |
| Los álbumes de 500 archivos seleccionados         | 2,8 ms   | 5,8 ms  |
| Los álbumes de 20 000 canciones de Karaoke        | 14 ms    | 24 ms   |

Hicieron falta dos cosas para bajar de 10 ms, porque la primera versión tardaba 25:

- **La memoria de SQLite.** Con sus 2 MB no cabe un Catálogo así, y lo leía del disco en cada consulta. Ahora son 8 MB como mucho, y solo si el Catálogo los llena. También mejora la lista entera, que tardaba 10 ms.
- **Por dónde se busca la página.** Con más de 500 archivos en el álbum, desde lo más nuevo del Catálogo hasta llenarla. Con menos, desde lo que hay en el álbum.

**Cuándo se pide la lista de álbumes:** al abrir el Catálogo, al cambiar un álbum o lo que tiene, al borrar entradas, y cuando una descarga termina, falla, se pausa o se anula, porque una lista a medias ya pudo archivar algo. En esos casos se pide también la página. No en cada tecla, ni con el Catálogo cerrado. Si terminan muchas a la vez, comparten la petición. Si hay archivos seleccionados, se pregunta a la vez en qué álbumes están y cuáles ya no existen (`albums_of`): la ventana no puede saberlo de los que están en otra página. Esa última medida es de 4 intentos, con el equipo sin otra carga.

## Cómo se guarda

Migración 10, en `history.rs`:

```sql
CREATE TABLE albums (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    name       TEXT NOT NULL,
    name_key   TEXT NOT NULL UNIQUE,  -- el nombre en minúsculas: con él se comparan
    created_at TEXT NOT NULL
);
CREATE TABLE album_items (
    album_id INTEGER NOT NULL,
    item_id  INTEGER NOT NULL,
    PRIMARY KEY (album_id, item_id)
) WITHOUT ROWID;
CREATE INDEX album_items_by_item ON album_items(item_id);
-- Una entrada o un álbum que se va deja sus álbumes, lo borre quien lo borre (como `songs`).
CREATE TRIGGER entries_leave_their_albums AFTER DELETE ON downloads
    BEGIN DELETE FROM album_items WHERE item_id = OLD.id; END;
CREATE TRIGGER albums_leave_their_entries AFTER DELETE ON albums
    BEGIN DELETE FROM album_items WHERE album_id = OLD.id; END;
ALTER TABLE pending_jobs ADD COLUMN album_id INTEGER;
ALTER TABLE pending_jobs ADD COLUMN album_name TEXT;
```

- **Descargar otra vez.** `record` crea la entrada nueva y `songs::replace_entries` borra la vieja. En esa misma transacción, los álbumes pasan a la nueva **antes** de borrar, porque el disparador se los llevaría. Basta con que sea la misma ruta. La condición de la canción no sirve aquí: deja fuera los tramos y lo que no tiene identificador (`history/songs.rs:337`).
- **El cambio de tono de Karaoke** también pide una columna nueva. Si va antes, esta migración es la 11.

## Contrato

| Qué                                                            | Para qué                                                          |
| -------------------------------------------------------------- | ----------------------------------------------------------------- |
| `Album { id, name, count, cover }`                             | Un álbum en la tira. `cover` es la miniatura más reciente, o nada |
| `HistoryQuery.album`                                           | Filtrar la lista                                                  |
| `HistoryItem.albums: id[]`                                     | Las casillas del diálogo, sin otra petición                       |
| `EnqueueRequest.album`: ninguno, `{ id }` o `{ name }`         | F7 y F8. En una lista, `name` es su título ya limpio              |
| `PendingJob.album`                                             | F9: el nombre hasta el primer archivo, y desde ahí el `id`        |
| `Job.noAlbum`                                                  | S3: no cabía el álbum que iba a crear                             |
| `KaraokeSong.albums: id[]`                                     | F12: las canciones no vienen de la lista del Catálogo             |
| `albums_list`, `album_create`, `album_rename`, `album_delete`  | F1, F3, F5 y F6                                                   |
| `album_items_change { itemIds, add, remove }`                  | F3 y F4, en una sola transacción                                  |
| `albums_of { itemIds }`: `ItemAlbums { id, albums }[]`         | F4: lo que sigue en el Catálogo de lo seleccionado, y sus álbumes |
| `files_add { album }`, `files_add_dropped { album }`           | F11: el álbum abierto, o ninguno. Nunca una ruta                  |
| `FilesAdded.album`                                             | F11: el álbum en el que entraron, o ninguno si ya no estaba       |
| Errores `album_name_taken`, `album_name_invalid`, `album_gone` | F6, y un álbum que se borró en otra parte                         |
| Error `too_many_albums`                                        | S3: ya hay 500                                                    |

Van juntos, en el mismo commit, `model.rs`, `types.ts`, `commands.ts`, el mock y sus pruebas.

En el núcleo, un módulo `history/albums.rs` guarda y pregunta, como `history/songs.rs`. El nombre es un tipo propio, `AlbumName`, que solo se crea ya limpio: así ninguna función puede recibir uno sin comprobar. Lo limpia `text::plain`, la misma función que ya limpiaba los títulos y las letras de las canciones: pasa a la capa base para que `history` pueda usarla. La ventana lo limpia igual (`store/albumName.ts`) para enseñarlo antes de que exista, y el núcleo lo repite al recibirlo.

`record_in` anota el archivo, crea el álbum si hace falta, y cambia en la fila de `pending_jobs` el nombre por el `id`, todo en una transacción. La descarga guarda en memoria lo mismo que esa fila, así que pausar, reintentar y cerrar ymd siguen desde ahí. Los `id` no se reutilizan (`AUTOINCREMENT`): el de un álbum borrado nunca es el de otro.

La base da los álbumes por su nombre en minúsculas, y la ventana los pone en el orden alfabético del idioma: «Árboles» va antes que «Boda».

## Pantallas

La maqueta va aparte y se aprobó el 2026-12-31.

- **Catálogo:** la tira va entre la búsqueda y la lista. Ocupa una sola fila. Los que no caben salen en **Ver todos**, un menú con buscador. El álbum abierto sale siempre en la fila.
- **Con el teclado:** la tira es un grupo de botones con `aria-pressed`. Al salir de un álbum o borrarlo, el foco va al título; al quitar un archivo, a la fila siguiente. En modo selección, la barra espaciadora marca y **Esc** sale: antes cierra lo que esté encima, o borra la búsqueda si el foco está en ella.
- **Selección:** la barra es la de Registro. La casilla ocupa el alto de la fila, pero pulsar la fila no la marca. No hay «seleccionar todo» ni rangos.
- **Varios archivos en el diálogo:** cada álbum tiene tres estados: todos, algunos o ninguno. Al pulsar pasa de algunos a todos, a ninguno y otra vez a algunos. Solo cambia lo que se toca; si no se toca nada, la selección sigue.
- **Recibir:** el selector va bajo los datos del enlace, encima de **Tramo** y **Opciones de esta descarga**. Al cerrar el diálogo de **Nuevo álbum…**, el foco vuelve al selector.
- **Textos:** una frase corta por explicación, en español e inglés.

### Karaoke

La maqueta no lo dibuja. El selector es el mismo de la ficha del enlace, con su nombre al lado, entre el título y las canciones. **Siguiente: …** es el botón principal de **Resultados** y va solo en su línea, porque un título puede ser largo.

- **La lista.** El selector ofrece solo los álbumes que tienen alguna canción. El elegido dura mientras ymd está abierto y no se guarda. Si se borra, o si su última canción sale de él, vuelve a **Todas las canciones**. Lo que se está preparando, y lo que falló, sale con cualquier álbum: ahí es donde se sigue y se cancela.
- **Con varias personas,** «siguiente» es primero el turno de quien falta. La canción siguiente solo se ofrece cuando ya cantaron todos, y los nombres se quedan puestos para ella.
- **Cuál es la siguiente.** El orden es el de la pantalla. Se saltan las que se están preparando otra vez. Las que no tienen la letra revisada, o ya no tienen su archivo original en el disco, sí se ofrecen, porque también se pueden cantar.
- **Sin micrófono y sin puntos** no hay **Resultados**, y el botón sale igual en **Se acabó la canción**.
- **Si la canción no es del álbum elegido,** porque se abrió desde el Catálogo, no se ofrece ninguna.
- **En las salas en línea** no cambia nada: ahí se elige entre todas.
- **Al cambiar un álbum en el Catálogo,** el núcleo manda `karaoke://songs` y la ventana vuelve a pedir las canciones. Al crearlo o cambiarle el nombre no hace falta: las canciones solo llevan su `id`. También lo manda **Agregar archivos** con un álbum abierto, si alguno ya estaba en el Catálogo: puede ser una canción. Los álbumes de todas salen de una sola consulta. Lo comprueban `a_song_says_which_albums_it_is_in`, `karaoke_hears_that_the_albums_change` y `karaoke_hears_of_a_song_that_is_added_to_an_album`.
- **Los nombres** (S4) tampoco llegan al programa que suena y escucha, ni a sus registros: `nothing_of_who_sings_is_logged`.

## Orden de trabajo

Después de **Agregar archivos**, porque cambian la misma pantalla. Cada PR deja ymd completo.

| PR                               | Qué lleva                                     | Cómo comprobarlo                                                                                              |
| -------------------------------- | --------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| 1. **Álbumes en el Catálogo**    | F1 a F3, F5, F6, F10, F13, S1 a S5, migración | `pnpm test:rust`, `pnpm check`, `albums.spec.ts` en claro y oscuro. A mano: un Catálogo de la 0.23.0, migrado |
| 2. **Seleccionar varios**        | F4, F11                                       | Teclado, cambio de página, 500 a la vez                                                                       |
| 3. **Elegir álbum al descargar** | F7 a F9                                       | Una lista real, pausarla, cerrar ymd y seguirla                                                               |
| 4. **Karaoke por álbum**         | F12                                           | Con canciones de prueba, sin micrófono                                                                        |

Cada uno lleva su página de la guía en `ymd-web`, en español y en inglés, que se une al publicar.

## Decisiones

Las propongo así; dime si prefieres otra cosa.

1. **Al vaciar el Catálogo, los álbumes se quedan vacíos**, porque el nombre lo escribiste tú.
2. **El selector de la ficha no recuerda el último álbum**: es fácil olvidarlo y mandar ahí lo que no va.
3. **Al terminar una canción sale un botón con la siguiente**, y nada empieza solo.
