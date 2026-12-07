# Novedades

Cada versión lleva su sección `## Nombre edicion (x.y.z)` (el nombre es opcional) con frases pensadas para quien usa la app. Tutti las muestra una vez, la primera vez que se abre tras actualizar.

## Tutti Saxofón (1.6.1)

### Dictado por voz

- **Micrófono en el chat:** dicta tu mensaje y el texto va saliendo con cada pausa. Funciona en tu equipo, sin enviar tu voz a ningún servidor. La primera vez descarga el modelo de voz (unos 150 MB).
- **Idioma:** cambia entre español e inglés con el selector junto al micrófono.

### Chat

- **Imágenes enviadas:** se ven como fichas con su nombre y tamaño encima del mensaje.
- **Caja más compacta:** empieza con una línea, crece hasta tres y entonces hace scroll. Una línea la separa de los botones de abajo y de las imágenes adjuntas.
- **Borrar historial** desde la columna de chats (no toca lo fijado ni lo abierto, y pide confirmación).

### Explorador y editor

- **Crear rutas anidadas:** al crear un archivo o carpeta puedes escribir `a/b/c.txt` y se crean las carpetas que falten. El campo de nombre ahora sale dentro de la carpeta elegida.
- **Agrandar el editor:** un botón en la fila de pestañas esconde el chat para que el código ocupe todo el hueco.
- **Más limpio:** el editor ya no muestra las barras de scroll y el minimapa es más estrecho.
- **Abrir archivo:** un botón junto al buscador limpia la lista de recientes.

## Tutti Saxofón (1.6.0)

### Tutti en Rust

- **Reescrito desde cero:** Tutti deja Electron y ahora es una app nativa. Tus ajustes se conservan.
- **Actualizaciones:** cuando haya una versión nueva aparece un botón en la barra de título. Como AppImage o instalada en Windows se descarga, se comprueba y la app se reinicia sola; si no, se abre la página de la versión.
- **Lo de siempre:** explorador, editor, terminales, git, servidores MCP y la carpeta `.tutti` de cada proyecto.

### Modo agentes

- **Chat con Claude, Codex y Copilot** junto al editor, con permisos, preguntas, planes, modelo, esfuerzo y modo. Para Copilot hace falta su CLI con la sesión iniciada (`copilot login`).
- **Menciones y comandos:** `@` y `#` añaden contexto del proyecto y `/` abre los comandos del agente.
- **Preguntas al margen (`/btw`):** con Claude, pregunta algo en un panel al lado sin interrumpir la respuesta ni guardarlo en la conversación.
- **Imágenes:** adjúntalas desde el menú **+** o pégalas en la caja del chat.
- **Historial en la columna de chats:** vuelve a una conversación de Claude o de Codex donde la dejaste.
- **Barra flotante:** abre Archivos, Cambios y la terminal, y se puede mover.

### GitHub Copilot

- **Sugerencias al escribir código** en el editor, tras iniciar sesión con tu cuenta de GitHub, también con el plan gratuito.
- **Consumo:** lo gastado de Copilot aparece junto al de los demás agentes.

### Antes de actualizar

- **El chat necesita las CLI instaladas:** esta versión ya no trae Claude ni Codex dentro; usa los que tengas en tu equipo.

### Todavía no está

- El dictado por voz de la versión 1.5 aún no se ha traído.
