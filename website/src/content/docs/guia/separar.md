---
title: Separar la voz
sidebar:
  label: Separar voz
description: El instrumental, la voz o un video de karaoke de lo que ya descargaste.
---

**Separar voz** divide el sonido de un archivo de tu **Catálogo** en voz y música. Guarda el instrumental, solo la voz o un video de karaoke, junto al original y sin tocarlo. Todo se hace en tu equipo, sin conexión.

## Antes de empezar: el Separador

El **Separador** es un add-on de ymd: un programa opcional con un modelo que distingue la voz. Instálalo en la sección **Add-ons**; se descargan unos 55 MiB. Sin él, **Separar voz** no aparece.

Al quitarlo se borran el programa y sus modelos, no los archivos que ya guardaste. Mientras haya separaciones en curso o en cola, no se puede actualizar ni quitar.

## Cómo se hace

1. En el [**Catálogo**](/ymd/guia/catalogo/), abre el menú **⋯** (**Más acciones**) de la fila y elige **Separar voz**. No sale si el archivo se movió o se borró.
2. Marca **Qué guardar**: uno o varios.
3. Elige **Cómo separar** y pulsa **Separar**.

La fila muestra el porcentaje y cuánto falta, y la **X** lo cancela sin dejar restos. Si pides varios, se hacen uno por uno, turnándose con las transcripciones y sin ocupar el turno de una descarga. Al terminar, el aviso ofrece **Abrir** y **Abrir carpeta**.

## Qué se guarda

| Opción               | Contiene                   | Archivo                      |
| -------------------- | -------------------------- | ---------------------------- |
| **Instrumental**     | La música, sin la voz      | `Canción (instrumental).mp3` |
| **Solo la voz**      | La voz, sin la música      | `Canción (voz).mp3`          |
| **Video de karaoke** | El mismo video, sin la voz | `Concierto (karaoke).mp4`    |

- **Formato:** el del original si es MP3, M4A, Opus o FLAC. En los demás casos, y si el original es un video, el audio sale en M4A.
- **Carátula y etiquetas:** se conservan. El título añade qué es, como «Canción (voz)».
- **Karaoke:** solo para videos. La imagen se copia tal cual, sin perder calidad, con sus subtítulos y capítulos.

El diálogo dice cuáles **Ya está guardado** y deja abrirlos. Si lo pides otra vez, ymd pregunta antes de empezar si quieres **Reemplazar** o **Descartar**.

## Rápida o Mejor

|                          | **Rápida**                            | **Mejor**                                   |
| ------------------------ | ------------------------------------- | ------------------------------------------- |
| Resultado                | Puede quedar algo de voz en la música | Separa más limpio                           |
| Una canción de 4 minutos | Alrededor de 1 minuto                 | Unos 4 minutos, según tu tarjeta gráfica    |
| Usa                      | El procesador                         | La tarjeta gráfica, aunque sea la integrada |
| Se descarga              | Con el Separador                      | La primera vez que la eliges: 240 MiB       |

Los tiempos son del equipo de pruebas, un portátil con un Ryzen 7 8845HS y su gráfica integrada. El tuyo puede tardar más o menos.

**Mejor** necesita una tarjeta gráfica compatible: con Vulkan en Windows y Linux, o un Mac con Apple Silicon. Si ymd no encuentra ninguna, la opción sale apagada y el diálogo explica por qué: sin ella tardaría cerca de media hora por canción.

:::tip
Con coros, mucho eco o una voz muy procesada queda más voz en el instrumental. Ahí es donde más se nota **Mejor**.
:::

## Requisitos

- **ffmpeg**, que ymd ya usa para casi todo. Está en [**Dependencias**](/ymd/dependencias/).
- Espacio libre mientras trabaja: unos 40 MB por minuto de audio, y lo que pesa el video si pides el karaoke. Se liberan al acabar. ymd lo comprueba antes de empezar.
- Memoria: hasta 1 GB con **Rápida** y 1,5 GB con **Mejor**.
- El Separador no está disponible en los equipos con Windows o Linux y procesador ARM.

## De dónde sale

Los modelos son de [KUIELab](https://github.com/kuielab/mdx-net-submission) (**Rápida**) y de [Kimberley Jensen](https://huggingface.co/KimberleyJSN/melbandroformer) (**Mejor**), con licencia MIT. El programa es [ymd-separate](https://github.com/galexbh/ymd-separate), de código abierto. ymd lleva dentro el tamaño y la suma SHA-256 de cada archivo, así que solo acepta esos; sus versiones nuevas llegan con las de ymd.

:::caution
Es para uso personal. Los derechos de la canción, también los del instrumental y de la voz por separado, siguen siendo de sus autores.
:::
