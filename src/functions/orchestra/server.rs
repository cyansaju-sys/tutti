//! El servidor MCP «tutti»: HTTP en 127.0.0.1 con una clave distinta en cada ejecución, JSON-RPC
//! y la lista de herramientas. Lo que hace cada una está en el `Hub`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};

use serde_json::{Value, json};

use super::Hub;
use crate::functions::system::storage;

pub const PROTOCOL: &str = "2025-03-26";
const MAX_BODY: usize = 1_000_000;
const MAX_HEADERS: u64 = 16 * 1024;

pub fn server_info() -> Value {
    json!({ "name": "tutti", "version": "0.2" })
}

/// Todas las herramientas; Claude Code las recibe ya permitidas.
pub const TOOL_NAMES: [&str; 15] = [
    "list_agents",
    "list_powers",
    "use_power",
    "list_roles",
    "assign_roles",
    "roles_status",
    "delegate_task",
    "report_done",
    "ask_leader",
    "answer_agent",
    "post_note",
    "read_notes",
    "get_updates",
    "wait_agent",
    "read_agent_output",
];
const NOTES_TOOLS: [&str; 2] = ["post_note", "read_notes"];
const ROLES_TOOLS: [&str; 3] = ["list_roles", "assign_roles", "roles_status"];
const POWERS_TOOLS: [&str; 2] = ["list_powers", "use_power"];

/// Qué partes opcionales se ofrecen a un agente.
#[derive(Clone, Copy, Default)]
pub struct Features {
    pub notes: bool,
    pub roles: bool,
    pub powers: bool,
}

impl Features {
    fn offers(&self, tool: &str) -> bool {
        (self.notes || !NOTES_TOOLS.contains(&tool))
            && (self.roles || !ROLES_TOOLS.contains(&tool))
            && (self.powers || !POWERS_TOOLS.contains(&tool))
    }
}

const INSTRUCTIONS: &str = "Eres un agente de una app que ejecuta varios agentes de programación en paralelo, cada uno con su propio modelo. Herramientas:
- list_agents: agentes abiertos e instalados, con modelo actual, nivel (basic, standard, advanced) y modelos que ofrece cada uno (available_models).
- delegate_task: manda una tarea a otro agente; si no está abierto, la app lo abre en su propio panel. Con \"model\" eliges el modelo exacto.
- read_agent_output / wait_agent: lee la pantalla de un agente o espera a que termine.
";
const ROLES_HINT: &str = "- list_roles: los roles del proyecto (nombre, especialidad, entregable, dificultad, de qué roles depende, agente y modelo sugeridos). Úsalo al repartir trabajo: si hay un rol que encaja, delega con su agente y su modelo y respeta sus dependencias.
- assign_roles: reparte una tarea a cada rol que indiques y Tutti las lanza solo, en el orden de las dependencias: cada rol empieza cuando terminaron aquellos de los que depende, con su agente y modelo, y recibe lo que entregaron. roles_status: cómo va ese plan.
- Los roles se gestionan SOLO con estas herramientas (list_roles, assign_roles, roles_status): no abras ni leas los archivos de la carpeta de roles (.tutti/agents o .agents/agents) ni los busques en disco; toda su información ya viene en list_roles.
";
const POWERS_HINT: &str = "- list_powers / use_power: los Powers son paquetes de herramientas y guías que se cargan solo cuando hacen falta. Al recibir una petición del usuario, antes de empezar, llama a list_powers con la petición en \"task\"; si alguno encaja (los que traen matches: true, o cuya descripción cuadre con la tarea), cárgalo con use_power y sigue su guía; si ninguno encaja, no cargues ninguno.
";
const DELEGATION_HINT: &str = "
Para repartir, llama a delegate_task con \"difficulty\" (easy, medium o hard) y la app asigna según capacidad. Lo fácil o mecánico (renombrar, texto, boilerplate, tests simples, búsquedas) va a agentes basic o standard; lo difícil (arquitectura, bugs sutiles, cambios amplios) hazlo tú o pásalo a uno advanced. Para elegir modelo usa available_models sin inventar nombres; si viene vacío, busca en la web el comando con el que ese agente lista sus modelos y ejecútalo. Cada tarea debe ser autosuficiente (archivos, objetivo, criterio de terminado) y sin que dos agentes editen los mismos archivos. Cuando un agente termina, la app te avisa con un mensaje «[Tutti]»: sigue con lo tuyo y lee el resultado con read_agent_output (wait_agent solo si no puedes avanzar sin él). Revisa siempre el resultado antes de darlo por bueno.

report_done es solo para trabajadores: úsala si la tarea te llegó de otro agente (con delegate_task) o de la app. Al acabarla llama a report_done: status \"done\" si la terminaste, \"blocked\" si necesitas una respuesta para seguir (explica cuál en summary) o \"failed\" si no pudiste hacerla; en summary, qué hiciste y si algo del criterio de terminado no se cumple. Sin report_done, quien te la pasó no sabe con certeza que acabaste. Si eres el líder o la tarea te la dio el usuario directamente, no la llames: contéstale a él.

Si mientras trabajas en una tarea delegada te falta información, pregunta con ask_leader en vez de suponer: la respuesta te llega escrita como «[Tutti] Respuesta…». Si te preguntan a ti (aviso «[Tutti] … pregunta»), contesta con answer_agent. ";
const NOTES_HINT: &str = "Las decisiones que afectan a otros agentes (nombres, contratos de API, formatos, convenciones) déjalas con post_note y lee las de los demás con read_notes antes de decidir algo parecido. ";
const UPDATES_HINT: &str = "Los avisos «[Tutti]» te llegan escritos cuando estás libre; si trabajas mucho rato seguido, consúltalos con get_updates.";

/// La pizarra compartida está apagada por defecto (`"agent_notes"` en los ajustes).
pub fn notes_enabled() -> bool {
    storage::setting("agent_notes") == Some(Value::Bool(true))
}

fn instructions(features: Features) -> String {
    let only = |on: bool, hint: &'static str| if on { hint } else { "" };
    [
        INSTRUCTIONS,
        only(features.roles, ROLES_HINT),
        only(features.powers, POWERS_HINT),
        DELEGATION_HINT,
        only(features.notes, NOTES_HINT),
        UPDATES_HINT,
    ]
    .concat()
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    let mut schema = json!({ "type": "object", "properties": properties });
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    json!({ "name": name, "description": description, "inputSchema": schema })
}

fn tools(features: Features) -> Vec<Value> {
    let string = |description: &str| json!({ "type": "string", "description": description });
    let integer = |description: &str| json!({ "type": "integer", "description": description });
    let all = vec![
        tool(
            "list_agents",
            "Lista los agentes abiertos (con id, modelo, nivel y si están ocupados) y los instalados que se pueden abrir, ambos con la lista de modelos que ofrece cada agente (available_models) para elegir a quién asignar cada tarea.",
            json!({}),
            &[],
        ),
        tool(
            "list_powers",
            "Powers instalados (nombre, descripción y palabras clave). Pasa la petición del usuario en \"task\" y los que encajan salen primero, con matches: true. Si uno encaja, cárgalo con use_power.",
            json!({ "task": string("La petición del usuario o la tarea que vas a hacer, con sus palabras.") }),
            &[],
        ),
        tool(
            "use_power",
            "Carga un Power cuando la tarea lo necesita: su guía, los archivos de steering y skills que trae y las herramientas de sus servidores MCP.",
            json!({ "name": string("Nombre del Power (de list_powers).") }),
            &["name"],
        ),
        tool(
            "list_roles",
            "Los roles del proyecto (carpeta roles de .tutti o .agents): nombre, título, especialidad, entregable, descripción, dificultad (low, medium, high), de qué roles depende (depends_on), y el agente y modelo que se le asignan. Úsalo para repartir el trabajo respetando el orden de las dependencias. No hace falta leer los archivos de los roles: aquí está todo.",
            json!({}),
            &[],
        ),
        tool(
            "assign_roles",
            "Asigna una tarea a cada rol (de list_roles) y las lanza en el orden de sus dependencias (depends_on): los que no dependen de nadie empiezan ya, cada uno con el agente y modelo de su rol, y el resto cuando terminan aquellos de los que dependen (reciben su resumen). Si un rol falla, los que dependen de él no se lanzan. Tutti te avisa con «[Tutti]» al avanzar y al terminar; consulta el estado con roles_status.",
            json!({ "tasks": { "type": "array", "description": "Una tarea por rol que participa.", "items": {
                "type": "object",
                "properties": { "role": string("Nombre del rol (de list_roles)."), "task": string("Lo que debe hacer ese rol, con el contexto necesario.") },
                "required": ["role", "task"] } } }),
            &["tasks"],
        ),
        tool(
            "roles_status",
            "El estado de los planes de roles lanzados con assign_roles: cada rol en espera, en curso, hecho, fallido o saltado, de qué espera y su resumen al terminar.",
            json!({}),
            &[],
        ),
        tool(
            "delegate_task",
            "Envía una tarea a otro agente. `agent` es el id de un agente abierto (p. ej. \"a2\") o el nombre de un agente instalado (p. ej. \"opencode\" o \"claude\"): si no hay uno libre, la app abre uno nuevo en su propio panel con la tarea ya cargada. Pasa `difficulty` para que la app revise la lista de agentes, compruebe su capacidad y asigne el más adecuado (con agent \"auto\" o sin `agent`); si el agente que pides no tiene capacidad suficiente, te lo rechaza y propone otro.",
            json!({
                "agent": string("Id de un agente abierto, nombre de uno instalado o \"auto\" (con difficulty) para que la app elija."),
                "difficulty": { "type": "string", "enum": ["easy", "medium", "hard"], "description": "Dificultad de la tarea: easy (mecánica), medium o hard (arquitectura, bugs sutiles)." },
                "model": string("Modelo concreto con el que debe trabajar el agente (uno de available_models de list_agents). Si el agente ya abierto usa otro, la app abre una instancia nueva con ese modelo. No todos los agentes lo permiten: la app te lo dice."),
                "force": { "type": "boolean", "description": "Mantener el agente pedido aunque no tenga capacidad suficiente." },
                "task": string("Instrucción completa y autosuficiente."),
                "new_instance": { "type": "boolean", "description": "Abrir uno nuevo aunque ya haya uno libre." },
            }),
            &["task"],
        ),
        tool(
            "report_done",
            "Solo para trabajadores: avisa del resultado de la tarea que te pasó otro agente (con delegate_task) o la app. Llámala al acabar esa tarea: así quien te la pasó sabe que terminaste y qué hiciste. No la uses para las tareas que te da el usuario directamente.",
            json!({
                "status": { "type": "string", "enum": ["done", "blocked", "failed"], "description": "done: terminada · blocked: necesitas una respuesta para seguir · failed: no se pudo hacer." },
                "summary": string("Qué hiciste y entregaste; si blocked, qué necesitas; si failed, por qué. Di si algo del criterio de terminado no se cumple."),
                "files_changed": { "type": "array", "items": { "type": "string" }, "description": "Archivos que creaste o editaste." },
            }),
            &["status", "summary"],
        ),
        tool(
            "ask_leader",
            "Pregunta algo a quien te pasó la tarea (el líder) sin darla por terminada. Te quedas esperando: la respuesta te llega escrita como «[Tutti] Respuesta…». Úsala en vez de suponer cuando te falte información.",
            json!({ "question": string("La pregunta, concreta y con el contexto necesario para contestarla.") }),
            &["question"],
        ),
        tool(
            "answer_agent",
            "Contesta a un agente que te preguntó con ask_leader o que se bloqueó (report_done con status blocked): sigue con su misma tarea y su contexto.",
            json!({ "agent_id": { "type": "string" }, "answer": { "type": "string" } }),
            &["agent_id", "answer"],
        ),
        tool(
            "post_note",
            "Deja una nota en la pizarra compartida del proyecto (.tutti/notes.md) para los demás agentes: decisiones que les afectan (nombres, contratos de API, formatos, convenciones). Breve y concreta.",
            json!({ "text": { "type": "string" } }),
            &["text"],
        ),
        tool(
            "read_notes",
            "Lee las últimas notas de la pizarra compartida del proyecto, con quién las dejó y cuándo.",
            json!({ "limit": integer("Cuántas (por defecto 30).") }),
            &[],
        ),
        tool(
            "get_updates",
            "Devuelve los avisos «[Tutti]» que tienes pendientes (tareas terminadas, preguntas, revisiones) y los da por entregados. La app te los escribe cuando estás libre; úsala si llevas mucho rato trabajando.",
            json!({}),
            &[],
        ),
        tool(
            "wait_agent",
            "Espera a que un agente termine (sin salida durante `quiet_seconds`) y devuelve las últimas líneas de su pantalla. Úsala solo si no puedes avanzar sin ese resultado: la app te avisa cuando un agente termina.",
            json!({
                "agent_id": { "type": "string" },
                "timeout_seconds": integer("Máximo a esperar (por defecto 120)."),
                "quiet_seconds": integer("Silencio que cuenta como terminado (5)."),
                "lines": integer("Cuántas líneas devolver (por defecto 80)."),
            }),
            &["agent_id"],
        ),
        tool(
            "read_agent_output",
            "Lee las últimas líneas de la pantalla de un agente y dice si sigue ocupado.",
            json!({ "agent_id": { "type": "string" }, "lines": integer("Cuántas líneas (por defecto 80).") }),
            &["agent_id"],
        ),
    ];
    all.into_iter()
        .filter(|t| features.offers(t["name"].as_str().unwrap_or_default()))
        .collect()
}

/// Algunos modelos mandan los argumentos como texto JSON: se aceptan igual.
fn arguments(raw: &Value) -> Value {
    let value = match raw {
        Value::String(text) => serde_json::from_str(text).unwrap_or_default(),
        other => other.clone(),
    };
    if value.is_object() { value } else { json!({}) }
}

/// Un mensaje JSON-RPC; `None` para las notificaciones.
pub fn handle(hub: &Hub, message: &Value, caller: &str) -> Option<Value> {
    hub.seen(caller);
    let id = message.get("id").filter(|id| !id.is_null())?;
    let params = &message["params"];
    let result = match message["method"].as_str().unwrap_or_default() {
        "initialize" => json!({
            "protocolVersion": params["protocolVersion"].as_str().unwrap_or(PROTOCOL),
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": server_info(), "instructions": instructions(hub.features(caller)) }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools(hub.features(caller)) }),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or_default();
            let known = TOOL_NAMES.contains(&name);
            let reply = if known && !hub.features(caller).offers(name) {
                Err(format!("{name} no está disponible en este proyecto.").into())
            } else {
                hub.call(name, &arguments(&params["arguments"]), caller)
            };
            let error = reply.is_err();
            let value = reply.unwrap_or_else(|e| e);
            let text = match value {
                Value::String(text) => text,
                other => serde_json::to_string_pretty(&other).unwrap_or_default(),
            };
            json!({ "content": [{ "type": "text", "text": text }], "isError": error })
        }
        method => {
            return Some(json!({ "jsonrpc": "2.0", "id": id,
                "error": { "code": -32601, "message": format!("método desconocido: {method}") } }));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

struct Request {
    method: String,
    path: String,
    authorization: String,
    length: usize,
    close: bool,
}

/// La línea de petición y las cabeceras; `None` al cerrarse la conexión o si no se entienden.
fn read_head(reader: &mut impl BufRead) -> Option<Request> {
    let mut reader = reader.take(MAX_HEADERS);
    let mut line = String::new();
    reader.read_line(&mut line).ok().filter(|&n| n > 0)?;
    let mut parts = line.split_whitespace();
    let mut request = Request {
        method: parts.next()?.to_owned(),
        path: parts.next()?.to_owned(),
        authorization: String::new(),
        length: 0,
        close: false,
    };
    loop {
        line.clear();
        reader.read_line(&mut line).ok().filter(|&n| n > 0)?;
        if line.trim().is_empty() {
            return Some(request);
        }
        let (name, value) = line.split_once(':')?;
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "authorization" => request.authorization = value.to_owned(),
            "content-length" => request.length = value.parse().ok()?,
            "connection" => request.close = value.eq_ignore_ascii_case("close"),
            _ => {}
        }
    }
}

fn respond(stream: &mut TcpStream, status: &str, body: &str, close: bool) -> bool {
    let connection = if close { "close" } else { "keep-alive" };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: {connection}\r\n\r\n",
        body.len()
    );
    stream.write_all(format!("{head}{body}").as_bytes()).is_ok() && !close
}

fn connection(hub: &Hub, mut stream: TcpStream) {
    let Ok(copy) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(copy);
    while let Some(request) = read_head(&mut reader) {
        // Sin la clave no se lee nada más.
        if request.authorization != format!("Bearer {}", hub.token()) {
            respond(
                &mut stream,
                "401 Unauthorized",
                r#"{"error":"unauthorized"}"#,
                true,
            );
            return;
        }
        if request.length > MAX_BODY {
            respond(
                &mut stream,
                "413 Content Too Large",
                r#"{"error":"too large"}"#,
                true,
            );
            return;
        }
        let mut body = vec![0; request.length];
        if reader.read_exact(&mut body).is_err() {
            return;
        }
        let close = request.close;
        let keep = match request.method.as_str() {
            // No hay canal de eventos del servidor.
            "GET" => respond(&mut stream, "405 Method Not Allowed", "", close),
            "DELETE" => respond(&mut stream, "200 OK", "", close),
            "POST" => answer(hub, &mut stream, &request.path, &body, close),
            _ => respond(&mut stream, "405 Method Not Allowed", "", close),
        };
        if !keep {
            return;
        }
    }
}

fn answer(hub: &Hub, stream: &mut TcpStream, path: &str, body: &[u8], close: bool) -> bool {
    // El último tramo de la ruta dice qué agente llama.
    let path = path.split('?').next().unwrap_or_default();
    let caller = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let Ok(data) = serde_json::from_slice::<Value>(body) else {
        return respond(
            stream,
            "400 Bad Request",
            r#"{"error":"invalid json"}"#,
            close,
        );
    };
    let reply = match &data {
        Value::Array(batch) => {
            let replies: Vec<Value> = batch
                .iter()
                .filter_map(|m| handle(hub, m, caller))
                .collect();
            (!replies.is_empty()).then_some(Value::Array(replies))
        }
        one => handle(hub, one, caller),
    };
    match reply {
        Some(value) => respond(stream, "200 OK", &value.to_string(), close),
        None => respond(stream, "202 Accepted", "", close),
    }
}

/// Abre el puerto y atiende en segundo plano mientras viva la app.
pub fn listen() -> std::io::Result<(TcpListener, u16)> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    Ok((listener, port))
}

pub fn serve(hub: Hub, listener: TcpListener) {
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let hub = hub.clone();
            // Un hilo por conexión: `wait_agent` puede tardar minutos.
            std::thread::spawn(move || connection(&hub, stream));
        }
    });
}

#[cfg(test)]
#[path = "../../../tests/functions/orchestra/server.rs"]
mod tests;
