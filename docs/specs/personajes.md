# Personajes y galería

Un personaje es una hoja de dibujos y un archivo de datos. No trae código, se mueve como todos y no da ventaja. Dos vienen con Karaoke; los demás se descargan de un solo sitio, el repositorio [`ymd-skins`](https://github.com/Sakuori/ymd-skins), y nada entra ahí sin que quien lo cuida lo acepte.

## Cómo se usa

1. En **Antes de cantar**, el botón del personaje abre **Personajes**: los incluidos, los tuyos y **Ver más**.
2. **Ver más** abre la galería, con dibujo, autor y peso, y **Descargar**.
3. **Crear el mío** guarda una carpeta con la plantilla. Se pinta en cualquier editor de imágenes, y **Probar** carga la carpeta y el personaje canta al momento.
4. **Enviar a la galería** abre un formulario de GitHub con los datos ya puestos, y la carpeta al lado para arrastrar la hoja. Hace falta cuenta de GitHub, pero no saber usar Git.
5. Una revisión automática contesta ahí mismo. Quien cuida el repositorio mira el dibujo y lo acepta, y desde entonces le sale a todos.

## La carpeta de quien dibuja

| Archivo          | Qué es                                                                                      |
| ---------------- | ------------------------------------------------------------------------------------------- |
| `sheet.png`      | La hoja donde se pinta: 2048×1280, transparente. Cada pieza va en su casilla                |
| `guide.png`      | La misma hoja con las casillas, las articulaciones y un muñeco gris. Se pone de capa debajo |
| `character.json` | Nombre, autor y colores de la cara. Las posiciones son optativas                            |
| `README.txt`     | Qué hacer, en el idioma de ymd                                                              |

Son ocho piezas, las mismas que ya mueve el escenario. **ymd dibuja los ojos y la boca**, así que la cabeza se pinta sin ellos. Un píxel de la hoja es una unidad del personaje, que mide 1130 de alto. `R` es el lado del micrófono, a la derecha de quien mira.

| Pieza   | Casilla (x, y, ancho, alto) | Articulación, dentro de la casilla | Cómo se pinta                              |
| ------- | --------------------------- | ---------------------------------- | ------------------------------------------ |
| `head`  | 0, 0, 640, 640              | Cuello: 320, 540                   | De frente, sin ojos ni boca                |
| `torso` | 640, 0, 512, 640            | Cadera: 256, 500                   | Del cuello a la cadera                     |
| `legR`  | 1152, 0, 448, 640           | Cadera: 200, 90                    | Hacia abajo. El pie toca el suelo en y 455 |
| `legL`  | 1600, 0, 448, 640           | Cadera: 248, 90                    | Igual, en espejo                           |
| `armR`  | 0, 640, 400, 640            | Hombro: 200, 90                    | Del hombro al codo, hacia abajo            |
| `armL`  | 400, 640, 400, 640          | Hombro: 200, 90                    | Igual, en espejo                           |
| `foreR` | 800, 640, 400, 640          | Codo: 200, 550                     | Hacia arriba, con el micrófono en la mano  |
| `foreL` | 1200, 640, 400, 640         | Codo: 200, 90                      | Del codo a la mano, hacia abajo            |

Una casilla de `L` vacía (`armL`, `legL`) usa la de `R` en espejo. Las otras seis son obligatorias. De 1600 en adelante, en la segunda fila, no se pinta nada.

```json
{
  "version": 1,
  "name": "Luna",
  "author": "Ana",
  "license": "CC-BY-4.0",
  "face": {
    "ink": "#2a1840",
    "white": "#fffaf0",
    "iris": "#6b3fb0",
    "brow": "#3b2358",
    "lips": "#5a1f3f",
    "tongue": "#ee7f7a",
    "eye": [19, 27]
  },
  "points": {
    "eyes": [
      [302, 390],
      [374, 390]
    ],
    "mouth": [338, 452]
  }
}
```

`name` y `author` tienen de 1 a 40 caracteres, en cualquier escritura y con emojis. Un carácter que no se ve solo vale donde una escritura o un emoji lo usa, detrás de su letra: así no hay un nombre que no se ve, ni el de otro con algo escondido. ymd y `ymd-karaoke` tienen la misma regla.

`points` es optativo, y cada punto también: píxeles de la hoja entera, tal como los enseña el editor.

| Punto                    | Sin él, en la hoja      | Qué es                             |
| ------------------------ | ----------------------- | ---------------------------------- |
| `eyes`                   | `[302,390] [374,390]`   | El centro de cada ojo              |
| `mouth`                  | `[338,452]`             | El centro de la boca               |
| `neck`                   | `[900,169]`             | Dónde se une la cabeza al torso    |
| `shoulderL`, `shoulderR` | `[797,193]` `[999,193]` | Dónde se unen los brazos           |
| `hipL`, `hipR`           | `[836,517]` `[954,517]` | Dónde se unen las piernas          |
| `elbow`                  | `[200,905]`             | El codo en `armR`                  |
| `floor`                  | `[1352,455]`            | El suelo en `legR`                 |
| `mic`                    | `[1042,915]`            | La cabeza del micrófono en `foreR` |

## Lo que sale de ahí

`ymd-karaoke` lee la carpeta en un proceso aparte y deja otra con dos archivos: la hoja nueva, a la mitad de tamaño, con las piezas recortadas y juntas en 1024×1024 como mucho, y sus datos con la forma de `Character` de `characters.ts`, más `author` y `license`. **La ventana solo ve esa hoja.**

## Comportamiento

| #   | Requisito                                                                                                                                           | Prueba                                 |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------- |
| F1  | Vienen dos personajes incluidos, y funcionan sin internet                                                                                           | `characters.test.tsx`                  |
| F2  | Cada persona elige el suyo, y ymd lo recuerda con su nombre. Si ya no está, canta uno incluido                                                      | `characters.test.tsx`                  |
| F3  | La lista solo se pide al pulsar **Ver más** o, en una sala, **Descargar los personajes**. Si hay una versión nueva de uno tuyo, sale **Actualizar** | `the_gallery_waits_for_a_click`        |
| F4  | Uno retirado deja de ofrecerse la próxima vez que ymd lee la lista. El que ya tenías no se borra                                                    | `a_withdrawn_character_is_not_offered` |
| F5  | Si algo está mal al probar, dice qué pieza es y cómo arreglarla                                                                                     | `a_wrong_piece_is_named`               |
| F6  | La ficha enseña autor y licencia, y trae **Reportar**                                                                                               | `characters.test.tsx`                  |
| F7  | Un personaje no cambia movimientos, puntos ni lo que se ve de las notas                                                                             | `the_show_never_changes_the_score`     |
| F8  | Los de la galería se piden solo si el add-on Karaoke está instalado: sin él no hay escenario                                                        | `characters.test.tsx`                  |

## Seguridad

| #   | Requisito                                                                                                                                                                                                                                                                                                                                                                                           | Prueba                                                       |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------ |
| S1  | De la carpeta solo se leen `character.json` y `sheet.png`, con esos nombres. Los datos solo admiten los campos de arriba: uno que no se conoce se rechaza                                                                                                                                                                                                                                           | `a_character_is_only_pictures`                               |
| S2  | `sheet.png` pesa 4 MB como mucho y mide justo 2048×1280, y `character.json`, 8 KB. El tamaño se mira antes de abrir el dibujo. Solo PNG de 8 bits, sin animación. ymd corta el proceso a los 10 s                                                                                                                                                                                                   | `a_huge_picture_is_not_opened`, `a_cleaning_that_hangs_ends` |
| S3  | La hoja nueva se escribe desde los píxeles, sin nada más del archivo original: ni metadatos ni trozos que no se conocen                                                                                                                                                                                                                                                                             | `nothing_of_the_file_is_left`                                |
| S4  | De la galería se descarga una hoja, sin paquete que extraer. El nombre del archivo lo pone ymd, y si se corta se queda la versión anterior                                                                                                                                                                                                                                                          | `a_cut_download_keeps_the_old_one`                           |
| S5  | La dirección es fija. La lista va **firmada** (minisign) con una clave que solo sirve para la galería, y dice el tamaño y la suma SHA-256 de cada hoja. No vale una sin firma o con las firmas viejas de minisign, ni una con un número menor que la última que se vio. Una más vieja puede ser solo la copia que GitHub guarda unos minutos: se rechaza igual, y el aviso pide volver a intentarlo | `an_unsigned_list_is_refused`, `an_old_list_is_refused`      |
| S6  | Lo que trae la lista, aun firmada, tiene límites: 2 MB (caben unos 96 personajes), 500 personajes, los textos con la regla de `name`, números dentro de lo que cabe en un personaje                                                                                                                                                                                                                 | `a_senseless_list_is_refused`                                |
| S7  | Lo de **Probar** pasa las mismas comprobaciones, aunque lo haya limpiado `ymd-karaoke`, y solo se ve en este equipo                                                                                                                                                                                                                                                                                 | `a_local_character_stays_here`                               |
| S8  | Lo descargado se vuelve a comprobar al abrirlo: una hoja cambiada en el disco no se dibuja, y lo que no es un PNG de su tamaño tampoco, aunque sus datos digan que sí                                                                                                                                                                                                                               | `a_changed_sheet_is_not_shown`                               |
| S9  | El detalle de un error, que es lo que se copia para reportarlo, no dice de quién es el equipo: la carpeta personal sale como `~`. Vale para todos los errores de ymd, no solo los de la galería                                                                                                                                                                                                     | `the_detail_of_a_download_does_not_say_whose_it_is`          |

Lo que una máquina no puede revisar es si el dibujo es de otra persona o si es ofensivo. Eso se mira a mano en cada propuesta.

## Rendimiento

| #   | Requisito                      | Límite                                                          |
| --- | ------------------------------ | --------------------------------------------------------------- |
| P1  | Abrir la galería               | Una descarga, con la lista y las miniaturas, de 2 MB como mucho |
| P2  | Revisar y limpiar un personaje | 2 s                                                             |
| P3  | Sin abrir la galería           | Ninguna conexión                                                |
| P4  | Una hoja descargada            | 1 MB                                                            |

## El programa

```
ymd-karaoke template  --protocol 1 --out carpeta
ymd-karaoke character --protocol 1 --in carpeta --out carpeta
```

`template` deja `sheet.png`, `guide.png` y `character.json` en una carpeta que ya existe y donde no están. `character` deja `sheet.png`, `small.png` (la misma hoja a la mitad, para la galería) y `character.json`. Los dos dicen `ready` y `done`.

Un personaje que no vale termina con `{"type":"error","kind":"character","why":"…","piece":"head","detail":"…"}`. `piece` falta cuando no es de una sola.

| `why`     | Qué pasa                                                                               |
| --------- | -------------------------------------------------------------------------------------- |
| `missing` | Falta `sheet.png` o `character.json`, o no se puede leer                               |
| `format`  | No es un PNG de los que valen                                                          |
| `size`    | La hoja no mide 2048×1280, o el archivo pesa demasiado                                 |
| `empty`   | Una casilla obligatoria no tiene nada pintado. Trae `piece`                            |
| `edge`    | Lo pintado toca el borde de su casilla, así que saldría cortado. Trae `piece`          |
| `outside` | Hay algo pintado fuera de las casillas                                                 |
| `data`    | `character.json` no se entiende o trae algo que no se conoce                           |
| `text`    | Falta el nombre o el autor, es muy largo o trae algo que no se ve                      |
| `point`   | Un punto está fuera de su casilla o deja un brazo o una pierna imposible. Trae `piece` |

## El contrato con la ventana

```rust
pub enum CharacterPiece { Head, Torso, ArmL, ForeL, ArmR, ForeR, LegL, LegR } // "head", "armL"…
pub struct KaraokeCharacter {
    pub id: String,            // "xolo-1"; "mine" el de la carpeta que se prueba
    pub version: u32,
    pub author: String,
    pub license: String,
    pub withdrawn: bool,
    pub data: CharacterData,   // lo mismo que `Character` en characters.ts, con `name`
}
pub enum GalleryState { New, Here, Newer } // "new", "here", "newer"
pub struct GalleryCharacter { pub character: KaraokeCharacter, pub small: String /* data:image/png */, pub bytes: u64, pub state: GalleryState }
pub enum CharacterFault { Missing, Format, Size, Empty, Edge, Outside, Data, Text, Point }
pub struct CharacterTrial { pub folder: String, pub character: Option<KaraokeCharacter>, pub fault: Option<CharacterFault>, pub piece: Option<CharacterPiece> }
```

| Comando                      | Recibe           | Devuelve                                                              |
| ---------------------------- | ---------------- | --------------------------------------------------------------------- |
| `karaoke_characters`         | nada             | `KaraokeCharacter[]`: los descargados y el que se prueba              |
| `karaoke_character_sheet`    | `id`             | Los bytes del PNG (`tauri::ipc::Response`)                            |
| `karaoke_gallery`            | nada             | `GalleryCharacter[]`. Es lo único, con el siguiente, que usa internet |
| `karaoke_character_get`      | `id`             | `KaraokeCharacter`, ya en el disco. También actualiza                 |
| `karaoke_character_remove`   | `id`             | nada                                                                  |
| `karaoke_character_template` | nada             | `string \| null`: la carpeta creada. Pregunta dónde, y la abre        |
| `karaoke_character_try`      | `again: boolean` | `CharacterTrial \| null`. Con `again` relee la misma carpeta          |
| `karaoke_character_send`     | nada             | nada. Revisa otra vez, abre el formulario y enseña la hoja            |
| `karaoke_character_report`   | `id`             | nada. Abre el formulario para reportar                                |

Errores nuevos: `gallery_unreachable`, `gallery_untrusted` y `character_failed`. La carpeta que se prueba la recuerda el núcleo mientras ymd está abierto, y la ventana nunca manda una ruta.

## La lista

`https://raw.githubusercontent.com/Sakuori/ymd-skins/gallery/gallery.json`, un solo archivo, para que la lista y su firma no puedan ser de momentos distintos:

```json
{
  "list": "{\"version\":1,\"number\":7,…}",
  "signature": "untrusted comment: …\n…\ntrusted comment: …\n…\n"
}
```

`signature` es la de minisign para los bytes de `list`, que por dentro es:

```json
{
  "version": 1,
  "number": 7,
  "characters": [
    {
      "id": "xolo-1",
      "version": 1,
      "author": "Sakuori",
      "license": "CC-BY-4.0",
      "bytes": 312044,
      "sha256": "…",
      "small": "iVBORw0…",
      "data": {
        "name": "Xolo",
        "tall": 1130,
        "pieces": {},
        "joints": {},
        "arm": 175,
        "leg": 365,
        "mic": {},
        "face": {}
      }
    }
  ],
  "withdrawn": ["otro-3"]
}
```

La hoja está en `https://raw.githubusercontent.com/Sakuori/ymd-skins/gallery/<id>/<version>.png`. Un `id` son letras minúsculas, números y guiones, 40 como mucho, y acaba en el número de su propuesta.

## El repositorio

| Parte               | Qué hace                                                                                                                                                                                                                            |
| ------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Formulario          | Nombre, autor, datos (ya puestos por ymd), la hoja arrastrada y las reglas: dibujo propio, sin personajes conocidos, personas reales ni marcas, con licencia CC BY 4.0                                                              |
| Tarea **revisar**   | Trata lo enviado como datos, sin claves ni permisos. Descarga la hoja solo de `github.com/user-attachments/`, la pasa por `ymd-karaoke character` y deja el resultado con su suma SHA-256                                           |
| Tarea **contestar** | Solo puede escribir en la propuesta. Dice qué falta, o enseña la vista previa                                                                                                                                                       |
| Tarea **publicar**  | Espera a que quien cuida el repositorio la apruebe (`environment: gallery`). La clave de la firma solo existe ahí. Publica justo la copia revisada: si la propuesta cambia, la aprobación pendiente se cancela y se revisa de nuevo |
| Tarea **retirar**   | A mano, con el `id`. También espera aprobación                                                                                                                                                                                      |

## Cambios respecto al plan

- El plan hablaba de hasta 24 piezas en 32 archivos. Son ocho en una sola hoja: el escenario ya se mueve con ocho, y quien dibuja abre un solo archivo.
- No hay paquete que juntar ni que extraer: los datos van escritos en el formulario y la hoja se arrastra sola. Es menos trabajo y quita la parte más delicada de revisar.
