# Quitar ymd del equipo

Qué se borra al desinstalar ymd, qué se queda y en qué orden. Hasta la 0.25.0, desinstalar dejaba las herramientas, los add-ons y las claves guardadas.

Las descargas se quedan siempre, estén donde estén.

En Windows se hace desde el desinstalador, con su casilla marcada. Mac y Linux no tienen uno: ahí se hace desde **Ajustes → Avanzado → Quitar ymd**, y después la persona quita el programa. En los tres sistemas borra el mismo proceso, `ymd --remove-everything`.

## Qué queda

|                                                          | Windows, sin la casilla | Windows con la casilla, Mac y Linux    |
| -------------------------------------------------------- | ----------------------- | -------------------------------------- |
| Descargas                                                | Quedan                  | Quedan                                 |
| Herramientas y add-ons                                   | Quedan                  | Se borran                              |
| Canciones, personajes y escenarios de Karaoke            | Quedan                  | Se borran                              |
| Catálogo, cookies, ajustes, registros y lo de la ventana | Quedan                  | Se borran                              |
| Cuentas y claves del llavero                             | Quedan                  | Se borran                              |
| Instaladores temporales de las actualizaciones           | Quedan                  | Se borran. En Mac y Linux no los hay   |
| Registro del puente de cookies en los navegadores        | Se borra                | Se borra                               |
| Servidor de salas en Cloudflare y bot en Telegram        | Quedan                  | Quedan: son de la cuenta de la persona |

## Comportamiento

| #   | Requisito                                                                                                                                                                                                                                                                                         | Prueba                                                                                                                                                                            |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| F1  | Con la casilla marcada no queda nada de ymd: programa, registro, llavero, herramientas, add-ons, datos, lo que guarda la ventana e instaladores temporales                                                                                                                                        | `nothing_of_ymd_stays`, y el desinstalador real: `marked`                                                                                                                         |
| F2  | Sin marcarla se van el programa y el registro del puente, y se queda lo demás. Al instalar otra vez, ymd está como estaba                                                                                                                                                                         | Real: `unmarked`                                                                                                                                                                  |
| F3  | Actualizar desde la app nunca borra datos. Instalar a mano una versión sobre otra tampoco, salvo que se marque la casilla, que viene sin marcar                                                                                                                                                   | Real: `over_another`                                                                                                                                                              |
| F4  | Las descargas mandan sobre todo lo demás. De la carpeta de datos se borra solo lo que está en una lista cerrada, y una carpeta con una descarga dentro se queda entera. Lo que no se reconoce se queda, y se dice. ymd guarda ahí los videos si el sistema no tiene carpeta de Videos o de Música | `downloads_inside_the_data_stay`, `a_file_of_the_catalog_stays_wherever_it_is`, `what_is_not_known_stays_and_is_told`, `only_what_ymd_writes_is_of_ymd`, y real: `downloads_stay` |
| F5  | De la carpeta normal de herramientas se borra todo lo que ymd puede instalar. De una elegida por la persona, solo lo que ymd anotó haber descargado, y la carpeta solo si queda vacía. Si ahí falta esa anotación no se borra nada, y se dice                                                     | `a_file_of_somebody_else_stays`, `without_the_list_nothing_goes`, `what_cannot_be_told_apart_or_reached_is_told`                                                                  |
| F6  | ymd recuerda en `tool-folders.json` las carpetas de herramientas que se dejan de usar, y también las limpia. De las que se cambiaron antes de esta versión no sabe nada. Si una está en un disco que no está, lo dice y sigue                                                                     | `former_folders_are_cleaned_too`, `each_folder_is_written_down_once`                                                                                                              |
| F7  | Se puede repetir: lo que ya no está no es un error                                                                                                                                                                                                                                                | `it_can_be_done_again`                                                                                                                                                            |
| F8  | Si algo falla, el desinstalador ofrece **Reintentar**, **Omitir** o **Anular**. **Anular** deja el programa instalado. No devuelve lo que ya se borró, y lo dice                                                                                                                                  | `what_could_not_go_is_told_and_goes_later`, `there_is_always_a_way_out`, y real: `blocked_then_retry`, `skip` y `cancel`                                                          |
| F9  | En silencio (`/S`) se quedan los datos. Con `/S /DELETEAPPDATA` se borran, y si algo falla termina con error                                                                                                                                                                                      | Real: `silent`                                                                                                                                                                    |
| F10 | En Mac y Linux, **Quitar ymd** cierra ymd y borra sus datos desde otro proceso. Antes dice cómo quitar el programa. En Windows cierra ymd y abre el desinstalador con la casilla marcada                                                                                                          | `remove.test.tsx`, y el programa real en Mac y Linux: `scripts/check-remove.sh`                                                                                                   |
| F11 | Antes de confirmar dice cuánto ocupa lo que se borra y cuántas descargas se quedan. Si hay servidor de salas o bot, dice que siguen en Cloudflare y en Telegram, y cómo quitarlos                                                                                                                 | `it_says_what_goes_and_what_stays`, y `e2e/remove.spec.ts` en claro y oscuro                                                                                                      |
| F12 | Al abrirse, ymd borra los instaladores temporales de más de un día, solo los que tienen su nombre exacto y nada más dentro                                                                                                                                                                        | `old_installers_go`                                                                                                                                                               |

## Seguridad

| #   | Requisito                                                                                                                                                                                                                                                                              | Prueba                                                                                                                                                                             |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| S1  | Nada se borra, ni el registro, mientras otro proceso use ymd. La ventana, el puente de cookies y el ayudante de contraseñas comparten un candado, y quien borra lo toma para él solo. Espera 10 s y, si no puede, no toca nada. Un ymd que se abra mientras tanto lo dice y no arranca | `nothing_goes_while_ymd_is_open`, `several_can_be_open`, y con procesos de verdad `the_helpers_hold_it_too` e `it_cannot_start_meanwhile`. Real: `open_then_closed`                |
| S2  | El orden es: candado, registro del puente, claves, archivos y, al final, el candado. Si el llavero no deja borrar las claves, se detiene ahí, y la última que borra es la que abre las cookies                                                                                         | `without_the_keys_the_data_stays`, `a_keychain_that_does_not_answer_is_not_waited_for_forever`, `a_browser_that_refuses_does_not_stop_it`                                          |
| S3  | Qué claves hay lo dice el llavero, no el índice de cuentas, que puede faltar o estar dañado. De cada una se comprueba que sea del servicio `ymd` y que tenga un nombre que ymd pueda escribir                                                                                          | `an_account_out_of_the_index_goes`, `another_program_keeps_its_key`, `only_the_entries_of_ymd_are_its_own`, y con el llavero real de cada sistema `the_system_lists_what_it_keeps` |
| S4  | Ningún nombre de cuenta, clave o ruta sale en argumentos ni mensajes. Solo qué clase de cosa quedó                                                                                                                                                                                     | `it_says_kinds_and_no_names`                                                                                                                                                       |
| S5  | No se siguen enlaces: se quita el enlace y se queda lo que hay detrás                                                                                                                                                                                                                  | `what_is_behind_a_link_stays`                                                                                                                                                      |
| S6  | Las carpetas de datos y de ajustes tienen que ser absolutas y llamarse `com.ymd.app`. Los nombres con una ruta dentro que aparezcan en la lista de una carpeta de herramientas no cuentan                                                                                              | `any_other_folder_is_refused`, `every_place_is_of_ymd`, `a_path_in_the_list_leads_nowhere`                                                                                         |
| S7  | El borrado solo empieza si los argumentos son exactamente los suyos. Un enlace «Descargar con ymd» o un navegador no llegan a él                                                                                                                                                       | `a_page_cannot_ask_for_it`                                                                                                                                                         |
| S8  | La ventana no manda rutas ni nombres: pide el resumen o pide quitar ymd, y nada más                                                                                                                                                                                                    | `remove.test.tsx`                                                                                                                                                                  |
| S9  | Sin permisos de administrador, sin conexiones y sin escribir registros, que volverían a crear la carpeta                                                                                                                                                                               | `it_writes_nothing`                                                                                                                                                                |
| S10 | Las pruebas no tocan el llavero, los navegadores ni el ymd de quien las ejecuta. Un ymd que no es una versión publicada no puede quitar el instalado                                                                                                                                   | `a_build_for_tests_has_its_own_service`                                                                                                                                            |

## Rendimiento

| #   | Requisito                                                  | Límite                        | Cómo se mide                                   |
| --- | ---------------------------------------------------------- | ----------------------------- | ---------------------------------------------- |
| R1  | Borrar 1,2 GB de herramientas                              | 10 s                          | `it_goes_in_time`, que se lanza a mano         |
| R2  | Tomar el candado al abrir ymd                              | 1 ms                          | `it_takes_no_time`, en 100 aperturas           |
| R3  | Buscar instaladores temporales al abrir, en un hilo aparte | 1 s con 5.000 carpetas ajenas | `it_looks_at_few_things`                       |
| R4  | Lo que crece el instalador de Windows                      | 30 KB                         | Instaladores compilados igual, antes y después |

## Cómo está hecho

- **Núcleo:** `core/src/app/remove_all/`. No es parte de `App`, porque abrir `App` crea carpetas y la base de datos. `inventory.rs` tiene las listas cerradas, `erase.rs` borra sin seguir enlaces e `installers.rs` busca los instaladores temporales. El candado es `core/src/lock.rs`. Lo que ymd tiene en una carpeta de herramientas lo sabe `deps/owned.rs`, y las carpetas que se dejaron de usar, `deps/former.rs`.
- **Lo que ymd escriba de nuevo** tiene que entrar en esas listas: un archivo en la carpeta de datos, en `inventory.rs`, y una clave del llavero que no sea de una cuenta, en `is_ours`. Lo que no está se queda en el equipo, y el aviso del código 7 lo delata.
- **Programa:** `src/remove.rs` en `src-tauri`. Con `--keep-keys` deja las claves. Con `--tell` pregunta él mismo lo que haga falta, en español o en inglés: así lo llama ymd donde no hay desinstalador.
- **Contrato:** `removal_preview` devuelve `RemovalPreview`, con tres tamaños (`toolsBytes`, `songsBytes` y `dataBytes`), `downloads`, `roomServer`, `telegramBot` y `uninstaller`. `remove_everything` no recibe nada.

### Lo que responde el programa

| Código | Qué pasó                                                                     | Qué dice el desinstalador                                                    |
| ------ | ---------------------------------------------------------------------------- | ---------------------------------------------------------------------------- |
| 0      | No queda nada de ymd                                                         | Nada, sigue                                                                  |
| 2      | ymd sigue abierto. No se borró nada                                          | **Reintentar** o **Cancelar**                                                |
| 3      | El llavero no dejó borrar las claves. Los archivos siguen ahí                | **Reintentar**, **Omitir** o **Anular**. **Omitir** repite con `--keep-keys` |
| 4      | Quedaron archivos que no se pudieron borrar                                  | **Reintentar**, **Omitir** o **Anular**                                      |
| 5      | No se sabe dónde está la carpeta de datos. No se borró nada                  | Lo mismo                                                                     |
| 6      | Limpio, salvo las claves, porque la persona pulsó **Omitir**                 | Nada, sigue                                                                  |
| 7      | Limpio, pero queda algo que ymd no conoce o que está en un disco que no está | Lo avisa y sigue                                                             |

El 7 manda sobre el 6: si pasan las dos cosas, responde 7. Cualquier otra respuesta, o no poder ejecutar el programa, se trata como el 4.

### Dónde está cada cosa

Las carpetas se llaman siempre `com.ymd.app`.

|         | Datos y ajustes                                                         | Ventana                                                                                       | Puente                                   |
| ------- | ----------------------------------------------------------------------- | --------------------------------------------------------------------------------------------- | ---------------------------------------- |
| Windows | `%APPDATA%`, y las herramientas en `%LOCALAPPDATA%\ymd\bin`             | `EBWebView`, en `%LOCALAPPDATA%`                                                              | Registro del usuario                     |
| Mac     | `~/Library/Application Support`                                         | `Caches`, `HTTPStorages`, `Preferences`, `Saved Application State` y `WebKit`, en `~/Library` | `com.ymd.cookies.json` de cada navegador |
| Linux   | `$XDG_DATA_HOME` y `$XDG_CONFIG_HOME`, o `~/.local/share` y `~/.config` | `$XDG_CACHE_HOME` o `~/.cache`, y lo de WebKit dentro de los datos                            | El mismo archivo                         |

### El desinstalador de Windows

Es el de Tauri, con `src-tauri/windows/hooks.nsh`. Ese archivo cierra ymd antes de tocar nada. Si la casilla está marcada y no es una actualización, ejecuta `ymd --remove-everything` y espera su respuesta. Solo si va bien, o si la persona omite lo que falta, quita el registro del puente y deja que Tauri siga con el programa.

Tauri borra la carpeta de datos entera cuando su casilla está marcada, sin mirar si hay descargas dentro. Por eso, después de borrar lo nuestro, se le quita la marca a su casilla, y `hooks.nsh` limpia las entradas del registro que Tauri se salta al no verla. Las entradas que ofrecen la extensión a los navegadores se quitan al final, porque solo el instalador las escribe.

El texto de la casilla, «Borrar también herramientas, add-ons, cuentas y ajustes», y los de los avisos van en `customLanguageFiles`. Tauri usa ese archivo en lugar del suyo, así que tiene que llevar todos sus textos: `installer-texts.test.mjs` avisa si los de Tauri cambian.

## Las pruebas de verdad

Solo corren en máquinas limpias de GitHub, dentro de `release.yml`, con lo que se acaba de compilar. En el equipo de alguien borrarían su ymd, así que fuera de GitHub se niegan a empezar.

- **Windows:** `scripts/check-uninstall.ps1` instala ymd, lo usa, lo desinstala y mira qué queda. Pulsa los botones de verdad. Sus casos son `marked`, `unmarked`, `over_another`, `open_then_closed`, `blocked_then_retry`, `skip`, `cancel`, `silent` y `downloads_stay`.
- **Mac y Linux:** `scripts/check-remove.sh` abre ymd, lo cierra, ejecuta `ymd --remove-everything` y mira qué queda.

Para probar un cambio antes de integrarlo, se lanza `release.yml` a mano sobre la rama. No publica nada.

## Lo que se decidió no hacer

- **Impedir el borrado al instalar a mano una versión sobre otra.** La casilla viene sin marcar. Si alguien la marca, se borra, que es lo que dice.
- **Borrar el servidor de salas y el bot.** Están en cuentas de la persona, y quitarlos pide una conexión y su permiso. **Quitar ymd** dice dónde se hace.
- **Dar por limpio un borrado a medias.** Con archivos sin borrar o claves que se quedan, el programa nunca responde `0`.
