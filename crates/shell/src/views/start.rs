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
const TILE: f32 = 92.0;
const COLUMN: f32 = 110.0;
pub const ICON_SIZE: f32 = 40.0;
pub const FOLDER_RADIUS: f32 = 11.5;
pub const HEADER: f32 = 30.0;
const FOLDER_COLS: usize = 4;
pub const ROWS: usize = 7;
const ROW: f32 = 50.0;
/// The card next to the results: its picture, names and button, and a line for everything else that can be done.
const CARD: f32 = 198.0;
const LINE: f32 = 34.0;
/// What stands above the recent files and all apps.
const HEADING: f32 = 34.0;
const FILE: f32 = 48.0;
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
    let pins = tiles.iter().map(|tile| {
        let column = match &edit {
            Some(change) if tile == &change.tile => change.column,
            Some(change) if Some(tile) == change.replaces.as_ref() => None,
            _ if folder.is_none() => st.cfg.bar.start_rows.iter().find(|r| r.tile == *tile).map(|r| r.column),
            _ => None,
        };
        (pin_size(st, tile), column)
    });
    let grid = Grid::pack(cols(st, folder.is_some(), width), pins);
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
    let mut y = pins_height(st, width) + files_height(st) + HEADING;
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
fn files_height(st: &State) -> f32 {
    match recent(st) {
        0 => 0.0,
        n => HEADING + n.div_ceil(2) as f32 * FILE,
    }
}
fn list_height(st: &State, width: f32) -> f32 {
    let apps = match st.cfg.search.apps_as {
        _ if listed(st).is_empty() => 0.0,
        AppsAs::Grid => HEADING + listed(st).len().div_ceil(cols(st, false, width)) as f32 * TILE,
        AppsAs::List => HEADING + rows(st).iter().map(row_height).sum::<f32>(),
    };
    pins_height(st, width) + files_height(st) + apps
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
    let (cols, mut height) = shape(st);
    let (w, h) = room(st, ctx);
    let width = (2.0 * PAD + cols as f32 * COLUMN).min(w);
    if !st.cfg.search.all_apps {
        height = height.min(146.0 + list_height(st, width - 2.0 * PAD));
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
    ui.field(a.cut_top(48.0), Field::Search, tr("Search apps, files and the web"), Some(g::SEARCH), 15.0);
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

fn folder_icon<'a>(ui: &Ui, r: Rect, apps: impl Iterator<Item = &'a str> + Clone) {
    if !ui.p.sees(r.inset(-4.0, -4.0)) {
        return;
    }
    let radius = FOLDER_RADIUS * r.w / ICON_SIZE;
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
    let r = ui.p.area().center(ICON_SIZE, ICON_SIZE);
    match tile {
        Tile::App(id) => app_icon(ui, r, id),
        Tile::Folder(id) => {
            if let Some(f) = ui.st.cfg.bar.start_pins.as_ref().and_then(|p| p.folder(*id)) {
                folder_icon(ui, r, f.apps.iter().map(String::as_str));
            }
        }
    }
}

pub fn folder_size(st: &State, ctx: Ctx) -> (f32, f32) {
    let panel = size(st, ctx);
    let width = 436.0f32.min(panel.0 - 24.0);
    let units = layout(st, st.start_folder, width - 2.0 * PAD).1.height.clamp(4, 12);
    let height = 80.0 + pin_side(st, true, width - 2.0 * PAD) * units as f32 * 0.25;
    (width, height.min(panel.1 - 32.0))
}

pub fn folder(ui: &mut Ui) {
    let Some(f) = ui.st.start_folder() else { return };
    let mut a = ui.p.area().inset(PAD, PAD);
    let header = a.cut_top(38.0);
    if ui.st.field == Some(Field::FolderName) {
        ui.field(header.inset(24.0, 0.0), Field::FolderName, tr("Folder name"), None, 16.0);
    } else {
        let width = (ui.p.measure(&f.name, 16.0, 600) + 32.0).clamp(72.0, header.w);
        let title = header.center(width, header.h);
        let s = ui.spot(title, &f.name, 12.0, Act::EditFolder(f.id));
        s.tip = Some(tr("Rename").into());
        ui.center(&f.name, title.inset(8.0, 0.0), 16.0, 600, ui.c.text);
    }
    a.cut_top(6.0);
    ui.out.body = Some((a, pin_side(ui.st, true, a.w) * layout(ui.st, Some(f.id), a.w).1.height.max(4) as f32 * 0.25));
}

pub fn folder_body(ui: &mut Ui) {
    let Some(f) = ui.st.start_folder() else { return };
    let mut a = ui.p.area();
    grid(ui, &mut a, Some(f.id));
}

/// The icon is always proportional to the selected size. Inferring that size
/// from the rectangle alone is ambiguous when the window is narrow.
pub fn tile_icon(spot: Rect, factor: f32) -> Rect {
    let edge = (ICON_SIZE * factor).min((spot.h - 26.0).max(1.0));
    spot.center(edge, edge).offset(0.0, -11.0)
}

/// Bottom trailing corner. The last few pixels are left clear of the scrollbar.
pub fn corner(spot: Rect, rtl: bool) -> Rect {
    rect(if rtl { spot.x } else { spot.right() - 21.0 }, spot.bottom() - 21.0, 21.0, 21.0)
}

fn tile_name(ui: &Ui, r: Rect, icon: Rect, name: &str, enlarged: bool) {
    let area = rect(r.x + 5.0, icon.bottom() + 4.0, r.w - 10.0, 20.0);
    ui.center(name, area, if enlarged { 14.0 } else { 12.0 }, if enlarged { 600 } else { 400 }, ui.c.text);
}

/// Draw both the static tiles and their individual layers during a drag.
pub fn paint_tile(ui: &Ui, r: Rect, tile: &Tile, group: Option<&str>) {
    let q = r.inset(4.0, 4.0);
    let size = pin_size(ui.st, tile);
    if size != Size::Normal {
        ui.plate(q, 16.0, ui.c.card);
    }
    let icon = tile_icon(q, size.units() as f32 * 0.25);
    let name = |title: &str| {
        if ui.st.pin_resize.as_ref().is_some_and(|(active, _)| tile == active) {
            let at = rect(r.cx() - 26.0, icon.bottom() + 3.0, 52.0, 20.0);
            ui.plate(at, 10.0, ui.c.accent);
            ui.center(&smooth_core::i18n::percent(size.percent()), at, 12.0, 600, ui.c.on_accent);
        } else {
            tile_name(ui, r, icon, title, size != Size::Normal);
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
        ui.out.pin_breaks = grid.breaks;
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
    for (tile, (x, y, span)) in tiles.iter().zip(grid.cells) {
        let r = rect(band.x + x as f32 * unit, band.y + y as f32 * unit, span as f32 * unit, span as f32 * unit);
        ui.out.pin_cells.push(r);
        if drag.is_some() {
            continue;
        }
        let q = r.inset(4.0, 4.0);
        let act = Act::StartTile(tile.clone());
        match tile {
            Tile::App(id) => {
                ui.spot(q, &st.app_name(id), 16.0, act).alt = Act::Open(What::Menu(Menu::StartApp(id.clone())));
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
        if let Some(r) = ui.out.pin_cells.get(d.gap).filter(|_| matches!(d.target, Target::Insert | Target::NewRow(_) | Target::Leading(..))) {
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
        for row in st.recent[..recent(st)].chunks(2) {
            for ((name, path), mut r) in row.iter().zip(a.cut_top(FILE).columns(2, 6.0)) {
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
            ui.spot(q, &app.name, 16.0, Act::Launch(app.id.clone())).alt = Act::Open(What::Menu(Menu::StartApp(app.id.clone())));
            let icon = tile_icon(q, 1.0);
            app_icon(ui, icon, &app.id);
            tile_name(ui, r, icon, &app.name, false);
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
        let up = drop(&mut st, &app("A"), Zone::Between(0));
        assert_eq!(up.cells, [(0, 0, 4)]);
        assert_eq!(letters(&st, ctx)[0].1, top);

        for id in ["B", "C", "D"] {
            st.cfg.bar.start_pins.as_mut().unwrap().set_pin(id, true);
        }
        st.cfg.bar.size_pin(app("C"), Size::Medium);
        st.cfg.bar.size_pin(app("D"), Size::Large);
        let down = drop(&mut st, &app("C"), Zone::Below(2));
        assert_eq!(down.cells.last(), Some(&(8, 7, 6)));
        let joined = drop(&mut st, &app("B"), Zone::Leading(3, 1));
        assert_eq!(joined.cells, [(0, 0, 4), (4, 0, 7), (4, 7, 4), (8, 7, 6)]);
        assert_eq!(st.cfg.bar.start_rows.len(), 1);
        assert_eq!(joined.breaks, [2]);
        drop(&mut st, &app("B"), Zone::Between(1));
        assert!(st.cfg.bar.start_rows.is_empty());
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
        let top = pins_height(&st, 660.0) + HEADING;
        assert_eq!(letters(&st, ctx).iter().find(|l| l.0 == 'G'), Some(&('G', top + TILE)));
        st.cfg.search.apps_as = AppsAs::List;
        assert_eq!(letters(&st, ctx)[1], ('B', top + LETTER + APP));
        assert_eq!(list_height(&st, 660.0), top + 7.0 * LETTER + 8.0 * APP);
        st.cfg.search.hidden = vec!["Alpha".into()];
        assert_eq!(letters(&st, ctx)[0], ('B', top));
        (st.cfg.search.pinned, st.cfg.search.all_apps) = (false, false);
        assert_eq!(list_height(&st, 660.0), 0.0);
    }

    #[test]
    fn folder_previews_centre_each_row_inside_the_tile() {
        for side in [ICON_SIZE, 60.0, 70.0] {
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
