//! Tiap jalur menunggu satu hash induk. Hanya baris yang sudah dilalui yang
//! menentukan posisinya, sehingga halaman berikutnya tidak menggeser grafik.

use std::{
    collections::{BTreeSet, HashMap},
    ops::Range,
};

use gpui_kit::{
    App, Bounds, IntoElement, PathBuilder, Styled as _, canvas, component::ActiveTheme as _, fill,
    point, px, size,
};

use super::HistoryRow;
use crate::components::ROW;

const STEP: f32 = 12.;
// Sisakan ruang untuk judul dan label branch pada jendela kecil.
pub(super) const VISIBLE: usize = 10;

#[derive(Debug, PartialEq)]
pub(in crate::app) struct Graph {
    // Rentang baris yang dilintasi tiap jalur, di luar baris simpulnya.
    // Dengan begitu memori mengikuti jumlah sisi, bukan lebar kali tinggi.
    spans: Vec<Vec<Range<usize>>>,
    lines: Vec<Line>,
}

#[derive(Clone, Debug, PartialEq)]
struct Line {
    node: Option<usize>,
    incoming: bool,
    parents: Vec<usize>,
}

impl Graph {
    pub(in crate::app) fn new(rows: &[HistoryRow]) -> Self {
        let mut lanes = HashMap::new();
        let mut free = BTreeSet::new();
        let mut width = 0;
        let mut spans: Vec<Vec<Range<usize>>> = Vec::new();
        let mut lines = Vec::with_capacity(rows.len());
        for (index, row) in rows.iter().enumerate() {
            let mut line = Line {
                node: None,
                incoming: false,
                parents: Vec::new(),
            };
            if let HistoryRow::Commit(commit) = row {
                let found = lanes.remove(commit.oid.as_str());
                let here = found.unwrap_or_else(|| allocate(&mut free, &mut width));
                line.node = Some(here);
                line.incoming = found.is_some();
                if line.incoming {
                    spans[here].last_mut().expect("active lane").end = index;
                }
                free.insert(here);
                for (ix, parent) in commit.parents.iter().enumerate() {
                    let lane = *lanes.entry(parent.as_str()).or_insert_with(|| {
                        let lane = if ix == 0 && free.remove(&here) {
                            here
                        } else {
                            allocate(&mut free, &mut width)
                        };
                        spans.resize_with(width, Vec::new);
                        spans[lane].push(index + 1..rows.len());
                        lane
                    });
                    line.parents.push(lane);
                }
            }
            lines.push(line);
        }
        spans.resize_with(width, Vec::new);
        Self { spans, lines }
    }

    pub(super) fn width(&self) -> usize {
        self.spans.len()
    }

    fn crosses(&self, lane: usize, row: usize) -> bool {
        let ranges = &self.spans[lane];
        let next = ranges.partition_point(|span| span.end <= row);
        ranges.get(next).is_some_and(|span| span.contains(&row))
    }

    pub(super) fn draw(&self, index: usize, start: usize, cx: &App) -> impl IntoElement {
        let line = self.lines[index].clone();
        let end = self.width().min(start + VISIBLE);
        let through = (start..end)
            .filter(|&lane| self.crosses(lane, index))
            .collect::<Vec<_>>();
        let theme = cx.theme();
        let colors = [
            theme.info,
            theme.success,
            theme.warning,
            theme.muted_foreground,
        ];
        let background = theme.background;
        let width = end - start;
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let top = bounds.top();
                let bottom = bounds.bottom();
                let middle = bounds.center().y;
                let x = |lane: usize| {
                    if lane < start {
                        bounds.left()
                    } else if lane >= end {
                        bounds.right()
                    } else {
                        bounds.left() + px(((lane - start) as f32 + 0.5) * STEP)
                    }
                };
                let color = |lane: usize| colors[lane % colors.len()];
                // Satu path per warna, termasuk jalur yang melintasi judul tanggal.
                for (i, ink) in colors.into_iter().enumerate() {
                    let mut path = PathBuilder::stroke(px(1.7));
                    let mut used = false;
                    for &lane in &through {
                        if lane % colors.len() == i {
                            path.move_to(point(x(lane), top));
                            path.line_to(point(x(lane), bottom));
                            used = true;
                        }
                    }
                    if let Some(here) = line.node {
                        let center = point(x(here), middle);
                        if !(start..end).contains(&here) && here % colors.len() == i {
                            // Panah di tepi menunjukkan arah simpul di luar tampilan.
                            let offset = if here < start { px(4.) } else { px(-4.) };
                            path.move_to(point(x(here) + offset, middle - px(4.)));
                            path.line_to(center);
                            path.line_to(point(x(here) + offset, middle + px(4.)));
                            used = true;
                        } else if line.incoming && here % colors.len() == i {
                            path.move_to(point(x(here), top));
                            path.line_to(center);
                            used = true;
                        }
                        for &to in &line.parents {
                            if to % colors.len() != i
                                || (here < start && to < start)
                                || (here >= end && to >= end)
                            {
                                continue;
                            }
                            path.move_to(center);
                            path.cubic_bezier_to(
                                point(x(to), bottom),
                                point(x(here), middle + px(6.)),
                                point(x(to), bottom - px(6.)),
                            );
                            used = true;
                        }
                    }
                    if used && let Ok(path) = path.build() {
                        window.paint_path(path, ink);
                    }
                }
                if let Some(here) = line.node.filter(|lane| (start..end).contains(lane)) {
                    let merge = line.parents.len() > 1;
                    let radius = px(if merge { 5. } else { 4. });
                    let bounds = Bounds::new(
                        point(x(here) - radius, middle - radius),
                        size(radius * 2., radius * 2.),
                    );
                    let ink = color(here);
                    window.paint_quad(
                        fill(bounds, if merge { background } else { ink })
                            .corner_radii(radius)
                            .border_widths(px(2.))
                            .border_color(ink),
                    );
                }
            },
        )
        .flex_none()
        .h(px(ROW))
        .w(px(width as f32 * STEP))
    }
}

fn allocate(free: &mut BTreeSet<usize>, width: &mut usize) -> usize {
    free.pop_first().unwrap_or_else(|| {
        *width += 1;
        *width - 1
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gitok_core::Commit;

    fn node(oid: &str, parents: &[&str]) -> HistoryRow {
        HistoryRow::Commit(Commit {
            oid: oid.into(),
            parents: parents.iter().map(|s| s.to_string()).collect(),
            author: String::new(),
            day: String::new(),
            committed_at: 0,
            time: String::new(),
            refs: Vec::new(),
            subject: String::new(),
        })
    }

    #[test]
    fn loading_older_commits_keeps_merge_lanes_across_dates() {
        let rows = [
            node("merge", &["main", "side"]),
            node("side", &["base"]),
            HistoryRow::Day("yesterday".into()),
            node("main", &["base"]),
            node("base", &[]),
        ];
        let first = Graph::new(&rows[..2]);
        let full = Graph::new(&rows);
        assert_eq!(first.lines, full.lines[..2]);
        assert_eq!(full.lines[0].parents, [0, 1]);
        assert_eq!(full.lines[1].node, Some(1));
        assert!(full.crosses(0, 2) && full.crosses(1, 2));
        assert_eq!(full.lines[3].parents, [1]);
        assert_eq!(full.lines[4].node, Some(1));
        assert!(full.lines[4].parents.is_empty());
    }

    #[test]
    fn wide_merges_preserve_every_lane_when_a_column_is_reused() {
        let parents = (0..VISIBLE + 3).map(|i| i.to_string()).collect::<Vec<_>>();
        let refs = parents.iter().map(String::as_str).collect::<Vec<_>>();
        let rows = [
            node("merge", &refs),
            node(refs[VISIBLE], &[]),
            node("another", &["new"]),
            HistoryRow::More,
        ];
        let graph = Graph::new(&rows);
        assert_eq!(graph.width(), parents.len());
        assert_eq!(graph.lines[2].node, Some(VISIBLE));
        assert!(!graph.crosses(VISIBLE, 1));
        assert!(graph.crosses(VISIBLE + 1, 1));
        assert!(graph.crosses(VISIBLE, 3));
        assert!(graph.crosses(VISIBLE + 1, 3));
    }

    #[test]
    fn independent_heads_and_octopus_merges_share_the_same_ancestor() {
        let graph = Graph::new(&[
            node("one", &["a", "b", "c"]),
            node("two", &["b"]),
            node("b", &[]),
            node("three", &["a"]),
            node("c", &["a"]),
            node("a", &[]),
        ]);
        assert_eq!(graph.width(), 4);
        assert_eq!(graph.lines[0].parents, [0, 1, 2]);
        assert!(!graph.lines[1].incoming);
        assert_eq!(graph.lines[1].parents, [1]);
        assert_eq!(graph.lines[3].node, Some(1));
        assert!((0..graph.width()).all(|lane| !graph.crosses(lane, 5)));
    }
}
