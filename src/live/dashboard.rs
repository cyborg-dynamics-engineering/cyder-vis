//! Dashboard widgets share a single decoded history per CAN signal.
mod canvas;
mod drawer;
pub(super) use drawer::Deck;
mod chart;
mod editor;

use super::{COLORS, Live, Series};
use crate::engine::{Engine, Id};
use egui::{Color32, Pos2, Rect, RichText, Ui, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};

const LIMIT: usize = 1024;
const EXTENT: f32 = 16384.;
const ACCENT: Color32 = COLORS[0];
type Source = (Id, String);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Kind {
    Chart,
    Value,
    Gauge,
    Bar,
    Indicator,
    Text,
}

impl Kind {
    const DATA: [Self; 5] = [
        Self::Chart,
        Self::Value,
        Self::Gauge,
        Self::Bar,
        Self::Indicator,
    ];
    fn name(self) -> &'static str {
        match self {
            Self::Chart => "Chart",
            Self::Value => "Value",
            Self::Gauge => "Gauge",
            Self::Bar => "Bar",
            Self::Indicator => "Indicator",
            Self::Text => "Text",
        }
    }

    fn size(self) -> Vec2 {
        match self {
            Self::Chart => vec2(512., 240.),
            Self::Gauge => vec2(256., 240.),
            Self::Text => vec2(320., 64.),
            _ => vec2(256., 144.),
        }
    }
    fn minimum(self) -> Vec2 {
        match self {
            Self::Chart => vec2(384., 176.),
            Self::Gauge => vec2(176., 160.),
            Self::Text => vec2(80., 40.),
            _ => vec2(144., 104.),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    source: Source,
    label: String,
    color: [u8; 3],
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    lines: Vec<Line>,
    bounds: Option<[f64; 2]>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Widget {
    kind: Kind,
    rows: Vec<Row>,
    span_us: i64,
    #[serde(skip)]
    chart: chart::State,
    label: String,
    color: [u8; 3],
    background: [u8; 3],
    position: [f32; 2],
    size: [f32; 2],
    range: [f64; 2],
    decimals: usize,
    threshold: f64,
    text_size: f32,
}

fn bytes(c: Color32) -> [u8; 3] {
    [c.r(), c.g(), c.b()]
}
fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

impl Widget {
    fn lines(&self) -> impl Iterator<Item = &Line> {
        self.rows.iter().flat_map(|row| &row.lines)
    }
    fn minimum(&self) -> Vec2 {
        let mut min = self.kind.minimum();
        if self.kind == Kind::Chart {
            min.y += self.rows.len().saturating_sub(1) as f32 * 104.;
        }
        min
    }
    fn rect(&self) -> Rect {
        Rect::from_min_size(self.position.into(), self.size.into())
    }
    fn set_kind(&mut self, kind: Kind) {
        self.kind = kind;
        self.size = Vec2::from(self.size)
            .max(self.minimum())
            .min(Vec2::splat(EXTENT))
            .into();
        self.position = Pos2::from(self.position)
            .min(pos2(EXTENT, EXTENT) - Vec2::from(self.size))
            .into();
    }
    fn value(&self, value: f64) -> String {
        if value.abs() >= 1e8 || (value != 0. && value.abs() < 10_f64.powi(-(self.decimals as i32)))
        {
            format!("{:.*e}", self.decimals, value)
        } else {
            format!("{:.*}", self.decimals, value)
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Sheet {
    #[serde(default = "first_name")]
    name: String,
    grid: u32,
    snap: bool,
    widgets: Vec<Widget>,
}

fn first_name() -> String {
    "Dashboard 1".into()
}

impl Default for Sheet {
    fn default() -> Self {
        Self {
            name: first_name(),
            grid: 16,
            snap: true,
            widgets: vec![],
        }
    }
}

impl Sheet {
    pub(super) fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty()
            || self.name.chars().count() > 64
            || self.name.chars().any(char::is_control)
            || !(8..=64).contains(&self.grid)
            || self.widgets.len() > LIMIT
            || self.widgets.iter().flat_map(Widget::lines).count() > LIMIT
        {
            return Err("Invalid dashboard grid or widget count.".into());
        }
        for w in &self.widgets {
            let rect = w.rect();
            let min = w.minimum();
            if !rect.is_finite()
                || rect.min.x < 0.
                || rect.min.y < 0.
                || rect.max.x > EXTENT
                || rect.max.y > EXTENT
                || w.size[0] < min.x
                || w.size[1] < min.y
                || w.label.chars().count() > 1024
                || !(10. ..=96.).contains(&w.text_size)
                || w.decimals > 6
                || !w.threshold.is_finite()
                || w.range[0] >= w.range[1]
                || !(w.range[1] - w.range[0]).is_finite()
                || !(10_000..=30_000_000).contains(&w.span_us)
                || (w.kind == Kind::Text) != w.rows.is_empty()
                || w.rows.len() > 32
                || (w.kind != Kind::Chart && w.lines().count() > 1)
                || w.rows.iter().any(|r| {
                    r.lines.is_empty()
                        || r.lines.len() > 16
                        || r.bounds
                            .is_some_and(|[a, b]| a >= b || !(b - a).is_finite())
                })
                || w.lines().any(|l| {
                    let (Id(id, extended), _) = &l.source;
                    l.label.chars().count() > 128
                        || *id > if *extended { 0x1fff_ffff } else { 0x7ff }
                })
            {
                return Err("Invalid dashboard widget settings.".into());
            }
        }
        Ok(())
    }

    fn align(&self, v: Vec2) -> Vec2 {
        if self.snap {
            let step = self.grid as f32;
            (v / step).round() * step
        } else {
            v
        }
    }

    // Try the current viewport first, then continue the sheet below occupied rows.
    fn place(&mut self, mut w: Widget, viewport: Rect) -> Result<usize, String> {
        if self.widgets.len() >= LIMIT
            || self.widgets.iter().flat_map(Widget::lines).count() + w.lines().count() > LIMIT
        {
            return Err("Dashboard is full.".into());
        }
        let step = self.grid as f32;
        let size = self
            .align(w.size.into())
            .max(w.minimum())
            .min(Vec2::splat(EXTENT));
        w.size = size.into();
        let start = self
            .align(viewport.min.to_vec2() + Vec2::splat(step))
            .max(Vec2::ZERO)
            .min(Vec2::splat(EXTENT) - size);
        let edge = viewport.right().max(start.x + size.x).min(EXTENT);
        let mut at = start;
        let mut next_y = EXTENT;
        loop {
            let rect = Rect::from_min_size(at.to_pos2(), size);
            let Some(hit) = self
                .widgets
                .iter()
                .find(|o| o.rect().expand(3.).intersects(rect))
            else {
                break;
            };
            let next = self.align(hit.rect().max.to_vec2() + Vec2::splat(step));
            at.x = next.x;
            next_y = next_y.min(next.y);
            if at.x + size.x > edge {
                at.x = start.x;
                at.y = next_y;
                next_y = EXTENT;
            }
            if at.y + size.y > EXTENT {
                // A crowded viewport near the end of the sheet still accepts a drop.
                at = start;
                break;
            }
        }
        w.position = at.into();
        self.widgets.push(w);
        Ok(self.widgets.len() - 1)
    }
}

#[derive(Default)]
pub(super) struct Dashboard {
    pub(super) sheet: Sheet,
    timeline: bool,
    editing: Option<usize>,
    picker: Option<editor::Picker>,
    viewport: Option<Rect>,
    grab: Option<canvas::Grab>,
    reveal: Option<usize>,
    offset: Option<Vec2>,
}

impl Dashboard {
    pub(super) fn reset_charts(&mut self) {
        for w in &mut self.sheet.widgets {
            w.chart = Default::default();
        }
    }

    pub(super) fn drop_signals(&mut self) {
        self.sheet.widgets.retain(|w| w.kind == Kind::Text);
        self.editing = None;
        self.picker = None;
        self.grab = None;
        self.reveal = None;
    }

    fn place(&mut self, w: Widget) -> Result<usize, String> {
        let viewport = self
            .viewport
            .unwrap_or(Rect::from_min_size(Pos2::ZERO, vec2(1120., 640.)));
        let i = self.sheet.place(w, viewport)?;
        self.reveal = Some(i);
        Ok(i)
    }

    fn add(
        &mut self,
        kind: Kind,
        source: Option<Source>,
        range: [f64; 2],
        label: String,
    ) -> Result<usize, String> {
        let color = if kind == Kind::Text {
            Color32::from_rgb(222, 232, 242)
        } else {
            COLORS[self
                .sheet
                .widgets
                .iter()
                .filter(|w| w.kind != Kind::Text)
                .count()
                % COLORS.len()]
        };
        let rows = source
            .into_iter()
            .map(|source| Row {
                lines: vec![Line {
                    label: source.1.chars().take(128).collect(),
                    source,
                    color: bytes(color),
                }],
                bounds: None,
            })
            .collect();
        self.place(Widget {
            kind,
            rows,
            label: label.chars().take(1024).collect(),
            color: bytes(color),
            background: [27, 36, 48],
            span_us: 10_000_000,
            chart: Default::default(),
            position: [0.; 2],
            size: kind.size().into(),
            range,
            decimals: 2,
            threshold: 1.,
            text_size: 24.,
        })
    }
}

struct Signal {
    index: usize,
    unit: String,
    range: [f64; 2],
}
fn signal(engine: &Engine, (id, name): &Source) -> Result<Signal, String> {
    let raw = id.0 | if id.1 { 1 << 31 } else { 0 };
    let (index, s) = engine
        .parser
        .dbc()
        .and_then(|d| d.messages.iter().find(|m| m.id.raw() == raw))
        .and_then(|m| m.signals.iter().enumerate().find(|(_, s)| s.name == *name))
        .ok_or_else(|| format!("Dashboard signal {name} is missing. Check the linked DBC."))?;
    let range = if s.min < s.max && (s.max - s.min).is_finite() {
        [s.min, s.max]
    } else {
        [-100., 100.]
    };
    Ok(Signal {
        index,
        unit: s.unit.clone(),
        range,
    })
}

impl Live {
    pub(super) fn sync_series(&mut self, engine: &mut Engine) -> Result<(), String> {
        // Retain one history per source across all sheets. Only sources on
        // the current sheet contribute a colour to Receive and Timeline.
        use std::collections::HashMap;
        let mut sources = HashMap::new();
        let lines = || {
            self.boards.items.iter().enumerate().flat_map(|(i, board)| {
                board
                    .sheet
                    .widgets
                    .iter()
                    .flat_map(Widget::lines)
                    .map(move |line| (i, line))
            })
        };
        for (i, line) in lines() {
            let color = sources
                .entry(line.source.0)
                .or_insert_with(HashMap::new)
                .entry(line.source.1.as_str())
                .or_insert(None);
            if i == self.boards.active && color.is_none() {
                *color = Some(rgb(line.color));
            }
        }
        self.series.retain_mut(|s| {
            if let Some(color) = sources
                .get_mut(&s.id)
                .and_then(|by_name| by_name.remove(s.name.as_str()))
            {
                s.active_color = color;
                true
            } else {
                false
            }
        });
        // Keep first-appearance order for newly added timeline lanes.
        for (_, line) in lines() {
            let src = &line.source;
            let Some(active_color) = sources
                .get_mut(&src.0)
                .and_then(|by_name| by_name.remove(src.1.as_str()))
            else {
                continue;
            };

            let info = signal(engine, src)?;
            let mut series = Series {
                id: src.0,
                name: src.1.clone(),
                signal: info.index,
                unit: info.unit,
                active_color,
                points: Default::default(),
                latest: None,
            };
            // A newly added readout should immediately reflect a held or infrequent frame.
            if let Some(sample) = engine.rows.iter().find(|r| Id::of(&r.frame) == src.0)
                && let Some(active) = engine.parser.signals(&sample.frame)
                && let Some(s) = active.message.signals.get(info.index)
                && active.active(s)
                && let Some(v) = engine.parser.value(active.message, s, sample.frame.data())
            {
                series.push(
                    sample.frame.timestamp().unwrap_or_default(),
                    v,
                    sample.frame.trace_number,
                );
            }
            self.series.push(series);
        }

        engine.set_plotted(self.series.iter().map(|s| s.id).collect());
        Ok(())
    }

    pub(super) fn add_chart(&mut self, engine: &Engine, id: Id, name: &str) -> Result<(), String> {
        let src = (id, name.to_owned());
        let info = signal(engine, &src)?;
        let i =
            self.boards
                .current_mut()
                .add(Kind::Chart, Some(src), info.range, name.to_owned())?;
        if self.view.span > 0 {
            self.boards.current_mut().sheet.widgets[i].span_us =
                self.view.span.clamp(10_000, 30_000_000);
        }
        Ok(())
    }

    pub(super) fn toggle(&mut self, engine: &mut Engine, id: Id, name: String) {
        let result = if let Some(i) = self.boards.current().sheet.widgets.iter().position(|w| {
            w.kind == Kind::Chart
                && w.lines().count() == 1
                && w.lines().any(|l| l.source.0 == id && l.source.1 == name)
        }) {
            self.boards.current_mut().remove(i);
            self.sync_series(engine)
        } else {
            self.add_chart(engine, id, &name)
                .and_then(|_| self.sync_series(engine))
        };
        if let Err(error) = result {
            engine.error(error);
        }
    }

    pub fn dashboard(&mut self, ui: &mut Ui, engine: &mut Engine) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            self.boards.menu_button(ui);
            ui.separator();
            let board = self.boards.current_mut();
            ui.selectable_value(&mut board.timeline, false, "Sheet");
            ui.selectable_value(&mut board.timeline, true, "Timeline");
            ui.separator();
            if !board.timeline {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("+ Add widget")
                                .strong()
                                .color(Color32::from_rgb(15, 31, 37)),
                        )
                        .fill(ACCENT),
                    )
                    .clicked()
                {
                    board.editing = None;
                    board.picker = Some(editor::Picker::default());
                }
                if ui.button("+ Text").clicked() {
                    board.picker = None;
                    match board.add(Kind::Text, None, [0., 1.], "Text".into()) {
                        Ok(i) => board.editing = Some(i),
                        Err(e) => engine.error(e),
                    }
                }
                ui.separator();
                ui.label("Grid");
                ui.add(
                    egui::DragValue::new(&mut board.sheet.grid)
                        .range(8..=64)
                        .suffix(" px"),
                )
                .on_hover_text("Distance between dots");
                ui.checkbox(&mut board.sheet.snap, "Snap")
                    .on_hover_text("Align to the grid when moving or resizing");
                if ui
                    .button("Home")
                    .on_hover_text("Scroll to the top left")
                    .clicked()
                {
                    board.offset = Some(Vec2::ZERO);
                }
                ui.separator();
            }
            if !cfg!(target_arch = "wasm32")
                && ui
                    .button(if engine.display_paused {
                        "Resume view"
                    } else {
                        "Pause view"
                    })
                    .on_hover_text("Freeze all live displays. Acquisition and recording continue.")
                    .clicked()
            {
                engine.display_paused = !engine.display_paused;
                if !engine.display_paused {
                    self.view.center = None;
                }
            }
            if let Some(n) = self.source
                && ui.button(format!("Show frame #{n}")).clicked()
            {
                self.locate = Some(n);
            }
            if board.timeline
                && let Some(t) = self.view.playhead
            {
                ui.label(format!("Cursor {:.6} s (app)", t as f64 / 1e6));
            }
        });
        if self.boards.drawer(ui) {
            self.source = None;
            self.view = Default::default();
            if let Err(e) = self.sync_series(engine) {
                engine.error(e);
            }
        }
        let board = self.boards.current_mut();
        if board.timeline {
            self.timeline(ui);
            return;
        }
        if let Some(p) = board.canvas(ui, &self.series, self.now) {
            self.source = p.source;
            self.view.focus(p.us);
        }
        match board.windows(ui, engine) {
            Ok(true) => {
                if let Err(e) = self.sync_series(engine) {
                    engine.error(e);
                }
            }
            Err(e) => engine.error(e),
            _ => {}
        }
    }
}

impl Series {
    fn matches(&self, line: &Line) -> bool {
        self.id == line.source.0 && self.name == line.source.1
    }
}
