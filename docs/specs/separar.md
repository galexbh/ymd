# Separar la voz de un archivo del Catálogo

Divide el sonido de un archivo en voz y música, y guarda lo que elija la persona: el instrumental, la voz o el mismo video sin voz. Lo hace el **Separador**, un programa opcional que trabaja en el equipo, sin conexión. Vive en su propio repo, [`ymd-separate`](https://github.com/galexbh/ymd-separate), y su `PROTOCOL.md` describe cómo se habla con él.

## Comportamiento

| #   | Requisito                                                                                                                                                       | Prueba                                                                                                                                      |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| F1  | Con el Separador instalado, el menú de cada archivo gana **Separar voz**. Sin él no aparece, salvo que quede algo por resolver                                  | `separate.test.tsx`                                                                                                                         |
| F2  | El diálogo pregunta **Qué guardar**: Instrumental (marcado de inicio), Solo la voz y, en los videos, Video de karaoke. Sin ninguno, el botón se apaga           | `separate.test.tsx`                                                                                                                         |
| F3  | Y **Cómo separar**: **Rápida** o **Mejor**, con lo que tarda cada una. Recuerda lo último elegido mientras ymd siga abierto                                     | `separate.test.tsx`                                                                                                                         |
| F4  | **Mejor** se descarga la primera vez que se elige, diciendo cuánto pesa. No descarga nada sin ese clic. Sin una gráfica compatible no se ofrece, y dice por qué | `separate.test.tsx`, `the_best_quality_needs_a_graphics_card`                                                                               |
| F5  | Guarda al lado del original, que no se toca: `canción (instrumental).mp3`, `canción (voz).mp3`, `video (karaoke).mp4`                                           | `a_song_gets_its_two_tracks_next_to_it`, `names.rs`                                                                                         |
| F6  | El audio sale en el formato del original si es MP3, M4A, Opus o FLAC; si no, en M4A. Conserva carátula y etiquetas                                              | `real_ffmpeg_keeps_everything_but_the_sound`                                                                                                |
| F7  | El karaoke copia la imagen sin recomprimir y conserva subtítulos y capítulos                                                                                    | `a_video_keeps_its_image_in_the_karaoke`, `real_ffmpeg_keeps_everything_but_the_sound`                                                      |
| F8  | La fila muestra la etapa, el porcentaje, el tiempo que falta y **Cancelar**. Cierra en 4 s como mucho y no deja restos                                          | `separate.test.tsx`, `canceling_closes_the_separator_and_leaves_nothing`                                                                    |
| F9  | Al terminar, un aviso ofrece **Abrir** y **Abrir carpeta**. El diálogo enseña lo que ese archivo ya tiene hecho                                                 | `separationNotice.test.tsx`, `separate.test.tsx`                                                                                            |
| F10 | Si ya hay archivos con esos nombres, una sola pregunta, y antes de empezar. El sí vale para los que nombra y ningún otro                                        | `files_in_the_way_are_asked_about_first`, `a_file_that_appears_meanwhile_is_asked_about_at_the_end`, `a_yes_is_only_for_the_files_it_named` |
| F11 | **Separador** en **Add-ons**, con qué hace, espacio, licencias y que es para uso personal. Quitarlo borra también los modelos                                   | `addons.test.tsx`, `the_separator_arrives_with_its_large_model`                                                                             |

**Fuera de alcance:** separar batería, bajo o guitarra (no hay modelo con licencia clara), letra en pantalla, archivos que no estén en el Catálogo.

## Etapas

`queued → audio → separating → saving → done`, y `conflict`, `error` o `canceled` cuando toca.

- **Turno:** una separación o una transcripción a la vez, porque las dos necesitan todo el equipo. Las descargas no esperan a ninguna.
- **Antes de empezar** se mira lo que puede pararla: que falte el modelo, que haya archivos con esos nombres, que no quepa en el disco. Así nadie espera para nada.
- **Lo que ya está hecho** se reconoce por el nombre, en español y en inglés. El Catálogo no cambia de formato.
- **Todo se hace en una carpeta de `tmp/`** y se copia al lado del original al final, si el archivo y su entrada siguen como estaban.

## Contrato IPC

```
SeparateRequest       itemId, outputs: ("instrumental" | "vocals" | "karaoke")[], quality: "fast" | "best"
SeparationJob         runId, itemId, title, outputs, quality, stage, progress, eta, missing, conflicts, error
SeparationOptions     made: SeparationOutput[], best: BestQuality, bestSize
DepId                 + "separator"
ErrorCode             + "separator_missing" | "separate_failed" | "no_audio"

separation_options(itemId)            → SeparationOptions
separation_start(request)             → SeparationJob
separation_resolve(runId, replace)
separation_cancel(runId)
separations_list()                    → SeparationJob[]
separator_install(runId)              → DepsReport
separation://update                   SeparationJob
```

- `separator_install` descarga lo que le falta a esa separación, no lo que diga la interfaz. Su avance llega con `id: "separator"` y se cancela con `deps_cancel`.
- Para abrir un resultado, la interfaz manda el id del archivo y cuál de los tres quiere. La ruta se busca en Rust.

## Separador

- **Instalación:** el programa y el modelo de **Rápida** llegan juntos. El de **Mejor**, de 240 MiB, aparte.
- **Dónde quedan:** el programa y cada modelo, en su carpeta con versión dentro de la de herramientas. Cada una llega entera, por cambio de nombre, así que añadir **Mejor** no molesta a una separación en curso.
- **Ejecución:** prioridad baja, con los mismos límites y cierre que los otros add-ons (`addon/program.rs`). Hay éxito solo con `done`, código 0 y dos pistas tan largas como la original.
- **La gráfica** se pregunta al programa (`--probe`) al abrir el diálogo. Si no la hay, se vuelve a preguntar la próxima vez.

### Por qué estos modelos

Muchos programas de este tipo se anuncian como MIT, pero sus modelos no lo son.

| Modelo                                 | Voz / instrumental | Descarga                   | Licencia del modelo           |             |
| -------------------------------------- | ------------------ | -------------------------- | ----------------------------- | ----------- |
| KUIELab MDX-Net                        | 8,9 / 14,4 dB      | 30 MB                      | MIT                           | **Rápida**  |
| Mel-Band RoFormer, de Kimberley Jensen | 11,6 / 16,2 dB     | 252 MB con pesos de 8 bits | MIT                           | **Mejor**   |
| Demucs v4                              | —                  | 84 a 333 MB                | «Solo para fines científicos» | Descartado  |
| DeFormer, de Meta                      | —                  | —                          | No comercial                  | Descartado  |
| Los de UVR, unwa, becruily o viperx    | Parecida o mejor   | 20 a 900 MB                | Sin declarar o no comercial   | Descartados |

Más decibelios es más limpio. Las cifras son de [otro proyecto](https://github.com/ngtongsheng/sstem/blob/main/docs/models.md), con 50 canciones y el mismo método para los dos.

Parte de la música con la que se entrenan modelos así es solo para investigación, y no todos los autores detallan cuál usaron. Es la opción más limpia que se encontró, no una garantía.

### Mediciones

En un Ryzen 7 8845HS con su gráfica integrada, una Radeon 780M:

|                              | Canción de 4 minutos | Memoria |
| ---------------------------- | -------------------- | ------- |
| **Rápida**, en el procesador | 45 s                 | 0,8 GB  |
| **Mejor**, en la gráfica     | 3 min 30 s           | 1 GB    |
| **Mejor**, en el procesador  | 26 min               | —       |

Con una hora de audio, **Rápida** la terminó con 0,6 GB como mucho. **Mejor** trabaja por tramos de 5 minutos y se mantuvo en 1,4 GB; se midió solo el primero.

**Rápida** usa `rten`, escrito en Rust. ONNX Runtime tardó un 17 % menos, pero es una biblioteca de C++ que habría que llevar aparte.

## Errores

| Código              | Cuándo                                                           | Botones                                         |
| ------------------- | ---------------------------------------------------------------- | ----------------------------------------------- |
| `separator_missing` | Falta el programa o el modelo de **Mejor**                       | **Instalar y seguir**                           |
| `separate_failed`   | El programa falló, tardó demasiado o devolvió algo que no encaja | **Reintentar** y, en **Mejor**, **Usar Rápida** |
| `no_audio`          | El archivo no tiene sonido                                       | —                                               |

## Seguridad y rendimiento

| #   | Requisito                                                                                                  | Prueba                                                                           |
| --- | ---------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| S1  | El programa y los modelos solo se instalan si coinciden con la suma que lleva ymd                          | `deps_manager.rs`                                                                |
| S2  | El Separador no usa la red                                                                                 | CI de `ymd-separate`: separa con la red cortada y revisa sus dependencias        |
| S3  | Los temporales van en una carpeta propia, que se borra al acabar, al cancelar o al abrir ymd tras un corte | `canceling_closes_the_separator_and_leaves_nothing`, `quitting_stops_everything` |
| S4  | Lo que devuelve el Separador se trata como ajeno                                                           | `a_separator_that_misbehaves_leaves_nothing`                                     |
| S5  | Sin `unsafe`, `unwrap` ni `expect` propios. Cada programa recibe una lista de argumentos                   | Clippy, `names_are_only_names`                                                   |
| S6  | Los registros guardan etapa y código, no título ni ruta                                                    | Revisión del código                                                              |
| P1  | **Rápida:** una canción de 4 minutos en 1 minuto o menos                                                   | Mediciones                                                                       |
| P2  | **Mejor:** la meta son 4 minutos y el límite, 16                                                           | Mediciones                                                                       |
| P3  | 3 GB de memoria como mucho, también con 1 hora de audio                                                    | Mediciones                                                                       |
| P4  | Prioridad baja y sin ocupar el turno de una descarga                                                       | `it_waits_for_the_other_add_ons`, `process::command`                             |
| P5  | Comprueba el espacio libre antes de empezar                                                                | `needed` en `separate/mod.rs`                                                    |
| P6  | El instalador crece 100 KB como mucho. No se cumple: crece 137 KB, 30 de ellos en imágenes                 | Instaladores de la 0.15.0 y de esta, compilados igual                            |
