use super::{Browser, Command};
use crate::recording::compare::{Options, Report, Stats};
use egui::{Button, DragValue, ScrollArea, TextEdit, Ui};
use std::{path::PathBuf, sync::Arc};

#[derive(Default)]
pub(super) struct Comparison {
    reference: Option<PathBuf>,
    options: Options,
    pub report: Option<Arc<Report>>,
    pub seek: Option<i64>,
}

fn summary(s: &Stats) -> String {
    format!(
        "{} frames · mean {} · max {}",
        s.count,
        s.mean_us.map_or_else(|| "—".into(), |m| format!("{m:.1}")),
        s.max_us.map_or_else(|| "—".into(), |n| n.to_string())
    )
}
impl Browser {
    pub(super) fn comparison_ui(&mut self, ui: &mut Ui) {
        ui.collapsing("Compare complete captures",|ui|{
            ui.weak("The open capture is the candidate. Comparison ignores display filters. Use the same DBC for both files.");
            ui.horizontal_wrapped(|ui|{
                if ui.button("Choose reference…").clicked() && let Some(path)=self.dialog().add_filter("CAN captures",&["mf4","log"]).pick_file(){
                    self.comparison.reference=Some(path);
                    self.comparison.report=None;
                }
                if let Some(path)=&self.comparison.reference{ui.label(path.display().to_string());}
            });
            ui.horizontal_wrapped(|ui|{
                let o=&mut self.comparison.options;
                ui.label("Anchor");
                let mut changed=ui.add(TextEdit::singleline(&mut o.anchor).desired_width(120.).hint_text("can0/123")).changed();
                changed|=ui.add(TextEdit::singleline(&mut o.signal).desired_width(140.).hint_text("Message.Signal (optional)")).changed();
                if !o.signal.is_empty(){ui.label("Rising through");changed|=ui.add(DragValue::new(&mut o.rising).speed(0.1)).changed();}
                ui.label("Tolerance µs");changed|=ui.add(DragValue::new(&mut o.tolerance_us)).changed();
                ui.label("Max gap µs (0 off)");changed|=ui.add(DragValue::new(&mut o.max_gap_us)).changed();
                if changed{self.comparison.report=None;}
                if ui.add_enabled(self.comparison.reference.is_some(),Button::new("Compare")).clicked(){
                    self.comparison.report=None;
                    self.start(Command::Compare(self.comparison.reference.clone().unwrap(),self.comparison.options.clone()));
                }
            });
            let Some(report)=self.comparison.report.clone() else{return};
            ui.horizontal_wrapped(|ui|{
                ui.strong(report.result.to_uppercase());
                if let Some(ns)=report.offset_ns{
                    ui.label(format!("Candidate minus reference · {ns} ns"));
                }
                if ui.button("Save JSON…").clicked() && let Some(path)=self.dialog().set_file_name("comparison.json").save_file()
                    && let Err(e)=report.save(&path){self.fail(e);}
                if report.excerpt_us.is_some()&&ui.button("Save marked MF4…").clicked()&&let Some(path)=self.dialog().set_file_name("evidence.mf4").save_file(){
                    self.start(Command::Evidence(path,report.clone()));
                }
            });
            for reason in &report.reasons{ui.colored_label(ui.visuals().warn_fg_color,reason);}
            if let [Some(a),Some(b)]=report.alignment{
                ui.label(format!("Anchor times · reference {} µs · candidate {} µs",a.us,b.us));
            }
            if let (Some([start,end]),Some([a,b]))=(report.overlap_us,report.excluded_us){
                ui.label(format!("Overlap {start} to {end} µs from anchor · excluded before/after (µs) · reference {}/{} · candidate {}/{}",a[0],a[1],b[0],b[1]));
            }
            if report.metrics.is_empty(){return;}
            ui.weak("Cycle times in µs · reference → candidate. Select a time to locate evidence in the current timeline.");
            let mut go=None;
            ScrollArea::both().id_salt("comparison metrics").max_height(146.).show_rows(ui,22.,report.metrics.len(),|ui,rows|{
                for i in rows{
                    let m=&report.metrics[i];
                    ui.horizontal(|ui|{
                        if ui.link(format!("{} µs",m.evidence_us)).clicked(){go=Some(m.evidence_us);}
                        ui.strong(&m.label);
                        if !m.violations.is_empty(){ui.colored_label(ui.visuals().warn_fg_color,m.violations.join(", "));}
                        ui.label(format!("{} → {}",summary(&m.reference),summary(&m.candidate)));
                        if let Some(limit)=m.limit_us{ui.label(format!("limit {limit}"));}
                    });
                }
            });
            if let Some(t)=go{
                if let Some(play)=&mut self.playback{
                    let n=play.data.seek(t);
                    play.select(n);
                    self.show_event(n);
                }else{
                    self.comparison.seek=Some(t);
                    self.start(Command::Replay);
                }
            }
        });
    }
}
