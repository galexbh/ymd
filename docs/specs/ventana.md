# La ventana de ymd por capas

La ventana (`src/`) dibuja lo que hace el núcleo y le pide cosas. Sigue la misma idea que [el núcleo](nucleo.md): cada carpeta usa solo las de abajo, lo de fuera entra por una sola puerta, `ipc`, y una prueba lo comprueba.

## Estructura

| Capa          | Carpetas                             | Qué tiene                                                                              |
| ------------- | ------------------------------------ | -------------------------------------------------------------------------------------- |
| 7. Aplicación | `app`                                | El marco: la barra, los avisos, los atajos y qué pantalla se ve                        |
| 6. Pantallas  | `screens`                            | Cada pantalla, y en `screens/shared` lo que comparten                                  |
| 5. Estado     | `store`                              | Lo que se sabe de descargas, catálogo, add-ons y salas                                 |
| 5. Piezas     | `ui`                                 | Botones, filas y ventanas, que no saben para qué se usan                               |
| 4. Tema       | `theme`                              | Claro, oscuro y color                                                                  |
| 3. Idiomas    | `i18n`                               | Los textos en español y en inglés                                                      |
| 2. Puerta     | `ipc`                                | Lo único que habla con Tauri: comandos, avisos, la ventana, el sistema y las versiones |
| 1. Base       | `shared`, `data`, `assets`, `styles` | Lo que no depende de nada. `shared` se compila también en la extensión                 |

`store` y `ui` están en la misma capa y no se usan entre sí. `App.tsx`, `main.tsx` y `dev` están por encima de todo.

Fuera de la tabla quedan las pruebas y `ipc/mock`, el sistema simulado: no se publican. Solo `main.tsx` carga `ipc/mock/boot`.

## Requisitos

| #   | Requisito                                                                                                                                         | Prueba                                                                               |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------ |
| V1  | Cada capa usa solo las de abajo, y `store` y `ui` no se usan entre sí                                                                             | `src/__tests__/architecture.test.ts`                                                 |
| V2  | Solo `src/ipc` habla con Tauri y con sus complementos                                                                                             | La misma                                                                             |
| V3  | Lo que usan las pantallas y el estado no vive en `app`: `native.ts` está en `ipc`, y `clipboardLink.ts` y `clip.ts`, en `store`                   | La misma                                                                             |
| V4  | Un solo sitio para seguir los trabajos sobre un archivo del catálogo, `store/runs.ts`: transcripción, separación, canción y envío a Telegram      | `runs.test.ts`, y las de los cuatro, sin tocar                                       |
| V5  | Cada clase de trabajo del catálogo se describe en un solo archivo de `screens/catalog/work/`. La fila los muestra todos igual y no conoce ninguno | Las del catálogo, sin tocar                                                          |
| V6  | Un solo lugar escucha el teclado mientras se canta, `useSingKeys`. La barra espaciadora detiene la canción aunque el foco esté en un volumen      | `space pauses from the volume`, a solas y en una sala                                |
| V7  | El instalador no lleva dibujos de Karaoke ni datos simulados                                                                                      | `scripts/check-dist.mjs`, en `build-check`                                           |
| V8  | Un código de error sin su arreglo decidido no compila                                                                                             | TypeScript, en `errorFixes.ts`                                                       |
| V9  | Nada cambia a la vista                                                                                                                            | Las capturas de Playwright, punto por punto contra las de antes, sin cambiar ninguna |

### Agregar una clase de trabajo al catálogo

1. Su estado, con `makeRuns` de `store/runs.ts`.
2. Un archivo en `screens/catalog/work/` que devuelve un `Work`: qué la empieza, qué se dice mientras va, qué la detiene, su aviso y lo que pregunta antes.
3. Una línea en `useWorks.ts`, que decide el orden.

Cuando hay varios trabajos a la vez, la fila los muestra todos, y su botón cancela el que está en marcha. El menú **⋯** los tiene todos.

## Seguridad

| #   | Requisito                                                                              | Prueba                    |
| --- | -------------------------------------------------------------------------------------- | ------------------------- |
| S1  | La ventana no gana ningún permiso                                                      | `capabilities/` no cambia |
| S2  | Lo que puede hacer la ventana fuera de ella se lee en una sola carpeta, `ipc`          | V2                        |
| S3  | Nada de las pruebas llega a quien instala ymd: ni textos, ni imágenes, ni el simulador | V7                        |

## Rendimiento

| #   | Requisito                     | Límite                                      |
| --- | ----------------------------- | ------------------------------------------- |
| P1  | Tamaño del código publicado   | No crece. Antes, 1 075 KB sin comprimir     |
| P2  | Dibujar una fila del catálogo | Las mismas suscripciones que antes, o menos |

## Decisiones

| Tema                      | Decisión                                                 | Por qué                                                                                              |
| ------------------------- | -------------------------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| Comprobar las capas       | Una prueba propia, que lee los `import`                  | Hace falta una regla, no una dependencia. Es igual que la del núcleo                                 |
| Carpetas                  | Las que había                                            | El problema eran unos archivos fuera de lugar, no los nombres                                        |
| Lo que es de cada trabajo | Se queda en su archivo: esperar, heredar o preguntar     | Los cuatro se parecen en seguir un trabajo, no en lo que hacen                                       |
| Datos simulados           | `vite.config.ts` dice que cargar `ipc/mock` no hace nada | El empaquetador no podía saberlo, y dejaba en el instalador lo que `fixtures.ts` calcula al cargarse |
| Buscar datos simulados    | Por los textos que solo tiene el simulador               | Una lista de nombres prohibidos no ve uno nuevo                                                      |
| Arreglo de un error       | Una línea por código, también si no tiene                | Con un valor por defecto, uno nuevo se quedaba sin arreglo y nadie lo decidía                        |
| Cargar Karaoke al abrirlo | No                                                       | Son 183 KB menos al abrir, pero no se nota: la primera pantalla tarda 200 ms con él y sin él         |
