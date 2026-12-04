//! Qué agentes se ven y dónde, con las reglas de la app anterior. Solo maneja identificadores.

use eframe::egui::{Rect, pos2};

/// Hasta 3 en horizontal y 2 en vertical.
pub const MAX_VISIBLE: usize = 6;

pub struct Layout {
    /// Todos, en el orden en que se abrieron.
    pub ids: Vec<u32>,
    pub active: Option<u32>,
    /// Los que se ven además del activo.
    split: Vec<u32>,
    /// Cuántos huecos tiene la vista.
    want: usize,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            ids: Vec::new(),
            active: None,
            split: Vec::new(),
            want: 1,
        }
    }
}

impl Layout {
    /// El que tiene el protagonismo: el activo o, si no está, el último.
    pub fn current(&self) -> Option<u32> {
        self.active
            .filter(|id| self.ids.contains(id))
            .or_else(|| self.ids.last().copied())
    }

    /// Los que se ven, en el orden de la lista.
    pub fn visible(&self) -> Vec<u32> {
        let current = self.current();
        self.ids
            .iter()
            .copied()
            .filter(|id| Some(*id) == current || self.split.contains(id))
            .collect()
    }

    /// Huecos libres de la vista dividida: piden elegir un agente.
    pub fn slots(&self) -> usize {
        self.want.saturating_sub(self.visible().len())
    }

    /// El agente nuevo se suma a la cuadrícula (o llena un hueco). No admite más de 6: de eso se
    /// encargan los grupos.
    pub fn open(&mut self, id: u32) {
        let shown = self.visible();
        self.want = self.want.max(shown.len() + 1).min(MAX_VISIBLE);
        self.split = shown;
        self.ids.push(id);
        self.active = Some(id);
    }

    pub fn close(&mut self, id: u32) {
        let was_shown =
            self.ids.contains(&id) && (self.active == Some(id) || self.split.contains(&id));
        self.ids.retain(|&x| x != id);
        self.split.retain(|&x| x != id);
        if self.active == Some(id) {
            self.active = self.ids.last().copied();
        }
        if was_shown {
            self.want = self.want.saturating_sub(1).max(1);
        }
    }

    /// Cierra un hueco vacío; `false` si no había.
    pub fn close_slot(&mut self) -> bool {
        if self.ids.is_empty() || self.slots() == 0 {
            return false;
        }
        self.want -= 1;
        true
    }

    /// Muestra `n` a la vez: el activo y los siguientes de la lista; lo que falte queda en hueco.
    pub fn show_many(&mut self, n: usize) {
        self.want = n.clamp(1, MAX_VISIBLE);
        let len = self.ids.len();
        let from = self
            .current()
            .and_then(|c| self.ids.iter().position(|&x| x == c))
            .unwrap_or(0);
        self.split = (1..self.want.min(len))
            .map(|k| self.ids[(from + k) % len])
            .collect();
    }

    /// Selecciona uno. Si ya se veía, los demás no cambian; si no, ocupa el sitio del activo.
    pub fn focus(&mut self, id: u32) {
        if let Some(previous) = self.active.filter(|p| self.ids.contains(p)) {
            for shown in &mut self.split {
                if *shown == id {
                    *shown = previous;
                }
            }
        }
        self.active = Some(id);
    }
}

/// Grupos de hasta 6 agentes; se ve uno cada vez. Siempre hay al menos uno, aunque esté vacío.
pub struct Groups {
    list: Vec<Layout>,
    current: usize,
}

impl Default for Groups {
    fn default() -> Self {
        Self {
            list: vec![Layout::default()],
            current: 0,
        }
    }
}

impl Groups {
    pub fn layout(&self) -> &Layout {
        &self.list[self.current]
    }

    pub fn layout_mut(&mut self) -> &mut Layout {
        &mut self.list[self.current]
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn index(&self) -> usize {
        self.current
    }

    /// Va al grupo que se esté viendo; si está lleno, al último con sitio o a uno nuevo.
    pub fn open(&mut self, id: u32) {
        let room = |l: &Layout| l.ids.len() < MAX_VISIBLE;
        if !room(self.layout()) {
            self.current = match self.list.iter().rposition(room) {
                Some(i) => i,
                None => {
                    self.list.push(Layout::default());
                    self.list.len() - 1
                }
            };
        }
        self.layout_mut().open(id);
    }

    /// Cierra el agente; un grupo que se queda vacío desaparece.
    pub fn close(&mut self, id: u32) {
        let Some(at) = self.list.iter().position(|l| l.ids.contains(&id)) else {
            return;
        };
        self.list[at].close(id);
        if self.list[at].ids.is_empty() && self.list.len() > 1 {
            self.list.remove(at);
            if self.current > at || self.current >= self.list.len() {
                self.current -= 1;
            }
        }
    }

    pub fn show_group(&mut self, index: usize) {
        self.current = index.min(self.list.len() - 1);
    }

    /// Selecciona un agente, esté en el grupo que esté.
    pub fn focus(&mut self, id: u32) {
        if let Some(at) = self.list.iter().position(|l| l.ids.contains(&id)) {
            self.current = at;
            self.layout_mut().focus(id);
        }
    }

    /// El siguiente (o anterior) agente, recorriendo todos los grupos.
    pub fn neighbour(&self, forward: bool) -> Option<u32> {
        let all: Vec<u32> = self.list.iter().flat_map(|l| l.ids.clone()).collect();
        let at = all
            .iter()
            .position(|&x| Some(x) == self.layout().current())?;
        let step = if forward { 1 } else { all.len() - 1 };
        Some(all[(at + step) % all.len()])
    }
}

/// Las celdas para `count` paneles: hasta 3 por fila (4 van en 2×2) y la última fila reparte todo
/// el ancho entre los suyos.
pub fn grid(area: Rect, count: usize, gap: f32) -> Vec<Rect> {
    let count = count.max(1);
    let cols = match count {
        1..=3 => count,
        4 => 2,
        _ => 3,
    };
    let rows = count.div_ceil(cols);
    let height = (area.height() - gap * (rows - 1) as f32) / rows as f32;
    (0..count)
        .map(|i| {
            let row = i / cols;
            let in_row = if row + 1 < rows {
                cols
            } else {
                count - cols * (rows - 1)
            };
            let width = (area.width() - gap * (in_row - 1) as f32) / in_row as f32;
            let min = pos2(
                area.left() + (i - row * cols) as f32 * (width + gap),
                area.top() + row as f32 * (height + gap),
            );
            Rect::from_min_size(min, eframe::egui::vec2(width, height))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    fn with(n: u32) -> Layout {
        let mut layout = Layout::default();
        (1..=n).for_each(|id| layout.open(id));
        layout
    }

    #[test]
    fn the_seventh_agent_starts_another_group() {
        assert_eq!(with(3).visible(), [1, 2, 3]);
        let mut groups = Groups::default();
        (1..=7).for_each(|id| groups.open(id));
        assert_eq!((groups.len(), groups.index()), (2, 1));
        assert_eq!(groups.layout().visible(), [7]);
        assert_eq!(groups.neighbour(true), Some(1));
        groups.focus(2);
        assert_eq!((groups.index(), groups.layout().visible().len()), (0, 6));
        // Con el primero lleno, el siguiente va al que tiene sitio.
        groups.open(8);
        assert_eq!(groups.layout().visible(), [7, 8]);
        groups.close(7);
        groups.close(8);
        assert_eq!((groups.len(), groups.index()), (1, 0));
        (1..=6).for_each(|id| groups.close(id));
        assert_eq!((groups.len(), groups.layout().current()), (1, None));
    }

    #[test]
    fn splitting_leaves_slots_that_can_be_closed() {
        let mut layout = with(2);
        layout.show_many(4);
        assert_eq!((layout.visible().len(), layout.slots()), (2, 2));
        layout.open(3);
        assert_eq!((layout.visible().len(), layout.slots()), (3, 1));
        assert!(layout.close_slot());
        assert!(!layout.close_slot());
        layout.close(3);
        assert_eq!((layout.visible(), layout.slots()), (vec![1, 2], 0));
        layout.show_many(1);
        assert_eq!(layout.visible().len(), 1);
        layout.show_many(99);
        assert_eq!(layout.slots(), 4);
    }

    #[test]
    fn the_last_row_takes_the_whole_width() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 400.0));
        let sizes = |n| -> Vec<(f32, f32)> {
            grid(area, n, 0.0)
                .iter()
                .map(|r| (r.width(), r.height()))
                .collect()
        };
        assert_eq!(sizes(3), [(200.0, 400.0); 3]);
        assert_eq!(sizes(4), [(300.0, 200.0); 4]);
        assert_eq!(
            sizes(5)[2..],
            [(200.0, 200.0), (300.0, 200.0), (300.0, 200.0)]
        );
        assert_eq!(sizes(6), [(200.0, 200.0); 6]);
    }
}
