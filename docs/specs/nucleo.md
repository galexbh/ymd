# ymd en dos paquetes: el núcleo y la ventana

ymd se divide en `ymd-core`, que sabe todo lo que hace ymd y no conoce ninguna ventana, y la aplicación de Tauri, que recibe lo que pide la interfaz, llama al núcleo y responde. Es una arquitectura hexagonal: las reglas en el centro, y lo de fuera detrás de interfaces que las pruebas sustituyen.

## Estructura

```
src-tauri/
  Cargo.toml    espacio de trabajo y la aplicación
  src/          main, lib, commands/, tray, shell
  tests/        las pruebas que necesitan el ejecutable de ymd
  core/         el paquete ymd-core
    src/        todo lo demás
    tests/      las demás pruebas, sus archivos y el yt-dlp falso
```

Cada módulo del núcleo usa los de su capa o los de abajo, y nunca en círculo:

| Capa             | Módulos                                                          |
| ---------------- | ---------------------------------------------------------------- |
| 6. Casos de uso  | `app`                                                            |
| 5. Trabajos      | `jobs`, `transcribe`, `separate`, `karaoke`, `rooms`, `telegram` |
| 4. Servicios     | `auth`, `history`, `addon`                                       |
| 3. Herramientas  | `ytdlp`, `deps`                                                  |
| 2. Configuración | `settings`, `diagnostics`                                        |
| 1. Base          | `model`, `paths`, `process`, `text`, `tmp`, `timers`, `open_url` |

`rooms`, las salas en línea, usa `karaoke` para cantar y para oír, y `karaoke` no sabe que hay salas.

El núcleo habla con el exterior por once interfaces. Diez son de quien las usa: `JobEnv`, `TranscriptEnv`, `SeparateEnv`, `KaraokeEnv`, `SkinEnv`, `RoomsEnv`, `CloudEnv`, `TelegramEnv`, `SecretStore` (las cuentas) y `Vault` (el llavero). La otra es `app::Shell`, la ventana: le da los avisos, el idioma del sistema y el portapapeles mientras se ve, y abre las páginas y las carpetas que pide el núcleo.

## Requisitos

| #   | Requisito                                                                                                                                                                                                                                                                                 | Prueba                                                                      |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------- |
| A1  | `ymd-core` no depende de Tauri ni de sus complementos                                                                                                                                                                                                                                     | `the_core_knows_no_window`, y el compilador                                 |
| A2  | Ningún círculo, y cada módulo usa solo su capa o las de abajo                                                                                                                                                                                                                             | `modules_only_use_the_layers_below`                                         |
| A3  | Un comando de Tauri recibe, llama y responde. Las reglas están en `app`: guardar ajustes, instalar y quitar herramientas, reanudar y descartar descargas, qué abre cada botón y el arranque                                                                                               | `core/tests/app.rs`, con un `Shell` falso                                   |
| A4  | Una sola lista de trabajos para los tres add-ons, `addon::runs::Runs`. Empiezan en el orden en que se pidieron                                                                                                                                                                            | Las de los tres add-ons, sin tocar, y las de `Runs`                         |
| A5  | El contrato con la interfaz no cambia                                                                                                                                                                                                                                                     | Vitest, Playwright y la lista de comandos                                   |
| A6  | No se pierde ninguna prueba                                                                                                                                                                                                                                                               | `cargo test -- --list`, antes y después                                     |
| A7  | El historial de cada archivo se conserva                                                                                                                                                                                                                                                  | Un commit que solo mueve. `git log --follow`                                |
| A8  | `pnpm test:rust`, `pnpm lint:rust` y el CI cubren los dos paquetes                                                                                                                                                                                                                        | El recuento de A6 en el CI                                                  |
| A9  | Una sola forma de ejecutar y escuchar a `ymd-karaoke` para los dibujos: `karaoke/skins/program.rs`                                                                                                                                                                                        | Las de personajes y escenarios, sin tocar                                   |
| A10 | Los dibujos hablan con el exterior por una sola interfaz, `SkinEnv`, y comparten lo que es igual: lo descargado (`skins/shelf.rs`) y la carpeta de quien dibuja (`skins/folder.rs`). Lista, datos, galería y envío siguen aparte, porque sus formatos son distintos                       | Las mismas                                                                  |
| A11 | Los dibujos incluidos tienen su propio servicio, `karaoke/included.rs`. No esperan a uno que se esté probando, y su error habla de Karaoke y no del escenario                                                                                                                             | `an_included_drawing_does_not_wait_for_a_trial`                             |
| A12 | El llavero tiene una sola puerta, `auth::vault::Vault`: leer, guardar, borrar y listar. No sabe nada de cuentas, de Telegram ni de las salas: cada uno pone nombre a su entrada y entiende su valor. Los nombres y los valores no cambian, y una compilación de pruebas usa otro servicio | `the_entries_keep_their_names` y `a_malformed_key_is_made_again`            |
| A13 | `app/tools.rs` nombra cada herramienta. Un add-on nuevo no compila hasta decidir qué pasa si está en uso                                                                                                                                                                                  | El compilador, con `wildcard_enum_match_arm`                                |
| A14 | Quedan en el registro dos errores que se perdían: un archivo que ya no se usa y no se pudo borrar, y no poder avisar a la ventana de cómo quedaron las herramientas                                                                                                                       | `what_could_not_be_removed_is_told` y `the_window_not_told_is_written_down` |
| A15 | El trabajo con los archivos de las herramientas está en `deps/files.rs`. `deps/manager.rs` decide qué se descarga y a quién le toca                                                                                                                                                       | Las de `deps/manager`, sin tocar                                            |
| A16 | Al probar otra vez un dibujo se usa la última carpeta, y solo se pregunta si no hay ninguna. La regla está en `app`, como la de elegir archivos: `App::try_character` y `App::try_venue`                                                                                                  | `try_again_uses_the_last_folder`                                            |
| A17 | Solo los archivos de una lista usan la red, otros programas, SQLite o el llavero. Uno nuevo se decide, y el que deja de usarlos sale de ella                                                                                                                                              | `only_adapters_reach_outside`                                               |

`Runs` conserva las diferencias que son a propósito:

|                                  | Transcriptor                                         | Separador                     | Telegram            |
| -------------------------------- | ---------------------------------------------------- | ----------------------------- | ------------------- |
| Pregunta por archivos existentes | Al guardar y, con el video, también antes de empezar | Antes de empezar y al guardar | Nunca               |
| Cancelar mientras guarda         | El texto no, termina enseguida. El video sí          | Sí, la copia es larga         | No guarda           |
| Un reintento hereda              | El texto guardado, si solo faltaba el video          | Nada                          | Las partes enviadas |

Un trabajo toma su sitio en la cola al pedirlo y lo conserva mientras ymd mira el archivo. Si esa primera mirada tarda, por ejemplo al preguntar por la tarjeta gráfica o con un disco de red apagado, los siguientes esperan. Al cancelarlo, o si queda en una pregunta, deja su sitio.

## Seguridad

| #   | Requisito                                                                                                                                                                    | Prueba                                      |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------- |
| S1  | La ventana no gana ningún permiso                                                                                                                                            | `capabilities/` no cambia                   |
| S2  | Claves, contraseñas y cookies no llegan a la interfaz, a un registro ni a los argumentos, salvo lo previsto                                                                  | Las que ya había, sin tocar                 |
| S3  | `unsafe`, `unwrap`, `expect` y `panic`, prohibidos en los dos paquetes. `unsafe` tiene dos excepciones, en Windows y con su porqué al lado: `open_url.rs` y `process/job.rs` | Clippy: cada paquete las prohíbe en su raíz |
| S4  | Nada de las pruebas llega al instalador: ni el yt-dlp falso ni `YMD_DATA_DIR` ni `YMD_TELEGRAM_API`                                                                          | Búsqueda en el `ymd.exe` final              |
| S5  | Los registros del núcleo siguen saliendo, y censurados                                                                                                                       | La del filtro, que va por nombre de paquete |

## Rendimiento

| #   | Requisito                              | Límite                                      |
| --- | -------------------------------------- | ------------------------------------------- |
| P1  | Tamaño del instalador                  | +50 KB como mucho sobre 5 717 842 bytes     |
| P2  | Memoria en reposo y tiempo de arranque | Sin diferencia apreciable, en cinco medidas |
| P3  | Recompilar y probar tras un cambio     | No peor que con un solo paquete             |

## Decisiones

| Tema         | Decisión                                                     | Por qué                                                               |
| ------------ | ------------------------------------------------------------ | --------------------------------------------------------------------- |
| Lugar        | `src-tauri/core/`                                            | `Cargo.lock`, las cachés y la auditoría se quedan donde están         |
| SQLite       | Sin interfaz                                                 | Las pruebas usan una base real, que dice más que una falsa            |
| Tipos        | Uno solo para el núcleo y la interfaz: `model.rs`            | Duplicarlos añade conversiones y errores, y no quita ninguno          |
| Carpetas     | Por función. Sin `domain`, `application` ni `infrastructure` | Con ellas no se puede probar nada que hoy no se pueda                 |
| Versión      | Una para los dos paquetes                                    | La usan el puente de cookies y las descargas                          |
| Dependencias | Ninguna nueva, salvo `keyring-core`                          | Ya venía dentro de `keyring`, y es la única que dice qué entradas hay |
