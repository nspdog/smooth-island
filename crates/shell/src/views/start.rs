//! Start and search are one panel: typing turns the first into the second.
use crate::state::*;
use crate::ui::*;
use smooth_core::applist::{self, Row};
use smooth_core::color::{rgb, Color};
use smooth_core::config::{AppsAs, StartAt, StartSize};
use smooth_core::i18n::tr;
use smooth_core::start::{Grid, Size, Target, Tile};
use smooth_core::{rect, Rect};

const PAD: f32 = 18.0;
/// One pitch across pins, app rows and folder contents. The app rows
/// don't need the space for the resize grip.
const COLUMN: f32 = 96.0;
const TILE: f32 = COLUMN - 12.0;
const ICON_SIZE: f32 = 44.0;
pub const FOLDER_SIZE: f32 = 50.0;
pub const DRAG_SIZE: f32 = FOLDER_SIZE + 8.0;
pub const ICON_LIFT: f32 = 12.0;
pub const HEADER: f32 = 30.0;
const FOLDER_COLS: usize = 4;
const FOLDER_PAD: f32 = 14.0;
const FOLDER_TITLE: f32 = 36.0;
const FOLDER_GAP: f32 = 4.0;
const FOLDER_FRAME: f32 = 2.0 * FOLDER_PAD + FOLDER_TITLE + FOLDER_GAP;
pub const ROWS: usize = 7;
const ROW: f32 = 50.0;
/// The card next to the results: its picture, names and button, and a line for everything else that can be done.
const CARD: f32 = 198.0;
const LINE: f32 = 34.0;
/// What stands above the recent files and all apps.
const HEADING: f32 = 34.0;
const FILE: f32 = 48.0;
const START_FRAME: f32 = PAD * 2.0 + 48.0 + 12.0 + 40.0 + 10.0;
/// All apps as a list: a letter, and an app or a folder.
const LETTER: f32 = 30.0;
const APP: f32 = 42.0;
const AZ: &str = "A–Z";

/// Keep the same footprint while pins move, recent files arrive or folders open.
fn shape(st: &State) -> (usize, f32) {
    match st.cfg.search.start_size {
        StartSize::Small => (5, 584.0),
        StartSize::Normal => (6, 720.0),
        StartSize::Large => (8, 840.0),
    }
}
fn cols(st: &State, folder: bool, width: f32) -> usize {
    let max = if folder { FOLDER_COLS } else { shape(st).0 };
    ((width / 78.0).floor() as usize).clamp(2, max)
}
fn pin_side(st: &State, folder: bool, width: f32) -> f32 {
    width / cols(st, folder, width) as f32
}

/// One layout for drawing, hit testing, drag previews and the A–Z index.
pub fn layout(st: &State, folder: Option<u32>, width: f32) -> (Vec<Tile>, Grid) {
    let mut tiles = st.start_pins().tiles(folder).unwrap_or_default();
    if let Some(d) = st.pin_drag.as_ref().filter(|d| d.folder == folder) {
        tiles.clone_from(&d.tiles);
        smooth_core::layout::move_item(&mut tiles, d.from, d.gap);
    }
    let edit = st.pin_drag.as_ref().filter(|d| d.folder == folder).and_then(|d| d.preview_row());
    let bar = &st.cfg.bar;
    let pins = tiles.iter().map(|tile| {
        use smooth_core::start::RowEdit;
        let (column, slot) = match &edit {
            _ if folder.is_some() => (None, None),
            Some(RowEdit::Slots(slots)) => (None, slots.iter().find(|s| s.tile == *tile)),
            Some(RowEdit::Break(active, col)) if tile == active => (*col, None),
            _ => (bar.start_rows.iter().find(|r| r.tile == *tile).map(|r| r.column), bar.start_slots.iter().find(|s| s.tile == *tile)),
        };
        (pin_size(st, tile), column, slot)
    });
    let grid = Grid::arrange(cols(st, folder.is_some(), width), pins);
    (tiles, grid)
}
fn pin_size(st: &State, tile: &Tile) -> Size {
    match &st.pin_resize {
        Some((active, size)) if active == tile => *size,
        _ => st.cfg.bar.pin_size(tile),
    }
}
/// The apps listed below the pins.
fn listed(st: &State) -> Vec<&smooth_platform::apps::App> {
    let s = &st.cfg.search;
    st.apps.iter().filter(|a| s.all_apps && !s.hidden.contains(&a.id)).collect()
}
/// The same as a list.
fn rows(st: &State) -> Vec<Row> {
    let apps: Vec<(&str, &str)> = listed(st).iter().map(|a| (a.name.as_str(), if st.cfg.search.folders { a.folder.as_str() } else { "" })).collect();
    applist::rows(&apps, &st.open_folders)
}
fn row_height(r: &Row) -> f32 {
    if matches!(r, Row::Letter(_)) {
        LETTER
    } else {
        APP
    }
}
/// The letters all apps begin with, and how far down each of them is.
pub fn letters(st: &State, ctx: Ctx) -> Vec<(char, f32)> {
    let width = rest(st, ctx).0 - 2.0 * PAD;
    let mut y = pins_height(st, width) + files_height(st, width) + HEADING;
    match st.cfg.search.apps_as {
        AppsAs::Grid => applist::letters(listed(st).iter().map(|a| a.name.as_str())).into_iter().map(|(l, i)| (l, y + (i / cols(st, false, width)) as f32 * TILE)).collect(),
        AppsAs::List => {
            let mut out = vec![];
            for r in rows(st) {
                if let Row::Letter(l) = r {
                    out.push((l, y));
                }
                y += row_height(&r);
            }
            out
        }
    }
}
fn searching(st: &State) -> bool {
    !st.draft(Field::Search).trim().is_empty()
}

fn pins_height(st: &State, width: f32) -> f32 {
    if !st.cfg.search.pinned {
        return 0.0;
    }
    HEADER + layout(st, None, width).1.height.max(4) as f32 * pin_side(st, false, width) * 0.25 + row_hint(st)
}
/// Reserve a slim landing strip only during a drag. When the hand moves
/// into it the ghost tile itself takes its place at the selected column.
fn row_hint(st: &State) -> f32 {
    if st.pin_drag.as_ref().is_some_and(|d| d.folder.is_none() && !matches!(d.target, Target::NewRow(_))) {
        42.0
    } else {
        0.0
    }
}
fn file_columns(width: f32) -> usize {
    if width < 264.0 {
        1
    } else {
        2
    }
}
fn files_height(st: &State, width: f32) -> f32 {
    match recent(st) {
        0 => 0.0,
        n => HEADING + n.div_ceil(file_columns(width)) as f32 * FILE,
    }
}
fn apps_height(st: &State, width: f32) -> f32 {
    let count = listed(st).len();
    match st.cfg.search.apps_as {
        _ if count == 0 => 0.0,
        AppsAs::Grid => HEADING + count.div_ceil(cols(st, false, width)) as f32 * TILE,
        AppsAs::List => HEADING + rows(st).iter().map(row_height).sum::<f32>(),
    }
}
fn list_height(st: &State, width: f32) -> f32 {
    pins_height(st, width) + files_height(st, width) + apps_height(st, width)
}

fn room(st: &State, ctx: Ctx) -> (f32, f32) {
    let margin = if st.cfg.search.start_at == StartAt::Middle { (crate::layout::max_strip(st) + 10.0).max(60.0) } else { 12.0 };
    let (x, y) = st.cfg.bar.edge.turn((12.0, margin));
    ((ctx.w - 2.0 * x).max(1.0), (ctx.h - 2.0 * y).max(1.0))
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if searching(st) {
        let list = (st.results.len().min(ROWS) as f32 * ROW).max(CARD + 3.0 * LINE);
        // Enough for any of them, so that it stays as it is while going through the list.
        let list = st.results.iter().take(ROWS).map(|h| CARD + h.more.len() as f32 * LINE).fold(list, f32::max);
        let (w, h) = room(st, ctx);
        return (800.0f32.min(w), (PAD + 48.0 + 12.0 + list + 12.0 + 20.0 + PAD).min(h));
    }
    rest(st, ctx)
}
/// While nothing is looked for.
fn rest(st: &State, ctx: Ctx) -> (f32, f32) {
    let (columns, mut height) = shape(st);
    let (w, h) = room(st, ctx);
    let width = (2.0 * PAD + columns as f32 * COLUMN).min(w);
    let body = (width - 2.0 * PAD).max(1.0);
    let indexed = st.apps.len().saturating_sub(st.cfg.search.hidden.len());
    if !st.cfg.search.all_apps || (!st.apps.is_empty() && indexed <= columns * (height / TILE).ceil() as usize) {
        // A small library needs less empty glass. Reserve space by pin count
        // instead of the current positions, so moving a tile or changing its
        // size never moves the panel under the pointer.
        let count = if st.cfg.search.pinned { st.cfg.bar.start_pins.as_ref().map_or_else(|| st.pins().len(), |p| p.0.len()) } else { 0 };
        let across = cols(st, false, body);
        let pins = if st.cfg.search.pinned {
            let rows = count.div_ceil(across).max(if count == 0 { 1 } else { 2 });
            HEADER + rows as f32 * pin_side(st, false, body)
        } else {
            0.0
        };
        let apps = apps_height(st, body);
        let mut content = pins + apps;
        if count * Size::Large.units() > across * 4 && apps > HEADING + TILE && st.cfg.search.apps_as == AppsAs::Grid {
            // Keep at least one full row of the library beneath two rows
            // of mixed 150% and 175% shortcuts.
            let rows = (Size::Medium.units() + Size::Large.units()) as f32 * 0.25;
            content = content.max(HEADER + rows * pin_side(st, false, body) + HEADING + TILE);
        }
        content += START_FRAME + files_height(st, body);
        height = height.min(if st.cfg.search.all_apps { content.max(500.0) } else { content });
    }
    (width, height.min(h))
}
/// Where it is in the middle of the screen. The field stays where it is when typing turns Start into search.
pub fn middle(st: &State, ctx: Ctx, s: (f32, f32)) -> Rect {
    let height = rest(st, ctx).1.max(s.1);
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - height) / 2.0).round(), s.0, s.1)
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let prompt = tr("Search apps, files and the web");
    let prompt = if ui.p.measure(prompt, 15.0, 400) + 56.0 > a.w { tr("Search") } else { prompt };
    ui.field(a.cut_top(48.0), Field::Search, prompt, Some(g::SEARCH), 15.0);
    a.cut_top(12.0);
    if searching(st) {
        return results(ui, a);
    }
    let mut foot = a.cut_bottom(40.0);
    a.cut_bottom(10.0);
    ui.out.body = Some((a, list_height(st, a.w)));

    // From the right. The first one behind a menu, so that no single click turns the computer off.
    let mut buttons =
        vec![(g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power))), (g::LOCK, tr("Lock"), Act::Session(Session::Lock)), (g::SETTINGS, tr("Windows settings"), Act::Url("ms-settings:".into()))];
    if st.cfg.search.places {
        // By the names Windows has for them, wherever they are.
        buttons.extend(
            [(g::PICTURE, tr("Pictures"), "shell:My Pictures"), (g::DOWNLOAD, tr("Downloads"), "shell:Downloads"), (g::FILE, tr("Documents"), "shell:Personal")]
                .map(|(gl, l, at)| (gl, l, Act::Url(at.into()))),
        );
    }
    let me = foot.cut_left((foot.w - 40.0 * buttons.len() as f32).min(260.0));
    let pic = rect(me.x, me.cy() - 15.0, 30.0, 30.0);
    let name = Some(st.cfg.general.name.trim()).filter(|n| !n.is_empty()).unwrap_or(&st.user);
    match st.user_picture.as_ref().and_then(|p| st.icon(p)) {
        Some(b) => ui.p.image(&b, pic, 15.0, 1.0),
        None => {
            ui.p.fill(pic, 15.0, c.accent);
            let initial: String = name.chars().next().unwrap_or('S').to_uppercase().collect();
            ui.center(&initial, pic, 13.5, 600, c.on_accent);
        }
    }
    ui.text(name, rect(pic.right() + 10.0, me.y, me.w - 40.0, me.h), 13.0, 600, c.text);
    ui.spot(me.inset(-4.0, 1.0), tr("Account settings"), 16.0, Act::Url("ms-settings:yourinfo".into()));
    for (gl, l, act) in buttons {
        let b = foot.cut_right(40.0);
        ui.icon_button(b.center(36.0, 36.0), gl, l, act).tip = Some(l.into());
    }
}
fn recent(st: &State) -> usize {
    if st.cfg.search.recent {
        st.recent.len().min(6)
    } else {
        0
    }
}

fn app_icon(ui: &Ui, r: Rect, id: &str) {
    ui.picture(&IconRef::App(id.into()), r);
}

/// A pair, two rows, then a miniature three-column grid. Do not shrink
/// the first nine icons any further when the folder grows.
fn miniature(r: Rect, count: usize, i: usize) -> Rect {
    let cols = if count > 4 { 3 } else { 2 };
    let row = i / cols;
    let pitch = r.w * if cols == 3 { 0.275 } else { 0.4125 };
    let size = pitch * if count <= 2 { 0.935 } else { 0.86 };
    let centre = |index: usize, n: usize| (index as f32 - (n - 1) as f32 * 0.5) * pitch;
    r.center(size, size).offset(centre(i % cols, (count - row * cols).min(cols)), centre(row, count.div_ceil(cols)))
}

pub fn folder_radius(side: f32) -> f32 {
    side * 0.28
}

fn folder_icon<'a>(ui: &Ui, r: Rect, apps: impl Iterator<Item = &'a str> + Clone) {
    if !ui.p.sees(r.inset(-4.0, -4.0)) {
        return;
    }
    let radius = folder_radius(r.w);
    if ui.c.edge.is_some() {
        ui.plate(r, radius, ui.c.card);
    }
    let (shadow, top, bottom, rim) = if ui.c.edge.is_some() {
        (0.0, Color::WHITE.alpha(0.0), Color::WHITE.alpha(0.0), 0.0)
    } else if ui.c.dark {
        (0.20, Color::WHITE.alpha(0.36), Color::WHITE.alpha(0.19), 0.32)
    } else {
        (0.115, Color::WHITE.alpha(0.90), rgb(0xfafcff).alpha(0.46), 0.84)
    };
    for i in (0..5).rev() {
        let spread = i as f32 * 0.42;
        let shade = rgb(0x02091b).alpha(shadow * (5 - i) as f32 / 15.0);
        ui.p.fill(r.inset(-spread, -spread).offset(0.0, 1.35), radius + spread, shade);
    }
    ui.p.fill_gradient(r, radius, &[(0.0, top), (1.0, bottom)], false);
    ui.p.stroke(r, radius, 0.9, Color::WHITE.alpha(rim));
    ui.p.stroke(r.inset(1.0, 1.0), radius - 1.0, 0.5, Color::WHITE.alpha(0.08));
    let preview = apps.take(9);
    let count = preview.clone().count();
    for (i, id) in preview.enumerate() {
        app_icon(ui, miniature(r, count, i), id);
    }
}

pub fn drag_icon(ui: &Ui, tile: &Tile) {
    let side = if matches!(tile, Tile::Folder(_)) { FOLDER_SIZE } else { ICON_SIZE };
    let r = ui.p.area().center(side, side);
    match tile {
        Tile::App(id) => app_icon(ui, r, id),
        Tile::Folder(id) => {
            if let Some(f) = ui.st.cfg.bar.start_pins.as_ref().and_then(|p| p.folder(*id)) {
                folder_icon(ui, r, f.apps.iter().map(String::as_str));
            }
        }
    }
}

/// Avoid clipping shortcuts, then prefer the smallest footprint with
/// a bias toward square sheets. Keep the sheet still while rearranging
/// or resizing by measuring the committed layout.
fn folder_grid(st: &State, limit: usize) -> (usize, usize) {
    let sizes: Vec<_> = st.start_folder().into_iter().flat_map(|f| &f.apps).map(|id| st.cfg.bar.pin_size(&Tile::App(id.clone()))).collect();
    let height = |n| Grid::pack(n, sizes.iter().map(|&size| (size, None))).height.max(4);
    if sizes.len() > 9 {
        return (limit, height(limit));
    }
    (2..=limit)
        .map(|n| (n, height(n)))
        .min_by_key(|&(n, h)| {
            let w = 4 * n;
            (h.saturating_sub(12), w * h + w + h + 4 * h.saturating_sub(w))
        })
        .unwrap_or((2, 4))
}

pub fn folder_size(st: &State, ctx: Ctx) -> (f32, f32) {
    let panel = size(st, ctx);
    let available = (panel.0 - 24.0 - 2.0 * FOLDER_PAD).max(1.0);
    let (columns, units) = folder_grid(st, cols(st, true, available));
    let width = (columns as f32 * COLUMN).min(available);
    let height = FOLDER_FRAME + pin_side(st, true, width) * units.min(12) as f32 * 0.25;
    (width + 2.0 * FOLDER_PAD, height.min((panel.1 - 32.0).max(1.0)))
}

pub fn folder(ui: &mut Ui) {
    let Some(f) = ui.st.start_folder() else { return };
    let mut a = ui.p.area().inset(FOLDER_PAD, FOLDER_PAD);
    let header = a.cut_top(FOLDER_TITLE);
    if ui.st.field == Some(Field::FolderName) {
        ui.field(header.inset(6.0, 0.0), Field::FolderName, tr("Folder name"), None, 16.0);
    } else {
        let text = ui.p.measure(&f.name, 16.0, 600);
        let width = (text + 32.0).max(72.0).min(header.w);
        let title = header.center(width, header.h);
        let s = ui.spot(title, &f.name, 12.0, Act::EditFolder(f.id));
        s.tip = Some(if text > title.w - 16.0 { f.name.clone() } else { tr("Rename").into() });
        ui.center(&f.name, title.inset(8.0, 0.0), 16.0, 600, ui.c.text);
    }
    a.cut_top(FOLDER_GAP);
    ui.out.body = Some((a, pin_side(ui.st, true, a.w) * layout(ui.st, Some(f.id), a.w).1.height.max(4) as f32 * 0.25));
}

pub fn folder_body(ui: &mut Ui) {
    let Some(f) = ui.st.start_folder() else { return };
    let mut a = ui.p.area();
    grid(ui, &mut a, Some(f.id));
}

/// The icon is always proportional to the selected size. Inferring that size
/// from the rectangle alone is ambiguous when the window is narrow.
fn tile_icon(spot: Rect, side: f32, factor: f32) -> Rect {
    let edge = (side * factor).min((spot.h - 28.0).min(spot.w).max(1.0));
    spot.center(edge, edge).offset(0.0, -ICON_LIFT)
}

/// This rectangle is also the origin of the folder's opening animation.
pub fn folder_tile_icon(spot: Rect, factor: f32) -> Rect {
    tile_icon(spot, FOLDER_SIZE, factor)
}

/// Bottom trailing corner. The last few pixels are left clear of the scrollbar.
pub fn corner(spot: Rect, rtl: bool) -> Rect {
    rect(if rtl { spot.x } else { spot.right() - 21.0 }, spot.bottom() - 21.0, 21.0, 21.0)
}

/// A regular pin leaves 15 DIP below its caption for the corner dots.
/// In a tighter column reserve their width instead, in either direction.
fn caption(r: Rect, frame: Rect, grip: bool) -> Rect {
    let tight = grip && frame.bottom() + 24.0 > r.bottom() - 15.0;
    let (gap, h) = if tight { (2.0, 18.0) } else { (4.0, 20.0) };
    let y = frame.bottom() + gap;
    let inset = if grip && y + h > r.bottom() - 15.0 { 14.0 } else { 5.0 };
    rect(r.x + inset, y, (r.w - 2.0 * inset).max(1.0), h)
}

fn tile_font(enlarged: bool) -> (f32, u16) {
    if enlarged {
        (13.5, 600)
    } else {
        (12.0, 400)
    }
}

fn tile_tip(ui: &Ui, area: Rect, name: &str, enlarged: bool) -> Option<String> {
    let (size, weight) = tile_font(enlarged);
    (ui.p.measure(name, size, weight) > area.w).then(|| name.to_owned())
}

fn tile_name(ui: &Ui, area: Rect, name: &str, enlarged: bool) {
    let (size, weight) = tile_font(enlarged);
    ui.center(name, area, size, weight, ui.c.text);
}

/// Draw both the static tiles and their individual layers during a drag.
pub fn paint_tile(ui: &Ui, r: Rect, tile: &Tile, group: Option<&str>) {
    let q = r.inset(4.0, 4.0);
    let size = pin_size(ui.st, tile);
    let factor = size.units() as f32 * 0.25;
    // Keep the label baseline still when a folder preview replaces an app.
    let frame = folder_tile_icon(q, factor);
    let icon = if matches!(tile, Tile::Folder(_)) || group.is_some() { frame } else { tile_icon(q, ICON_SIZE, factor) };
    let name = |title: &str| {
        if ui.st.pin_resize.as_ref().is_some_and(|(active, _)| tile == active) {
            let at = rect(r.cx() - 26.0, frame.bottom() + 3.0, 52.0, 20.0);
            ui.plate(at, 10.0, ui.c.accent);
            ui.center(&smooth_core::i18n::percent(size.percent()), at, 12.0, 600, ui.c.on_accent);
        } else {
            tile_name(ui, caption(r, frame, true), title, size != Size::Normal);
        }
    };
    let pins = ui.st.cfg.bar.start_pins.as_ref();
    match (tile, group) {
        (Tile::App(id), None) => {
            app_icon(ui, icon, id);
            name(&ui.st.app_name(id));
        }
        (Tile::App(id), Some(held)) => {
            folder_icon(ui, icon, [id.as_str(), held].into_iter());
            let base = tr("New folder");
            name(&pins.map_or_else(|| base.to_owned(), |p| p.folder_name(base)));
        }
        (Tile::Folder(id), _) => {
            let Some(f) = pins.and_then(|p| p.folder(*id)) else { return };
            // Even a full preview should show what is about to be added.
            folder_icon(ui, icon, f.apps.iter().take(if group.is_some() { 8 } else { 9 }).map(String::as_str).chain(group));
            name(&f.name);
        }
    }
    if group.is_some() {
        ui.p.stroke(q.inset(1.0, 1.0), 15.0, 2.0, ui.c.accent);
    }
}

/// Split each free interval at column boundaries. A large shortcut can
/// reach the right edge even if its width isn't a whole number of cells.
/// The drag and the painter share these same logical hit rectangles.
pub fn pin_slots(grid: &Grid, width: f32, cell: f32, held: usize, slot_preview: bool) -> Vec<(Rect, usize, usize)> {
    let Some(&(held_x, held_y, span)) = grid.cells.get(held) else { return vec![] };
    let wide = (width / cell).round() as usize * 4;
    let unit = cell / 4.0;
    let mut slots = Vec::new();
    let mut cells = grid.cells.iter().enumerate().peekable();
    for (row, &top) in grid.tops.iter().enumerate() {
        let bottom = grid.tops.get(row + 1).copied().unwrap_or(grid.height);
        let mut left = 0;
        loop {
            let item = cells.next_if(|(_, cell)| cell.1 == top);
            if item.is_some_and(|(i, _)| i == held) {
                continue;
            }
            let right = item.map_or(wide, |(_, c)| c.0);
            if right >= left + span {
                let mut x = left;
                while x < right {
                    let col = (x / 4 * 4).clamp(left, right - span);
                    let end = if col + span == right { right } else { (x / 4 + 1) * 4 };
                    let (mut lo, mut hi) = (x, end);
                    if top == held_y && !(slot_preview && col != held_x) {
                        // Never steal the original tap from its own tile. In a
                        // preview the next snap target may overlap the ghost.
                        if col < held_x {
                            hi = hi.min(held_x);
                        } else {
                            lo = lo.max(held_x + span);
                        }
                    }
                    if lo < hi {
                        let r = rect(unit * lo as f32, HEADER + unit * top as f32, unit * (hi - lo) as f32, unit * (bottom - top) as f32);
                        slots.push((r, row, col));
                    }
                    x = end;
                }
            }
            let Some((_, c)) = item else { break };
            left = c.0 + c.2;
        }
    }
    slots
}

/// Centre mixed sizes within their row. The visual, drop preview, hit
/// target and resize grip all use this exact square.
fn pin_rect(grid: &Grid, band: Rect, unit: f32, (x, y, span): (usize, usize, usize)) -> Rect {
    let bottom = grid.tops.get(grid.tops.partition_point(|&top| top <= y)).copied().unwrap_or(grid.height);
    let top = y as f32 + bottom.saturating_sub(y + span) as f32 * 0.5;
    let side = span as f32 * unit;
    rect(band.x + x as f32 * unit, band.y + top * unit, side, side)
}

fn grid(ui: &mut Ui, a: &mut Rect, folder: Option<u32>) {
    let st = ui.st;
    let cell = pin_side(st, folder.is_some(), a.w);
    let drag = st.pin_drag.as_ref().filter(|d| d.folder == folder);
    let (tiles, grid) = layout(st, folder, a.w);
    if tiles.is_empty() && folder.is_none() {
        ui.text(tr("Right-click an app to pin it here"), a.cut_top(cell).inset(6.0, 0.0), 13.0, 400, ui.c.faint);
    }
    let unit = cell * 0.25;
    let band = a.cut_top(unit * grid.height as f32);
    ui.out.pin_side = cell;
    ui.out.pin_gap = drag.map(|d| d.gap);
    if folder.is_none() && !tiles.is_empty() {
        let active = drag.filter(|d| matches!(d.target, Target::NewRow(_)));
        let top = active.map_or(band.bottom(), |d| band.y + grid.cells[d.gap].1 as f32 * unit);
        ui.out.pin_landing = Some((top, band.bottom().max(top + cell)));
        if let Some(d) = drag {
            ui.out.pin_slots = pin_slots(&grid, band.w, cell, d.gap, matches!(d.target, Target::Free(..)));
            let (x, y, side) = grid.cells[d.gap];

            let ghost = pin_rect(&grid, band, unit, (x, y, side));
            for (slot, _, _) in &ui.out.pin_slots {
                if slot.w < cell * 0.6 || ghost.contains(slot.cx(), slot.cy()) || !ui.p.sees(*slot) {
                    continue;
                }
                let hole = slot.center(slot.w.min(cell), cell).inset(5.0, 5.0);
                ui.p.stroke(hole, 15.0, 1.0, ui.c.accent.alpha(0.20));
            }
        }
        let hint = row_hint(st);
        if hint > 0.0 {
            let count = cols(st, false, band.w);
            for slot in a.cut_top(hint).columns(count, 0.0) {
                let mark = slot.inset(6.0, 7.0);
                ui.p.fill(mark, 9.0, ui.c.accent.alpha(0.055));
                ui.p.stroke(mark, 9.0, 1.0, ui.c.accent.alpha(0.34));
            }
        }
    }
    for (tile, &cell) in tiles.iter().zip(&grid.cells) {
        let r = pin_rect(&grid, band, unit, cell);
        ui.out.pin_cells.push(r);
        if drag.is_some() {
            continue;
        }
        let q = r.inset(4.0, 4.0);
        let act = Act::StartTile(tile.clone());
        match tile {
            Tile::App(id) => {
                let name = st.app_name(id);
                let frame = folder_tile_icon(q, cell.2 as f32 * 0.25);
                let tip = tile_tip(ui, caption(r, frame, true), &name, cell.2 > 4);
                let s = ui.spot(q, &name, 16.0, act);
                s.alt = Act::Open(What::Menu(Menu::StartApp(id.clone())));
                s.tip = tip;
            }
            Tile::Folder(id) => {
                let Some(f) = st.cfg.bar.start_pins.as_ref().and_then(|p| p.folder(*id)) else { continue };
                let s = ui.spot(q, &f.name, 16.0, act);
                s.alt = Act::Open(What::Menu(Menu::StartFolder(*id)));
                s.detail = tr("Folder").into();
                s.tip = Some(f.name.clone());
            }
        }
        if !ui.live_pins {
            paint_tile(ui, r, tile, None);
        }
    }
    if let Some(d) = drag {
        if let Some(r) = ui.out.pin_cells.get(d.gap).filter(|_| matches!(d.target, Target::Insert | Target::NewRow(_) | Target::Free(..))) {
            ui.chosen(r.inset(4.0, 4.0), 16.0, 0.13);
        }
    }
}

pub fn pins_header(ui: &Ui, r: Rect) {
    ui.text(tr("Pinned"), r.inset(6.0, 0.0), 13.0, 600, ui.c.dim);
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    if st.cfg.search.pinned {
        let header = a.cut_top(HEADER);
        if !ui.live_pins {
            pins_header(ui, header);
        }
        grid(ui, &mut a, None);
    }
    if recent(st) > 0 {
        ui.text(tr("Recent"), a.cut_top(HEADING).inset(6.0, 0.0), 13.0, 600, c.dim);
        let columns = file_columns(a.w);
        for row in st.recent[..recent(st)].chunks(columns) {
            for ((name, path), mut r) in row.iter().zip(a.cut_top(FILE).columns(columns, 6.0)) {
                r = r.inset(2.0, 2.0);
                ui.spot(r, name, 12.0, Act::Url(path.clone())).alt = Act::Open(What::Menu(Menu::File(path.clone())));
                r.cut_left(8.0);
                ui.picture(&IconRef::File(path.clone()), r.cut_left(28.0).center(26.0, 26.0));
                r.cut_left(10.0);
                ui.text(name, r, 12.5, 400, c.text);
            }
        }
    }
    // The list takes a moment after the start.
    if listed(st).is_empty() {
        return;
    }
    let mut top = a.cut_top(HEADING).inset(6.0, 0.0);
    let w = ui.p.measure(AZ, 12.0, 600) + 20.0;
    let az = top.cut_right(w).center(w, 24.0);
    ui.spot(az, tr("Go to a letter"), 9.0, Act::Open(What::Menu(Menu::Letters))).tip = Some(tr("Go to a letter").into());
    ui.center(AZ, az, 12.0, 600, c.dim);
    ui.text(tr("All apps"), top, 13.0, 600, c.dim);
    if st.cfg.search.apps_as == AppsAs::List {
        return list(ui, a);
    }
    let cols = cols(st, false, a.w);
    for row in listed(st).chunks(cols) {
        for (app, r) in row.iter().zip(a.cut_top(TILE).columns(cols, 0.0)) {
            let q = r.inset(4.0, 3.0);
            let icon = tile_icon(q, ICON_SIZE, 1.0);
            let label = caption(r, icon, false);
            let tip = tile_tip(ui, label, &app.name, false);
            let s = ui.spot(q, &app.name, 16.0, Act::Launch(app.id.clone()));
            s.alt = Act::Open(What::Menu(Menu::StartApp(app.id.clone())));
            s.tip = tip;
            app_icon(ui, icon, &app.id);
            tile_name(ui, label, &app.name, false);
        }
    }
}

fn list(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let all = listed(st);
    for row in rows(st) {
        let r = a.cut_top(row_height(&row)).inset(2.0, 1.0);
        let (pic, text) = (rect(r.x + 10.0, r.cy() - 13.0, 26.0, 26.0), rect(r.x + 48.0, r.y, r.w - 60.0, r.h));
        match row {
            Row::Letter(l) => {
                ui.spot(rect(r.x + 6.0, r.y, 36.0, r.h), &l.to_string(), 9.0, Act::Open(What::Menu(Menu::Letters))).detail = tr("Go to a letter").into();
                ui.text(&l.to_string(), r.inset(18.0, 0.0), 12.5, 600, c.dim);
            }
            Row::Folder { name, count, open } => {
                ui.spot(r, &name, 12.0, Act::AppFolder(name.clone())).role = Role::Toggle(open);
                ui.p.icon(g::FOLDER, pic, 20.0, c.accent);
                ui.p.icon(if open { g::UP } else { g::DOWN }, rect(r.right() - 34.0, r.y, 24.0, r.h), 11.0, c.dim);
                ui.right(&count.to_string(), rect(r.right() - 84.0, r.y, 46.0, r.h), 12.0, 400, c.faint);
                ui.text(&name, rect(text.x, r.y, text.w - 80.0, r.h), 13.0, 400, c.text);
            }
            Row::App { at, inside } => {
                let app = all[at];
                let by = if inside { 32.0 } else { 0.0 };
                let r = rect(r.x + by, r.y, r.w - by, r.h);
                ui.spot(r, &app.name, 12.0, Act::Launch(app.id.clone())).alt = Act::Open(What::Menu(Menu::StartApp(app.id.clone())));
                app_icon(ui, pic.offset(by, 0.0), &app.id);
                ui.text(&app.name, rect(text.x + by, r.y, text.w - by, r.h), 13.0, 400, c.text);
            }
        }
    }
}

fn results(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut foot = if a.h >= 320.0 { a.cut_bottom(20.0) } else { Rect::default() };
    for (key, what) in [("Enter", tr("Open")), ("Ctrl + Enter", tr("As administrator")), ("↑ ↓", tr("Choose")), ("Esc", tr("Close"))] {
        let w = ui.p.measure(key, 11.0, 600) + 12.0;
        if w + ui.p.measure(what, 11.5, 400) + 12.0 > foot.w {
            break;
        }
        let k = foot.cut_left(w);
        ui.plate(k, 6.0, c.track);
        ui.center(key, k, 11.0, 600, c.dim);
        foot.cut_left(7.0);
        let w = ui.p.measure(what, 11.5, 400) + 18.0;
        ui.text(what, foot.cut_left(w), 11.5, 400, c.faint);
    }
    if foot.h > 0.0 {
        a.cut_bottom(12.0);
    }
    let card = a.w >= 480.0 && a.h >= CARD;
    let mut side = if card { a.cut_right(a.w * 0.4) } else { Rect::default() };
    if card {
        a.cut_right(14.0);
    }
    if st.results.is_empty() {
        ui.empty(a, g::SEARCH, tr("Nothing found"), st.draft(Field::Search));
        return;
    }
    // Keep the keyboard selection visible even on a short screen or with a touch keyboard.
    let row = (a.h / st.results.len().min(ROWS) as f32).clamp(36.0, ROW);
    let visible = (((a.h + 0.01) / row).floor() as usize).clamp(1, ROWS);
    let first = (st.selected + 1).saturating_sub(visible);
    for (i, h) in st.results.iter().take(ROWS).enumerate().skip(first).take(visible) {
        let r = a.cut_top(row);
        let q = r.inset(0.0, 1.5);
        if i == st.selected {
            ui.out.ring = Some((q, 13.0));
        }
        let s = ui.spot(q, &format!("{}. {}", h.title, h.kind), 13.0, Act::Result(i));
        s.role = Role::Radio(i == st.selected);
        s.alt = match (&h.act, &h.icon) {
            (Act::Launch(id), _) => Act::Open(What::Menu(Menu::StartApp(id.clone()))),
            (_, IconRef::File(p)) => Act::Open(What::Menu(Menu::File(p.clone()))),
            _ => Act::None,
        };
        let mut r = q.inset(10.0, 0.0);
        ui.picture(&h.icon, r.cut_left(30.0).center(28.0, 28.0));
        r.cut_left(12.0);
        let w = ui.p.measure(h.kind, 11.5, 400) + 4.0;
        ui.right(h.kind, r.cut_right(w), 11.5, 400, c.faint);
        r.cut_right(8.0);
        if h.sub.is_empty() || q.h < 43.0 {
            ui.text(&h.title, r, 13.5, 600, c.text);
        } else {
            ui.text(&h.title, rect(r.x, r.y + 5.0, r.w, 20.0), 13.5, 600, c.text);
            ui.text(&h.sub, rect(r.x, r.y + 24.0, r.w, 17.0), 11.5, 400, c.dim);
        }
    }
    let Some(h) = st.results.get(st.selected).filter(|_| card) else { return };
    ui.card(side);
    side = side.inset(14.0, 16.0);
    let file = matches!(h.icon, IconRef::File(_));
    let pic = side.cut_top(if file { 76.0 } else { 62.0 });
    match &h.icon {
        IconRef::File(p) => ui.picture(&IconRef::File(format!("preview:{p}")), pic.center(110.0, 72.0)),
        i => ui.picture(i, pic.center(58.0, 58.0)),
    }
    side.cut_top(10.0);
    ui.center(&h.title, side.cut_top(24.0), 16.0, 600, c.text);
    ui.center(if h.sub.is_empty() { h.kind } else { &h.sub }, side.cut_top(20.0), 12.0, 400, c.dim);
    side.cut_top(12.0);
    ui.button(side.cut_top(36.0), None, tr("Open"), Kind::Primary, Act::Result(st.selected));
    for (gl, l, act) in &h.more {
        if side.h < LINE {
            break;
        }
        side.cut_top(2.0);
        let mut r = side.cut_top(32.0);
        let bad = *gl == g::DELETE;
        ui.spot(r, l, 10.0, act.clone());
        r.cut_left(10.0);
        ui.p.icon(*gl, r.cut_left(18.0), 14.0, if bad { c.bad } else { c.dim });
        r.cut_left(10.0);
        ui.text(l, r, 13.0, 400, if bad { c.bad } else { c.text });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::config::Config;

    fn state(cfg: Config) -> State {
        State::new(cfg, smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None })
    }

    #[test]
    fn mixed_pin_sizes_align_and_keep_separate_targets() {
        let grid = Grid::pack(6, Size::ALL.map(|s| (s, None)));
        for unit in [24.0, 20.375] {
            let band = rect(8.0, HEADER, unit * 24.0, grid.height as f32 * unit);
            let mut end = band.x;
            for &cell in &grid.cells {
                let r = pin_rect(&grid, band, unit, cell);
                assert_eq!(r.cy(), band.cy());
                assert!(r.x >= end && r.right() <= band.right());
                end = r.right();
            }
        }
    }

    #[test]
    fn every_vacancy_in_a_sparse_first_row_accepts_any_pin_without_shifting_its_neighbours() {
        use smooth_core::start::{Drag, Slot, StartPins, Zone};
        for across in 2..=8 {
            for mask in 1..(1 << across) - 1 {
                let occupied = |i: &usize| mask & (1 << i) != 0;
                let ids: Vec<_> = (0..across).filter(occupied).map(|i| i.to_string()).collect();
                let pins = StartPins::from_bar(&ids);
                let slots: Vec<_> = (0..across).filter(occupied).map(|i| Slot { tile: Tile::App(i.to_string()), row: 0, column: 4 * i }).collect();
                let grid = Grid::arrange(across, slots.iter().map(|s| (Size::Normal, None, Some(s))));
                for (held, src) in slots.iter().enumerate() {
                    let targets = pin_slots(&grid, across as f32 * COLUMN, COLUMN, held, false);
                    assert_eq!(targets.len(), across - slots.len());
                    for (r, row, col) in targets {
                        assert_eq!(row, 0);
                        assert_eq!(r.x, col as f32 * COLUMN / 4.0);
                        assert!(!occupied(&(col / 4)));
                        let mut drag = Drag::new(&pins, None, &src.tile).unwrap();
                        drag.on_grid(&grid);
                        drag.aim(Some(Zone::Free(row, col)), false);
                        let Some(smooth_core::start::RowEdit::Slots(placed)) = drag.row_edit() else { panic!("missing drop") };
                        let mut expected = slots.clone();
                        expected[held].column = col;
                        expected.sort_by_key(|s| s.column);
                        assert_eq!(placed, expected);
                    }
                }
            }
        }
    }

    #[test]
    fn pin_preview_and_drop_use_the_same_geometry_at_any_width() {
        let mut st = state(Config::default());
        st.taskbar_pins = (0..16).map(|i| i.to_string()).collect();
        let app = |id: &str| Tile::App(id.into());
        st.cfg.bar.start_large = vec![app("0"), app("8"), app("11")];
        for width in [656.0, 388.0, 260.0] {
            let mut pins = st.start_pins();
            let mut drag = smooth_core::start::Drag::new(&pins, None, &app("0")).unwrap();
            drag.aim(Some(smooth_core::start::Zone::Between(11)), false);
            st.pin_drag = Some(drag);
            let preview = layout(&st, None, width);
            assert!(st.pin_drag.take().unwrap().finish(&mut pins, "Work"));
            st.cfg.bar.start_pins = Some(pins);
            let settled = layout(&st, None, width);
            assert_eq!(preview.0, settled.0);
            assert_eq!(preview.1.cells, settled.1.cells);
            assert_eq!(settled.1.cells[10].2, 7);
            st.cfg.bar.start_pins = None;
        }
    }

    #[test]
    fn start_manual_breaks_track_the_drop_even_from_a_single_shortcut() {
        use smooth_core::start::{Drag, Zone};
        let ctx = Ctx { apps: 0, monitor: 0, w: 1366.0, h: 768.0 };
        let app = |id: &str| Tile::App(id.into());
        let mut st = state(Config::default());
        st.taskbar_pins = vec!["A".into()];
        st.apps = ["a", "b"].map(|id| smooth_platform::apps::App { id: id.into(), name: id.into(), ..Default::default() }).into();
        let initial = size(&st, ctx);
        let width = initial.0 - 2.0 * PAD;
        let cell = pin_side(&st, false, width);
        let top = letters(&st, ctx)[0].1;
        let drop = |st: &mut State, tile: &Tile, zone: Zone| {
            let mut pins = st.start_pins();
            let mut d = Drag::new(&pins, None, tile).unwrap();
            let (_, base) = layout(st, None, width);
            d.on_grid(&base);
            d.aim(Some(zone), false);
            st.pin_drag = Some(d);
            let preview = layout(st, None, width);
            let d = st.pin_drag.take().unwrap();
            let change = d.row_edit().unwrap();
            d.finish(&mut pins, "Work");
            st.cfg.bar.replace_start_pins(pins);
            st.cfg.bar.apply_row(change);
            st.cfg.repair();
            let settled = layout(st, None, width);
            assert_eq!(preview.0, settled.0);
            assert_eq!(preview.1.cells, settled.1.cells);
            assert_eq!(size(st, ctx), initial);
            settled.1
        };
        let down = drop(&mut st, &app("A"), Zone::Below(3));
        assert_eq!(down.cells, [(12, 4, 4)]);
        assert_eq!(letters(&st, ctx)[0].1, top + cell);
        let up = drop(&mut st, &app("A"), Zone::Free(0, 0));
        assert_eq!(up.cells, [(0, 0, 4)]);
        assert_eq!(letters(&st, ctx)[0].1, top);

        for id in ["B", "C", "D"] {
            st.cfg.bar.start_pins.as_mut().unwrap().set_pin(id, true);
        }
        st.cfg.bar.size_pin(app("C"), Size::Medium);
        st.cfg.bar.size_pin(app("D"), Size::Large);
        let down = drop(&mut st, &app("C"), Zone::Below(2));
        assert_eq!(down.cells.last(), Some(&(8, 7, 6)));
        let joined = drop(&mut st, &app("B"), Zone::Free(1, 4));
        assert_eq!(joined.cells, [(0, 0, 4), (14, 0, 7), (4, 7, 4), (8, 7, 6)]);
        assert_eq!(st.cfg.bar.start_slots.len(), 4);
        assert_eq!(joined.breaks, [2]);
        let back = drop(&mut st, &app("B"), Zone::Free(0, 4));
        assert_eq!(back.cells[1], (4, 0, 4));
        assert_eq!(back.cells[3], (8, 7, 6));
    }

    #[test]
    fn start_zoom_is_independent_of_the_dock() {
        let mut st = state(Config::default());
        let ctx = Ctx { apps: 0, monitor: 0, w: 1024.0, h: 690.0 };
        let initial = middle(&st, ctx, size(&st, ctx));
        for zoom in [70., 120., 150.] {
            st.size = Some(zoom);
            st.cfg.general.size = zoom;
            assert_eq!(initial, middle(&st, ctx, size(&st, ctx)));
        }
    }

    #[test]
    fn start_in_the_middle_keeps_its_field_in_place_and_off_the_bar() {
        let mut cfg = Config::default();
        cfg.search.start_at = StartAt::Middle;
        let mut st = state(cfg);
        st.taskbar_pins = (0..20).map(|i| i.to_string()).collect();
        for size in [StartSize::Small, StartSize::Normal, StartSize::Large] {
            st.cfg.search.start_size = size;
            for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (960.0, 540.0)] {
                let ctx = Ctx { apps: 0, monitor: 0, w, h };
                st.drafts.clear();
                let start = middle(&st, ctx, super::size(&st, ctx));
                st.drafts.insert(Field::Search, smooth_core::edit::TextBox::new("notes"));
                let search = middle(&st, ctx, super::size(&st, ctx));
                assert!((start.cx() - w / 2.0).abs() <= 0.5 && (start.cy() - h / 2.0).abs() <= 0.5);
                assert!(start.x >= 0.0 && start.right() <= w && start.bottom() <= h - 60.0, "{start:?} on {w}x{h}");
                assert!(search.bottom() <= h && search.y <= start.y, "{search:?} on {w}x{h}");
                assert_eq!(search.y, start.y);
            }
        }
    }
    #[test]
    fn a_letter_leads_to_where_its_apps_are() {
        let mut st = state(Config::default());
        st.apps = ["Alpha", "Beta", "Bravo", "Calc", "Delta", "Echo", "Fax", "Golf"].map(|n| smooth_platform::apps::App { id: n.into(), name: n.into(), ..Default::default() }).into();
        let ctx = Ctx { apps: 0, monitor: 0, w: 1920.0, h: 1080.0 };
        let width = size(&st, ctx).0 - 2.0 * PAD;
        let top = pins_height(&st, width) + HEADING;
        assert_eq!(letters(&st, ctx).iter().find(|l| l.0 == 'G'), Some(&('G', top + TILE)));
        st.cfg.search.apps_as = AppsAs::List;
        assert_eq!(letters(&st, ctx)[1], ('B', top + LETTER + APP));
        assert_eq!(list_height(&st, width), top + 7.0 * LETTER + 8.0 * APP);
        st.cfg.search.hidden = vec!["Alpha".into()];
        assert_eq!(letters(&st, ctx)[0], ('B', top));
        (st.cfg.search.pinned, st.cfg.search.all_apps) = (false, false);
        assert_eq!(list_height(&st, width), 0.0);
    }

    #[test]
    fn a_short_app_list_removes_empty_space_and_a_move_preserves_the_window() {
        use smooth_core::start::{Drag, Zone};
        let ctx = crate::ui::tests::screen(1080.0);
        let mut st = state(Config::default());
        st.cfg.search.start_size = StartSize::Normal;
        st.taskbar_pins = vec!["A".into(), "B".into(), "C".into()];
        let app = |n: usize| smooth_platform::apps::App { id: n.to_string(), name: n.to_string(), ..Default::default() };
        st.apps = (0..8).map(app).collect();
        let initial = size(&st, ctx);
        assert_eq!(initial.0, 6.0 * COLUMN + PAD * 2.0);
        let width = initial.0 - 2.0 * PAD;
        assert!(initial.1 < shape(&st).1 && initial.1 >= START_FRAME + list_height(&st, width));
        assert!(initial.1 <= START_FRAME + list_height(&st, width) + COLUMN);
        let tile = Tile::App("A".into());
        st.pin_resize = Some((tile.clone(), Size::Large));
        assert_eq!(size(&st, ctx), initial);
        st.pin_resize = None;
        let mut drag = Drag::new(&st.start_pins(), None, &tile).unwrap();
        drag.aim(Some(Zone::Below(5)), false);
        st.pin_drag = Some(drag);
        assert_eq!(size(&st, ctx), initial);
        st.pin_drag = None;
        st.cfg.bar.size_pin(tile.clone(), Size::Medium);
        assert_eq!(size(&st, ctx), initial);
        st.apps = (0..90).map(app).collect();
        assert_eq!(size(&st, ctx).1, shape(&st).1);
        st.cfg.search.all_apps = false;
        let pins_only = size(&st, ctx);
        st.pin_drag = Some(Drag::new(&st.start_pins(), None, &tile).unwrap());
        assert_eq!(size(&st, ctx), pins_only);
        st.pin_drag.as_mut().unwrap().aim(Some(Zone::Below(3)), false);
        assert_eq!(size(&st, ctx), pins_only);
    }

    #[test]
    fn narrow_panels_shorten_the_search_prompt_and_stack_recent_files() {
        let ctx = Ctx { w: 276.0, h: 540.0, ..crate::ui::tests::screen(1080.0) };
        let mut st = state(Config::default());
        st.cfg.search.recent = true;
        st.recent = vec![("A".into(), "a".into()), ("B".into(), "b".into())];
        let out = crate::ui::tests::Easel::new().draw(&st, ctx, size(&st, ctx), draw);
        assert!(out.spots.iter().any(|s| matches!(s.act, Act::Field(Field::Search)) && s.label == tr("Search")));
        assert_eq!(files_height(&st, out.body.unwrap().0.w), HEADING + 2.0 * FILE);
        assert_eq!(files_height(&st, 6.0 * COLUMN), HEADING + FILE);
    }

    #[test]
    fn regular_pin_captions_fit_common_names_and_offer_a_tip_if_clipped() {
        let mut st = state(Config::default());
        let ctx = crate::ui::tests::screen(1080.0);
        st.taskbar_pins = ["Приложения", "Новая папка", "Microsoft Edge", "A very long application name"].map(str::to_string).into();
        let width = size(&st, ctx).0 - 2.0 * PAD;
        let out = crate::ui::tests::Easel::new().draw(&st, ctx, (width, list_height(&st, width)), body);
        let tips: Vec<_> = out.spots.iter().filter(|s| matches!(s.act, Act::StartTile(_))).map(|s| s.tip.as_deref()).collect();
        assert_eq!(tips, [None, None, None, Some("A very long application name")]);
    }

    #[test]
    fn app_and_folder_frames_reserve_the_caption_at_all_three_sizes() {
        for size in Size::ALL {
            let factor = size.units() as f32 * 0.25;
            for pitch in [78.0, 85.5, COLUMN] {
                let side = pitch * factor;
                let spot = rect(0.0, 0.0, side, side).inset(4.0, 4.0);
                let folder = folder_tile_icon(spot, factor);
                let icon = tile_icon(spot, ICON_SIZE, factor);
                assert!(icon.w <= folder.w && folder.w <= spot.w);
                assert_eq!((icon.cx(), icon.cy()), (folder.cx(), folder.cy()));
                assert!(folder.y >= spot.y && folder.bottom() + 24.0 <= spot.bottom());
                let label = caption(rect(0.0, 0.0, side, side), folder, true);
                for rtl in [true, false] {
                    let grip = corner(spot, rtl);
                    let x = if rtl { grip.right() - 13.0 } else { grip.x + 13.0 };
                    assert!(label.bottom() <= grip.y + 11.0 || label.x >= x + 1.0 || label.right() <= x - 1.0);
                }
                if pitch == COLUMN {
                    assert_eq!((icon.w, folder.w), (ICON_SIZE * factor, FOLDER_SIZE * factor));
                    assert!(folder_radius(folder.w) < folder.h * 0.5);
                }
            }
        }
    }

    fn with_folder(n: usize) -> State {
        use smooth_core::start::{Folder, Pin, StartPins};
        let mut st = state(Config::default());
        st.cfg.bar.start_pins = Some(StartPins(vec![Pin::Folder(Folder { id: 1, name: "A folder with a deliberately long name".into(), apps: (0..n).map(|i| i.to_string()).collect() })]));
        st.start_folder = Some(1);
        st
    }

    #[test]
    fn folders_fit_their_shortcuts_and_scroll_beyond_three_rows() {
        let easel = crate::ui::tests::Easel::new();
        let ctx = crate::ui::tests::screen(1080.0);
        for (n, columns) in [(2usize, 2usize), (3, 3), (4, 2), (5, 3), (6, 3), (7, 4), (8, 4), (9, 3), (12, 4), (36, 4)] {
            let st = with_folder(n);
            let sheet = folder_size(&st, ctx);
            let (body, total) = easel.draw(&st, ctx, sheet, folder).body.unwrap();
            let rows = n.div_ceil(columns);
            assert_eq!(body.w, columns as f32 * COLUMN);
            assert_eq!(total, rows as f32 * COLUMN);
            assert_eq!(body.h, rows.min(3) as f32 * COLUMN);
            let pins = easel.draw(&st, ctx, (body.w, total), folder_body);
            assert_eq!(pins.pin_cells.len(), n);
            assert_eq!(pins.pin_cells.last().unwrap().bottom(), total);
            assert!(pins.pin_cells.iter().all(|r| r.right() <= body.w));
        }
    }

    #[test]
    fn mixed_sizes_in_a_folder_use_available_width_without_moving_during_a_drag() {
        use smooth_core::start::{Drag, Zone};
        let ctx = crate::ui::tests::screen(1080.0);
        let mut st = with_folder(2);
        let app = |id: &str| Tile::App(id.into());
        st.cfg.bar.size_pin(app("0"), Size::Medium);
        st.cfg.bar.size_pin(app("1"), Size::Large);
        let wide = folder_size(&st, ctx);
        assert_eq!(wide, (4.0 * COLUMN + 2.0 * FOLDER_PAD, COLUMN * 1.75 + FOLDER_FRAME));
        let mut drag = Drag::new(&st.start_pins(), Some(1), &app("0")).unwrap();
        drag.aim(Some(Zone::Between(2)), false);
        st.pin_drag = Some(drag);
        assert_eq!(wide, folder_size(&st, ctx));
        st.pin_drag = None;
        st.field = Some(Field::FolderName);
        let narrow = Ctx { w: 276.0, h: 540.0, ..ctx };
        let sheet = folder_size(&st, narrow);
        let panel = size(&st, narrow);
        assert!(sheet.0 <= panel.0 - 24.0 && sheet.1 <= panel.1 - 32.0);
        let out = crate::ui::tests::Easel::new().draw(&st, narrow, sheet, folder);
        let (body, total) = out.body.unwrap();
        assert!(out.edits.iter().any(|(f, field, _)| *f == Field::FolderName && field.right() <= sheet.0 && field.bottom() <= body.y));
        assert!(total >= 3.25 * pin_side(&st, true, body.w));
    }

    #[test]
    fn folder_avoids_extra_scrolling_and_stays_put_until_resize_finishes() {
        let mut st = with_folder(6);
        for (i, size) in [Size::Large, Size::Medium, Size::Large, Size::Normal, Size::Normal, Size::Medium].into_iter().enumerate() {
            st.cfg.bar.size_pin(Tile::App(i.to_string()), size);
        }
        assert_eq!(folder_grid(&st, 4), (4, 20));
        let mut st = with_folder(3);
        st.cfg.bar.size_pin(Tile::App("0".into()), Size::Medium);
        let before = folder_grid(&st, 4);
        st.pin_resize = Some((Tile::App("1".into()), Size::Medium));
        assert_eq!(folder_grid(&st, 4), before);
    }

    #[test]
    fn folder_previews_centre_each_row_inside_the_tile() {
        for side in Size::ALL.map(|s| FOLDER_SIZE * s.units() as f32 * 0.25) {
            let r = rect(31.5, 72.0, side, side);
            for count in 1..=9 {
                let icons: Vec<_> = (0..count).map(|i| miniature(r, count, i)).collect();
                let cols = if count <= 4 { 2 } else { 3 };
                for row in icons.chunks(cols) {
                    assert!(((row[0].x + row.last().unwrap().right()) / 2.0 - r.cx()).abs() < 0.001);
                    assert!(row.windows(2).all(|p| p[0].right() < p[1].x));
                }
                assert!(icons.iter().all(|i| i.x > r.x && i.y > r.y && i.right() < r.right() && i.bottom() < r.bottom()));
                assert!(((icons[0].y + icons.last().unwrap().bottom()) / 2.0 - r.cy()).abs() < 0.001);
                assert!(icons.iter().zip(icons.iter().skip(cols)).all(|(a, b)| a.bottom() < b.y));
            }
        }
    }
}
