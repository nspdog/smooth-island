//! The pinned grid in Start. Folder ids survive a rename, a move and changes to shortcuts.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StartPins(pub Vec<Pin>);

/// An app is still a string, so old lists of ids work as they are.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Pin {
    App(String),
    Folder(Folder),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Folder {
    pub id: u32,
    pub name: String,
    pub apps: Vec<String>,
}

/// A drag refers to an item, never to its position in a list that may change under the pointer.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Tile {
    App(String),
    Folder(u32),
}

/// Sizes are stored in quarter cells. Solve the layout in integers so that the
/// rightmost edge is exact even at fractional DPI or after several reflows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    #[default]
    Normal,
    Medium,
    Large,
}

impl Size {
    pub const ALL: [Self; 3] = [Self::Normal, Self::Medium, Self::Large];

    pub fn units(self) -> usize {
        match self {
            Self::Normal => 4,
            Self::Medium => 6,
            Self::Large => 7,
        }
    }

    pub fn percent(self) -> usize {
        25 * self.units()
    }
}

/// A manual break follows the first tile of the row. The column is counted
/// from the leading edge and clamped at layout time, never in the saved file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowStart {
    pub tile: Tile,
    pub column: usize,
}

/// A pin explicitly placed within a row. Counting rows, rather than storing
/// pixel offsets, lets the line above grow or shrink with its contents.
/// Columns share the quarter-cell units used by Size.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    pub tile: Tile,
    pub row: usize,
    pub column: usize,
}

#[derive(Clone, Debug)]
pub enum RowEdit {
    Break(Tile, Option<usize>),
    Slots(Vec<Slot>),
}

#[derive(Default, Debug)]
pub struct Grid {
    pub cells: Vec<(usize, usize, usize)>,
    pub height: usize,
    pub breaks: Vec<usize>,
    /// Top of each row, including intentionally empty ones.
    pub tops: Vec<usize>,
    pub anchored: bool,
    width: usize,
}

impl Grid {
    pub fn pack(cols: usize, pins: impl IntoIterator<Item = (Size, Option<usize>)>) -> Self {
        Self::arrange(cols, pins.into_iter().map(|(size, column)| (size, column, None)))
    }

    /// The order of the pins is the reading order. Explicit slots keep their
    /// horizontal gaps when possible. A temporarily narrower window or larger
    /// neighbour shifts conflicting cells without changing the saved layout.
    pub fn arrange<'a>(cols: usize, pins: impl IntoIterator<Item = (Size, Option<usize>, Option<&'a Slot>)>) -> Self {
        let width = cols.max(1) * 4;
        let mut grid = Self { width, tops: vec![0], ..Self::default() };
        let mut x = 0;
        for (size, column, slot) in pins {
            let span = size.units().min(width);
            let current = grid.tops.len() - 1;
            let (row, desired) = if let Some(slot) = slot {
                grid.anchored = true;
                // Do not allocate an unbounded scroll area for a corrupt row.
                (slot.row.min(grid.cells.len() + 32), slot.column)
            } else if let Some(col) = column {
                (current + 1, col.saturating_mul(4))
            } else {
                (current, 0)
            };
            if row > current {
                grid.breaks.push(grid.cells.len());
                for _ in current..row {
                    grid.tops.push(grid.height.max(grid.tops.last().unwrap() + 4));
                }
                x = 0;
            } else if x + span > width {
                x = 0;
                grid.tops.push(grid.height);
            }
            x = x.max(desired.min(width - span));
            let y = *grid.tops.last().unwrap();
            grid.cells.push((x, y, span));
            grid.height = grid.height.max(y + span);
            x += span;
        }
        grid
    }

    pub fn positions(&self, tiles: &[Tile]) -> Vec<Slot> {
        tiles
            .iter()
            .zip(&self.cells)
            .map(|(tile, &(column, y, _))| {
                let row = self.tops.partition_point(|&top| top < y);
                Slot { tile: tile.clone(), row, column }
            })
            .collect()
    }

    /// First try the adjacent free cell, even when no neighbour is pinned.
    /// If blocked, keyboard reordering falls back to the existing reading order.
    pub fn step(&self, from: usize, dx: isize, dy: isize) -> Option<Zone> {
        let &(x, y, span) = self.cells.get(from)?;
        let here = self.tops.partition_point(|&top| top < y);
        let row = here.checked_add_signed(dy)?;
        let col = x.saturating_add_signed(4 * dx).min(self.width - span);
        if (row, col) == (here, x) {
            return None;
        }
        if let Some(&top) = self.tops.get(row) {
            if self.cells.iter().enumerate().any(|(i, &(left, line, side))| i != from && line == top && left < col + span && left + side > col) {
                return None;
            }
        } else if here > 0 && self.cells.iter().filter(|c| c.1 == y).count() == 1 {
            // Do not keep inserting empty rows below the last lone pin.
            return None;
        }
        Some(Zone::Free(row, col))
    }

    /// Ctrl+Up/Down goes to the closest column of the preceding or following row.
    pub fn vertical(&self, from: usize, down: bool) -> isize {
        let Some(&(x, y, span)) = self.cells.get(from) else { return 0 };
        let candidates = self.cells.iter().enumerate().filter(|&(_, &(_, row, _))| if down { row > y } else { row < y });
        candidates.min_by_key(|&(_, &(col, row, n))| (row.abs_diff(y), (2 * x + span).abs_diff(2 * col + n))).map_or(0, |(i, _)| i as isize - from as isize)
    }
}

/// Three detents, with a quiet band either side of each boundary. Travel is
/// measured relative to the original corner rather than the animated layer.
pub fn resized(original: Size, current: Size, dx: f32, dy: f32) -> Size {
    let displacement = (dx + dy) * 0.5;
    let projected = |s: Size| (s.units() as f32 - 4.0) * 17.0;
    let edge = |a: Size, b: Size| (projected(a) + projected(b)) * 0.5 + if current.units() <= a.units() { 3.0 } else { -3.0 };
    let extent = projected(original) + displacement;
    if extent > edge(Size::Medium, Size::Large) {
        Size::Large
    } else if extent > edge(Size::Normal, Size::Medium) {
        Size::Medium
    } else {
        Size::Normal
    }
}

/// A boundary before the given slot, or the shortcut at that slot in the displayed grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Between(usize),
    Below(usize),
    Free(usize, usize),
    Over(usize),
}

impl Zone {
    /// Fractions of the cell width and height. Leave the gutters free for insertion.
    pub fn at(slot: usize, x: f32, y: f32) -> Self {
        // The icon sits a little above the centre. Leave the label, the
        // handle and the horizontal gutters available for reordering.
        if (0.24..=0.76).contains(&x) && (0.13..=0.72).contains(&y) {
            Self::Over(slot)
        } else {
            Self::Between(slot + usize::from(x > 0.5))
        }
    }
}

/// Indices in a target refer to the unmodified grid, even while the neighbours slide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Cancel,
    Insert,
    NewRow(usize),
    Free(usize, usize),
    Wait(usize),
    Group(usize),
    Out,
}

pub struct Drag {
    pub folder: Option<u32>,
    pub tiles: Vec<Tile>,
    pub from: usize,
    pub gap: usize,
    pub target: Target,
    /// Keep the gap's row still while hovering over another app, just as
    /// the slot is kept still until an insertion or a cancellation.
    gap_target: Target,
    /// Snapshot before any insertion previews. Crossing a neighbour on the
    /// way to an empty slot must not turn its temporary slide into a move.
    home: Vec<Slot>,
    anchored: bool,
}

impl Drag {
    pub fn new(pins: &StartPins, folder: Option<u32>, pin: &Tile) -> Option<Self> {
        let tiles = pins.tiles(folder)?;
        let from = tiles.iter().position(|t| t == pin)?;
        Some(Self { folder, tiles, from, gap: from, target: Target::Cancel, gap_target: Target::Cancel, home: vec![], anchored: false })
    }

    pub fn on_grid(&mut self, grid: &Grid) {
        if self.folder.is_none() && grid.cells.len() == self.tiles.len() {
            self.home = grid.positions(&self.tiles);
            self.anchored = grid.anchored || !grid.breaks.is_empty();
        }
    }

    /// The held tile leaves a hole. All intervening tiles move one place towards its old position.
    pub fn position(&self, i: usize) -> usize {
        if i == self.from {
            return self.gap;
        }
        let compact = i - usize::from(i > self.from);
        compact + usize::from(compact >= self.gap)
    }

    /// The edges of each cell and the space between cells are insertion points.
    /// Keep a potential group under the pointer until it is armed or the pointer leaves.
    pub fn aim(&mut self, zone: Option<Zone>, outside_folder: bool) {
        self.place(zone, outside_folder);
        if !matches!(self.target, Target::Wait(_) | Target::Group(_)) {
            self.gap_target = self.target;
        }
    }

    fn place(&mut self, zone: Option<Zone>, outside_folder: bool) {
        let slot = match zone {
            None => {
                self.target = if self.folder.is_some() && outside_folder { Target::Out } else { Target::Cancel };
                self.gap = self.from;
                return;
            }
            Some(Zone::Below(column)) if self.folder.is_none() => {
                self.gap = self.tiles.len() - 1;
                self.target = Target::NewRow(column);
                return;
            }
            Some(Zone::Below(_)) => self.tiles.len() - 1,
            Some(Zone::Free(row, column)) if !self.home.is_empty() => {
                self.gap = self.home.iter().enumerate().filter(|(i, s)| *i != self.from && (s.row, s.column) < (row, column)).count();
                self.target = Target::Free(row, column);
                return;
            }
            Some(Zone::Free(..)) => return,
            Some(Zone::Between(edge)) => edge - usize::from(edge > self.gap),
            Some(Zone::Over(slot)) if slot == self.gap => {
                self.target = self.gap_target;
                return;
            }
            Some(Zone::Over(slot)) => {
                if slot != self.gap && slot < self.tiles.len() && self.folder.is_none() && matches!(self.tiles[self.from], Tile::App(_)) {
                    let compact = slot - usize::from(slot > self.gap);
                    let i = compact + usize::from(compact >= self.from);
                    self.target = if matches!(self.tiles[i], Tile::Folder(_)) || self.target == Target::Group(i) { Target::Group(i) } else { Target::Wait(i) };
                    return;
                }
                slot
            }
        };
        self.gap = slot.min(self.tiles.len() - 1);
        self.target = Target::Insert;
    }

    /// A folder takes the destination's position even when the previous
    /// arrangement was automatic. Its source alone leaves a hole.
    pub fn row_edit(&self) -> Option<RowEdit> {
        if matches!(self.target, Target::Wait(_) | Target::Group(_)) {
            if self.home.is_empty() {
                return None;
            }
            let mut slots = self.home.clone();
            slots.remove(self.from);
            return Some(RowEdit::Slots(slots));
        }
        self.preview_row()
    }

    pub fn preview_row(&self) -> Option<RowEdit> {
        if self.folder.is_some() {
            return None;
        }
        let tile = &self.tiles[self.from];
        let (row, column) = match self.gap_target {
            Target::Free(row, col) => (row, col),
            Target::NewRow(col) => {
                let Some(last) = self.home.last() else { return Some(RowEdit::Break(tile.clone(), Some(col))) };
                (last.row + 1, col.saturating_mul(4))
            }
            Target::Insert if self.anchored => {
                let mut slots = self.home.clone();
                for (i, tile) in self.tiles.iter().enumerate() {
                    slots[self.position(i)].tile.clone_from(tile);
                }
                return Some(RowEdit::Slots(slots));
            }
            Target::Insert => return Some(RowEdit::Break(tile.clone(), None)),
            _ => return None,
        };
        let mut slots = self.home.clone();
        let held = slots.remove(self.from);
        slots.insert(self.gap, Slot { row, column, ..held });
        Some(RowEdit::Slots(slots))
    }

    pub fn preview(&self, i: usize) -> Option<&str> {
        match &self.tiles[self.from] {
            Tile::App(id) if self.target == Target::Group(i) => Some(id),
            _ => None,
        }
    }

    pub fn arm(&mut self) {
        if let Target::Wait(i) = self.target {
            self.target = Target::Group(i);
        }
    }

    pub fn finish(self, pins: &mut StartPins, name: &str) -> bool {
        // The app index may have refreshed while the button was down.
        if pins.tiles(self.folder).as_ref() != Some(&self.tiles) {
            return false;
        }
        match self.target {
            Target::Cancel => false,
            Target::Out => match (self.folder, &self.tiles[self.from]) {
                (Some(id), Tile::App(app)) => pins.move_out(id, app),
                _ => false,
            },
            // The timer only delays the animated preview on the way across
            // the grid. A drop in the icon's centre always groups.
            Target::Wait(i) | Target::Group(i) => pins.group(&self.tiles[self.from], &self.tiles[i], name),
            Target::Insert | Target::NewRow(_) | Target::Free(..) => pins.shift(self.folder, &self.tiles[self.from], self.gap as isize - self.from as isize),
        }
    }
}

impl Pin {
    fn matches(&self, tile: &Tile) -> bool {
        match (self, tile) {
            (Pin::App(a), Tile::App(b)) => a == b,
            (Pin::Folder(f), Tile::Folder(id)) => f.id == *id,
            _ => false,
        }
    }
}

impl StartPins {
    pub fn from_bar(ids: &[String]) -> Self {
        Self(ids.iter().cloned().map(Pin::App).collect())
    }

    pub fn folder(&self, id: u32) -> Option<&Folder> {
        self.folders().find(|f| f.id == id)
    }

    fn folder_mut(&mut self, id: u32) -> Option<&mut Folder> {
        self.0.iter_mut().find_map(|p| match p {
            Pin::Folder(f) if f.id == id => Some(f),
            _ => None,
        })
    }

    pub fn contains(&self, id: &str) -> bool {
        self.0.iter().any(|p| match p {
            Pin::App(a) => a == id,
            Pin::Folder(f) => f.apps.iter().any(|a| a == id),
        })
    }

    pub fn set_pin(&mut self, id: &str, on: bool) {
        if on {
            if !self.contains(id) {
                self.0.push(Pin::App(id.into()));
            }
        } else {
            self.0.retain_mut(|p| match p {
                Pin::App(a) => a != id,
                Pin::Folder(f) => {
                    f.apps.retain(|a| a != id);
                    true
                }
            });
            self.dissolve();
        }
    }

    /// Move a tile by some places, up to the end of the grid.
    pub fn shift(&mut self, folder: Option<u32>, tile: &Tile, by: isize) -> bool {
        let Some((n, from)) = self.tiles(folder).and_then(|t| Some((t.len(), t.iter().position(|t| t == tile)?))) else { return false };
        let to = from.saturating_add_signed(by).min(n - 1);
        match folder.map(|id| self.folder_mut(id)) {
            None => crate::layout::move_item(&mut self.0, from, to),
            Some(Some(f)) => crate::layout::move_item(&mut f.apps, from, to),
            Some(None) => return false,
        }
        from != to
    }
    /// The app next to this one in the grid, for a folder of the two.
    pub fn neighbour(&self, id: &str) -> Option<&str> {
        let at = self.0.iter().position(|p| p.matches(&Tile::App(id.into())))?;
        [Some(at + 1), at.checked_sub(1)].into_iter().flatten().find_map(|i| match self.0.get(i)? {
            Pin::App(a) => Some(a.as_str()),
            Pin::Folder(_) => None,
        })
    }
    pub fn folders(&self) -> impl Iterator<Item = &Folder> {
        self.0.iter().filter_map(|p| match p {
            Pin::Folder(f) => Some(f),
            Pin::App(_) => None,
        })
    }

    /// A folder with a single app in it is only in the way, and one with none even more.
    fn dissolve(&mut self) {
        for p in &mut self.0 {
            if let Pin::Folder(f) = p {
                if f.apps.len() == 1 {
                    *p = Pin::App(f.apps.remove(0));
                }
            }
        }
        self.0.retain(|p| !matches!(p, Pin::Folder(f) if f.apps.is_empty()));
    }

    pub fn tiles(&self, folder: Option<u32>) -> Option<Vec<Tile>> {
        Some(if let Some(id) = folder {
            self.folder(id)?.apps.iter().cloned().map(Tile::App).collect()
        } else {
            self.0
                .iter()
                .map(|p| match p {
                    Pin::App(a) => Tile::App(a.clone()),
                    Pin::Folder(f) => Tile::Folder(f.id),
                })
                .collect()
        })
    }

    /// Use the same available name in the preview and on release.
    pub fn folder_name(&self, base: &str) -> String {
        let mut title = base.to_owned();
        let mut suffix = 2;
        while self.folders().any(|f| f.name == title) {
            title = format!("{base} ({suffix})");
            suffix += 1;
        }
        title
    }

    /// Keep the destination's place. The hovered shortcut is the first child.
    pub fn group(&mut self, from: &Tile, to: &Tile, name: &str) -> bool {
        let Tile::App(app) = from else { return false };
        let index = |t| self.0.iter().position(|p| p.matches(t));
        let (Some(i), Some(j)) = (index(from), index(to)) else { return false };
        if i == j {
            return false;
        }
        match &mut self.0[j] {
            Pin::Folder(f) => f.apps.push(app.clone()),
            Pin::App(other) => {
                let apps = vec![other.clone(), app.clone()];
                let id = (1..).find(|&id| self.folder(id).is_none()).unwrap();
                self.0[j] = Pin::Folder(Folder { id, name: self.folder_name(name), apps });
            }
        }
        self.0.remove(i);
        true
    }

    pub fn rename(&mut self, id: u32, name: &str) {
        if let Some(f) = self.folder_mut(id).filter(|_| !name.trim().is_empty()) {
            f.name = name.trim().into();
        }
    }

    pub fn ungroup(&mut self, id: u32) {
        let Some(i) = self.0.iter().position(|p| p.matches(&Tile::Folder(id))) else { return };
        if let Pin::Folder(f) = self.0.remove(i) {
            self.0.splice(i..i, f.apps.into_iter().map(Pin::App));
        }
    }

    pub fn move_out(&mut self, folder: u32, app: &str) -> bool {
        let Some(i) = self.0.iter().position(|p| p.matches(&Tile::Folder(folder))) else { return false };
        let Pin::Folder(f) = &mut self.0[i] else { return false };
        let Some(j) = f.apps.iter().position(|a| a == app) else { return false };
        let id = f.apps.remove(j);
        self.0.insert(i + 1, Pin::App(id));
        self.dissolve();
        true
    }

    pub fn mend(&mut self, mut resolve: impl FnMut(&str) -> String) {
        for p in &mut self.0 {
            match p {
                Pin::App(a) => *a = resolve(a),
                Pin::Folder(f) => {
                    for a in &mut f.apps {
                        *a = resolve(a);
                    }
                }
            }
        }
        self.repair();
    }

    /// A shortcut and a program can turn out to refer to the same app.
    pub fn repair(&mut self) {
        let mut apps = HashSet::new();
        let mut folders = HashSet::new();
        self.0.retain_mut(|p| match p {
            Pin::App(a) => apps.insert(a.clone()),
            Pin::Folder(f) => {
                if !folders.insert(f.id) {
                    f.id = (1..).find(|id| folders.insert(*id)).unwrap();
                }
                f.apps.retain(|a| apps.insert(a.clone()));
                true
            }
        });
        self.dissolve();
    }
}

/// A pin in the layout Windows writes: an app by its id, or the file of a shortcut.
#[derive(Clone, Debug, PartialEq)]
pub enum Exported {
    App(String),
    Link(String),
}

/// The pins in what `Export-StartLayout` writes, in their order. It puts the apps of a folder in a row and does not tell
/// that there was one. `None`: this is something else, such as the layout of Windows 10.
pub fn exported(json: &str) -> Option<Vec<Exported>> {
    let root: serde_json::Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
    let text = |pin: &serde_json::Value, key: &str| pin.get(key)?.as_str().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let pin = |p| text(p, "desktopAppLink").map(Exported::Link).or_else(|| text(p, "packagedAppId").or_else(|| text(p, "desktopAppId")).map(Exported::App));
    Some(root.get("pinnedList")?.as_array()?.iter().filter_map(pin).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn app(s: &str) -> Tile {
        Tile::App(s.into())
    }

    fn pins() -> StartPins {
        StartPins::from_bar(&["a".into(), "b".into(), "c".into()])
    }

    #[test]
    fn a_free_drop_survives_edges_grouping_and_reopen() {
        let mut cfg = Config::parse("[bar]\nstart_pins=['a','b','c']");
        let drag = |cfg: &mut Config, name: &str, path: &[Zone]| {
            let mut pins = cfg.bar.start_pins.clone().unwrap();
            let tiles = pins.tiles(None).unwrap();
            let grid = Grid::arrange(6, tiles.iter().map(|t| (Size::Normal, None, cfg.bar.start_slots.iter().find(|s| s.tile == *t))));
            let mut drag = Drag::new(&pins, None, &app(name)).unwrap();
            drag.on_grid(&grid);
            for &zone in path {
                drag.aim(Some(zone), false);
            }
            let edit = drag.row_edit().unwrap();
            drag.finish(&mut pins, "Folder");
            cfg.bar.replace_start_pins(pins);
            cfg.bar.apply_row(edit);
            *cfg = Config::parse(&cfg.text().unwrap());
        };
        use Zone::*;
        let positions = |cfg: &Config| cfg.bar.start_slots.iter().map(|s| (s.tile.clone(), s.row, s.column)).collect::<Vec<_>>();
        drag(&mut cfg, "a", &[Between(2), Over(2), Between(3), Free(0, 20), Over(2)]);
        assert_eq!(positions(&cfg), [(app("b"), 0, 4), (app("c"), 0, 8), (app("a"), 0, 20)]);
        drag(&mut cfg, "a", &[Free(0, 12)]);
        assert_eq!(positions(&cfg), [(app("b"), 0, 4), (app("c"), 0, 8), (app("a"), 0, 12)]);
        drag(&mut cfg, "a", &[Over(1)]);
        assert_eq!(positions(&cfg), [(app("b"), 0, 4), (Tile::Folder(1), 0, 8)]);
        let mut pins = cfg.bar.start_pins.clone().unwrap();
        pins.move_out(1, "a");
        cfg.bar.replace_start_pins(pins);
        cfg.repair();
        assert_eq!(positions(&cfg), [(app("b"), 0, 4), (app("c"), 0, 8)]);
        drag(&mut cfg, "a", &[Free(0, 0)]);
        assert_eq!(positions(&cfg), [(app("a"), 0, 0), (app("b"), 0, 4), (app("c"), 0, 8)]);
    }

    #[test]
    fn keyboard_and_mouse_can_choose_the_same_open_slots() {
        let a = Slot { tile: app("a"), row: 0, column: 8 };
        let b = Slot { tile: app("b"), row: 1, column: 20 };
        let grid = Grid::arrange(6, [(Size::Normal, None, Some(&a)), (Size::Large, None, Some(&b))]);
        assert_eq!(grid.step(0, -1, 0), Some(Zone::Free(0, 4)));
        assert_eq!(grid.step(0, 1, 0), Some(Zone::Free(0, 12)));
        assert_eq!(grid.step(0, 0, 1), Some(Zone::Free(1, 8)));
        assert_eq!(grid.step(1, 0, -1), Some(Zone::Free(0, 17)));
        assert_eq!(grid.step(1, 0, 1), None);
        let occupied = Grid::pack(6, [(Size::Normal, None); 3]);
        assert_eq!(occupied.step(1, 1, 0), None);
        assert_eq!(occupied.step(2, 1, 0), Some(Zone::Free(0, 12)));
    }

    #[test]
    fn right_anchored_pins_recover_after_a_narrower_panel_or_larger_neighbour() {
        let slots = [Slot { tile: app("a"), row: 0, column: 4 }, Slot { tile: app("b"), row: 0, column: 8 }, Slot { tile: app("c"), row: 0, column: 20 }];
        let layout = |n, first, last| Grid::arrange(n, [first, Size::Normal, last].into_iter().zip(&slots).map(|(size, s)| (size, None, Some(s))));
        for cols in 2..=8 {
            for a in Size::ALL {
                for c in Size::ALL {
                    let grid = layout(cols, a, c);
                    let mut occupied = HashSet::new();
                    for (x, y, span) in grid.cells {
                        for i in x..x + span {
                            for j in y..y + span {
                                assert!(i < cols * 4 && j < grid.height && occupied.insert((i, j)));
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(layout(6, Size::Normal, Size::Normal).cells, [(4, 0, 4), (8, 0, 4), (20, 0, 4)]);
        assert_eq!(layout(6, Size::Medium, Size::Large).cells, [(4, 0, 6), (10, 0, 4), (17, 0, 7)]);
    }

    #[test]
    fn moving_between_rows_does_not_arm_a_folder() {
        let mut p = pins();
        let mut d = Drag::new(&p, None, &app("a")).unwrap();
        d.aim(Some(Zone::at(1, 0.5, 0.5)), false);
        assert_eq!(d.target, Target::Wait(1));
        d.aim(Some(Zone::at(1, 0.5, 0.98)), false);
        d.arm();
        assert_eq!(d.target, Target::Insert);
        d.aim(Some(Zone::at(5, 0.5, 0.5)), false);
        assert_eq!(d.gap, 2);
        assert!(d.finish(&mut p, "Folder"));
        assert_eq!(p.tiles(None).unwrap(), ["b", "c", "a"].map(app));
    }

    #[test]
    fn moves_the_gap_in_both_directions_then_inserts() {
        let mut p = pins();
        let mut d = Drag::new(&p, None, &app("a")).unwrap();
        d.aim(Some(Zone::at(1, 0.95, 0.5)), false);
        assert_eq!([0, 1, 2].map(|i| d.position(i)), [1, 0, 2]);
        d.aim(Some(Zone::at(2, 0.05, 0.5)), false);
        assert_eq!(d.gap, 1);
        d.aim(Some(Zone::at(2, 0.95, 0.5)), false);
        assert!(d.finish(&mut p, "Folder"));
        assert_eq!(p.tiles(None).unwrap(), ["b", "c", "a"].map(app));
        let mut d = Drag::new(&p, None, &app("a")).unwrap();
        d.aim(Some(Zone::at(0, 0.0, 0.5)), false);
        assert!(d.finish(&mut p, "Folder"));
        assert_eq!(p, pins());
    }

    #[test]
    fn a_sustained_hover_previews_and_a_changed_grid_cancels() {
        let mut p = pins();
        let mut d = Drag::new(&p, None, &app("c")).unwrap();
        d.aim(Some(Zone::at(0, 0.5, 0.5)), false);
        assert_eq!(d.target, Target::Wait(0));
        d.arm();
        d.aim(Some(Zone::at(0, 0.52, 0.5)), false);
        assert_eq!(d.target, Target::Group(0));
        d.aim(Some(Zone::at(1, 0.5, 0.5)), false);
        assert_eq!(d.target, Target::Wait(1));
        d.aim(None, false);
        d.arm();
        assert!(!d.finish(&mut p, "Folder"));
        assert_eq!(p, pins());
        let mut d = Drag::new(&p, None, &app("c")).unwrap();
        d.aim(Some(Zone::at(0, 0.5, 0.5)), false);
        d.arm();
        p.set_pin("a", false);
        assert!(!d.finish(&mut p, "Folder"));
        assert!(p.folder(1).is_none());
    }

    #[test]
    fn hover_on_a_shifted_app_uses_the_visible_target() {
        let mut p = pins();
        let mut d = Drag::new(&p, None, &app("a")).unwrap();
        d.aim(Some(Zone::at(2, 0.98, 0.5)), false);
        d.aim(Some(Zone::at(0, 0.5, 0.5)), false);
        d.arm();
        assert!(d.finish(&mut p, "Tools"));
        assert_eq!(p.folder(1).unwrap().apps, ["b", "a"]);
        let mut d = Drag::new(&p, None, &app("c")).unwrap();
        d.aim(Some(Zone::at(0, 0.5, 0.5)), false);
        assert_eq!(d.target, Target::Group(0));
        assert!(d.finish(&mut p, "Tools"));
        let mut d = Drag::new(&p, Some(1), &app("c")).unwrap();
        d.aim(Some(Zone::at(0, 0.5, 0.5)), false);
        d.arm();
        assert!(d.finish(&mut p, "Tools"));
        assert_eq!(p.folder(1).unwrap().apps, ["c", "b", "a"]);
        let mut d = Drag::new(&p, Some(1), &app("b")).unwrap();
        d.aim(None, true);
        assert!(d.finish(&mut p, "Tools"));
        p.ungroup(1);
        assert_eq!(p.tiles(None).unwrap(), ["c", "a", "b"].map(app));
    }

    #[test]
    fn reads_the_layout_windows_writes() {
        let json = r#"{"pinnedList":[{"desktopAppLink":"%APPDATA%\\Editor.lnk"},{"packagedAppId":"One!App"},{"secondaryTile":{}},{"desktopAppId":" MSEdge "},{"desktopAppId":""},null]}"#;
        let pins = [Exported::Link(r"%APPDATA%\Editor.lnk".into()), Exported::App("One!App".into()), Exported::App("MSEdge".into())];
        assert_eq!(exported(&format!("\u{feff}{json}")), Some(pins.into()));
        assert!(["", "{}", "<LayoutModificationTemplate/>", r#"{"pinnedList":1}"#].iter().all(|s| exported(s).is_none()));
    }
    #[test]
    fn dropping_on_an_icon_groups_even_before_the_preview_but_its_edges_reorder() {
        for (x, y) in [(0.12, 0.4), (0.5, 0.81), (0.5, 0.04)] {
            assert!(matches!(Zone::at(0, x, y), Zone::Between(_)));
        }
        let mut p = pins();
        let mut d = Drag::new(&p, None, &app("c")).unwrap();
        d.aim(Some(Zone::at(0, 0.12, 0.4)), false);
        assert!(d.finish(&mut p, "Tools"));
        assert_eq!(p.tiles(None).unwrap(), ["c", "a", "b"].map(app));
        for preview in [false, true] {
            let mut list = p.clone();
            let mut d = Drag::new(&list, None, &app("c")).unwrap();
            d.aim(Some(Zone::at(1, 0.5, 0.41)), false);
            if preview {
                d.arm();
            }
            assert!(d.finish(&mut list, "Tools"));
            assert_eq!(list.tiles(None).unwrap(), [Tile::Folder(1), app("b")]);
            assert_eq!(list.folder(1).unwrap().apps, ["a", "c"]);
        }
    }

    #[test]
    fn a_folder_keeps_more_apps_than_its_preview_and_dissolves_on_the_last_pair() {
        let ids = (0..36).map(|i| i.to_string()).collect::<Vec<_>>();
        let mut p = StartPins::from_bar(&ids);
        for id in &ids[1..] {
            let mut drag = Drag::new(&p, None, &app(id)).unwrap();
            drag.aim(Some(Zone::at(0, 0.5, 0.45)), false);
            assert!(drag.finish(&mut p, "Tools"));
        }
        assert_eq!(p.folder(1).unwrap().apps, ids);
        for id in ids[1..].iter().rev() {
            assert!(p.move_out(1, id));
        }
        assert_eq!(p, StartPins::from_bar(&ids));
    }

    #[test]
    fn mixed_pin_sizes_never_collide_or_change_reading_order() {
        for cols in 1..=8 {
            for mask in 0..243 {
                let sizes = (0..5).map(|i| (Size::ALL[(mask / 3usize.pow(i)) % 3], (i == 2).then_some(cols / 2)));
                let grid = Grid::pack(cols, sizes.clone());
                let mut filled = HashSet::new();
                let mut previous = None;
                for ((size, _), &(x, y, span)) in sizes.zip(&grid.cells) {
                    assert_eq!(span, size.units().min(cols * 4));
                    assert!(previous.is_none_or(|p| p < (y, x)));
                    previous = Some((y, x));
                    for row in y..y + span {
                        for col in x..x + span {
                            assert!(col < cols * 4 && row < grid.height && filled.insert((col, row)));
                        }
                    }
                }
            }
        }
        let grid = Grid::pack(4, [Size::Large, Size::Normal, Size::Normal, Size::Normal, Size::Normal, Size::Normal].map(|s| (s, None)));
        assert_eq!((grid.vertical(1, true), grid.vertical(5, false)), (4, -4));
    }

    #[test]
    fn dragging_a_corner_handles_either_axis_and_return_to_the_origin() {
        use Size::*;
        assert_eq!(Size::ALL.map(Size::percent), [100, 150, 175]);
        for (x, y) in [(45., 0.), (0., 45.), (22., 22.)] {
            assert_eq!(resized(Normal, Normal, x, y), Medium);
        }
        assert_eq!(resized(Normal, Medium, 43., 43.), Medium);
        assert_eq!(resized(Normal, Medium, 53., 53.), Large);
        assert_eq!(resized(Normal, Large, 41., 41.), Large);
        assert_eq!(resized(Large, Large, -16., -16.), Medium);
        assert_eq!(resized(Large, Medium, -43., -43.), Normal);
        for size in Size::ALL {
            for from in Size::ALL {
                assert_eq!(resized(size, from, 0., 0.), size);
            }
        }
    }

    #[test]
    fn a_hover_on_the_way_back_keeps_the_manual_row_preview_still() {
        let mut d = Drag::new(&pins(), None, &app("a")).unwrap();
        d.aim(Some(Zone::Below(3)), false);
        d.aim(Some(Zone::Over(0)), false);
        d.arm();
        assert!(matches!(d.preview_row(), Some(RowEdit::Break(_, Some(3)))));
        assert!(d.row_edit().is_none());
        d.aim(Some(Zone::Over(2)), false);
        assert!(matches!(d.row_edit(), Some(RowEdit::Break(_, Some(3)))));
        d.aim(None, false);
        assert!(d.row_edit().is_none() && d.preview_row().is_none());
    }

    #[test]
    fn manual_row_survives_grouping_and_round_trip() {
        let mut cfg = Config::parse("[bar]\nstart_pins=['a','b','c']\nstart_large=['a']\nstart_medium=['a','b','b','gone']");
        assert_eq!(cfg.bar.pin_size(&app("a")), Size::Large);
        assert_eq!(cfg.bar.start_medium, [app("b")]);
        let mut pins = pins();
        let mut drag = Drag::new(&pins, None, &app("b")).unwrap();
        drag.aim(Some(Zone::Below(3)), false);
        let edit = drag.row_edit().unwrap();
        assert!(drag.finish(&mut pins, "Folder"));
        cfg.bar.apply_row(edit);
        cfg.bar.replace_start_pins(pins.clone());
        assert_eq!(Config::parse(&toml::to_string_pretty(&cfg).unwrap()), cfg);
        assert!(pins.group(&app("a"), &app("b"), "Folder"));
        cfg.bar.replace_start_pins(pins.clone());
        cfg.repair();
        assert_eq!(cfg.bar.start_rows, [RowStart { tile: Tile::Folder(1), column: 3 }]);
        assert!(pins.move_out(1, "a"));
        cfg.bar.replace_start_pins(pins.clone());
        cfg.repair();
        assert_eq!(cfg.bar.start_rows, [RowStart { tile: app("b"), column: 3 }]);
        pins.set_pin("b", false);
        cfg.bar.replace_start_pins(pins);
        cfg.repair();
        assert!(cfg.bar.start_rows.is_empty() && cfg.bar.start_medium.is_empty());
    }

    #[test]
    fn a_folder_with_one_app_left_is_that_app() {
        let folder = || {
            let mut p = pins();
            assert!(p.group(&app("b"), &app("a"), "Work"));
            p
        };
        let mut p = folder();
        assert!(p.move_out(1, "a"));
        assert_eq!(p.tiles(None).unwrap(), ["b", "a", "c"].map(app));
        let mut p = folder();
        p.set_pin("a", false);
        assert_eq!(p.tiles(None).unwrap(), ["b", "c"].map(app));
        // Both turn out to be one app, or the file was changed by hand.
        let mut p = folder();
        p.mend(|_| "x".into());
        assert_eq!(p.tiles(None).unwrap(), [app("x")]);
        let c = Config::parse("[bar]\nstart_pins = ['a', { id = 1, name = 'Work', apps = [] }, { id = 2, name = 'Play', apps = ['b'] }]");
        assert_eq!(c.bar.start_pins.unwrap().tiles(None).unwrap(), ["a", "b"].map(app));
    }

    #[test]
    fn the_keyboard_can_do_it_too() {
        let mut p = pins();
        assert_eq!([p.neighbour("a"), p.neighbour("c"), p.neighbour("d")], [Some("b"), Some("b"), None]);
        assert!(p.shift(None, &app("a"), 1) && p.shift(None, &app("a"), 6) && !p.shift(None, &app("a"), 1));
        assert_eq!(p.tiles(None).unwrap(), ["b", "c", "a"].map(app));
        assert!(p.shift(None, &app("a"), -6) && !p.shift(None, &app("d"), -1) && !p.shift(Some(3), &app("a"), 1));
        assert_eq!(p, pins());
        p.group(&app("b"), &app("a"), "Work");
        assert!(p.shift(Some(1), &app("b"), -1));
        assert_eq!((&p.folder(1).unwrap().apps[..], p.neighbour("c")), (&["b".to_string(), "a".into()][..], None));
    }

    #[test]
    fn unique_names_and_no_nested_folders() {
        let mut p = pins();
        p.set_pin("d", true);
        assert!(p.group(&app("a"), &app("c"), "Folder"));
        assert!(p.group(&app("d"), &app("b"), "Folder"));
        assert_eq!(p.folder(2).unwrap().name, "Folder (2)");
        assert!(!p.group(&Tile::Folder(2), &Tile::Folder(1), "Folder"));
        let mut d = Drag::new(&p, None, &Tile::Folder(2)).unwrap();
        d.aim(Some(Zone::at(1, 0.5, 0.5)), false);
        d.arm();
        assert!(d.finish(&mut p, "Folder"));
        assert_eq!(p.tiles(None).unwrap(), [Tile::Folder(1), Tile::Folder(2)]);
    }

    #[test]
    fn pins_are_unique_across_folders_and_can_be_removed_from_search() {
        let mut p = pins();
        p.group(&app("a"), &app("b"), "Work");
        p.set_pin("a", true);
        p.mend(|s| if s == "c" { "a".into() } else { s.into() });
        assert_eq!(p.0.len(), 1);
        p.set_pin("a", false);
        assert!(!p.contains("a") && p.contains("b"));
        p.set_pin("b", false);
        assert!(p.0.is_empty());
    }

    #[test]
    fn sizes_survive_a_move_and_expire_with_their_tiles() {
        let mut cfg = Config::parse("[search]\nstart_at='pill'\n[bar]\nstart_pins=['a','b','c']\nstart_large=['a','a','deleted',7]");
        assert_eq!(cfg.search.start_at, crate::config::StartAt::Middle);
        assert_eq!(cfg.bar.start_large, [app("a")]);
        let pins = cfg.bar.start_pins.as_mut().unwrap();
        pins.shift(None, &app("a"), 1);
        pins.group(&app("a"), &app("b"), "Work");
        cfg.bar.start_large.push(Tile::Folder(1));
        assert_eq!(Config::parse(&toml::to_string_pretty(&cfg).unwrap()), cfg);
        cfg.bar.start_pins.as_mut().unwrap().set_pin("a", false);
        cfg.repair();
        assert!(cfg.bar.start_large.is_empty());
    }

    #[test]
    fn old_lists_and_folders_round_trip_in_toml() {
        let mut cfg = Config::parse(
            r#"[bar]
start_pins = ["a", "b", "c"]"#,
        );
        assert_eq!(cfg.bar.start_pins, Some(pins()));
        let p = cfg.bar.start_pins.as_mut().unwrap();
        p.group(&app("a"), &app("b"), "Work");
        p.rename(1, "  Работа  ");
        p.rename(1, " ");
        assert_eq!(p.folder(1).unwrap().name, "Работа");
        assert_eq!(Config::parse(&toml::to_string_pretty(&cfg).unwrap()), cfg);
        let p = cfg.bar.start_pins.as_mut().unwrap();
        p.group(&app("c"), &Tile::Folder(1), "Work");
        assert_eq!(Config::parse(&toml::to_string_pretty(&cfg).unwrap()), cfg);
        cfg.bar.start_pins.as_mut().unwrap().ungroup(1);
        assert_eq!(Config::parse(&toml::to_string_pretty(&cfg).unwrap()), cfg);
    }
}
