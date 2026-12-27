---
title: Transcribir y traducir
sidebar:
  label: Transcribir
description: Subtítulos y texto de lo que ya descargaste, también en otro idioma.
---

**Transcribir** guarda lo que se dice en un archivo de tu **Catálogo**: subtítulos para verlo y un texto para leerlo, buscar en él o copiarlo. ymd usa los subtítulos que ya tiene el sitio y, si no los hay, convierte la voz en texto en tu equipo. También puede [traducirlos](#en-otro-idioma-con-el-traductor).

## Cómo se hace

1. En el [**Catálogo**](/ymd/guia/catalogo/), abre el menú **⋯** (**Más acciones**) de la fila y elige **Transcribir**. No sale si el archivo se movió o se borró.
2. Deja **Idioma hablado** en **Detectar** y pulsa **Transcribir**.

La fila muestra cómo va, con el porcentaje cuando el texto se hace en tu equipo, y la **X** lo cancela. Si pides varios, se hacen uno por uno, sin ocupar el turno de una descarga. Al terminar, ymd avisa y el menú de la fila gana **Abrir texto**.

## Qué se guarda

Los archivos quedan junto al original, con su nombre y el idioma:

| Archivo | Se guarda con | Sirve para                                                         |
| ------- | ------------- | ------------------------------------------------------------------ |
| `.srt`  | Video         | Ver el video con subtítulos; muchos reproductores los cargan solos |
| `.txt`  | Video y audio | Leer, buscar o copiar                                              |

Por ejemplo, `Conferencia.mp4` deja `Conferencia.es.srt` y `Conferencia.es.txt`. Si no se sabe el idioma, el nombre no lo lleva. Una traducción se guarda aparte, con el suyo: `Conferencia.en.srt` y `Conferencia.en.txt`.

Si ya existe un archivo con ese nombre, ymd no lo toca: te pregunta si quieres **Reemplazar** o **Descartar**.

:::tip
El texto automático, del sitio o de tu equipo, puede fallar en nombres y cifras. Revísalo antes de citarlo.
:::

## Qué subtítulos se usan

Primero, los que hizo una persona en el idioma hablado. Si no los hay, los automáticos del audio original. Los que el sitio traduce por su cuenta no se usan, porque no dicen lo que se oye.

Elige el **Idioma hablado** cuando el video esté doblado a varios idiomas o cuando el texto salga en otro.

Los subtítulos del sitio no sirven en estos casos:

- No los hay en el idioma hablado. Es lo normal fuera de YouTube y en la música.
- El archivo es un [tramo](/ymd/guia/descargar/#descargar-solo-un-tramo).
- El archivo no dura lo mismo que el video del sitio, con un margen de un segundo. Pasa si quitaste segmentos con SponsorBlock: los subtítulos quedarían desfasados.

Entonces, el texto se hace en tu equipo. También puedes pedirlo así desde el principio: desmarca **Usar los subtítulos del sitio si los hay**.

## En tu equipo, con el Transcriptor

El **Transcriptor** es un add-on de ymd: un programa opcional, con un modelo que reconoce la voz. La primera vez que haga falta, ymd te dice cuánto ocupa (unos 710 MiB) y espera a que pulses **Instalar y seguir**. Lo instala y sigue con tu archivo. También está en la sección **Add-ons**: abre su tarjeta para ver qué hace y cuánto ocupa, instalarlo o quitarlo. Mientras haya transcripciones en curso o en cola, no se puede actualizar ni quitar.

- **Idiomas:** entiende 25 idiomas europeos: alemán, búlgaro, checo, croata, danés, eslovaco, esloveno, español, estonio, finés, francés, griego, húngaro, inglés, italiano, letón, lituano, maltés, neerlandés, polaco, portugués, rumano, ruso, sueco y ucraniano. En **Detectar**, un audio en otro idioma da un texto sin sentido. En la lista, los demás idiomas dicen **(solo con subtítulos)**.
- **Tiempo:** depende de tu equipo. Una hora de audio tarda unos minutos, menos si hay una tarjeta gráfica que pueda usar.
- **Recursos:** usa cerca de 1 GB de memoria mientras trabaja y cede el procesador a los demás programas.
- **Nombre del archivo:** el Transcriptor no dice qué idioma oyó. Con **Detectar**, los archivos se llaman `Conferencia.srt` y `Conferencia.txt`; si eliges el idioma, o si lo traduces, llevan `.es`.

Está pensado para voz: con música o canciones acierta poco.

El modelo es [Parakeet Ultra](https://huggingface.co/handy-computer/parakeet-ultra-gguf), de NVIDIA, con licencia [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/deed.es), en el formato que publica handy-computer. El programa es [ymd-transcribe](https://github.com/galexbh/ymd-transcribe), de código abierto. ymd lleva dentro el tamaño y la suma SHA-256 de los dos, así que solo acepta esos archivos; sus versiones nuevas llegan con las de ymd.

El Transcriptor no está disponible en los equipos con Windows o Linux y procesador ARM. Ahí solo se usan los subtítulos del sitio.

## En otro idioma, con el Traductor

Al pulsar **Transcribir**, elige un idioma en **Traducir a**. ymd guarda los dos, el original y la traducción, cada uno en su archivo. En el reproductor eliges cuál ver, y **Abrir texto** abre la traducción.

Si el archivo **ya tiene su texto**, el botón dice **Traducir**: ymd traduce ese texto, con las correcciones que le hayas hecho, sin volver a pedir los subtítulos ni a escuchar el audio.

**De dónde sale la traducción:**

1. De los subtítulos del sitio, si una persona los hizo en ese idioma.
2. Si no, del **Traductor**, en tu equipo. La traducción automática del sitio no se usa.

Si el sitio solo tiene los subtítulos en el idioma que pides, el original lo escribe el Transcriptor. Sin él, se guarda solo la traducción.

El **Traductor** es otro add-on. La primera vez, ymd te dice cuánto se descarga y espera a que pulses **Instalar y seguir**. El programa pesa menos de 1 MiB, y cada idioma, de 14 a 48 MiB. Entre dos idiomas que no son el inglés hacen falta dos, porque la traducción pasa por él. En **Add-ons** ves los que tienes; al quitar el Traductor se borran todos.

- **Idiomas:** 37, los de la lista menos el maltés.
- **Idioma del texto:** lo dices tú, lo dice el sitio o lo reconoce el Traductor. Si se equivoca, usa **Elegir el idioma**. Si el texto ya está en el idioma que pediste, ymd lo guarda y te lo dice.
- **Tiempo:** depende de tu equipo. En el de pruebas, una hora hablada tardó 10 segundos, y 17 pasando por el inglés. Escuchar el audio, si hace falta, tarda más que traducirlo.
- **Subtítulos automáticos sin puntuación:** para traducir bien hay que saber dónde acaba cada frase. Si los del sitio no lo dicen y tienes el Transcriptor, ymd escucha el audio en lugar de usarlos.
- **Si falla,** el original se guarda igual, y **Reintentar** solo traduce.

:::tip
Traduce frase a frase. Va bien con charlas y tutoriales; falla más con jerga, chistes, nombres propios y canciones.
:::

Los modelos son los que [Mozilla](https://github.com/mozilla/translations) hizo para Firefox, con licencia [MPL 2.0](https://www.mozilla.org/MPL/2.0/). El programa es [ymd-translate](https://github.com/galexbh/ymd-translate), de código abierto. Como con el Transcriptor, ymd solo acepta los archivos cuyo tamaño y suma SHA-256 lleva dentro, y no está disponible en Windows ni Linux con procesador ARM.

## Privacidad

ymd pide los subtítulos al mismo sitio del que descargaste, con las cookies o la cuenta que tengas configuradas. El Transcriptor y el Traductor trabajan sin conexión: ni tu archivo ni el texto salen de tu equipo.
