---
title: Dependencias
description: Las herramientas que ymd instala, dónde se guardan y cómo se verifican.
---

ymd instala las herramientas que necesita en tu carpeta de usuario, comprueba su suma SHA-256 cuando el autor la publica y las mantiene actualizadas. No instala nada a nivel de sistema. La pantalla **Dependencias** muestra cada herramienta con su nivel, estado (**Instalado**, **Del sistema**, **Falta**), versión y verificación.

## Herramientas

| Herramienta                                               | Nivel       | Uso                                                                                                | Origen                                                                                                                                                                                                                                                       |
| --------------------------------------------------------- | ----------- | -------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| [yt-dlp](https://github.com/yt-dlp/yt-dlp)                | requerida   | El motor de descargas.                                                                             | Ejecutable oficial del canal elegido (estable, nightly o master), verificado con `SHA2-256SUMS`.                                                                                                                                                             |
| [FFmpeg](https://ffmpeg.org/) (ffmpeg y ffprobe)          | requerida   | Une video y audio y convierte formatos.                                                            | [yt-dlp/FFmpeg-Builds](https://github.com/yt-dlp/FFmpeg-Builds) en Windows y Linux, verificado con `checksums.sha256`. En macOS: `brew install ffmpeg`.                                                                                                      |
| [Node.js](https://nodejs.org/)                            | recomendada | Entorno JavaScript (Node.js) que YouTube exige para obtener los formatos.                          | La última versión LTS (22 o posterior) de [nodejs.org](https://nodejs.org/dist/), verificada con `SHASUMS256.txt`. Solo se guarda el ejecutable `node`.                                                                                                      |
| [aria2c](https://aria2.github.io/)                        | opcional    | Descargas por varias conexiones a la vez.                                                          | Windows: [aria2/aria2](https://github.com/aria2/aria2) (sin suma publicada). macOS: `brew install aria2`. Linux: `sudo apt install aria2`.                                                                                                                   |
| [AtomicParsley](https://github.com/wez/atomicparsley)     | opcional    | Incrusta portadas en archivos MP4 y M4A.                                                           | [wez/atomicparsley](https://github.com/wez/atomicparsley) (sin suma publicada) en Windows, macOS Apple Silicon y Linux x64; si no, con Homebrew o apt.                                                                                                       |
| [Transcriptor](https://github.com/galexbh/ymd-transcribe) | opcional    | [Convierte la voz en texto](/ymd/guia/transcribir/#en-tu-equipo-con-el-transcriptor) en tu equipo. | El programa, de GitHub, y el modelo [Parakeet Ultra](https://huggingface.co/handy-computer/parakeet-ultra-gguf) de NVIDIA ([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/deed.es)), de Hugging Face. Unos 710 MiB. Windows x64, macOS y Linux x64. |

Cuando no hay una compilación descargable para tu sistema, la pantalla muestra el comando del gestor de paquetes en su lugar.

Acciones: **Instalar todo lo recomendado**, **Buscar actualizaciones**, y por herramienta **Instalar**, **Actualizar** o **Quitar**. **Cancelar** detiene una instalación en curso. Si una instalación falla, la copia anterior, si existía, sigue intacta.

## Carpeta de herramientas

| Sistema | Ubicación predeterminada                                        |
| ------- | --------------------------------------------------------------- |
| Windows | `%LOCALAPPDATA%\ymd\bin`                                        |
| macOS   | `~/Library/Application Support/com.ymd.app/bin`                 |
| Linux   | `$XDG_DATA_HOME/com.ymd.app/bin` (normalmente `~/.local/share`) |

Las herramientas se guardan aquí, fuera de la instalación de ymd; borrarlas no afecta tus descargas. La ubicación se cambia en **Ajustes → Avanzado → Carpeta de herramientas** (**Volver a la predeterminada** la restablece). Tiene que ser una carpeta de tu equipo: como ymd ejecuta los programas que hay en ella, una ubicación de red (`\\equipo\carpeta`) no se acepta y se usa la predeterminada; una unidad asignada (`Z:\`) sí sirve. **Abrir carpeta de datos** abre la carpeta donde ymd guarda su historial, su copia de cookies y sus [registros](/ymd/solucion-de-problemas/#registros-de-ymd).

## Verificación

Cada descarga se comprueba con la suma SHA-256 que publica el autor antes de reemplazar la copia instalada. La columna **Verificación** indica **verificado SHA-256** o **sin verificación** (aria2c y AtomicParsley no publican sumas). El reemplazo es atómico: una actualización a medias no deja una herramienta rota.

El Transcriptor es una excepción: ymd lleva dentro el tamaño y la suma SHA-256 de su programa y de su modelo, así que solo acepta esos archivos. Sus versiones nuevas llegan con las de ymd. Mientras haya transcripciones en curso o en cola, no se puede actualizar ni quitar.

## Copias del sistema

Si una herramienta ya está instalada en el sistema (en el `PATH`), aparece como **Del sistema** y se usa. Si el yt-dlp o el Node.js del sistema está desactualizado (en Node.js, anterior a la última LTS), ymd puede **Instalar copia actualizada**: la suya tendrá prioridad y el archivo del sistema no se toca.

## Entorno JavaScript

YouTube exige ejecutar JavaScript para entregar los formatos. yt-dlp usa el primero que encuentre, en este orden:

1. Node.js instalado por ymd.
2. Node, Deno, Bun o QuickJS del sistema.

ymd solo pasa a yt-dlp los entornos en una versión que yt-dlp admite (en Node.js, la 22 o posterior). La sección **Entorno JavaScript** de Dependencias muestra cuál usará yt-dlp y qué otros encontró. Si no hay ninguno, instala Node.js con un clic (**Instalar Node.js**).

ymd gestiona Node.js LTS. Un Deno instalado en el sistema se sigue detectando y usando.
