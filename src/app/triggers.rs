use crate::{
    engine::{Engine, Id},
    incident::{Config, Level},
};
use egui::{DragValue, Ui};

fn identifier(ui: &mut Ui, id: &mut Id) {
    ui.label("ID (hex)");
    ui.checkbox(&mut id.1, "Extended");
    let max = if id.1 { 0x1fff_ffff } else { 0x7ff };
    ui.add(
        DragValue::new(&mut id.0)
            .hexadecimal(if id.1 { 8 } else { 3 }, false, true)
            .range(0..=max),
    );
}

pub(super) fn ui(ui: &mut Ui, engine: &mut Engine, config: &mut Config, directory: &str) {
    ui.collapsing("Triggered recording",|ui|{
        ui.weak("Saves all raw frames as MF4 in the recording folder. Rotation deletes the oldest clips from this run.");
        ui.add_enabled_ui(!engine.incident.armed,|ui|{
            ui.horizontal_wrapped(|ui|{
                ui.label("Before");
                ui.add(DragValue::new(&mut config.pre_ms).range(0..=3_600_000).suffix(" ms"));
                ui.label("After");
                ui.add(DragValue::new(&mut config.post_ms).range(1..=3_600_000).suffix(" ms"));
                ui.label("History");
                ui.add(DragValue::new(&mut config.capacity).range(1..=2_000_000).suffix(" frames"));
                ui.label("Keep");
                ui.add(DragValue::new(&mut config.keep).range(1..=1000).suffix(" clips"));
                ui.checkbox(&mut config.rearm,"Auto rearm");
            });
            ui.horizontal_wrapped(|ui|{
                ui.checkbox(&mut config.bus_changes,"Bus state change");
                let mut on=config.heartbeat.is_some();
                if ui.checkbox(&mut on,"Missing heartbeat").changed(){
                    config.heartbeat=on.then_some(Id(0,false));
                }
                if let Some(id)=&mut config.heartbeat{
                    identifier(ui,id);
                    ui.weak("Uses the rule set in Timing.");
                }
            });
            ui.horizontal_wrapped(|ui|{
                let mut on=config.level.is_some();
                if ui.checkbox(&mut on,"Rising threshold").changed(){
                    config.level=on.then(||Level{id:Id(0,false),signal:String::new(),limit:1.,hysteresis:0.1});
                }
                if let Some(level)=&mut config.level{
                    identifier(ui,&mut level.id);
                    ui.add(egui::TextEdit::singleline(&mut level.signal).desired_width(140.).hint_text("DBC signal"));
                    ui.label("Limit");
                    ui.add(DragValue::new(&mut level.limit).speed(0.1));
                    ui.label("Hysteresis");
                    ui.add(DragValue::new(&mut level.hysteresis).speed(0.01));
                }
            });
            if ui.add_enabled(engine.timing.connected,egui::Button::new("Arm triggered recording")).clicked()
                && let Err(e)=engine.arm(config.clone(),directory.into()){engine.error(e);}
        });
    });
    if engine.incident.armed {
        ui.horizontal_wrapped(|ui| {
            ui.strong(if engine.incident.capturing {
                "Saving incident"
            } else {
                "Armed"
            });
            ui.label(format!("{} frames buffered", engine.incident.retained));
            if ui.button("Manual marker").clicked() {
                engine.mark();
            }
            if ui.button("Disarm").clicked() {
                engine.disarm();
            }
        });
    }
    if let Some(warning) = &engine.incident.warning {
        ui.colored_label(ui.visuals().warn_fg_color, warning);
    }
    if let Some(path) = &engine.incident.path {
        let name = path.display().to_string();
        ui.add(egui::Label::new(&name).truncate())
            .on_hover_text(name);
    }
}
