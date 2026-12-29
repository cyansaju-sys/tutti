# Tutti

**Forma tu orquesta de IA en la era de los agentes.**

Tutti es un editor de escritorio para trabajar con agentes de código. Reúne en una ventana el explorador, el editor, las terminales, git, los servidores MCP y la carpeta `.tutti` de cada proyecto. Claude Code, Codex, Copilot, OpenCode, Gemini CLI, Antigravity y los demás tocan juntos, cada uno con su instrumento.

Es una app nativa escrita en Rust: no lleva Electron ni un navegador por debajo.

> **Tutti no incluye IA.** Usa los agentes que ya tengas instalados, con tu cuenta o tu clave, y el consumo corre por tu cuenta.

[Instalar](#instalar) · [Qué incluye](#qué-incluye) · [Atajos](#atajos) · [Desarrollo](#desarrollo) · [Privacidad](#privacidad)

## Instalar

Hay paquete para Linux y Windows de 64 bits (x86_64).

### Linux

```bash
curl -fsSL https://github.com/cyansaju-sys/tutti/releases/latest/download/install.sh | bash
```

Descarga el AppImage de la última release en `~/.local/share/tutti/`, y crea el comando `tutti` y la entrada del menú de aplicaciones. No hace falta ser administrador. Para quitarla, ejecuta `install.sh --uninstall`; tus ajustes en `~/.config/tutti` se conservan.

### Windows

Descarga `Tutti-Setup-X.Y.Z.exe` de la [última release](https://github.com/cyansaju-sys/tutti/releases/latest) y ábrelo. Se instala para tu usuario, sin permisos de administrador, y añade el comando `tutti` a tu PATH. Si tenías la versión anterior, la quita.

El instalador no está firmado: si Windows muestra el aviso de SmartScreen, pulsa **Más información → Ejecutar de todas formas**. Hace falta tener git instalado.

### Desde la terminal

| Comando | Qué abre |
| --- | --- |
| `tutti` | El último proyecto (si ya hay otra ventana abierta, una ventana sin proyecto) |
| `tutti .` | La carpeta actual como proyecto |
| `tutti ruta/al/archivo` | Su repositorio (o su carpeta) con ese archivo en el editor |
| `tutti --new-window` | Una ventana sin proyecto |

**Actualizaciones.** Cuando hay una versión nueva aparece un botón en la barra de título. Instalada con el AppImage o con el instalador de Windows, la descarga, comprueba su hash y se reinicia; de otra forma abre la página de la versión. Al abrirse tras actualizar muestra las novedades, que salen de [CHANGELOG.md](CHANGELOG.md).

**Si vienes de la versión anterior (Electron):** se conservan tus ajustes, y su botón de actualizar te pasa a esta. El chat necesita ahora que tengas instaladas las CLI de los agentes. El dictado por voz todavía no está.

## Qué incluye

### Modo chat

Un chat con **Tutti Code, Claude, Codex y Copilot** junto al editor. Se activa desde la pantalla de bienvenida y la app siempre arranca en modo normal. Empieza en Tutti Code:

- Permisos, preguntas y planes; elección de modelo, esfuerzo y modo.
- `@` y `#` añaden contexto del proyecto y se ven resaltados, y `/` abre los comandos del agente.
- `/btw` hace una pregunta al margen a Claude sin interrumpir la respuesta ni guardarla en la conversación.
- Imágenes adjuntas o pegadas.
- Historial de conversaciones de Claude, Codex y OpenCode, para retomarlas.

**Tutti Code** funciona con [OpenCode](https://opencode.ai): hace falta tener instalada su versión 2. Con `/connect` se conecta un proveedor desde el propio chat.

Para el chat de Copilot hace falta su CLI con la sesión iniciada (`copilot login`).

### Agentes en terminal

Detecta los agentes instalados (Claude Code, OpenCode, Codex, Gemini CLI, Aider, Cursor Agent, Goose, Amp, Qwen Code, Copilot CLI, Kiro y otros) y puedes añadir los tuyos. Cada uno se abre en su panel.

**Reparto de tareas.** Tutti abre un servidor local para que un agente le encargue tareas a otro y elija el adecuado según la dificultad. Escucha solo en `127.0.0.1`, y se desactiva con `"orchestration": false` en `settings.json`.

### Editor y explorador

- Pestañas con resaltado de sintaxis, marcas de git, autocompletado y vista previa de Markdown.
- Buscar y reemplazar en el archivo o en todo el proyecto.
- Sugerencias de GitHub Copilot al escribir (hay que iniciar sesión; sirve el plan gratuito). Están apagadas hasta que las actives, porque envían código fuera.
- `Ctrl+L` envía la selección al agente activo.
- Las operaciones del explorador nunca pisan algo que exista, y borrar manda a la papelera.

### Git

Cambios por preparar y confirmar, mensaje de commit con IA, ramas, comparación en dos columnas y grafo de commits.

### La carpeta `.tutti`

Lo que los agentes necesitan saber de tu proyecto, en texto plano y versionable: documentación, roadmap, specs, hooks, steering, skills y roles. Si hay un `AGENTS.md`, Tutti solo escribe entre sus marcas `<!-- tutti:start -->` y `<!-- tutti:end -->`.

Los hooks ejecutan comandos del repositorio, así que no corren hasta que los permites en cada proyecto.

### Servidores MCP, Powers y consumo

- Añadir, probar, editar y sincronizar los servidores MCP entre tus agentes.
- Powers para dar a los agentes capacidades empaquetadas.
- Consumo de tokens y límites, con el historial de sesiones.

### Apariencia

Tema claro, oscuro o el del sistema; interfaz en español e inglés; atajos configurables.

## Atajos

Se pueden cambiar desde los ajustes.

| Atajo | Acción |
| --- | --- |
| `Ctrl+E` o `Ctrl+Shift+P` | Abrir un archivo por su nombre |
| `Ctrl+S` / `Ctrl+W` | Guardar / cerrar el archivo |
| `Ctrl+G` | Ir a una línea |
| `Ctrl+F` / `Ctrl+H` | Buscar / reemplazar en el archivo |
| `Ctrl+Shift+F` / `Ctrl+Shift+H` | Buscar / reemplazar en el proyecto |
| `Ctrl+L` | Enviar la selección al agente |
| `Ctrl+Shift+L` | Permitir o bloquear la edición |
| `Ctrl+Shift+N` | Abrir un agente |
| `Ctrl+Shift+T` | Mostrar u ocultar la terminal |
| `Ctrl+Shift+B` | Mostrar u ocultar la barra lateral |
| `Ctrl+Shift+E` · `A` · `G` · `J` · `X` | Archivos · Agentes · Git · Tutti · Powers |
| `Ctrl+Q` | Cerrar la aplicación |

## Desarrollo

Hace falta Rust (edición 2024) y Node 20 o más reciente.

```bash
(cd bridge && npm install --omit=optional)
cargo run
```

| Para | Comando |
| --- | --- |
| Ejecutar y relanzar al guardar | `cargo dev` (necesita `cargo-watch`) |
| Pruebas | `cargo test` |
| Formato | `cargo fmt` |
| Lint | `cargo clippy --all-targets` |
| AppImage | `scripts/appimage.sh` (necesita `appimagetool`) |
| Instalador de Windows | `scripts/windows.sh` (en Windows; necesita NSIS e ImageMagick) |

```text
src/
  app.rs       la ventana: reparte las zonas y conecta los widgets
  functions/   la lógica (disco, git, LSP, MCP, chat, ajustes, .tutti), sin interfaz
  widgets/     cada zona o vista
  ui/          piezas visuales compartidas
  i18n/        los textos en español e inglés
bridge/        puente en Node con los SDK de los agentes
tests/         pruebas, con la misma estructura que src/
```

Las convenciones del código están en [AGENTS.md](AGENTS.md).

### Publicar una versión

1. Sube `version` en `Cargo.toml` y añade su sección a `CHANGELOG.md` y `CHANGELOG.en.md`.
2. Con el cambio en `master`, crea y sube el tag: `git tag vX.Y.Z && git push origin master vX.Y.Z`.
3. GitHub Actions pasa las pruebas, crea los paquetes de Linux y Windows con sus `latest*.yml` e `install.sh`, y deja la release **en borrador**. Si falla Windows, sale solo Linux.
4. Prueba los paquetes y publica el borrador.

## Privacidad

Tutti lee los registros y la configuración de tus agentes en tu equipo para mostrar el historial, el consumo y los servidores MCP.

Sale a internet para buscar actualizaciones en GitHub, consultar tus límites de uso y, si las activas, pedir sugerencias a GitHub Copilot. Los agentes que uses envían lo que les pidas a sus propios proveedores.

## Licencia

[Apache 2.0](LICENSE). Las versiones publicadas antes del cambio siguen bajo la licencia MIT. Los SDK de los agentes, los iconos y los logos conservan sus propias licencias y marcas.

Tutti Code usa [OpenCode](https://github.com/anomalyco/opencode) (licencia MIT, Copyright (c) 2025 opencode). Tutti no lo desarrolla el equipo de OpenCode ni está afiliado a él. OpenCode y su logo son marcas de Anomaly.
