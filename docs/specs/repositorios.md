# Los repositorios de ymd

Cómo están configurados en GitHub los siete repositorios de `Sakuori`, y por qué. Se cambió el 1 de enero de 2027. Si cambias algo en Settings, cámbialo también aquí.

Las reglas no dejan excepciones, tampoco para quien administra. En una emergencia se apagan en **Settings → Rules** y se vuelven a encender después.

| #   | Requisito                                                                                                                                                                                               | Dónde                              |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------- |
| G1  | A `main` solo se llega con un PR y con el CI en verde. No se fuerza ni se borra. No pide la aprobación de otra persona, porque no hay nadie más en la organización                                      | Los siete                          |
| G2  | Bloquean Windows y Linux. Ni macOS, cuyas máquinas a veces no llegan, ni la auditoría de dependencias: un aviso que todavía no tiene arreglo no puede parar todo lo demás                               | Los siete                          |
| G3  | Las etiquetas `v*` y `models-*` no se mueven ni se borran. Si una versión falla antes de publicarse y hay que cambiar código, se usa el número siguiente                                                | Los que publican                   |
| G4  | Una versión publicada ya no cambia (_immutable releases_): ni sus archivos ni su etiqueta. Sus notas sí se corrigen. Lo que no se subió antes de publicar, como un paquete de macOS, va en la siguiente | Los que publican, desde esta fecha |
| G5  | Avisos de dependencias con fallos y su PR de arreglo, búsqueda de claves subidas y bloqueo al subirlas, y un buzón privado para avisar de un fallo                                                      | Los siete                          |
| G6  | Solo corren las acciones de GitHub y las de otros que se nombran abajo, todas fijadas por SHA                                                                                                           | Los siete                          |
| G7  | El PR de alguien de fuera espera permiso para usar el CI, siempre                                                                                                                                       | Los siete                          |
| G8  | CodeQL revisa el código y los workflows. Avisa, no bloquea                                                                                                                                              | `ymd` y `ymd-skins`                |
| G9  | Solo _merge commits_, y la rama se borra al integrar. La rama `gallery` de `ymd-skins`, que es la galería publicada, no se fuerza ni se borra                                                           | Los siete                          |

Los que publican son `ymd`, `ymd-karaoke`, `ymd-transcribe`, `ymd-translate` y `ymd-separate`.

## Lo que pide `main`

| Repositorio                                             | Trabajos que tienen que pasar                                 |
| ------------------------------------------------------- | ------------------------------------------------------------- |
| `ymd`                                                   | `ci`, que mira todos los demás menos la auditoría             |
| `ymd-karaoke`, `-transcribe`, `-translate`, `-separate` | `lint`, `x86_64-pc-windows-msvc` y `x86_64-unknown-linux-gnu` |
| `ymd-web`                                               | `build`                                                       |
| `ymd-skins`                                             | `check`                                                       |

Un trabajo que cambia de nombre deja su regla esperando para siempre: se cambian los dos a la vez. En `ymd` no hace falta, porque la regla solo conoce `ci`.

## Acciones de otros

| Acción                    | Para qué                                                 | Dónde               |
| ------------------------- | -------------------------------------------------------- | ------------------- |
| `Swatinem/rust-cache`     | No volver a compilar las dependencias de Rust            | `ymd` y los add-ons |
| `taiki-e/install-action`  | Traer ya compiladas las herramientas de revisión de Rust | `ymd` y los add-ons |
| `pnpm/action-setup`       | Instalar pnpm                                            | `ymd` y `ymd-web`   |
| `tauri-apps/tauri-action` | Compilar los instaladores                                | `ymd`               |

Otra acción se agrega primero en **Settings → Actions**, y antes se mira si es oficial, quién la mantiene y si hace falta.

## Lo que se decidió no hacer

- **La clave que firma las actualizaciones en un entorno aparte.** Con una sola persona protege poco, y no dejaría compilar una rama para probar el instalador.
- **Pedir commits firmados.** No agrega nada a la verificación en dos pasos mientras no haya más personas.
