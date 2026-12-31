# Traducir un texto del Catálogo

Pasa a otro idioma los subtítulos y el texto de un archivo. Parte de lo que hace [Transcribir](transcribir.md) y añade una etapa. La traducción sale de dos sitios:

1. **Subtítulos del sitio** hechos por una persona en ese idioma.
2. **Traductor**, un programa opcional que traduce en el equipo. Vive en su propio repo, [`ymd-translate`](https://github.com/Sakuori/ymd-translate), y su `PROTOCOL.md` describe cómo se habla con él.

## Comportamiento

| #   | Requisito                                                                                                                                                                                     | Prueba                                                                                                                           |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| F1  | El diálogo **Transcribir** tiene **Traducir a**, en **No traducir** de inicio                                                                                                                 | `translate.test.tsx`                                                                                                             |
| F2  | Quedan los dos idiomas. Video: `.srt` y `.txt` de cada uno. Audio: solo los `.txt`. La excepción: el sitio solo tiene los de una persona en ese idioma y no hay Transcriptor para el original | `a_video_gets_its_captions_in_both_languages`, `a_song_gets_the_text_in_both_languages`, `a_translation_of_the_site_comes_first` |
| F3  | Con subtítulos de una persona en ese idioma no arranca el Traductor. Nunca se usa la traducción automática del sitio                                                                          | `a_translation_of_the_site_comes_first`, `captions/tests.rs`                                                                     |
| F4  | Un archivo que ya tiene su texto **solo se traduce**, con sus correcciones: no se pregunta al sitio ni se escucha el audio. Siempre desde el original, nunca desde otra traducción            | `a_file_with_its_text_is_only_translated`, `the_original_is_not_mistaken_for_a_translation`                                      |
| F5  | El idioma del texto lo dice la persona, el sitio o el Traductor. Si ya es el pedido, se guarda y se dice                                                                                      | `the_person_can_say_the_language`, `a_text_that_is_in_that_language_is_saved_and_told`                                           |
| F6  | La fila muestra **Traduciendo**, con porcentaje y **Cancelar**. Cierra en 4 s como mucho y no deja archivos                                                                                   | `canceling_closes_the_translator_and_leaves_nothing`                                                                             |
| F7  | Al terminar, **Abrir texto** abre la traducción                                                                                                                                               | `a_video_gets_its_captions_in_both_languages`                                                                                    |
| F8  | Si hay archivos con esos nombres, una sola pregunta al final                                                                                                                                  | `files_in_the_way_are_one_question`                                                                                              |
| F9  | Si falta el Traductor o un idioma, muestra cuánto se descarga y **Instalar y seguir**. No descarga nada sin ese clic                                                                          | `translate.test.tsx`, `without_the_translator_the_original_is_saved_and_the_rest_waits`                                          |
| F10 | **Traductor** en **Add-ons**, con los idiomas descargados. Quitarlo los borra                                                                                                                 | `addons.test.tsx`, `languages_are_added_one_by_one_and_leave_with_the_translator`                                                |
| F11 | Si la traducción falla, el original se guarda igual y **Reintentar** solo traduce                                                                                                             | `a_translator_that_misbehaves_leaves_the_original`, `a_language_nobody_translates_is_told_and_nothing_else`                      |

**Fuera de alcance:** doblar la voz, dos idiomas a la vez en pantalla, traducir títulos, letras de canciones.

## Etapas

`queued → captions → audio → transcribing → translating → saving → done`. Un archivo que ya tiene su texto va de `queued` a `translating`. Si se pidió también el video con los subtítulos puestos, se hace después de `saving` y lleva la traducción: [transcribir.md](transcribir.md).

- **Qué texto se traduce** si ya lo tiene: el original, que es el que recuerda el Catálogo. Una traducción no cambia lo que recuerda, así que da igual cuántas haya, de cuándo sean o si se borran. Su idioma está en el nombre del archivo. Si la persona dice otro idioma, el texto no sirve y se hace de nuevo.
- **Qué texto se abre:** el último que hizo ymd, original o traducción.
- **Frases:** los subtítulos se juntan hasta completar cada una, se traduce entera y se reparte en su mismo tramo, según su longitud.
- **Sin puntuación:** si los subtítulos son automáticos y no dicen dónde acaba una frase, y el Transcriptor está instalado y conoce el idioma, se escucha el audio. Si eso falla, se usan los subtítulos.
- **Sitios que mezclan:** yt-dlp no distingue en TikTok los subtítulos de personas de los traducidos por una máquina, así que ahí no se usan como traducción.
- **El Catálogo** no cambia de formato: la columna `transcript` guarda la ruta del original.

## Contrato IPC

```
TranscribeRequest.translateTo  string | null
TranscriptStage                + "translating" (progress de 0 a 1)
TranscriptJob.translateTo      string | null
TranscriptJob.missing          { pairs: string[], size: number } | null
DepId                          + "translator"
DepStatus.languages            string[], los modelos que tiene: "en-es"
translator_install(runId)      → DepsReport
```

- `missing.pairs` está vacío mientras no se sepa el idioma del texto, porque solo el Traductor puede decirlo. Al instalarlo y seguir, la interfaz descarga lo que falte sin preguntar otra vez: el aviso ya decía cuánto pesa cada idioma.
- `translator_install` toma los modelos de esa transcripción, no de la interfaz. Su avance llega con `id: "translator"` y se cancela con `deps_cancel`.

## Traductor

- **Instalación:** `DepId` `translator`. El programa pesa menos de 1 MiB; cada modelo, de 14 a 48 MiB, y traduce en un solo sentido entre el inglés y otro idioma. Son 72, en `deps/translator_models.rs`, con su tamaño y su SHA-256. Están en la versión `models-1` de `ymd-translate`, sin modificar.
- **Rutas:** directa si uno de los dos idiomas es el inglés; si no, pasa por él y hacen falta dos modelos.
- **Dónde quedan:** en `ymd-translate-models-1/<par>/`, dentro de la carpeta de herramientas. Cada carpeta llega entera, por cambio de nombre, así que añadir un idioma no molesta a una traducción en curso.
- **Ejecución:** prioridad baja, con los mismos límites y cierre que el Transcriptor (`addon/program.rs`). Hay éxito solo con todas las frases, `done` y código 0.

### Por qué estos modelos

|          | Modelos de Firefox                  | Hy-MT3 1.8B        | VoxNexus 0.6B                  | Traducción de YouTube             |
| -------- | ----------------------------------- | ------------------ | ------------------------------ | --------------------------------- |
| Descarga | 14 a 48 MiB por idioma              | 1 348 MB           | 363 MB                         | Nada                              |
| Motor    | Rust                                | C++                | C++                            | —                                 |
| Licencia | MPL 2.0                             | Apache 2.0         | Propia, con acceso restringido | —                                 |
| Problema | Traduce frase a frase, sin contexto | Pesado y más lento | Licencia                       | Falla con «demasiadas peticiones» |

### Mediciones

En un Ryzen 7 8845HS, sin gráfica, con 1 hora hablada (9 000 palabras):

| Ruta                       | Tiempo | Memoria |
| -------------------------- | ------ | ------- |
| Inglés → español           | 10,2 s | 106 MB  |
| Francés → inglés → español | 17,2 s | 158 MB  |

## Errores

| Código               | Cuándo                                                                                        | Botones                                     |
| -------------------- | --------------------------------------------------------------------------------------------- | ------------------------------------------- |
| `translator_missing` | Falta el programa o un modelo. El original está guardado                                      | **Instalar y seguir**, **Elegir el idioma** |
| `same_language`      | El texto ya está en ese idioma. Está guardado                                                 | **Elegir el idioma**                        |
| `translate_failed`   | No reconoció el idioma, no hay modelo para él, o el programa falló. El original está guardado | **Reintentar**, **Elegir el idioma**        |

## Seguridad y rendimiento

| #   | Requisito                                                                                                                                                    | Prueba                                                                                            |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------- |
| S1  | El programa y los modelos solo se instalan si coinciden con la suma que lleva ymd                                                                            | `a_language_that_is_not_the_pinned_one_is_refused`, `a_translator_ymd_did_not_install_is_not_run` |
| S2  | El Traductor no usa la red                                                                                                                                   | CI de `ymd-translate`: traduce con la red cortada y revisa sus dependencias                       |
| S3  | El texto va en un archivo temporal, nunca en los argumentos, y se borra al acabar                                                                            | `a_video_gets_its_captions_in_both_languages`                                                     |
| S4  | Lo que devuelve el Traductor se trata como ajeno. Una frase vacía o que se repite sin fin deja la original. Un texto hecho para ser lento no detiene la cola | `a_translator_that_misbehaves_leaves_the_original`, `hostile_text_is_read_once`                   |
| S5  | Sin `unsafe`, `unwrap` ni `expect` propios. `fxtranslate` usa `unsafe` en el cálculo, y por eso va en un proceso aparte                                      | Clippy                                                                                            |
| S6  | Los registros guardan etapa y código, no texto, título ni ruta                                                                                               | Revisión del código                                                                               |
| P1  | 1 hora hablada en 60 s o menos; pasando por el inglés, en 120 s                                                                                              | Mediciones                                                                                        |
| P2  | 300 MB de memoria como mucho                                                                                                                                 | Mediciones                                                                                        |
| P3  | Prioridad baja y sin ocupar el turno de una descarga                                                                                                         | `process::command`, `program::run`                                                                |
