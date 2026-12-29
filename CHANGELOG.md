# Novedades

Cada versión lleva su sección `## Nombre edicion (x.y.z)` (el nombre es opcional) con frases pensadas para quien usa la app. Tutti las muestra una vez, la primera vez que se abre tras actualizar.

## Tutti Saxofón (1.6.10)

### Modo chat

- **Fijados y Recientes:** la columna de chats separa las conversaciones en dos grupos plegables. Puedes fijar también las abiertas (clic derecho → «Fijar»), «Recientes» muestra las primeras con «Ver todo», y un chat nuevo no aparece hasta que le envías algo. Cada sesión lleva el logo de su agente.
- **El archivo abierto va con tu mensaje:** ya no hace falta seleccionar líneas; el archivo que estás viendo se adjunta, y puedes enviarlo sin escribir nada o quitarlo con la ×.
- **Selector de modelo:** se abre como un diálogo con buscador y marca el modelo en uso. En Tutti Code agrupa por proveedor e incluye los usados hace poco.
- **Ver imágenes en grande:** pulsa una imagen adjunta, antes o después de enviarla.

### Agentes y sesiones

- **Más historial:** aparecen también las sesiones de Antigravity, Copilot CLI y Kiro, y se retoman en una terminal. Las de Antigravity y Copilot no se pueden borrar desde Tutti.
- **Antigravity:** ahora está entre los agentes que Tutti reconoce.
- **Cuenta en «Uso»:** se ve con qué cuenta has iniciado sesión en cada agente.
- **Alto ajustable:** arrastra la raya entre «Uso» y el historial, o entre el explorador y los roles; con doble clic vuelve a su tamaño.

### Terminales

- **Historial restaurado:** al volver a abrir un proyecto, sus terminales regresan con lo que había en ellas y, en Linux, en la misma carpeta.
- **Ratón en los programas:** OpenCode, vim y otros responden a clics y arrastres; con Mayús seleccionas texto como siempre. Lo que copian llega a tu portapapeles.
- **Más atajos de teclado:** funcionan Alt+letra, Ctrl+Retroceso y las flechas con Ctrl, Alt o Mayús. En los agentes, Mayús+Enter inserta un salto de línea.

### Git

- **Publicar rama:** una rama nueva se sube al remoto con un botón.
- **Cambios sin commit en el grafo:** el grafo pequeño los muestra en una fila propia, unida al commit en el que estás.
- **Ramas y tags más claros:** cada etiqueta lleva su icono y el color de su línea en el grafo.

### Ventana y ajustes

- **Título de la ventana:** muestra el archivo o la conversación y el proyecto, para distinguirlo en la barra de tareas.
- **Icono propio:** la ventana y el instalador usan el logo de Tutti.
- **GitHub Copilot:** se configura ahora dentro de los ajustes del editor.
- **Nueva licencia:** Tutti pasa de MIT a Apache 2.0.

## Tutti Saxofón (1.6.9)

### Modo chat

- **Automatizaciones:** una pestaña nueva con tareas que Tutti lanza solas con el agente que elijas, a mano, cada día o un día de la semana a una hora. Se crean con un formulario, conversando con un agente, desde tres plantillas o importando un archivo `.automation.md`, y viven en la carpeta de Tutti del proyecto. La pestaña ocupa todo el ancho y el chat vuelve al lanzar una.
- **Comando `/mcp`:** un diálogo con los servidores MCP y su estado (conectado, falló, conectando…). En Tutti Code, elegir uno lo conecta o desconecta; en los demás agentes lo reinicia.
- **MCP en Tutti Code:** ahora ve los servidores del `.mcp.json` y los de `~/.claude.json`, tanto en el chat como al abrirlo en una terminal.
- **Columna de chats renovada:** filas «Automatizaciones» y «Personalizaciones», cabecera «Sesiones» con filtro de abiertas, búsqueda y menú «⋯», el grupo plegable «Chats» con su «+» y el grupo «Listo» para las sesiones terminadas (clic derecho en una sesión → «Marcar como lista»).
- **Nueva sesión:** el botón lleva borde y muestra su atajo, y `Ctrl+N` abre una sesión nueva con el agente actual.
- **Menciones con @:** la lista incluye también las carpetas del proyecto.
- **Personalizaciones rediseñadas:** cada apartado muestra cuántos elementos tiene y su contenido va en un panel con borde. Los apartados salen de la columna de chats y se abren desde «Personalizaciones».

### Terminales

- **Selección estable:** al desplazarse por el historial, el texto seleccionado se queda donde estaba.

## Tutti Saxofón (1.6.8)

### Modo chat

- **Barra de subagentes:** cuando se usan subagentes, aparece encima de la caja de texto una barra plegable con lo que hace cada uno; al pulsar uno se despliega su detalle en la conversación.
- **Nueva sesión en un clic:** el botón empieza la sesión con el agente actual; la flecha de al lado permite elegir otro.
- **Indicador de trabajo:** tres puntos animados sustituyen al círculo que giraba.
- **Lista de chats más limpia:** la conversación activa ya no lleva la barra de color en el borde.

## Tutti Saxofón (1.6.7)

### Modo chat

- **Mods:** unos scripts en las carpetas de mods pueden reaccionar al enviar un mensaje y al terminar la respuesta, y modificar el mensaje antes de enviarlo.
- **Uso de la conversación:** nuevo comando que muestra lo gastado: coste, tokens de entrada y salida y porcentaje leído de la caché.

### Terminales

- **Vista dividida:** el nuevo botón «Dividir terminal» abre otra terminal junto a la activa y se ven las dos a la vez; el borde entre ellas se arrastra para repartir el ancho.
- **Aviso en los enlaces:** al pasar el ratón por un enlace aparece su dirección y «Ctrl+clic para abrir».

### Git

- **Contador de cambios:** la barra lateral muestra con una insignia cuántos cambios tiene el repositorio.

### Instalación

- **Instalador sin límites:** el `install.sh` de Linux ya no consulta la API de GitHub, así que no falla con el error 403 cuando tu conexión ha hecho demasiadas peticiones.

## Tutti Saxofón (1.6.6)

### Terminales

- **Seleccionar bajando:** al arrastrar para seleccionar y sacar el ratón por abajo o por arriba, el historial se desplaza solo.
- **Enlaces:** al pasar el ratón sobre un enlace `http` o `https` se subraya, y con Ctrl+clic se abre en el navegador.
- **Maximizado de verdad:** el panel de terminales maximizado ocupa todo el hueco, sin dejar un trozo del editor.

### Git

- **Preparar por bloques:** en la comparación de un archivo, cada bloque de cambios tiene sus botones: Preparar y Descartar si está sin preparar, Quitar si ya está preparado.
- **Historial de un archivo:** nuevo reloj en la barra del editor (y «Historial del archivo» en el menú del explorador) con los commits que tocaron el archivo, un filtro por mensaje, autor o hash, y por commit los botones Suave, Duro, Etiqueta y Rama. Un clic en la fila abre lo que cambió.

### Editor

- **Botón de agrandar:** solo aparece en modo chat, y tanto él como el del panel de terminales usan un icono de cuatro esquinas para distinguirlos de los de la ventana.

## Tutti Saxofón (1.6.5)

### Modo chat

- **Nuevo nombre y menú:** «Modo agentes» pasa a llamarse «Modo chat» y se activa desde la pantalla de bienvenida. Tutti siempre arranca en modo normal.
- **Volver a normal:** la barra flotante del chat tiene un botón, junto al de terminal, para volver al modo normal.
- **Todo llega al chat:** archivos, selección, prompts de los hooks y peticiones `ask` de Tutti se envían al chat cuando estás en modo chat.
- **Historial de mensajes:** con ↑ y ↓ en el campo recuperas los mensajes que ya enviaste.
- **# más completo:** muestra todos los grupos al empezar y ofrece «Crear» para specs, docs y steering que aún no existen.
- **Crear con #:** lo que eliges como «Crear» (spec, doc o steering) se crea al enviar el mensaje y el agente lo rellena sin duplicarlo. `#steering` ahora reconoce los archivos que ya existen.
- **Carpeta de recursos:** si el proyecto tiene `.agents`, los recursos se guardan ahí; si no, en `.tutti`.
- **#file y #dir más limpios:** ya no listan `.tutti` ni `.agents`.
- **Lista de sugerencias:** es más grande y la fila seleccionada siempre se ve al navegar.
- **Columna de sesiones:** nuevo aspecto, con Configuración fijada abajo del todo y la sección «Recursos» renombrada.

### Editor

- **Ajustes activos:** tamaño de letra, números de línea, ajuste de línea, guardado automático y formato al guardar ya se pueden cambiar en Ajustes → Editor, igual que las notas para agentes.
- **Atajos de línea:** Tab y Shift+Tab, Alt+↑/↓ para mover, Shift+Alt+↑/↓ para duplicar, Ctrl+Shift+K para borrar, Ctrl+Enter para abrir línea y Ctrl+/ para comentar.
- **Paréntesis y comillas:** se cierran solos y se resalta su pareja.
- **Av Pág y Re Pág:** funcionan y el desplazamiento con teclado o ratón es más fluido, sin rebotes al llegar abajo.
- **Números de línea:** quedan alineados con las líneas partidas y ocupan menos espacio.

### Terminales

- **Barra de desplazamiento:** se puede arrastrar, y la rueda es más fina.
- **Aplicaciones a pantalla completa:** la rueda se manda como ratón o flechas, y Shift+Re Pág / Av Pág recorre el historial.

### Historial

- **OpenCode:** las sesiones de OpenCode, desde terminal o desde Tutti, aparecen en el historial, se pueden retomar y borrar.

### Git

- **Mensaje del commit:** Claude reutiliza una sola sesión por proyecto en lugar de abrir una nueva cada vez.

### Ventanas

- **Ventana nueva vacía:** si ya hay otra ventana abierta, la nueva empieza sin proyecto.

### Modo claro

- **Mejor contraste:** selección, enlaces, avisos, grafo de git y colores del autocompletado se ven mejor con el tema claro.

## Tutti Saxofón (1.6.4)

### Chat

- **Hora en tus mensajes:** cada mensaje que envías muestra su hora encima, y se recuerda al retomar la sesión (en las sesiones anteriores a esta versión no aparece).
- **Elegir agente en una lista:** el agente de arriba del chat abre una lista con todos, con su logo y una marca en el que usas.
- **Botón /:** abre la lista de comandos sin escribir nada en el campo.
- **Botones más cuidados:** el campo de texto y los botones de + y / miden lo mismo y tienen el mismo color.

### Explorador

- **Intro abre y escribe:** al abrir un archivo con Intro, el cursor pasa directamente al editor.

### Git

- **Mensaje del commit:** mientras se redacta, un arco de carga gira alrededor de la estrella.

### Barra de título

- **Botón de actualizar:** con las esquinas menos redondeadas.

## Tutti Saxofón (1.6.3)

### Tutti Code

- **Nuevo agente en el chat:** Tutti Code funciona con OpenCode y es con el que empieza el chat. Necesita OpenCode 2 instalado.
- **Conecta tu proveedor:** escribe /connect para añadir una cuenta o una clave sin salir del chat, y /models para elegir modelo con buscador.
- **Sus comandos:** también tiene /compact para resumir la conversación, y /undo y /redo para deshacer y rehacer (los archivos, si el proyecto usa git).
- **Tu proyecto:** recibe los servidores MCP de .mcp.json, respeta los permisos de .tutti/settings.json y adjunta los archivos que nombres con @.

### Chat y terminales

- **Menciones resaltadas:** los @ y # se ven de otro color al escribir, en los mensajes y en los paneles de los agentes.

### Terminales

- **Al cambiar de proyecto:** una pantalla con el logo muestra el que se abre; las terminales y los agentes abiertos se cierran, y lo que tuvieran corriendo se termina. Cerrar una terminal también termina lo que lanzó.

### Barra de título

- **Proyecto anterior y siguiente:** los botones < y > junto al nombre del proyecto cambian entre los que has abierto, también de otras veces.

## Tutti Saxofón (1.6.2)

### Chat

- **Sugerencias de Claude:** al acabar cada respuesta, el campo propone tu siguiente mensaje; pulsa Tab para usarlo. Gasta una llamada extra al modelo y se apaga en los ajustes del editor.

### Editor

- **Sangría al pulsar Enter:** la línea nueva sigue la de la anterior y gana un nivel al abrir un bloque.
- **JSON:** vuelven los colores de siempre, con las claves en azul, los textos en verde y los números en naranja.
- **Sugerencias al escribir:** la lista tiene un aspecto nuevo, con un icono en cada opción.
- **Clic derecho:** ya no deshace el texto que tienes seleccionado.

### Git

- **Cambiar de rama:** haz doble clic en su etiqueta dentro del grafo.
- **Más limpio:** la lista de cambios ya no muestra la barra de scroll.

### General

- **Tecla de menú:** la del teclado abre el menú contextual en el editor, la terminal y el explorador.
- **Buscar actualizaciones:** nueva opción en el menú del engranaje para comprobarlo al momento.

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
