//! The live DBC selection uses the same successful-decoding rule as the MF4 viewer.
use crate::can_parser::CanParser;
use crosscan::can::CanFrame;
use std::collections::HashSet;

#[derive(Clone)]
pub struct Selection {
    pub messages: Option<HashSet<String>>,
    pub non_decoded: bool,
}
impl Default for Selection {
    fn default() -> Self {
        Self {
            messages: None,
            non_decoded: true,
        }
    }
}

pub struct DbcFilter {
    parser: CanParser,
    selection: Selection,
}
impl Default for DbcFilter {
    fn default() -> Self {
        Self {
            parser: CanParser::new(),
            selection: Selection::default(),
        }
    }
}
impl DbcFilter {
    pub fn update_parser(&mut self, parser: &CanParser) {
        if self.parser.dbc() != parser.dbc() {
            self.parser = parser.clone();
            self.selection = Selection::default();
        }
    }
    pub fn selection(&self) -> &Selection {
        &self.selection
    }
    pub fn set_selection(&mut self, selection: Selection) -> Result<(), String> {
        let dbc = self
            .parser
            .dbc()
            .ok_or("Load a DBC file before filtering messages.")?;
        if selection.messages.as_ref().is_some_and(|names| {
            names
                .iter()
                .any(|name| !dbc.messages.iter().any(|message| &message.name == name))
        }) {
            return Err("The selection contains a message absent from the loaded DBC.".into());
        }
        self.selection = selection;
        Ok(())
    }
    pub fn matches(&self, frame: &CanFrame) -> bool {
        if self.selection.messages.is_none() && self.selection.non_decoded {
            return true;
        }
        let Some(message) = self.parser.message(frame) else {
            return self.selection.non_decoded;
        };
        let selected = self
            .selection
            .messages
            .as_ref()
            .is_none_or(|names| names.contains(&message.name));
        // A truncated or non-finite frame counts as raw. Decode only when
        // that distinction could affect the decision, without allocating rows.
        if selected == self.selection.non_decoded
            || message
                .signals
                .iter()
                .all(|signal| self.parser.value(message, signal, frame.data()).is_some())
        {
            selected
        } else {
            self.selection.non_decoded
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selects_decodable_messages_and_raw_frames_and_keeps_selection_on_reconnect() {
        let mut parser = CanParser::new();
        parser.open_dbc("tests/transmit.dbc".into()).unwrap();
        let known = CanFrame::new_eff(0x10302, &[0x6f, 0x12, 0x83, 0x3a, 11, 1, 0, 0]).unwrap();
        let unknown = CanFrame::new(0x100, &[0; 8]).unwrap();
        let short = CanFrame::new_eff(0x10302, &[0]).unwrap();
        let mut filter = DbcFilter::default();
        filter.update_parser(&parser);
        filter
            .set_selection(Selection {
                messages: Some(["SetComplementaryFilter".to_string()].into_iter().collect()),
                non_decoded: false,
            })
            .unwrap();
        assert!(filter.matches(&known));
        assert!(!filter.matches(&unknown) && !filter.matches(&short));
        filter.update_parser(&parser);
        assert!(!filter.matches(&unknown));
        assert!(
            filter
                .set_selection(Selection {
                    messages: Some(["missing".to_string()].into_iter().collect()),
                    non_decoded: true
                })
                .is_err()
        );
        assert!(!filter.matches(&unknown));
        filter
            .set_selection(Selection {
                messages: Some([].into_iter().collect()),
                non_decoded: true,
            })
            .unwrap();
        assert!(!filter.matches(&known));
        assert!(filter.matches(&unknown) && filter.matches(&short));
        filter
            .set_selection(Selection {
                messages: Some([].into_iter().collect()),
                non_decoded: false,
            })
            .unwrap();
        assert!(!filter.matches(&known) && !filter.matches(&unknown));
        filter.update_parser(&CanParser::new());
        assert!(filter.matches(&known) && filter.matches(&unknown));
    }
}
