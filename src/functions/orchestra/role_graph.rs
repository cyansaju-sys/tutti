//! Dónde va cada rol en el grafo de dependencias: como un organigrama, un rol queda debajo de
//! todo aquello de lo que depende y cada uno centrado sobre los que cuelgan de él.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::plan::Role;

#[derive(Debug)]
pub struct Node {
    pub id: String,
    pub title: String,
    pub agent: String,
    pub deps: Vec<String>,
    /// Fila, desde arriba.
    pub level: usize,
    /// Columna; puede quedar entre dos.
    pub slot: f32,
    /// Alguien depende de él, pero no existe como rol.
    pub missing: bool,
}

#[derive(Debug)]
pub struct Layout {
    pub nodes: Vec<Node>,
    pub columns: usize,
    pub rows: usize,
    /// Con un ciclo no hay un orden posible.
    pub cycles: bool,
}

struct Levels<'a> {
    deps: &'a BTreeMap<String, Vec<String>>,
    level: HashMap<String, usize>,
    visiting: HashSet<String>,
    cycles: bool,
}

impl Levels<'_> {
    fn of(&mut self, id: &str) -> usize {
        if let Some(&known) = self.level.get(id) {
            return known;
        }
        if !self.visiting.insert(id.to_owned()) {
            self.cycles = true;
            return 0;
        }
        let deps = self.deps.get(id).cloned().unwrap_or_default();
        let level = deps.iter().map(|d| self.of(d) + 1).max().unwrap_or(0);
        self.visiting.remove(id);
        self.level.insert(id.to_owned(), level);
        level
    }
}

fn place(
    id: &str,
    children: &HashMap<String, Vec<String>>,
    slots: &mut HashMap<String, f32>,
    next: &mut usize,
) {
    let kids = children.get(id).map_or(&[][..], Vec::as_slice);
    let slot = if kids.is_empty() {
        *next += 1;
        (*next - 1) as f32
    } else {
        for kid in kids {
            place(kid, children, slots, next);
        }
        (slots[&kids[0]] + slots[&kids[kids.len() - 1]]) / 2.0
    };
    slots.insert(id.to_owned(), slot);
}

pub fn layout(roles: &[Role]) -> Layout {
    let mut deps: BTreeMap<String, Vec<String>> = roles
        .iter()
        .map(|r| (r.name.clone(), r.depends_on.clone()))
        .collect();
    for d in roles.iter().flat_map(|r| &r.depends_on) {
        deps.entry(d.clone()).or_default();
    }
    let mut levels = Levels {
        deps: &deps,
        level: HashMap::new(),
        visiting: HashSet::new(),
        cycles: false,
    };
    for id in deps.keys() {
        levels.of(id);
    }
    let (level, cycles) = (levels.level, levels.cycles);

    let mut ids: Vec<&String> = deps.keys().collect();
    ids.sort_by_key(|id| level[*id]);
    // Cada rol cuelga de la más profunda de sus dependencias. Solo hacia arriba: así no hay bucles.
    let mut children: HashMap<String, Vec<String>> = HashMap::new();
    let mut hanging = HashSet::new();
    for &id in &ids {
        let parent = deps[id]
            .iter()
            .filter(|d| level[*d] < level[id])
            .max_by_key(|d| level[*d]);
        if let Some(parent) = parent {
            children.entry(parent.clone()).or_default().push(id.clone());
            hanging.insert(id);
        }
    }
    let mut slots = HashMap::new();
    let mut next = 0;
    for &id in ids.iter().filter(|id| !hanging.contains(*id)) {
        place(id, &children, &mut slots, &mut next);
    }

    let nodes: Vec<Node> = ids
        .iter()
        .map(|&id| {
            let role = roles.iter().find(|r| &r.name == id);
            Node {
                id: id.clone(),
                title: role.map_or_else(|| id.clone(), |r| r.title.clone()),
                agent: role.map(|r| r.agent.clone()).unwrap_or_default(),
                deps: deps[id].clone(),
                level: level[id],
                slot: slots.get(id).copied().unwrap_or(0.0),
                missing: role.is_none(),
            }
        })
        .collect();
    Layout {
        columns: next.max(1),
        rows: nodes.iter().map(|n| n.level + 1).max().unwrap_or(0),
        nodes,
        cycles,
    }
}

#[cfg(test)]
#[path = "../../../tests/functions/orchestra/role_graph.rs"]
mod tests;
