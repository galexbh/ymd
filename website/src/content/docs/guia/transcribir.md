---
title: Transcribir
description: Subtítulos y texto de lo que ya descargaste.
---

**Transcribir** guarda lo que se dice en un archivo de tu **Catálogo**: subtítulos para verlo y un texto para leerlo, buscar en él o copiarlo. ymd usa los subtítulos que ya tiene el sitio.

## Cómo se hace

1. En el [**Catálogo**](/ymd/guia/catalogo/), pulsa **Transcribir** en la fila del archivo. No sale si el archivo se movió o se borró.
2. Deja **Idioma hablado** en **Detectar** y pulsa **Transcribir**.

La fila muestra cómo va, y la **X** lo cancela. Si pides varios, se hacen uno por uno, sin ocupar el turno de una descarga. Al terminar, ymd avisa y en la fila aparece el botón **Abrir texto**.

## Qué se guarda

Los archivos quedan junto al original, con su nombre y el idioma:

| Archivo | Se guarda con | Sirve para                                                         |
| ------- | ------------- | ------------------------------------------------------------------ |
| `.srt`  | Video         | Ver el video con subtítulos; muchos reproductores los cargan solos |
| `.txt`  | Video y audio | Leer, buscar o copiar                                              |

Por ejemplo, `Conferencia.mp4` deja `Conferencia.es.srt` y `Conferencia.es.txt`.

Si ya existe un archivo con ese nombre, ymd no lo toca: te pregunta si quieres **Reemplazar** o **Descartar**.

:::tip
Los subtítulos automáticos pueden fallar en nombres y cifras. Revisa el texto antes de citarlo.
:::

## Qué subtítulos se usan

Primero, los que hizo una persona en el idioma hablado. Si no los hay, los automáticos del audio original. Los que el sitio traduce por su cuenta no se usan, porque no dicen lo que se oye.

Elige el **Idioma hablado** cuando el video esté doblado a varios idiomas o cuando ymd no encuentre los subtítulos.

## Cuándo no se puede

Verás [**El sitio no tiene subtítulos que sirvan**](/ymd/solucion-de-problemas/#el-sitio-no-tiene-subtítulos-que-sirvan) en estos casos:

- El sitio no tiene subtítulos en el idioma hablado. Es lo normal fuera de YouTube y en la música.
- El archivo es un [tramo](/ymd/guia/descargar/#descargar-solo-un-tramo).
- El archivo no dura lo mismo que el video del sitio, con un margen de un segundo. Pasa si quitaste segmentos con SponsorBlock: los subtítulos quedarían desfasados.

## Privacidad

ymd pide los subtítulos al mismo sitio del que descargaste, con las cookies o la cuenta que tengas configuradas. No envía tu archivo ni el texto a ningún lugar.
