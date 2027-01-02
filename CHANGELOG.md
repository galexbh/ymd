# Changelog

Todas las versiones notables de ymd. Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/); las versiones siguen [SemVer](https://semver.org/lang/es/).

## [Unreleased]

## [0.27.1] - 2027-01-02

### Cambios

- **Dependencias**: **aria2c** y **AtomicParsley** también se verifican con SHA-256 antes de instalarse. Sus autores no publican la suma: ymd conoce la de las versiones de hoy, y usa la que da GitHub para las que salgan después. Las copias que ya tenías aparecen como verificadas si son las oficiales, sin descargarlas otra vez.
- **Dependencias**: una herramienta que ya estaba en tu sistema, como Node.js, ya no dice «sin verificación»: ymd no la descargó.

## [0.27.0] - 2027-01-02

### Novedades

- **Karaoke**: **Reducir ruido** quita de tu micrófono el ventilador y otros ruidos que no paran, también para quienes te oyen en una sala en línea. Viene activado. Si prefieres tu voz tal como entra, desactívalo en **Antes de cantar** o en la sala: ymd lo recuerda para cada micrófono.

### Cambios

- **Karaoke** necesita su versión 0.5.0: al abrirlo, pulsa **Actualizar**. Tus canciones se quedan como están.

## [0.26.0] - 2027-01-01

### Novedades

- **Karaoke**: canta en otros dos escenarios de papel, **Patio nocturno** y **Terraza de piedra**. Elige uno en **Escenario**, en **Antes de cantar**: cada uno florece cuando lo miras. **Sin escenario** es ahora una opción más de esa ventana. Solo cambia lo que se ve, no los puntos.
- **Karaoke**: descarga más escenarios de la galería con **Ver más**, igual que los personajes. Una persona revisa cada dibujo antes de que entre, y ymd solo se conecta cuando abres la galería o descargas uno.
- **Karaoke**: dibuja tu propio escenario con **Crear el mío**. ymd guarda una carpeta con la hoja y su guía, te dice qué pieza falla al probarla y te ayuda a enviarla a la galería.
- **Ajustes → Avanzado**: con **Quitar ymd** se borran también sus herramientas, add-ons, cuentas y ajustes, y tus descargas se quedan. Antes te dice qué se borra y cuánto ocupa. En Windows también puedes hacerlo desde el desinstalador, si marcas su casilla.

### Cambios

- **Karaoke** necesita su versión 0.4.0: al abrirlo, pulsa **Actualizar**. Tus canciones se quedan como están.
- **Karaoke**: los dibujos de los escenarios y de los personajes vienen ahora con el add-on, y no con ymd. Quien no canta ya no los descarga.
- **Transcriptor** 0.2.0 tarda menos de la mitad con el procesador, y un 20 % menos con la tarjeta gráfica. Transcribe igual de bien. **Actualizar** sale en **Add-ons**.
- Instaladores más pequeños: 0,8 MB menos en Windows, 1,7 MB en Mac y 1 MB en el paquete `.deb`.

### Correcciones

- **Windows**: al cancelar o pausar una descarga se cierra todo lo que estaba en marcha. Antes, si yt-dlp abría otro programa en ese instante, podía seguir trabajando sin que lo vieras.
- **Karaoke**: en una sala en línea, la barra espaciadora detiene tu canción también justo después de mover un volumen. Antes no hacía nada hasta que pulsabas otra parte de la ventana.

## [0.25.0] - 2027-01-01

### Cambios

- **Linux**: ymd necesita ahora Ubuntu 24.04, Debian 13 u otra distribución con glibc 2.39 o más nueva. A cambio, el AppImage trae un WebKit más reciente. Si tu sistema es más antiguo, quédate en la 0.24.0: esta no se abriría.

## [0.24.0] - 2026-12-31

### Novedades

- **Catálogo**: agrega audios y videos que ya tienes, con **Agregar archivos** o soltándolos en la ventana, y úsalos como los que descargas: transcribir, traducir, separar la voz, cantar y enviar a Telegram. ymd solo anota dónde están: no los mueve, copia ni borra. Los resultados quedan junto al original.
- **Catálogo**: agrupa tus archivos en álbumes, como «Familia» o «Para cantar». Crea uno con **Nuevo álbum** y llénalo desde el menú **⋯** de una fila o, con varios a la vez, desde **Seleccionar**. Ningún archivo se mueve de su carpeta, y borrar un álbum no borra lo que tiene.
- **Recibir**: elige en **Álbum** dónde poner lo que descargas. Una lista de reproducción puede crear uno con su nombre.
- **Karaoke**: elige un **Álbum** para ver solo sus canciones. Al terminar una, ymd ofrece la siguiente, y tú decides cuándo empieza.
- **Karaoke**: si una canción te queda muy alta o muy baja, cambia su **Tono** en **Antes de cantar** o en la barra mientras cantas: hasta 6 semitonos hacia arriba o hacia abajo, a la misma velocidad. Los puntos siguen el tono que suena, y ymd recuerda el de cada canción. En las salas en línea suena en el original.

### Cambios

- **Karaoke** necesita su versión 0.3.0: al abrirlo, pulsa **Actualizar**. Tus canciones se quedan como están.
- **Transcriptor y Separador**: si la carpeta del archivo no acepta archivos nuevos, ymd lo dice al empezar. Antes lo sabías al guardar, tras minutos de trabajo.
- **Karaoke**: si una canción dura más de 20 minutos, **Cantar** lo dice al abrirse, antes de que busques la letra o descargues algo.

### Correcciones

- Un nombre largo elegido en una lista, como el de un preajuste, se corta con puntos suspensivos y ya no se sale de su campo.
- **Transcriptor y Separador**: un resultado ya no puede reemplazar un archivo que está en tu catálogo. Si tiene el mismo nombre, ymd dice cuál es y no hace el trabajo. Los demás se siguen reemplazando solo con tu permiso.

### Seguridad

- En Linux, `zbus` pasa a la 5.19.3, que corrige un bloqueo que podía dejar sin respuesta a los programas que hablan con ymd (RUSTSEC-2026-0752).

## [0.23.0] - 2026-12-31

### Novedades

- **Transcriptor**: guarda también el video con los subtítulos puestos en la imagen, para verlos en cualquier tele o teléfono. Es una casilla al transcribir un video. Si ya tiene su texto, se usa ese, con tus correcciones, y si pides una traducción, el video la lleva. Queda junto al original, del mismo tamaño.
- **Karaoke**: canta en pantalla completa, para verlo en una tele, con el botón al final de la barra o la tecla **F**. La letra crece, y la barra y el cursor se esconden a los 3 segundos. **Esc** sale primero de la pantalla completa. También en las salas en línea.
- **Telegram**: el botón **Video** ofrece también los preajustes de video que creaste en **Ajustes → Preajustes**, después de las calidades del sitio. Antes solo salían los de audio, en **Música**. Si uno no cabe por Telegram ni en su formato más ligero, no aparece.

### Seguridad

- **Add-ons**: un archivo que por dentro es una lista de otros ya no hace que FFmpeg los abra. Pasaba al transcribir, separar la voz, preparar una canción o enviar a Telegram, y solo con archivos de la misma carpeta o de una de dentro.

## [0.22.1] - 2026-12-31

### Cambios

- **Karaoke**: si cierras la ventana con tu sala en línea abierta, ymd pregunta si también la cierras. Antes solo se escondía en la bandeja, y la sala seguía abierta, gastando el tiempo gratis de tu cuenta de Cloudflare.

## [0.22.0] - 2026-12-30

### Novedades

- **Karaoke**: ahora es un juego. Conecta un micrófono y canta por puntos, hasta 10 000 por canción. Las notas vienen como barras, tu voz es un trazo encima y cada línea dice cómo te fue: **Perfecto**, **Bien**, **Casi** o **Se fue**. La octava no cuenta, así que cualquier voz puede con cualquier canción.
- **Karaoke**: pueden cantar de una a cuatro personas por turnos, con un solo micrófono, y al final salen los **Resultados**. La mejor marca se guarda por canción y dificultad.
- **Karaoke**: antes de cantar eliges quiénes cantan, la dificultad (**Fácil**, **Normal** o **Difícil**) y el micrófono, con su nivel en vivo. **Probar retraso** mide cuánto tarda en llegar tu voz. Sin micrófono se canta como hasta ahora.
- **Karaoke**: con micrófono, un personaje de papel canta contigo en un escenario. Abre la boca con tu voz, se mueve con la música y celebra tus aciertos. Con 4 líneas seguidas en **Bien** o **Perfecto** se encienden las luces, y con 8 el escenario florece. Marca **Sin escenario** para dejar solo la letra, las notas y los puntos.
- **Karaoke**: elige quién actúa por cada persona en **Personajes**, junto a su nombre. Vienen Kiri y Amate, y **Ver más** abre una galería con los que dibujan otras personas. Cada uno se revisa a mano antes de entrar, y ymd solo consulta la galería cuando la abres.
- **Karaoke**: **Crear el mío** te da una plantilla para pintar tu personaje en cualquier editor de imágenes. Lo ves cantar al momento y, si algo está mal, te dice qué pieza es y cómo arreglarla. Si quieres compartirlo, **Enviar a la galería** abre el formulario con los datos puestos; hace falta una cuenta de GitHub.
- **Karaoke**: si la canción ya venía sin la voz original, como una versión de karaoke, ymd lo nota al prepararla. Se canta con la música y la letra, sin puntos, y **Antes de cantar** lo dice. Usa **Buscar la letra**: sin una voz que oír, ymd no puede poner a tiempo la que pegues ni hacer un borrador.
- **Karaoke**: **Cantar en línea** los junta aunque cada quien esté en su casa. **Crear sala** la monta en tu cuenta gratis de Cloudflare y te dice qué permiso le das a ymd antes de abrir el navegador; se hace una sola vez. Tus amigos usan **Entrar a una sala** con la invitación que les mandes, no necesitan cuenta, y nadie entra sin que tú lo dejes: si alguien toca mientras haces otra cosa, ymd te avisa. **Mi servidor de salas** lo actualiza o lo quita.
- **Karaoke**: en una sala en línea cantan hasta ocho personas por turnos, cada una desde su equipo. Quien la crea elige la canción, el orden y la dificultad, y puede cambiar la invitación sin sacar a nadie. Cuando te toca, los demás te oyen y ven tus puntos; con **Que no me oigan** solo mandas tus notas y tus puntos. Si alguien pierde la conexión, su lugar se guarda 2 minutos, y quien cantaba sigue donde iba, con sus puntos.
- **Karaoke**: ymd no graba tu voz, y solo sale de tu equipo cuando cantas en una sala en línea, para que te oigan los demás. El micrófono solo está abierto antes de cantar y mientras suena la canción, y se cierra al pausar, al salir y al esconder la ventana.
- **Karaoke**: esta versión de ymd usa un programa de Karaoke nuevo. Si ya lo tenías, al abrir **Karaoke** sale **Actualizar**. Pesa poco y tus canciones se quedan como están.

### Correcciones

- Cada pantalla se abre desde arriba. Antes heredaba la altura a la que habías dejado la anterior.
- **Karaoke**: una canción con un título muy largo ya no saca los controles de la pantalla.
- **Errores**: el detalle técnico que copias para reportar algo ya no lleva tu carpeta personal, que suele tener tu nombre. En su lugar sale `~`.
- **Add-ons**: cuando un add-on tiene una versión nueva, su tarjeta lo dice. Antes solo salía un punto rojo en el panel lateral y no se sabía de cuál era. El punto ya no es rojo, y al pasar el mouse dice qué significa.
- **Add-ons**: el estado de cada tarjeta queda a la misma altura que el de las demás de su fila.
- **Catálogo**, **Dependencias** y **Add-ons**: la descripción bajo el título es una sola oración corta.
- **Ajustes → Avanzado → ymd**: si la versión nueva no tiene instalador para tu sistema, como pasa a veces en Mac, **Buscar actualización** lo dice. Antes salía un error.
- **Linux**: otro programa de la misma PC ya no puede cortarle a ymd las notificaciones y el llavero del sistema, ni hacer que gaste memoria de más (RUSTSEC-2026-0740 y RUSTSEC-2026-0741).

## [0.21.0] - 2026-12-29

### Novedades

- **Karaoke**: **Buscar la letra** la encuentra aunque el sitio de la canción no la tenga. Pregunta a [LRCLIB](https://lrclib.net), una base de letras abierta, y te enseña las primeras líneas de cada una para que elijas la de tu canción. A LRCLIB le llega lo que diga el campo, solo cuando pulsas **Buscar**, y qué letra elegiste.

### Correcciones

- **Telegram**: si ymd se cerraba a mitad de algo pedido con los botones del bot, al volver a abrirlo podía llegar el archivo equivocado, como los subtítulos en vez del video.

## [0.20.1] - 2026-12-29

### Novedades

- **Karaoke**: si oyes la canción antes o después de ver la letra, las flechas junto a **Letra** la adelantan o la atrasan mientras cantas. Pasa con algunos audífonos Bluetooth, y ymd recuerda el ajuste.

### Correcciones

- **Karaoke**: al preparar una canción, las tres formas de poner la letra salen desde el principio. **Empezar con un borrador** aparecía varios segundos después, aunque el Transcriptor ya estuviera instalado. Si el sitio no tiene la letra, ahora lo dice.
- **Karaoke**: cada línea sube un momento antes de que toque cantarla. En las canciones rápidas llegaba justo cuando ya había que empezar.
- **Karaoke**: al abrir una canción, el aviso «Abriendo la canción» ya no se pinta encima de la letra.

## [0.20.0] - 2026-12-29

### Novedades

- **Telegram**: cada archivo llega al chat con botones para pedirlo en otro formato. **Video** enseña las calidades que tiene de verdad, con lo que pesa cada una, y **Música**, tus preajustes de audio.
- Cada formato es un archivo aparte, con el formato en el nombre, como `Concierto (480p).mp4`. Si ya lo tenías en la PC, te lo envía sin descargarlo otra vez.
- Lo que pides con un botón trae otro, **Pedir siempre así**, para que todo llegue en ese formato. Reemplaza al comando `/formato`, que ya no existe. El que tenías elegido se conserva.
- **Otros formatos** abre lo que tus add-ons pueden hacer con el archivo. **Sin voz** te devuelve la canción instrumental, o el video sin la voz. **Letra** escribe en el chat lo que dice la canción.
- **Subtítulos** te devuelve el video con ellos en la imagen, así que se ven en cualquier teléfono. Si el video dura más de 2 horas o no cabe por Telegram, llegan en un archivo `.srt`.
- Con el Traductor instalado, la letra y el video con subtítulos traen el botón **Traducir**.
- Si ya lo habías hecho en la PC, el bot solo lo envía. Mientras trabaja te dice cómo va, y lo puedes cancelar desde el chat.
- **Karaoke**: un add-on nuevo para cantar las canciones de tu **Catálogo**. Suena la música sin la voz y la letra se marca al ritmo. Todo se hace en tu PC. Está para Windows y Linux.
- **Karaoke**: la letra sale de los subtítulos que escribió una persona. Si no los hay, la pegas tú o empiezas con un borrador, y ymd pone cada palabra en su momento. Puedes corregir una línea sin tocar las demás.
- **Karaoke**: una canción se prepara una sola vez y se puede cantar aunque borres su archivo. Al esconder o minimizar ymd, se pausa.

### Correcciones

- **Telegram**: si un video en 4K no cabe por Telegram, el bot ya puede ofrecerte uno en 1440p o 1080p. Antes lo más alto era 720p.
- **Telegram**: la copia más ligera que ofrece el bot ya llega en la calidad que dice el botón. En algunos sitios podía llegar una menor.
- **Telegram**: con **Saltar lo ya descargado** activado, un video que ya tenías en otro formato llega en el que pediste.
- Si una descarga termina y no se puede guardar en el **Catálogo**, el aviso lo dice. Antes decía «Archivado».
- Con **Saltar lo ya descargado** activado, un video que no se pudo guardar en el **Catálogo** se vuelve a descargar cuando lo pides otra vez o reanudas la lista. Antes se saltaba siempre.
- **Transcriptor**, **Traductor** y **Separador** 0.1.1: en Windows ya funcionan aunque la PC no tenga Visual C++. Antes no abrían, por falta de `VCRUNTIME140.dll`. **Actualizar** sale en **Add-ons**.
- **Transcriptor**: el modelo Parakeet Ultra es de Moondream, hecho a partir de uno de NVIDIA. ymd decía que era de NVIDIA.

## [0.19.0] - 2026-12-29

### Novedades

- **Telegram**: tu bot puede enviar archivos de hasta unos 2 GB, enteros. Hasta ahora el tope era de 50 MB. Los videos en MP4 se ven en el chat, y los de MKV y WebM llegan como archivo.
- Al activar el add-on eliges **Con bot**, que es lo de siempre, o **Con bot y API**. Lo segundo pide registrarte una vez en my.telegram.org con tu número, y ymd te dice qué poner. Si ya usas el add-on, está en su tarjeta, en **API de Telegram → Configurar**, y no hace falta otro bot.
- ymd entra a Telegram como tu bot, nunca con tu cuenta personal. Los datos de la API son tuyos y se guardan en el llavero del sistema. Si Telegram los rechaza algún día, ymd lo dice y sigue con el bot y sus 50 MB.
- Si se corta internet a mitad de un archivo grande, el envío sigue por donde iba.
- Los archivos de más de 50 MB van directo a los servidores de Telegram y no usan el proxy del sistema.

### Correcciones

- **Windows**: el autocompletado del sistema ya no recuerda lo que escribes en ymd, como un enlace, un nombre de usuario o un código de verificación. Antes lo guardaba en tu perfil de ymd, sin que ymd lo usara. Las contraseñas nunca se guardaron ahí.

## [0.18.1] - 2026-12-29

### Cambios

- **Telegram**: los mensajes reenviados a tu bot también cuentan como pedidos. Y el enlace puede venir en el texto de una foto o un video, no solo en un mensaje de texto. Solo cuentan los enlaces que se ven escritos: si está detrás de una palabra, cópialo y mándalo.

## [0.18.0] - 2026-12-29

### Novedades

- **Telegram**: pide descargas desde el teléfono. Comparte el enlace con tu bot y la PC lo descarga y te envía el archivo al chat. Un mensaje dice cómo va, con un botón para cancelar, y desaparece cuando llega el archivo.
- Con `/formato` eliges en el chat uno de tus **Preajustes**. Mientras no lo cambies, llega en M4A.
- Si un video pasa de 50 MB, se queda en la PC y el bot te ofrece una calidad que sí cabe.
- La PC tiene que estar encendida, con ymd abierto o en segundo plano. Si no, Telegram guarda tus enlaces hasta 24 h. Lo que quedó a medias sigue solo al abrir ymd.
- Solo tu cuenta puede pedir: el bot no le contesta a nadie más. Si ya usabas el add-on, no tienes que volver a vincularlo. Lo que envías desde el **Catálogo** funciona como antes.

### Correcciones

- **Recibir**: con **Playlists completas** desactivado, el enlace de una lista ya no la descarga entera, solo su primer video.

## [0.17.1] - 2026-12-28

### Correcciones

- **Linux (AppImage)**: funciona con un yt-dlp instalado con `apt` o `pip`. Antes no arrancaba, porque recibía la configuración que la AppImage prepara para ymd. Por lo mismo, en un Linux reciente podían no abrirse los enlaces, los archivos ni las carpetas.
- **Linux (AppImage)**: la carpeta para cargar la extensión sin la tienda ya no desaparece al cerrar ymd, y se pone al día con cada versión. Si la habías cargado así, cárgala una vez más desde **Ajustes**.

## [0.17.0] - 2026-12-28

### Novedades

- **Telegram**: add-on nuevo que envía los archivos del **Catálogo** a tu teléfono. Te llegan al chat de un bot que es solo tuyo, con su título y su portada, desde **⋯ → Enviar a Telegram**. ymd te guía para crear el bot, detecta su clave al copiarla y la guarda en el llavero del sistema. Es gratis. Un audio de más de 50 MB llega en partes; un video tiene que pesar menos.
- A diferencia de los otros add-ons, este usa internet: los archivos pasan por los servidores de Telegram. Viene desactivado, y así ymd no se conecta a Telegram.

### Cambios

- **ymd y sus add-ons viven ahora en [Sakuori](https://github.com/Sakuori)**, y la documentación, en su sitio nuevo, https://ymd.galexbh.dev, con el diseño de la app, una demostración en el navegador y una página por add-on. Las direcciones anteriores de los repositorios llevan a las nuevas, y las versiones ya instaladas siguen actualizándose.

### Correcciones

- **Linux (AppImage)**: con ymd cerrado, la extensión vuelve a entregar las cookies y **Descargar con ymd** lo abre. El navegador guardaba una ruta temporal que desaparecía al cerrar ymd, y en un equipo compartido otra cuenta podía ocupar ese lugar. Se corrige sola la próxima vez que lo abras.
- **Catálogo**: un video con un título larguísimo ya aparece. Si una descarga no se puede guardar en él, su fila lo dice. Y con un disco de red apagado, abre sin esperar por cada archivo.
- **Registro**: **Reintentar** ya no deja una fila en cola cuando esa descarga ya empezó o falló, y una fila quitada no vuelve a aparecer.
- **Separador**: una carátula dañada ya no hace fallar la separación.
- **Transcriptor, Separador y Telegram** trabajan en el orden en que pediste cada archivo. Al pedir varios seguidos, uno podía adelantarse.
- **Dependencias y add-ons**: cancelar mientras se extrae para en el acto; una actualización que se quedó a medias se vuelve a instalar, y no se puede quitar una herramienta que acaba de empezar a usarse.
- **Al cerrar ymd** no arranca ninguna descarga más ni queda ningún programa abierto en segundo plano.
- **macOS**: ymd encuentra el Node, Deno, Bun o QuickJS que instalaste con Homebrew.
- **Listas**: una con un nombre larguísimo ya crea su carpeta en Linux. En todos los sistemas, un nombre de más de 200 bytes se recorta, así que los videos nuevos de una lista así van a una carpeta con el nombre más corto.
- **Cookies**: si el disco se llena, la copia a medio escribir se borra al instante.

## [0.16.0] - 2026-12-27

### Novedades

- **Separar voz**: en el menú de cada archivo del **Catálogo**, guarda junto a él el instrumental, solo la voz o un video de karaoke. El original no se toca, y se conservan la carátula, las etiquetas, los subtítulos y los capítulos.
- **Separador**: add-on nuevo que lo hace en tu equipo, sin conexión. **Rápida** separa una canción de 4 minutos en alrededor de 1 minuto; **Mejor** tarda más, separa más limpio y necesita una tarjeta gráfica compatible, aunque sea la integrada. Usa modelos de KUIELab y de Kimberley Jensen (MIT).

### Cambios

- **Catálogo**: cada fila deja a la vista **Abrir archivo** y **Mostrar en la carpeta**. Lo demás está en el menú **⋯**.

### Correcciones

- **Transcribir**: **Reemplazar** solo cambia los archivos que nombró la pregunta. Si otro con uno de esos nombres aparece antes de responder, ymd vuelve a preguntar.
- Si falta uno de los archivos de un add-on, por ejemplo porque lo retiró el antivirus, ymd lo muestra como no instalado y ofrece instalarlo de nuevo.
- La descripción de un botón ya no se queda a la vista después de usarlo con el ratón.

## [0.15.0] - 2026-12-27

### Novedades

- **Traducir**: al pulsar **Transcribir** puedes elegir un idioma en **Traducir a**. ymd guarda el original y la traducción, cada uno en su archivo. Un archivo que ya tiene su texto solo se traduce, con las correcciones que le hayas hecho.
- **Traductor**: add-on nuevo que traduce en tu equipo, sin conexión, entre 37 idiomas. El programa pesa menos de 1 MiB, y cada idioma, de 14 a 48 MiB, se descarga la primera vez que hace falta. Usa los modelos que Mozilla hizo para Firefox (MPL 2.0). Si el sitio tiene subtítulos hechos por una persona en tu idioma, usa esos.

### Correcciones

- ymd abre aunque la **Carpeta de herramientas** esté en un disco desconectado o el Catálogo esté dañado. El archivo dañado se aparta, no se borra. Si algo impide abrir ymd, ahora lo explica.
- Unos ajustes que no se pueden leer se apartan antes de empezar con los predeterminados; antes se guardaban encima.
- Si el llavero del sistema estaba bloqueado al abrir ymd, las cookies de la extensión vuelven a funcionar al desbloquearlo, sin reiniciar.
- La actualización automática de yt-dlp espera si una descarga empezó mientras llegaba la versión nueva.
- **Exportar diagnóstico**: el nombre de un archivo podía aparecer en el informe cuando fallaba al renombrarlo.
- Si dos archivos esperan a que se instale el Transcriptor, cancelar uno ya no detiene la descarga del otro.

## [0.14.0] - 2026-12-27

### Novedades

- **Add-ons**: sección nueva para las funciones opcionales. Cada una tiene su tarjeta; al abrirla explica qué hace, cuánto ocupa y cómo se usa. El **Transcriptor** pasa a ella desde **Dependencias**.

### Cambios

- **Nombre de archivo**: el predeterminado es solo el título, sin el identificador entre corchetes. Si otro archivo ya tiene ese nombre, el nuevo lo lleva para que no se pierda ninguno. Una plantilla que hayas escrito no cambia, ni los archivos ya descargados.
- **Dependencias**: las explicaciones de **Entorno JavaScript** y **Carpeta de herramientas** se abren con el icono de información junto al título.
- **Preajustes**: las calidades de audio «VBR 0», «VBR 2» y «VBR 5» se llaman ahora **Variable, la mejor**, **Variable, alta** y **Variable, media**.
- **Atajos**: <kbd>Ctrl</kbd>+<kbd>5</kbd> abre **Add-ons** y <kbd>Ctrl</kbd>+<kbd>6</kbd>, **Ajustes**.

## [0.13.0] - 2026-12-27

### Novedades

- **Transcribir**: en cada fila del **Catálogo**, guarda junto al archivo lo que se dice en él, en `.srt` para verlo con subtítulos y en `.txt` para leer o copiar. Usa los subtítulos que ya tiene el sitio: los hechos a mano o los automáticos del idioma original, nunca una traducción.
- **Transcriptor**: si el sitio no tiene subtítulos, convierte la voz en texto en tu equipo, sin conexión. Es una herramienta opcional de unos 710 MiB que entiende 25 idiomas europeos. ymd ofrece instalarla cuando hace falta, y está en **Dependencias**. Usa el modelo Parakeet Ultra de NVIDIA (CC BY 4.0).
- **Dependencias**: una instalación en curso se puede cancelar.

### Cambios

- El Catálogo cambia de formato al abrir esta versión: ymd 0.12.2 ya no podrá abrirlo.

## [0.12.2] - 2026-12-27

### Correcciones

- **Probar cookies** ya no dice que funcionan cuando YouTube las rechaza: avisa si la sesión caducó, si pide confirmar que no eres un bot o si limitó tu conexión.
- Un video que YouTube bloquea con un captcha ya no aparece como «no disponible».

## [0.12.1] - 2026-12-27

### Correcciones

- Cuando un sitio limita tu conexión por exceso de peticiones, ymd lo dice y propone abrir el enlace en el navegador y esperar. Antes aparecía como un fallo inesperado, una conexión perdida o un video no disponible.

## [0.12.0] - 2026-12-25

### Novedades

- **Pausar y reanudar**: detén una descarga y síguela después desde donde iba. **Pausar todo** y **Reanudar todo** están en la barra inferior del **Registro**. Un tramo empieza de nuevo al reanudarlo.
- **Catálogo**: **Limpiar faltantes** quita de una vez las anotaciones cuyo archivo ya no está. Las de un disco sin conectar se conservan.
- **Recibir** avisa cuando un video **Ya está en tu Catálogo**, con botones para abrirlo o mostrarlo en su carpeta. Al escribir el enlace y pulsar <kbd>Enter</kbd>, la primera vez se detiene en la ficha para que lo veas.
- Al volver a pegar una lista, vienen elegidas **solo las que faltan** y las demás llevan la marca **Ya la tienes**.

### Cambios

- **Volver a descargar** un video que vino de una lista baja solo ese video, no la lista entera.
- Al volver a descargar en el mismo archivo, su entrada del Catálogo se reemplaza en lugar de repetirse.
- El Catálogo cambia de formato al abrir esta versión: ymd 0.11.0 ya no podrá abrirlo.

### Correcciones

- Una lista deja una entrada en el **Catálogo** por cada archivo, con su enlace y su miniatura. Antes solo quedaba la del último, y ninguna si algún video fallaba. Las listas descargadas antes no se pueden completar.
- Lo que se guardó de una lista queda anotado aunque la canceles o falle a medias.
- Reanudar una descarga interrumpida ya no puede archivar una canción cortada ni un archivo dañado. Pasaba si ymd se cerraba mientras convertía el audio o copiaba el archivo a otro disco, o si se apagaba **aria2c** antes de reanudar.
- Al cancelar mientras el archivo se copia a otro disco, ya no queda ahí una copia incompleta.

## [0.11.0] - 2026-12-24

### Novedades

- **Diseño nuevo.** ymd se dibuja ahora con paneles de vidrio y tarjetas sobre un fondo con luz. Los colores, los nombres de las pantallas y el **N.º** siguen igual.
  - **Recibir** reúne el mostrador y la ficha del enlace en un solo panel, y cada descarga es una tarjeta con su estado, su barra y sus cifras.
  - **Registro** muestra cuántas descargas hay en cada filtro. La **Velocidad total** y **Programar inicio** van en una barra flotante.
  - Los estados llevan icono y palabra en lugar de un sello.
  - Con «reducir transparencia» o alto contraste en el sistema, todo pasa a superficies opacas.
- **Icono nuevo**: fichas archivadas con una flecha de descarga, en la app, la bandeja, el instalador, la extensión y el sitio.
- En Windows, la ventana dibuja sus propios botones de minimizar, maximizar y cerrar, y se arrastra desde la franja del título. El menú de diseños de Windows 11 no aparece al pasar el puntero por **Maximizar**; <kbd>Win</kbd>+<kbd>Z</kbd> y arrastrar a los bordes funcionan como siempre.
- **Extensión 1.5.0**: la ventana y la página de bienvenida estrenan el mismo diseño. No cambian los permisos ni lo que se envía a ymd.

### Cambios

- La versión de yt-dlp ya no aparece en la barra lateral; está en **Dependencias**.
- ymd ocupa más de una cuarta parte menos una vez instalado y su instalador pesa menos.

### Correcciones

- Las casillas marcadas muestran su marca: antes solo cambiaban de color.
- ymd ya no borra archivos `.old` y `.part` de otros programas cuando la **Carpeta de herramientas** es una carpeta que ya usabas, como Descargas. Ahora solo borra los restos de sus propias herramientas.
- En macOS, el menú de la bandeja sigue el idioma del sistema; antes salía siempre en español.
- Una descarga ya no se queda en curso cuando yt-dlp terminó pero FFmpeg o aria2c siguen abiertos.
- Guardar o quitar una cuenta ya no puede vaciar la lista de las demás si el archivo de cuentas falla.
- Si la actualización de una herramienta falla a medias, ymd recupera la versión anterior al volver a abrirse.
- Borrar las cookies mientras el navegador las sincroniza ya no las deja a medias.
- Un llavero del sistema bloqueado ya no frena las descargas en curso.

### Seguridad

- Los registros y el zip de diagnóstico ya no guardan la dirección del enlace, el id, el servidor ni el nombre del archivo que yt-dlp cita en sus errores.
- Un fallo pasajero del llavero del sistema ya no deja las cookies sin cifrar: la sincronización falla y se reintenta después.
- La **Carpeta de herramientas** tiene que estar en tu equipo. Una ubicación de red (`\\equipo\carpeta`) vuelve a la predeterminada; una unidad asignada sigue valiendo.
- La ventana solo tiene los permisos que usa y ya no puede pedir que se abra un archivo cualquiera.
- Un título de video ya no puede hacerse pasar por la salida que ymd lee de yt-dlp.

## [0.10.1] - 2026-10-25

### Cambios

- El botón de **Recibir** ahora dice **Descargar** (antes **Ingresar**).

### Correcciones

- Los preajustes de audio ya no guardan el nombre del canal como artista. Si el video no trae artista propio, la etiqueta queda vacía. **Separar artista y título** sigue llenándola cuando el título tiene la forma «Artista - Canción».

### Seguridad

- Dependencias de Rust al día con los avisos de RustSec de octubre (`rustls`, `rustls-webpki`, `webpki-root-certs`, `ctutils`). El actualizador ya no incluye la extracción de `.zip` / `.tar.gz` que ymd no usa, y con ella sale una versión antigua de `zip` con avisos críticos.

## [0.10.0] - 2026-10-12

### Novedades

- **«ymd Cookies» desde la Chrome Web Store.** La extensión ya está publicada en la [Chrome Web Store](https://chromewebstore.google.com/detail/ymd-cookies/hhojlkpllmndkaolmebblijfcjkjpdpi): se instala sin el modo de desarrollador y se actualiza sola. La tarjeta de **Ajustes → Cuentas** empieza con **Abrir la tienda en [navegador]**, que abre la ficha en tu navegador; la carpeta que trae ymd queda en **Sin la tienda: cargar la carpeta de ymd**.
- En Windows, el instalador de ymd ofrece la extensión de la tienda a Chrome, Brave y Edge: al abrirlos avisan de que se agregó **ymd Cookies** y basta con activarla. Desinstalar ymd la retira.

## [0.9.0] - 2026-10-11

### Novedades

- **Ajustes → Red.** Nueva sección con **Proxy** (`http`, `https`, `socks4`, `socks4a`, `socks5` o `socks5h`; sin usuario ni contraseña), **Versión de IP** (**Automática**, **Solo IPv4**, **Solo IPv6**), **Tiempo de espera** y **Reintentos**. Se aplican a las descargas, al análisis de enlaces y a **Probar cookies**. El **Límite de velocidad** pasa de **Ajustes → Descargas** a esta sección, sin cambios.

### Cambios

- **Tramo** se pliega como **Opciones de esta descarga**: está cerrado de inicio, muestra el tramo elegido junto al título («Tramo · 1:30–2:45») y queda abierto mientras el tramo no sea válido.

## [0.8.0] - 2026-10-11

### Novedades

- **Ajustes del audio en los preajustes.** Los preajustes de audio suman tres opciones, apagadas de inicio: **Separar artista y título** (un título «Artista - Canción» se guarda en las etiquetas de artista y de título), **Carátula cuadrada** (recorta la miniatura incrustada por el centro) e **Igualar volumen** (normaliza a -14 LUFS al convertir; no disponible con el formato **Original**). Están en **Ajustes → Preajustes**.
- **Descargar solo un tramo de un video.** La ficha de **Recibir** tiene el bloque **Tramo** con **Desde** y **Hasta** (`90`, `1:30` o `1:02:03`). ffmpeg vuelve a codificar alrededor de los cortes para que el archivo empiece y termine justo ahí; el nombre lleva el tramo al final (`[1.30-2.45]`) y la fila del registro lo muestra. No se ofrece para listas.

### Cambios

- **Carpeta del preajuste** vacía muestra la carpeta que se usará en su lugar (la de videos o de música de **Ajustes → Descargas**, según el tipo).

### Proyecto

- El release compila con `--locked`: usa exactamente las versiones de `Cargo.lock`, igual que la CI.
- El test que vacía los registros al salir ya no depende de la velocidad del runner (fallaba a veces en macOS).

## [0.7.0] - 2026-10-11

### Novedades

- **Node.js reemplaza a Deno como entorno JavaScript gestionado.** [Deno pasó a Cloudflare](https://blog.cloudflare.com/deno-joins-cloudflare/) y su entorno solo recibirá un año más de correcciones, así que ymd instala ahora la última versión LTS de Node.js (22 o posterior) desde nodejs.org, verificada con `SHASUMS256.txt`. Si no hay otro entorno, **Dependencias** ofrece **Instalar Node.js**. Un Node, Deno, Bun o QuickJS del sistema se sigue usando.

### Cambios

- **Ventana de la extensión más limpia.** El campo para escribir un sitio queda plegado tras **+ Otro sitio…**: los sitios conocidos se agregan con **Sitios sugeridos** o **Usar mi sesión de …**. Extensión 1.4.2.
- El interruptor «Actualizar yt-dlp solo» se llama ahora **Actualizar yt-dlp automáticamente** (**Ajustes → Avanzado → yt-dlp**).

### Correcciones

- **Menos trabajo con muchas descargas o con ymd en la bandeja.** La interfaz ya no se vuelve a dibujar entera con cada avance de descarga: solo cambia la fila de esa descarga, y la cuadrícula de una playlist en **Recibir** no se toca. Con la ventana oculta, el avance se aplica cada 2 s (los finales y errores siguen llegando al instante, igual que los avisos), la tarjeta de la extensión deja de consultar su estado y el **Catálogo** se actualiza al abrirlo en lugar de una vez por descarga terminada.
- ymd ya no acumula memoria con el tiempo: libera la actualización encontrada al volver a buscar, los errores de filas ya quitadas y los temporizadores de avisos cerrados antes de tiempo.
- **ymd en la bandeja ya no acumula descargas terminadas ni archivos temporales.** El **Registro** guarda las 200 descargas terminadas más recientes y quita solas las más antiguas; cada 30 minutos se borran las carpetas temporales y las copias de cookies que nadie usa, y al abrir ymd también los restos de una sincronización o una instalación interrumpidas. Las descargas sin terminar que nadie reanuda en 14 días se olvidan con sus archivos parciales.
- La contraseña del video y el código 2FA se olvidan en cuanto termina la descarga: **Reintentar** pide volver a pegar el enlace en **Recibir**.
- La limpieza de registros y la actualización diaria de yt-dlp siguen el reloj real: ya no se atrasan días cuando el equipo duerme.
- Una línea de progreso sin fin de yt-dlp o ffmpeg ya no hace crecer la memoria, y el detalle de un error se recorta a 2 KB.
- Un análisis de enlace que no responde en 60 s cierra yt-dlp y los procesos que haya abierto. Las consultas al sistema (navegador predeterminado, procesos abiertos) tienen un límite de 5 s.
- Un fallo interno durante una descarga la marca como fallida y libera su lugar en la cola, en vez de bloquearla.
- Dos navegadores que sincronizan cookies a la vez ya no mezclan el archivo de cookies con los datos de otro envío, y el puente responde con un error si una petición tarda más de 20 s.
- ymd busca entornos JavaScript una vez cada 10 minutos (o al instalar o quitar uno), no en cada descarga.
- Las últimas líneas del registro local se escriben antes de salir.
- **Extensión: sin reenvíos en bucle tras un error.** Si un envío falla, la extensión ya no reenvía las cookies con cada cambio: reintenta con la sincronización de cada 30 min, con espera creciente (30 min, 1 h, 2 h… hasta 6 h) si ymd rechazó el envío o no respondió. **Enviar ahora** sigue intentándolo en el momento. Extensión 1.4.4.
- **Extensión: un ymd que no responde ya no bloquea los envíos.** Cada mensaje al puente espera 30 s como máximo, y solo queda en cola un envío pendiente.
- **Extensión: más de 10.000 cookies se avisa sin enviar.** La ventana explica el motivo y el icono muestra **!** en rojo, igual que cuando ymd no pudo guardar las cookies.
- **Extensión: menos trabajo por cambio de cookie.** La lista de sitios se lee de memoria, un flujo continuo de cambios se envía como máximo 30 s después del primero, un envío pendiente se completa aunque el navegador haya suspendido la extensión, y la página de bienvenida deja de comprobar el anclaje una vez fijada.

### Proyecto

- Se eliminó el código de migración de versiones anteriores (ajustes, cookies, extensión y protocolo del puente); el protocolo exige ahora `version` y `extension`. Extensión 1.4.3.
- Documentación revisada: tono profesional y sin notas internas.
- README y portada de la documentación presentan ymd por lo que resuelve («Pega un enlace y guarda el video…»), con una sección «Qué resuelve este proyecto» y la nueva página [Casos de borde](https://ymd.galexbh.dev/desarrollo/casos-de-borde/): once problemas reales con su síntoma, causa, arreglo y código.

## [0.6.0] - 2026-10-11

### Novedades

- **Varios enlaces a la vez.** Pegar en **Recibir** un texto con dos o más enlaces abre el panel **Varios enlaces**: lista los enlaces (sin repetidos, hasta 200), marca como **Excluido** lo que no es un enlace y los encola todos con el preajuste del mostrador. La carpeta se pregunta una sola vez y **Playlists completas** decide si un enlace de lista baja la lista entera o solo el video. <kbd>Enter</kbd> encola y <kbd>Esc</kbd> cancela.
- **Límite de velocidad.** **Ajustes → Descargas → Límite de velocidad** pone un tope por descarga: **Sin límite**, 1, 2, 5, 10, 20 o 50 MB/s, u **Otro…** para escribir de 1 a 1000. Se aplica a las descargas que empiecen a partir de ese momento (yt-dlp `--limit-rate`, y también aria2c cuando está activado).
- **Programar el inicio de la cola.** En **Registro**, **Programar inicio** deja lo que esté en cola esperando hasta una hora (hoy, o mañana si ya pasó). Un aviso muestra «La cola empieza a las HH:MM» con **Empezar ahora**. La hora no se guarda al salir de ymd.
- **Las descargas ya no se pierden al cerrar ymd.** Si ymd se cierra con descargas en curso o en cola (con **Salir**, al apagar el equipo o tras un cierre inesperado), el **Registro** muestra «Hay N descargas sin terminar» al volver: **Reanudar** las devuelve a la cola con su mismo número y yt-dlp sigue desde donde iba; **Descartar** las olvida y borra los archivos parciales. Nada se reanuda solo. Las que usaron contraseña del video o código 2FA aparecen aparte para pegarlas de nuevo en **Recibir**: esos datos nunca se guardan.
- **Avisos con criterio.** La notificación del sistema llega solo si ymd está en segundo plano, agrupa las descargas que terminan juntas («3 descargas terminadas») y, si una falla, dice cuál y por qué; al volver a ymd se abre el **Registro**. Se apaga en **Ajustes → Descargas → Avisar cuando termine una descarga**.
- **Exportar diagnóstico.** En **Ajustes → Avanzado**, **Exportar diagnóstico** guarda un zip para adjuntar a un issue: versiones de ymd y de las herramientas, sistema, un resumen de los ajustes sin carpetas, los registros de los últimos 14 días y cuánto tardó cada etapa de las últimas descargas. No incluye cookies, contraseñas, el historial ni el archivo de ajustes. Al guardarlo, el aviso trae **Mostrar en la carpeta**.
- **Registros locales.** ymd anota en su carpeta de datos (`logs`, un archivo por día) cuánto tarda cada etapa de una descarga, cómo termina y su código de error, las actualizaciones de herramientas y las sincronizaciones de la extensión (solo cuántas cookies). Antes de escribir, borra enlaces con parámetros, rutas de tu carpeta personal, contraseñas y tokens; los archivos se borran solos a los 14 días y nunca salen de tu computadora.

### Cambios

- **Listas desplegables con el estilo de ymd.** En Windows, al abrir un selector (por ejemplo **Preajuste** en **Recibir**), la lista usa los colores, la tipografía y el check de la app en lugar de la lista gris del sistema. En macOS y Linux sigue la lista del sistema.
- **«Ninguno» ahora se llama «Sin sesión»** en **Origen de las cookies**, con una pista que explica para qué sirve: descargar como si no hubieras iniciado sesión.

### Correcciones

- **Abrir carpeta de datos** abre la carpeta donde ymd guarda de verdad sus datos (en Windows, `%APPDATA%\com.ymd.app`), no una carpeta vacía en `%LOCALAPPDATA%`.

### Proyecto

- Oxlint y oxfmt reemplazan a ESLint y Prettier: mismas reglas (incluidas las de hooks y React Compiler) y el mismo estilo, con `pnpm lint` y `pnpm format:check` varias veces más rápidos. La configuración vive en `.oxlintrc.json` y `.oxfmtrc.json`; en VS Code se recomienda la extensión Oxc.
- CI más rápida y barata: la cobertura de Rust sale del job `rust` en Linux (sin un job aparte que recompilaba todo), `build-check` corre solo en Linux con su propia caché y sin repetir `tsc`, los push a `main` ya no se cancelan entre sí y cargo usa `--locked`. El nuevo `warm-release-cache.yml` prepara en `main` la caché de Rust que lee `release.yml`, y `cache-cleanup.yml` borra a diario las cachés viejas de `main` para no pasar de los 10 GB.

## [0.5.1] - 2026-10-10

### Novedades

- **ymd se queda en la bandeja del sistema.** Al pulsar la X, la ventana se oculta junto al reloj (en macOS, en la barra de menús): las descargas siguen y **Descargar con ymd** responde al instante. El icono abre ymd con un clic y su menú trae **Abrir ymd** y **Salir**. La primera vez lo avisa una notificación. Para que la X cierre ymd, apaga **Ajustes → Avanzado → Al cerrar la ventana → Mantener ymd en la bandeja del sistema**.
- **Versión de la extensión.** La tarjeta de la extensión en **Ajustes → Cuentas** muestra qué versión de «ymd Cookies» sincroniza y avisa cuando ymd trae una más nueva: una extensión descomprimida no se actualiza sola, así que basta con pulsar recargar en la página de extensiones del navegador.

### Cambios

- **«Descargar con ymd» en más sitios.** El clic derecho ahora funciona sobre el video de YouTube, un texto seleccionado que sea un enlace y los reproductores incrustados en otras páginas, además de enlaces y la página. Nuevo atajo **Alt+Shift+Y** para enviar la pestaña abierta (se cambia en `brave://extensions/shortcuts`). Extensión 1.4.1.
- **Ventana de la extensión más compacta.** Se quitó el botón **Descargar con ymd** (lo hacen el clic derecho y el atajo); **Esta página** solo aparece cuando puede ofrecer **Usar mi sesión de …**; y con más de cinco sitios, **Sitios permitidos** se pliega tras **Mostrar todos**.
- **Pie de la barra lateral más simple.** Se quitó la fila **Entorno JS** (el entorno sigue en **Dependencias**) y se agregó un enlace a **galexbh.dev**, el sitio del autor.

## [0.5.0] - 2026-10-10

### Novedades

- **Página de bienvenida de la extensión.** Al instalar «ymd Cookies» se abre una página que guía para fijarla en la barra (y confirma cuando queda fijada) y para elegir sitios. Extensión 1.4.0.
- **Sitios sugeridos.** La ventana de la extensión ofrece YouTube, Vimeo, SoundCloud y Twitch para agregarlos con un clic, y **Permitir** en un sitio que perdió su permiso.

### Seguridad

- **Se quitó la importación manual de `cookies.txt`.** Un archivo exportado a mano guarda todas tus sesiones en texto plano, fuera de la protección del navegador. **Origen de las cookies** queda con **Ninguno**, **Extensión** y **Firefox**, y también desaparece **Importar desde el navegador ahora**. Si usabas un archivo importado, el origen pasa a **Ninguno** y ymd borra esa copia al arrancar. Usa la extensión o Firefox.

### Cambios

- **YouTube sigue listo sin pasos en la extensión que trae ymd.** La versión para la Chrome Web Store no trae ningún sitio de serie: su bienvenida ofrece **Usar YouTube**, y el navegador pide permiso para cada sitio que agregas. En **Ajustes → Cuentas**, **Sesión de YouTube** dice **Sin agregar** cuando la extensión no envía YouTube.

### Proyecto

- ymd acepta el ID que la Chrome Web Store asignó a «ymd Cookies» (`hhojlkpllmndkaolmebblijfcjkjpdpi`), además del de la versión descomprimida, para que ambas puedan hablar con ymd. La instalación automática desde el instalador de ymd sigue apagada hasta que la tienda publique la extensión.

## [0.4.0] - 2026-10-10

### Novedades

- **Descargar con ymd desde el navegador.** Clic derecho en un enlace, un video o la página → **Descargar con ymd**, o el botón **Descargar con ymd** en la ventana de la extensión (**Esta página**). ymd se abre, o pasa al frente si ya estaba abierto, con el enlace en **Recibir** y su ficha. Si el mostrador tenía otro enlace, te pregunta antes de cambiarlo, y nada se descarga sin tu clic. Extensión «ymd Cookies» 1.3.0.
- **Estado de la sesión de YouTube.** La ventana de la extensión y **Ajustes → Cuentas** dicen si la copia de cookies tiene tu sesión de YouTube (**Activa** o **Cerrada**), y el icono de la extensión muestra **!** cuando la sesión se cerró o no puede hablar con ymd. Se decide por el nombre de las cookies, nunca por su contenido.
- **Agregar el sitio actual.** En un sitio que ymd conoce (Vimeo, SoundCloud, Twitch…), la ventana de la extensión ofrece **Usar mi sesión de …** para agregarlo a la lista con un clic, sin escribir el dominio.

### Seguridad

- **Cookies cifradas en disco.** La copia de cookies de ymd se guarda cifrada (ChaCha20-Poly1305) con una clave aleatoria en el llavero del sistema, para que conserve la misma protección que el navegador da a tus sesiones. Las copias existentes se cifran solas la primera vez que ymd las lee. El texto plano solo existe durante una descarga, en la copia que recibe yt-dlp, y ymd borra al arrancar las que haya dejado un cierre forzado.
- **Extensión «ymd Cookies» más cerrada.** No acepta mensajes de otras extensiones ni de páginas web, solo responde a su propio popup, usa una política de contenido estricta (solo sus archivos, sin conexiones de red) y rechaza dominios compartidos por muchos sitios (`co.uk`, `github.io`…), que darían acceso a sitios ajenos.
- **Host nativo más estricto.** Como máximo 10.000 cookies por mensaje, y cada cookie con un dominio y una ruta válidos, sin caracteres de control y de 4096 bytes como máximo. El host sigue sin devolver nunca cookies.

### Cambios

- **Brave, Chrome, Edge y demás navegadores Chromium solo con la extensión.** **Origen de las cookies** ahora ofrece **Ninguno**, **Extensión**, **Firefox** (o **Firefox o Safari** en macOS) y **Archivo cookies.txt**. ymd ya no intenta leer directamente los navegadores Chromium: en Windows sus cookies están cifradas, y quedan bloqueadas mientras el navegador sigue en segundo plano (por ejemplo, el «Inicio rápido» de Edge), así que aparecían como «abiertos» sin ninguna ventana. Si tenías elegido uno, ymd pasa a **Extensión** solo.

### Proyecto

- Preparación para publicar «ymd Cookies» en la Chrome Web Store: paquete sin `key` (`pnpm ext:zip:store`, también en cada release), capturas para la ficha (`pnpm ext:shots`), [política de privacidad pública](https://ymd.galexbh.dev/cookies/privacidad-extension/) y ymd preparado para aceptar el ID que asigne la tienda.

## [0.3.1] - 2026-10-10

### Novedades

- **Aviso de versiones nuevas**: ymd busca actualizaciones al abrirse y cada 6 horas. Si está en segundo plano, también envía una notificación del sistema, una sola vez por versión. El aviso incluye **Ver novedades**.
- **Novedades con formato**: las notas de una versión nueva se muestran con títulos, listas y enlaces, en lugar del Markdown sin procesar.

### Cambios

- **La extensión «ymd Cookies» solo lee YouTube por defecto** (versión 1.1.0). Ya no incluye `google.com`: la sesión de YouTube vive en sus propias cookies, así que no hace falta tocar las de tu cuenta de Google. Al actualizarse la quita de la lista una vez; si la necesitas para otro sitio, puedes volver a agregarla.
- **«Mostrar la carpeta de la extensión»** abre el Explorador con la carpeta `extension` seleccionada, lista para arrastrarla a la página de extensiones.
- Ajustes → Cuentas menciona yt-dlp solo donde importa: su lista de sitios y su página de soporte.

### Proyecto

- Diagramas en la documentación de desarrollo: el puente de cookies, la arquitectura y el ciclo de una descarga.
- Node 24 (LTS) en CI y como requisito para desarrollar; dependencias de npm con versión exacta.
- GitHub Actions actualizadas, incluida `tauri-action` v1.

## [0.3.0] - 2026-10-10

### Novedades

- **Preajuste M4A (AAC)** entre los que vienen por defecto: audio en contenedor m4a que, con YouTube, suele guardarse sin recodificar.
- **La extensión «ymd Cookies» funciona en cualquier navegador Chromium**: Brave, Chrome, Edge, Vivaldi, Opera, Opera GX, Arc, Yandex, Whale, Thorium y otros.
- **Detección del navegador predeterminado**: la tarjeta de la extensión en Ajustes → Cuentas muestra los pasos para tu navegador. Si es Firefox, te ofrece usar sus cookies directamente.
- **Abrir la página de extensiones**: el botón abre tu navegador y copia la dirección (`brave://extensions`, `opera://extensions`…) para pegarla. Los navegadores no dejan que otro programa abra esa página por sí mismo.
- **Sitio de documentación** en español e inglés: https://ymd.galexbh.dev/

### Correcciones

- «Abrir carpeta de la extensión» no hacía nada; ahora abre la carpeta y, si falla, muestra la ruta.

### Proyecto

- Licencia MIT.
- CI más rápido: cada cambio ejecuta solo lo que afecta; en `main` se ejecuta todo.

## [0.2.0] - 2026-10-10

Primera versión pública: ymd pasa de prototipo a una app completa para descargar video y música con yt-dlp, sin terminal.

### Novedades

- **Descargas**
  - Descarga de video (mejor calidad, MP4 1080p, MP4 720p) o audio (MP3 320, audio original m4a/opus).
  - Progreso exacto: bytes reales, velocidad y tiempo restante.
  - Playlists con selección de entradas en una cuadrícula de miniaturas.
  - Cola con varias descargas a la vez (1–8), cancelar, reintentar y limpiar terminados.
  - Post-proceso: miniatura, metadatos y subtítulos incrustados, y SponsorBlock.
  - Preajustes editables y carpetas separadas para videos y música; también se puede elegir la carpeta en cada descarga.
- **Detección de enlaces copiados**
  - Al volver a ymd, si copiaste un enlace de YouTube, Vimeo, SoundCloud, TikTok, X, Instagram, Twitch, Bandcamp u otro proveedor conocido, se pega y se revisa solo, con «Deshacer».
  - Configurable en Ajustes → Descargas (apagado / sitios conocidos / cualquier enlace). Nunca guarda lo que copias.
- **Catálogo**
  - Historial con búsqueda por título, enlace, archivo o número de ingreso.
  - Abrir el archivo o su carpeta, volver a descargar y borrar.
- **Dependencias en un clic**
  - yt-dlp, ffmpeg/ffprobe y Deno se instalan en `%LOCALAPPDATA%\ymd\bin` (o la carpeta de datos en macOS/Linux), verificados con SHA-256.
  - yt-dlp se actualiza solo en el canal elegido (estable, nightly o master). Si la copia del sistema está vieja, ymd instala la suya.
  - Detecta Deno, Node, Bun o QuickJS y lo pasa a yt-dlp. aria2c y AtomicParsley son opcionales.
- **Cuentas y cookies**
  - **Extensión «ymd Cookies» para Brave, Chrome y Edge.** Envía a ymd las cookies de los sitios que elijas cuando cambian, con el navegador abierto y sin exportar archivos. Llega por Native Messaging, sin red. ymd registra el puente solo y la tarjeta en Ajustes → Cuentas guía la instalación.
  - Cookies del navegador (Firefox recomendado en Windows), con detección de perfiles y botón «Probar cookies».
  - Importación guiada de `cookies.txt`.
  - Cuentas por sitio guardadas en el llavero del sistema, con un buscador de los sitios que admiten cuenta en yt-dlp.
  - Lista con búsqueda de los ~1.700 sitios compatibles con yt-dlp y ayuda «¿Cómo agrego más?».
- **Errores que explican qué hacer**
  - Cada fallo de yt-dlp se traduce en un mensaje con su arreglo directo: verificación anti-bot, restricción de edad, cookies bloqueadas o cifradas, ffmpeg faltante, sin conexión, disco lleno…
- **Apariencia**
  - Diseño «Registro de archivo»: cada descarga es un ingreso numerado que se sella como ARCHIVADO con su fecha.
  - Tema claro y oscuro, color de acento personalizable (ajustado para mantener el contraste), densidad, esquinas y tamaño de texto.
  - Español e inglés.
- **Auto-actualización de ymd**
  - Las nuevas versiones se descargan firmadas desde GitHub Releases y se instalan con un clic.
- **Instalador**
  - NSIS por usuario, sin permisos de administrador. También `.dmg` para macOS y `.AppImage`/`.deb` para Linux.

### Seguridad y privacidad

- Las contraseñas de sitios viven solo en el llavero del sistema; nunca en disco ni en los argumentos de procesos.
- `cookies.txt` se guarda en la carpeta privada del usuario, con un botón para borrarlo.
- yt-dlp recibe una copia temporal de las cookies en cada ejecución.
- Los argumentos de yt-dlp nunca pasan por un shell.

### Notas conocidas

- **Sin firma de código:** el instalador de Windows no está firmado con Authenticode, así que SmartScreen muestra un aviso en la primera instalación («Más información» → «Ejecutar de todas formas»).
- **Extensión descomprimida:** «ymd Cookies» se carga en modo descomprimido (modo desarrollador), así que Brave puede mostrar un aviso de extensiones en modo desarrollador al iniciar.
- **Brave, Chrome y Edge en Windows:** cifran sus cookies (app-bound), así que yt-dlp no puede leerlas directamente. Usa la extensión, Firefox o `cookies.txt`.
- **Licencias:** yt-dlp y ffmpeg (GPL) se descargan al usarse y no van incluidos en el instalador.

[Unreleased]: https://github.com/Sakuori/ymd/compare/v0.27.1...HEAD
[0.27.1]: https://github.com/Sakuori/ymd/releases/tag/v0.27.1
[0.27.0]: https://github.com/Sakuori/ymd/releases/tag/v0.27.0
[0.26.0]: https://github.com/Sakuori/ymd/releases/tag/v0.26.0
[0.25.0]: https://github.com/Sakuori/ymd/releases/tag/v0.25.0
[0.24.0]: https://github.com/Sakuori/ymd/releases/tag/v0.24.0
[0.23.0]: https://github.com/Sakuori/ymd/releases/tag/v0.23.0
[0.22.1]: https://github.com/Sakuori/ymd/releases/tag/v0.22.1
[0.22.0]: https://github.com/Sakuori/ymd/releases/tag/v0.22.0
[0.21.0]: https://github.com/Sakuori/ymd/releases/tag/v0.21.0
[0.20.1]: https://github.com/Sakuori/ymd/releases/tag/v0.20.1
[0.20.0]: https://github.com/Sakuori/ymd/releases/tag/v0.20.0
[0.19.0]: https://github.com/Sakuori/ymd/releases/tag/v0.19.0
[0.18.1]: https://github.com/Sakuori/ymd/releases/tag/v0.18.1
[0.18.0]: https://github.com/Sakuori/ymd/releases/tag/v0.18.0
[0.17.1]: https://github.com/Sakuori/ymd/releases/tag/v0.17.1
[0.17.0]: https://github.com/Sakuori/ymd/releases/tag/v0.17.0
[0.16.0]: https://github.com/Sakuori/ymd/releases/tag/v0.16.0
[0.15.0]: https://github.com/Sakuori/ymd/releases/tag/v0.15.0
[0.14.0]: https://github.com/Sakuori/ymd/releases/tag/v0.14.0
[0.13.0]: https://github.com/Sakuori/ymd/releases/tag/v0.13.0
[0.12.2]: https://github.com/Sakuori/ymd/releases/tag/v0.12.2
[0.12.1]: https://github.com/Sakuori/ymd/releases/tag/v0.12.1
[0.12.0]: https://github.com/Sakuori/ymd/releases/tag/v0.12.0
[0.11.0]: https://github.com/Sakuori/ymd/releases/tag/v0.11.0
[0.10.1]: https://github.com/Sakuori/ymd/releases/tag/v0.10.1
[0.10.0]: https://github.com/Sakuori/ymd/releases/tag/v0.10.0
[0.9.0]: https://github.com/Sakuori/ymd/releases/tag/v0.9.0
[0.8.0]: https://github.com/Sakuori/ymd/releases/tag/v0.8.0
[0.7.0]: https://github.com/Sakuori/ymd/releases/tag/v0.7.0
[0.6.0]: https://github.com/Sakuori/ymd/releases/tag/v0.6.0
[0.5.1]: https://github.com/Sakuori/ymd/releases/tag/v0.5.1
[0.5.0]: https://github.com/Sakuori/ymd/releases/tag/v0.5.0
[0.4.0]: https://github.com/Sakuori/ymd/releases/tag/v0.4.0
[0.3.1]: https://github.com/Sakuori/ymd/releases/tag/v0.3.1
[0.3.0]: https://github.com/Sakuori/ymd/releases/tag/v0.3.0
[0.2.0]: https://github.com/Sakuori/ymd/releases/tag/v0.2.0
