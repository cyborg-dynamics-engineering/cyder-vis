use super::*;
use crate::can_parser::CanParser;
use std::mem::swap;

pub(super) struct Other {
    pub(super) engine: Engine,
    pub(super) live: Live,
    pub(super) tx: Transmit,
    pub(super) trace: Trace,
    pub(super) mapping: databases::Editor,
    pub(super) project: project::State,
    pub(super) tab: Tab,
}

fn caption(bus: &Engine) -> String {
    let residual = bus
        .residual_us
        .map_or_else(|| "—".into(), |t| format!("{t:+} µs"));
    format!(
        "Bus {} · {} · {} RX · {} lost · {}",
        bus.slot.unwrap(),
        bus.connected().unwrap_or("offline"),
        bus.received,
        bus.health.lost(),
        residual
    )
}
impl App {
    pub(super) fn enable_pair(&mut self) {
        match self.engine.dual_engine() {
            Ok(engine) => {
                self.tx.stop_all(&mut self.engine);
                let mut trace = Trace::new();
                trace.inherit_filters(&self.trace);
                self.other = Some(Box::new(Other {
                    engine,
                    live: Default::default(),
                    tx: Default::default(),
                    trace,
                    mapping: Default::default(),
                    project: Default::default(),
                    tab: Tab::Interface,
                }));
            }
            Err(e) => self.engine.error(e),
        }
    }
    pub(super) fn switch_bus(&mut self) {
        let Some(other) = self.other.as_mut() else {
            return;
        };
        self.tx.stop_all(&mut self.engine);
        other.tx.stop_all(&mut other.engine);
        swap(&mut self.engine, &mut other.engine);
        swap(&mut self.live, &mut other.live);
        swap(&mut self.tx, &mut other.tx);
        swap(&mut self.trace, &mut other.trace);
        swap(&mut self.mapping, &mut other.mapping);
        swap(&mut self.project, &mut other.project);
        self.probe = Default::default();
        swap(&mut self.tab, &mut other.tab);
        self.dragging_tab = None;
    }
    pub(super) fn tick_peer(&mut self, ctx: &Context) {
        let Some(other) = self.other.as_mut() else {
            return;
        };
        other.engine.tick();
        self.interfaces.check_peer(&mut other.engine);
        other.tx.tick(&mut other.engine);
        other.live.update(&mut other.engine);
        other.engine.update_peer(&self.engine);
        self.engine.update_peer(&other.engine);
        for error in other.engine.errors.drain(..) {
            self.engine
                .error(format!("Bus {} · {error}", other.engine.slot.unwrap()));
        }
        if other.engine.connected().is_some() {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }
    pub(super) fn pair_bar(&mut self, ctx: &Context) {
        let Some(other) = self.other.as_ref() else {
            return;
        };
        let peer = &other.engine;
        let mut switch = false;
        let mut leave = false;
        egui::TopBottomPanel::top("two buses").show(ctx,|ui|{
            ui.horizontal_wrapped(|ui|{
                let (first,second)=if self.engine.slot==Some(1){(&self.engine,peer)}else{(peer,&self.engine)};
                for bus in [first,second]{
                    let selected=bus.slot==self.engine.slot;
                    if ui.add_enabled(self.picker.is_none(),Button::selectable(selected,caption(bus))).on_hover_text(bus.health.description()).clicked()&&!selected{switch=true;}
                }
                let maps=if ui.button("View both maps").on_hover_text("Use both bus assignments for MF4 playback and export.").clicked(){Some(CanParser::paired(&first.parser,&second.parser))}else{None};
                if let Some(maps)=maps && let Err(e)=self.viewer.use_map(ctx,maps,"Bus 1 + 2 · uncalibrated".into()){self.engine.error(e);}
                if let Some(path)=&self.joined{
                    if ui.button("Stop joint recording").on_hover_text(path.display().to_string()).clicked(){
                        self.joined=None;
                        if let Err(e)=self.engine.stop_pair(peer){self.engine.error(e);}
                    }
                }else if ui.add_enabled(peer.connected().is_some()&&self.engine.connected().is_some(),Button::new("Record both…")).clicked()&&let Some(dir)=rfd::FileDialog::new().pick_folder(){
                    match self.engine.start_pair(peer,&dir){Ok(path)=>self.joined=Some(path),Err(e)=>self.engine.error(e)}
                }
                leave=ui.add_enabled(self.joined.is_none()&&peer.connected().is_none()&&!peer.tx_stopping(),Button::new("Single bus")).on_hover_text("Keep this slot and discard the disconnected slot.").clicked();
            });
            ui.horizontal_wrapped(|ui|{
                if self.engine.tx_enabled(){
                    ui.strong(format!("TX target · Bus {} · {}",self.engine.slot.unwrap(),self.engine.interface()));
                }else if !self.engine.receive_only && ui.add_enabled(self.engine.connected().is_some()&&!self.engine.tx_stopping()&&!peer.tx_stopping(),Button::new(format!("Select bus {} for TX",self.engine.slot.unwrap()))).clicked()&&let Err(e)=self.engine.permit_tx(peer){self.engine.error(e);}
                ui.colored_label(ui.visuals().warn_fg_color,"Uncalibrated · first stamp per bus aligned to host arrival · offsets vs host, not verified latency");
            });
        });
        if switch {
            self.switch_bus();
        } else if leave {
            self.engine.leave_dual();
            self.other = None;
        }
    }
}
