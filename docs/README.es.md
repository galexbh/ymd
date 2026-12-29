<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/ymd-isotype-dark.svg">
  <img src="assets/ymd-isotype-light.svg" alt="" width="96">
</picture>

<h1>ymd</h1>

<p><strong>Pega un enlace y guarda el video o la música en tu equipo.</strong><br>Sin terminal ni comandos, y con tu sesión cuando el video la pide.</p>

[![CI](https://github.com/Sakuori/ymd/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Sakuori/ymd/actions/workflows/ci.yml)
[![Versión](https://img.shields.io/github/v/release/Sakuori/ymd?display_name=tag&sort=semver&label=versi%C3%B3n)](https://github.com/Sakuori/ymd/releases/latest)
[![Licencia: MIT](https://img.shields.io/badge/licencia-MIT-blue.svg)](../LICENSE)
![Plataformas: Windows, macOS y Linux](https://img.shields.io/badge/plataformas-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey)
[![Documentación](https://img.shields.io/badge/docs-ymd.galexbh.dev-5b3fc4)](https://ymd.galexbh.dev/)

[**Descargar**](https://ymd.galexbh.dev/descargar/) ·
[Probar en el navegador](https://ymd.galexbh.dev/probar/) ·
[Documentación](https://ymd.galexbh.dev/) ·
[Contribuir](../.github/CONTRIBUTING.md) ·
[English](../README.md)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshot-receive-es-dark.webp">
  <img src="assets/screenshot-receive-es-light.webp" alt="Pantalla Recibir de ymd: la ficha de un video pegado, con una descarga en curso y otra terminada">
</picture>

ymd es una app de escritorio gratuita para Windows, macOS y Linux, hecha sobre [yt-dlp](https://github.com/yt-dlp/yt-dlp). Instala las herramientas que necesita, las mantiene al día y recuerda todo lo que descargas.

## Características

**Descargar**

- **Video y audio:** MP4, MKV o WebM hasta la calidad que elijas, o solo el audio en MP3, M4A, Opus o FLAC.
- **Listas:** completas o solo las entradas que elijas. Al pegar una otra vez, vienen elegidas solo las que faltan.
- **Tramos:** guarda solo la parte del video que necesitas.
- **Cola:** varias descargas a la vez, con progreso, velocidad y tiempo restante. Cada una se puede pausar, reanudar, cancelar o reintentar.
- **Preajustes:** guarda tu formato, calidad y carpeta, y vuelve a usarlos.

**Conservar**

- **Catálogo:** busca en todo lo que has descargado, abre el archivo o muéstralo en su carpeta.
- **Archivos terminados:** carátula, metadatos y subtítulos incrustados y, si quieres, sin los segmentos patrocinados, con SponsorBlock.

**Olvidarte del resto**

- **Herramientas gestionadas:** yt-dlp, FFmpeg y Node.js se instalan en la carpeta de tu usuario, verificados con SHA-256, y se actualizan solos.
- **Tu propia sesión:** extensión propia para Brave, Chrome y Edge, cookies de Firefox o cuentas en el llavero del sistema.
- **Errores con solución:** ymd explica qué falló y propone el siguiente paso.
- **Actualizaciones automáticas firmadas**, temas claro y oscuro, e interfaz en español e inglés.
- **Sin analítica ni telemetría.**

<table>
  <tr>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="assets/screenshot-catalog-es-dark.webp">
        <img src="assets/screenshot-catalog-es-light.webp" alt="El Catálogo, con el buscador y la lista de archivos descargados">
      </picture>
    </td>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="assets/screenshot-addons-es-dark.webp">
        <img src="assets/screenshot-addons-es-light.webp" alt="La sección Add-ons, con el Transcriptor, el Traductor, el Separador y Telegram">
      </picture>
    </td>
  </tr>
  <tr>
    <td align="center">Catálogo</td>
    <td align="center">Add-ons</td>
  </tr>
</table>

## Add-ons

Funciones opcionales. Se instalan y se quitan desde la sección **Add-ons**. Todas trabajan en tu equipo, sin conexión, menos Telegram: los enlaces y los archivos pasan por sus servidores.

| Add-on                                                        | Qué hace                                                                                                                | Código                                                        |
| ------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------- |
| [Transcriptor](https://ymd.galexbh.dev/add-ons/transcriptor/) | Convierte en texto y subtítulos lo que se dice en un video o un audio, en 25 idiomas europeos.                          | [`ymd-transcribe`](https://github.com/Sakuori/ymd-transcribe) |
| [Traductor](https://ymd.galexbh.dev/add-ons/traductor/)       | Traduce ese texto y esos subtítulos entre 37 idiomas.                                                                   | [`ymd-translate`](https://github.com/Sakuori/ymd-translate)   |
| [Separador](https://ymd.galexbh.dev/add-ons/separador/)       | Guarda el instrumental, solo la voz o un video de karaoke.                                                              | [`ymd-separate`](https://github.com/Sakuori/ymd-separate)     |
| [Telegram](https://ymd.galexbh.dev/add-ons/telegram/)         | Compartes un enlace desde el teléfono y recibes el archivo en el chat de tu propio bot. También envía los del Catálogo. | Parte de ymd                                                  |

## Instalación

La [página de descarga](https://ymd.galexbh.dev/descargar/) detecta tu sistema y ofrece su instalador más reciente. Todos los archivos están también en [Releases](https://github.com/Sakuori/ymd/releases).

| Plataforma          | Archivo                                 | Notas                                                      |
| ------------------- | --------------------------------------- | ---------------------------------------------------------- |
| Windows 10/11 (x64) | `ymd_<versión>_x64-setup.exe`           | Se instala para tu usuario, sin permisos de administrador. |
| macOS 11+           | `ymd_<versión>_universal.dmg`           | Apple Silicon e Intel. No todas las versiones lo incluyen. |
| Linux (x64)         | `ymd_<versión>_amd64.AppImage` o `.deb` |                                                            |

> [!NOTE]
> El instalador de Windows aún no tiene firma de código, por lo que SmartScreen puede mostrar un aviso la primera vez. Elige **Más información → Ejecutar de todas formas**.

Al abrir ymd por primera vez, la pantalla de inicio instala lo que falta. En macOS, FFmpeg viene de Homebrew y ymd te muestra el comando. Consulta la [guía de instalación](https://ymd.galexbh.dev/guia/instalacion/) de cada sistema, y en [Dependencias](https://ymd.galexbh.dev/dependencias/), qué se instala y dónde.

## Cookies y cuentas

Algunos videos piden que hayas iniciado sesión. ymd puede usar la de tu navegador: las cookies pasan de él a ymd por un canal local, no por la red, y se guardan cifradas. Las opciones, y qué comparte cada una, están en [Cookies y cuentas](https://ymd.galexbh.dev/cookies/por-que/).

## Desarrollo

Hacen falta Node 24+, Rust estable y, en Linux, los [prerrequisitos de Tauri 2](https://v2.tauri.app/start/prerequisites/).

```sh
corepack enable
pnpm install
pnpm tauri dev    # la app completa
pnpm dev:mock     # solo la interfaz, con un backend simulado
```

| Ruta              | Contenido                                                                              |
| ----------------- | -------------------------------------------------------------------------------------- |
| `src/`            | Interfaz (React 19, TypeScript)                                                        |
| `src-tauri/`      | La aplicación (Rust, Tauri 2): ventana, bandeja y comandos                             |
| `src-tauri/core/` | `ymd-core`, lo que hace ymd, sin ventana: cola, dependencias, autenticación, historial |
| `extension/`      | Extensión ymd Cookies (Manifest V3)                                                    |
| `e2e/`            | Tests end-to-end                                                                       |

Todo cambio entra con tests. Empieza por [CONTRIBUTING.md](../.github/CONTRIBUTING.md); la [documentación de desarrollo](https://ymd.galexbh.dev/desarrollo/contribuir/) cubre la arquitectura, los tests y las versiones. El sitio web está en [`ymd-web`](https://github.com/Sakuori/ymd-web), y las novedades, en el [changelog](../CHANGELOG.md).

## Qué resuelve este proyecto

- **Una herramienta de terminal convertida en una app para cualquiera.** Quien no usa la consola pega un enlace y descarga; la app instala, verifica y mantiene al día sus propias dependencias.
- **Usar la sesión del navegador de forma segura para descargar lo que pide una cuenta.** Es el mismo patrón que bajar tus propios datos de un portal donde tienes cuenta.
- **Publicar y actualizar una app de escritorio en tres sistemas operativos con CI.** Cada versión se compila y se publica desde GitHub Actions, y la app se actualiza sola con actualizaciones firmadas.

Los problemas concretos que hubo que resolver, con su causa y su arreglo, están en [Casos de borde](https://ymd.galexbh.dev/desarrollo/casos-de-borde/).

## Licencia

ymd se distribuye bajo la [licencia MIT](../LICENSE). El nombre **ymd** y su logotipo identifican al proyecto oficial y no están incluidos en ella: los proyectos derivados deben usar los suyos.

El instalador no incluye yt-dlp ni FFmpeg. ymd los descarga desde sus fuentes oficiales, y cada uno conserva su propia licencia: consulta la de [yt-dlp](https://github.com/yt-dlp/yt-dlp#license) y la de [FFmpeg](https://ffmpeg.org/legal.html).

ymd no está afiliado a YouTube ni a ningún otro sitio. Respeta los términos de cada sitio y descarga solo lo que tengas derecho a guardar.

## Agradecimientos

[yt-dlp](https://github.com/yt-dlp/yt-dlp), [FFmpeg](https://ffmpeg.org/), [Node.js](https://nodejs.org/), [Tauri](https://tauri.app/), [React](https://react.dev/) y [Lucide](https://lucide.dev/).
