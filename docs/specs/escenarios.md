# Escenarios del karaoke

Cada uno canta donde quiere: en uno de los tres que vienen con Karaoke, en uno de la galería `ymd-skins` o en el suyo.

Un escenario es un dibujo con sus piezas. No trae código, se mueve como todos, no cambia los puntos y no da ventaja.

## Cómo se usa

1. En **Antes de cantar**, la tarjeta **Escenario** enseña el que está elegido. Reemplaza la casilla **Sin escenario**.
2. Al pulsarla se abre **Escenarios**: los tres que vienen con Karaoke, los que descargaste, el tuyo y **Sin escenario**. Al pasar el cursor, cada uno florece.
3. **Ver más** abre la galería, con dibujo, autor, peso y **Descargar**.
4. **Crear el mío** guarda una carpeta con la plantilla. Se pinta la hoja, y al probarla alguien canta en ella.
5. **Enviar a la galería** abre el formulario de GitHub con el nombre y el autor puestos, y la carpeta al lado para arrastrar la hoja.

| Escenario         | De dónde sale                    |
| ----------------- | -------------------------------- |
| Teatro de papel   | Viene con Karaoke. Es el inicial |
| Patio nocturno    | Viene con Karaoke                |
| Terraza de piedra | Viene con Karaoke                |
| Los demás         | La galería                       |

En una sala, cada quien ve el escenario que eligió en su PC. El protocolo de las salas no cambia. El pasillo y la puerta de la sala siguen siendo los del teatro de papel.

## La hoja (The sheet)

`sheet.png` es un PNG de 2560×1600, de 8 bits, sin animación y de 8 MB como mucho. GitHub admite imágenes de 10 MB. Las cuatro hojas de prueba pesan de 5 a 5,3 MB.

| Pieza              | Casilla (x, y, ancho, alto)     | La pintura llega a                 | Cómo se pinta                                                            |
| ------------------ | ------------------------------- | ---------------------------------- | ------------------------------------------------------------------------ |
| `sky`              | 0, 0, 1600, 900                 | Toda la casilla, sin transparencia | El fondo, de lado a lado                                                 |
| `curtain`          | 1600, 0, 720, 900               | Toda la casilla, sin transparencia | La mitad izquierda del telón. Su borde derecho es el centro              |
| `lampA`, `lampB`   | 2320, 0 y 2320, 450; 240, 450   | Ningún borde                       | Los faroles. Cuelgan del centro de su borde de arriba                    |
| `side`             | 0, 900, 160, 700                | Izquierda y abajo                  | La columna o el telón recogido de la izquierda. Arriba la tapa la cenefa |
| `bloom`            | 160, 900, 1040, 700             | Izquierda y abajo                  | La mitad izquierda de lo que sube cuando florece                         |
| `branch`           | 1200, 900, 800, 400             | Ningún borde                       | La rama que entra por la izquierda                                       |
| `valance`          | 1200, 1300, 400, 300            | Izquierda, arriba y derecha        | La cenefa. Se repite: el final sigue en el principio                     |
| `floor`            | 1600, 1300, 400, 300            | Izquierda, abajo y derecha         | El suelo. Se repite                                                      |
| `petalA`, `petalB` | 2000, 900 y 2280, 900; 280, 350 | Ningún borde                       | Lo que cae cuando florece                                                |

Las once son obligatorias. En el rectángulo 2000, 1250, 560, 350 no se pinta nada. Lo de la derecha sale en espejo.

**Llegar a un borde** es tener pintura en alguno de sus últimos 4 píxeles. `sky` y `curtain` tienen que ser opacos en toda la casilla. Las demás piezas no pueden tocar esos 4 píxeles, para que nada salga cortado. Las cuatro hojas de prueba cumplen estas reglas.

La carpeta trae también `guide.png` (la hoja con las casillas y un ejemplo gris), `README.txt` y `stage.json`:

```json
{ "version": 1, "name": "Arrecife", "author": "Ana", "license": "CC-BY-4.0" }
```

No hay colores ni posiciones que escribir. Las luces usan los de ymd en todos los escenarios.

## Comportamiento

| #   | Requisito                                                                                                                                                                                                                                                                             | Prueba                                                         |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------- |
| F1  | Vienen tres con el add-on, y funcionan sin internet                                                                                                                                                                                                                                   | `venues.test.tsx`, `what_comes_with_karaoke_is_in_its_program` |
| F2  | ymd recuerda el elegido en `ymd.karaokeSinging`. Quien tenía **Sin escenario** lo conserva. Si el elegido ya no está, se usa el teatro de papel                                                                                                                                       | `singing.test.ts`                                              |
| F3  | La lista solo se pide al pulsar **Ver más**. Si hay versión nueva de uno tuyo, el botón dice **Actualizar**. Si la descarga falla, se queda la anterior                                                                                                                               | `the_stages_wait_for_a_click`, `venues.test.tsx`               |
| F4  | Uno retirado deja de ofrecerse. El que ya tenías no se borra                                                                                                                                                                                                                          | `a_withdrawn_stage_is_not_offered`                             |
| F5  | Al probar, cada uno de los nueve fallos tiene su texto, con el nombre de la pieza si es de una sola                                                                                                                                                                                   | `venues.test.tsx`, con los nueve                               |
| F6  | La ficha enseña autor y licencia, y trae **Reportar**                                                                                                                                                                                                                                 | `venues.test.tsx`                                              |
| F7  | Ningún escenario cambia los puntos, el ritmo ni lo que se ve de las notas y la letra: tienen su propio tablero opaco                                                                                                                                                                  | `theater.test.tsx`, capturas                                   |
| F8  | En la ventana solo se mueve el que se mira, menos de 5 s. Con movimiento reducido, ninguno                                                                                                                                                                                            | `venues.test.tsx`, `singing.spec.ts`                           |
| F9  | Se sigue apagando solo si la PC va lenta, como hasta ahora (E10 de `karaoke.md`)                                                                                                                                                                                                      | `theater.test.tsx`                                             |
| F10 | Si la hoja elegida no se puede leer, se canta en el teatro de papel. La ficha ofrece **Descargar** otra vez, o **Quitar** si fue retirada. Si ya estaba dañada al abrir ymd, es como si no estuviera, y la galería la ofrece otra vez. Si es la tuya, pide volver a probar la carpeta | `theater.test.tsx`, `venues.test.tsx`                          |
| F11 | Si Karaoke no puede dejar sus dibujos, se canta sin escenario. Se piden otra vez la siguiente vez                                                                                                                                                                                     | `theater.test.tsx`, `included.test.ts`                         |

## Seguridad

Valen S1 a S9 de `personajes.md`, con el mismo código donde es el mismo trabajo. Lo propio de los escenarios:

| #   | Requisito                                                                                                                                                                                                                                                       | Prueba                                                                           |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| S1  | De la carpeta solo se leen `stage.json` y `sheet.png`. Un campo desconocido se rechaza                                                                                                                                                                          | `a_stage_is_only_pictures`                                                       |
| S2  | El tamaño del archivo y las medidas se miran antes de abrir el dibujo. El proceso se corta a los 10 s                                                                                                                                                           | `a_huge_sheet_is_not_opened`                                                     |
| S3  | Lo que se publica se escribe desde los píxeles, con 256 colores y sin metadatos                                                                                                                                                                                 | `nothing_of_the_file_is_left`                                                    |
| S4  | La lista es otro archivo firmado, `stages.json`, con `"kind": "stages"`. El lector de escenarios exige ese `kind`. El de personajes rechaza una lista que traiga `kind` o `stages`. El 0.25.0 ya la rechaza, porque le falta `characters`                       | `a_list_of_something_else_is_refused`, y la misma lista con el lector del 0.25.0 |
| S5  | La lista lleva el tamaño y la suma SHA-256 de la hoja y de su miniatura. De las dos se comprueba además que sean PNG de 8 bits, sin animación y con las medidas que tocan, antes de abrirlas y al volver a leerlas del disco                                    | `a_changed_small_one_is_not_shown`, `a_small_one_with_other_measures_is_refused` |
| S6  | Límites de la lista: 1 MB, 500 escenarios. De una hoja, 1 MB. De una miniatura, 100 KB. Las piezas tienen que caber en la hoja y estar las once                                                                                                                 | `a_senseless_list_is_refused`                                                    |
| S7  | Las direcciones las arma ymd con el `id` y la versión. La lista no trae ninguna                                                                                                                                                                                 | `an_address_is_never_read_from_the_list`                                         |
| S8  | El último número visto de los personajes se queda donde está, en `characters/gallery.json`. El de los escenarios va en `venues/gallery.json`. Ninguno vuelve a empezar al actualizar ymd                                                                        | `the_number_of_the_characters_is_kept`                                           |
| S9  | En `ymd-skins`, el tipo sale solo de los encabezados del formulario, que son distintos. Uno con los dos, o con ninguno, se rechaza. El tipo va en el resultado, en el código que se aprueba y en el destino                                                     | `form.test.mjs`, `publish.test.mjs`                                              |
| S10 | Una propuesta sirve para un solo tipo, aunque se edite después. Al publicar se miran las dos listas y sus retirados                                                                                                                                             | `place.test.mjs`, `publish.test.mjs`                                             |
| S11 | Los dibujos incluidos viajan dentro del programa, que ymd ya comprueba con su suma SHA-256 al descargarlo. De cada uno se mira además que sea un WebP entero y de 200 KB como mucho. La ventana los pide por un nombre de una lista cerrada, nunca por una ruta | `all_of_them_have_to_be_there_and_whole`, `a_drawing_is_called_as_its_file`      |

Una máquina no puede saber si el dibujo es de otra persona o es ofensivo. Eso lo mira quien cuida la galería, en cada propuesta.

## Rendimiento y peso

Medido en el prototipo, en un Chromium sin ventana, a 1920×760, con 200 cuadros por escenario y sin personajes. En ese mismo Chromium, a 1920×1080 y cantando 30 s, la ventana usa de 239 a 265 MB en cualquiera de los cuatro: los dos nuevos y uno de la galería no usan más que el teatro. Falta la app real con una canción entera.

| #   | Requisito                        | Límite                                                                                           | Medido                                       |
| --- | -------------------------------- | ------------------------------------------------------------------------------------------------ | -------------------------------------------- |
| P1  | Dibujar un cuadro                | 2 ms, igual en todos                                                                             | 0,5 a 0,6 ms                                 |
| P2  | Preparar el escenario al abrirlo | 150 ms                                                                                           | 35 ms los incluidos, 82 ms los de la galería |
| P3  | Peso de cada escenario incluido  | 70 KB                                                                                            | Patio, 64 KB. Terraza, 63 KB                 |
| P4  | Hoja descargada                  | 1 MB                                                                                             | 405 a 497 KB, las diez primeras              |
| P5  | Abrir la galería                 | La lista. Cada miniatura se pide cuando se ve, cuatro a la vez como mucho, y se suelta al cerrar | 77 a 98 KB por miniatura                     |
| P6  | Sin pulsar **Ver más**           | Ninguna conexión                                                                                 | Ninguna                                      |
| P7  | Revisar y limpiar una hoja       | 4 s                                                                                              | 1 s. Con puro ruido, 1,8 s                   |

Los dibujos incluidos no van en el instalador de ymd. Van en `ymd-karaoke`, con los de Kiri y Amate: 241 KB entre los once archivos. Quien no canta no los descarga. El peso que queda en ymd está en P8 de `karaoke.md`.

Una regla para el código, encontrada al medir: el cielo y el telón de la galería se copian a un lienzo sin transparencia. Sin eso, cada cuadro en que cambian las luces tarda 7 ms en vez de 0,1.

## El programa

`ymd-karaoke` 0.4.0 agrega tres órdenes, con el mismo protocolo:

```
ymd-karaoke stage-template --protocol 1 --out carpeta
ymd-karaoke stage --protocol 1 --in carpeta --out carpeta
ymd-karaoke art --protocol 1 --out carpeta
```

`art` deja los once dibujos que vienen con Karaoke, en WebP. ymd los pide la primera vez que hacen falta, en una décima de segundo, y los guarda en memoria. Dónde está cada pieza lo sabe ymd, porque solo acepta la versión del programa que va con él.

`stage` deja tres archivos:

- `sheet.png`: las once piezas juntas, 2048×2048 y 256 colores como mucho, con su transparencia. `sky` queda en 1060×596, `curtain` en 432×540 y el resto a la mitad.
- `small.png`: la misma hoja a la mitad, con 128 colores como mucho. Cada posición y cada medida de `sheet.png` es par, así que las de `small.png` son justo la mitad.
- `stage.json`: nombre, autor, licencia y la casilla de cada pieza en `sheet.png`.

Cada pieza se recorta a lo pintado, menos por los lados donde su sitio importa: `side` conserva el alto y el ancho, `bloom`, `valance` y `floor` conservan el ancho. Los dos programas dicen `ready` y `done`, como los otros.

Un fallo termina con `{"type":"error","kind":"stage","why":"…","piece":"sky","detail":"…"}`. `why` es `missing`, `format`, `size`, `empty`, `edge`, `outside`, `data` o `text`, con el mismo significado que en los personajes, o uno nuevo:

| `why` | Qué pasa                                                                                           |
| ----- | -------------------------------------------------------------------------------------------------- |
| `gap` | La pintura no llega a un borde al que tiene que llegar, o `sky` o `curtain` no son opacos del todo |

El programa no juzga si la repetición de la cenefa o del suelo encaja. Se ve al probar y en la página de la revisión.

ymd pide justo la versión que trae fijada, como siempre. Los tres incluidos necesitan la 0.4.0, así que todo sale en la misma versión de ymd. Quien tenga la 0.3.0 tendrá que actualizar el add-on para volver a cantar, igual que en las versiones anteriores.

## El contrato con la ventana

En el código se llaman `venue`, porque `stage` y `scene` ya son otra cosa.

```rust
pub enum VenuePiece { Sky, Curtain, Side, Valance, Floor, Bloom, Branch, LampA, LampB, PetalA, PetalB }
pub struct VenueBox { pub x: u16, pub y: u16, pub w: u16, pub h: u16 }
pub struct VenueData { pub name: String, pub pieces: BTreeMap<VenuePiece, VenueBox> } // las once, siempre
pub struct KaraokeVenue { pub id: String, pub version: u32, pub author: String, pub license: String, pub withdrawn: bool, pub data: VenueData }
pub struct GalleryVenue { pub venue: KaraokeVenue, pub bytes: u64, pub state: GalleryState }
pub enum IncludedArt { TheaterSky, TheaterDrape, TheaterProps, PatioSky, PatioDrape, PatioProps, TerraceSky, TerraceDrape, TerraceProps, Kiri, Amate }
pub enum VenueFault { Missing, Format, Size, Empty, Edge, Outside, Data, Text, Gap }
pub struct VenueTrial { pub folder: String, pub venue: Option<KaraokeVenue>, pub fault: Option<VenueFault>, pub piece: Option<VenuePiece> }
```

| Comando                  | Recibe             | Devuelve                                                                            |
| ------------------------ | ------------------ | ----------------------------------------------------------------------------------- |
| `karaoke_included`       | `art: IncludedArt` | Los bytes del WebP: una de las tres partes de un escenario incluido, o Kiri o Amate |
| `karaoke_venues`         | nada               | `KaraokeVenue[]`: los descargados y el que se prueba                                |
| `karaoke_venue_sheet`    | `id`               | Los bytes del PNG                                                                   |
| `karaoke_venue_gallery`  | nada               | `GalleryVenue[]`. Usa internet                                                      |
| `karaoke_venue_small`    | `id`               | Los bytes de la miniatura. Usa internet la primera vez                              |
| `karaoke_venue_get`      | `id`               | `KaraokeVenue`, ya en el disco. Usa internet                                        |
| `karaoke_venue_remove`   | `id`               | nada                                                                                |
| `karaoke_venue_template` | nada               | `string \| null`                                                                    |
| `karaoke_venue_try`      | `again: boolean`   | `VenueTrial \| null`                                                                |
| `karaoke_venue_send`     | nada               | nada. Revisa otra vez, abre el formulario y enseña la hoja                          |
| `karaoke_venue_report`   | `id`               | nada                                                                                |

Los errores son `gallery_unreachable` y `gallery_untrusted`, que ya existen, y uno nuevo, `venue_failed`. El de un dibujo incluido es `karaoke_failed`.

**En el núcleo**, los escenarios van en `karaoke/venues/`. Lo que usan los personajes y los escenarios tal cual está en `karaoke/skins/`: el sobre firmado, la descarga con su suma, la regla de los textos, lo descargado, la carpeta de quien dibuja y la conversación con el programa. Lo demás va aparte. Los dibujos incluidos son de `karaoke/included.rs`. `architecture.rs` sigue en verde.

## La galería

`https://raw.githubusercontent.com/Sakuori/ymd-skins/gallery/stages.json`, con el mismo sobre de `gallery.json` (`list` y `signature`) y la misma clave. Por dentro:

```json
{
  "version": 1,
  "kind": "stages",
  "number": 1,
  "stages": [
    {
      "id": "arrecife-31",
      "version": 1,
      "author": "Ana",
      "license": "CC-BY-4.0",
      "bytes": 255400,
      "sha256": "…",
      "small": { "bytes": 34067, "sha256": "…" },
      "data": { "name": "Arrecife", "pieces": { "sky": { "x": 0, "y": 0, "w": 1060, "h": 596 } } }
    }
  ],
  "withdrawn": []
}
```

Las hojas quedan en `stages/<id>/<version>.png` y las miniaturas en `stages/<id>/<version>-small.png`.

**Por qué otra lista:** la de personajes lleva las miniaturas dentro y se llena cerca de los 100. Con los escenarios ahí, los ymd de hoy la rechazarían antes. Así los ymd anteriores siguen viendo sus personajes, sin enterarse.

**El formulario** es `.github/ISSUE_TEMPLATE/stage.yml`, con la etiqueta `stage`: nombre, autor, **Hoja · The sheet** y las reglas. No pide datos: el nombre y el autor ya son todo.

| Parte                 | Qué cambia                                                                                                                                                  |
| --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `propose.yml`         | Los mismos pasos sirven para los dos. El tipo se decide una vez, en la revisión (S9)                                                                        |
| Tarea **revisar**     | Sin permisos ni claves. Pasa la hoja por `ymd-karaoke stage`                                                                                                |
| Página de la revisión | Enseña el escenario montado a oscuras, encendido, en flor y con el telón cerrado, y la cenefa y el suelo repetidos tres veces. Así se ve si la unión encaja |
| Tarea **publicar**    | Espera tu aprobación en el ambiente `gallery`. Publica la copia revisada y firma `stages.json`                                                              |
| `withdraw.yml`        | Busca el `id` en las dos listas                                                                                                                             |
| `RULES.md`            | La regla 2 suma los escenarios de juegos, series y películas, y los edificios y símbolos de una marca, un país o una religión                               |
| `README`              | Una sección **The sheet** para cada tipo, con su guía                                                                                                       |
| `MAINTAINING.md`      | Qué mirar en un escenario y cómo retirar uno                                                                                                                |

## Lo que no se hace

- Escenarios con código, video o sonido.
- Un escenario distinto por canción o al azar.
- Que la sala imponga el suyo a los demás.
- Colores de luces propios. Si alguien los pide, caben después en `stage.json` con otra `version`.
