//! Comparación línea a línea en dos columnas, con los tramos sin cambios plegados.

/// Número (desde 1) y texto de una línea.
pub type Side = (usize, String);

#[derive(Debug, PartialEq)]
pub enum Row {
    Same(Side, Side),
    /// Borrada, añadida o las dos (cambiada).
    Change(Option<Side>, Option<Side>),
    Fold(usize),
}

/// Si la tabla de coincidencias no cabe, el tramo se da por reemplazado.
const MAX_CELLS: usize = 4_000_000;

#[derive(Clone, Copy, PartialEq)]
enum Op {
    Same,
    Del,
    Add,
}

fn operations(a: &[&str], b: &[&str]) -> Vec<Op> {
    let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let end = a[start..]
        .iter()
        .rev()
        .zip(b[start..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (x, y) = (&a[start..a.len() - end], &b[start..b.len() - end]);
    let mut out = vec![Op::Same; start];
    if x.is_empty() || y.is_empty() || (x.len() + 1).saturating_mul(y.len() + 1) > MAX_CELLS {
        out.extend(std::iter::repeat_n(Op::Del, x.len()));
        out.extend(std::iter::repeat_n(Op::Add, y.len()));
    } else {
        // Tabla del mayor tramo común, de atrás hacia delante.
        let w = y.len() + 1;
        let mut t = vec![0u32; (x.len() + 1) * w];
        for i in (0..x.len()).rev() {
            for j in (0..y.len()).rev() {
                t[i * w + j] = if x[i] == y[j] {
                    t[(i + 1) * w + j + 1] + 1
                } else {
                    t[(i + 1) * w + j].max(t[i * w + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < x.len() && j < y.len() {
            if x[i] == y[j] {
                out.push(Op::Same);
                i += 1;
                j += 1;
            } else if t[(i + 1) * w + j] >= t[i * w + j + 1] {
                out.push(Op::Del);
                i += 1;
            } else {
                out.push(Op::Add);
                j += 1;
            }
        }
        out.extend(std::iter::repeat_n(Op::Del, x.len() - i));
        out.extend(std::iter::repeat_n(Op::Add, y.len() - j));
    }
    out.extend(std::iter::repeat_n(Op::Same, end));
    out
}

/// Las filas de la vista, con `CONTEXT` líneas iguales alrededor de cada cambio.
/// Vacío si no hay diferencias.
pub fn rows(before: &str, after: &str) -> Vec<Row> {
    const CONTEXT: usize = 3;
    let a: Vec<&str> = before.lines().collect();
    let b: Vec<&str> = after.lines().collect();
    let ops = operations(&a, &b);
    let mut all = Vec::new();
    let (mut i, mut j, mut k) = (0, 0, 0);
    while k < ops.len() {
        if ops[k] == Op::Same {
            all.push(Row::Same(
                (i + 1, a[i].to_owned()),
                (j + 1, b[j].to_owned()),
            ));
            i += 1;
            j += 1;
            k += 1;
            continue;
        }
        let (mut del, mut add) = (Vec::new(), Vec::new());
        while k < ops.len() && ops[k] != Op::Same {
            if ops[k] == Op::Del {
                del.push((i + 1, a[i].to_owned()));
                i += 1;
            } else {
                add.push((j + 1, b[j].to_owned()));
                j += 1;
            }
            k += 1;
        }
        // Lo borrado y lo añadido se emparejan fila a fila.
        let count = del.len().max(add.len());
        let (mut del, mut add) = (del.into_iter(), add.into_iter());
        all.extend((0..count).map(|_| Row::Change(del.next(), add.next())));
    }

    let mut keep = vec![false; all.len()];
    for (n, row) in all.iter().enumerate() {
        if matches!(row, Row::Change(..)) {
            let last = (n + CONTEXT).min(all.len() - 1);
            keep[n.saturating_sub(CONTEXT)..=last].fill(true);
        }
    }
    if !keep.contains(&true) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut hidden = 0;
    for (row, keep) in all.into_iter().zip(keep) {
        if !keep {
            hidden += 1;
            continue;
        }
        if hidden > 0 {
            out.push(Row::Fold(std::mem::take(&mut hidden)));
        }
        out.push(row);
    }
    if hidden > 0 {
        out.push(Row::Fold(hidden));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_are_paired_and_the_rest_folded() {
        let before = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
        let found = rows(before, "1\n2\n3\n4\n5\n6\n7\nocho\n9\nmás\n");
        assert_eq!(found[0], Row::Fold(4));
        assert!(found.contains(&Row::Change(
            Some((8, "8".into())),
            Some((8, "ocho".into()))
        )));
        assert_eq!(
            found.last(),
            Some(&Row::Change(None, Some((10, "más".into()))))
        );
        assert!(rows(before, before).is_empty());
        assert_eq!(rows("", "a").len(), 1);
    }
}
