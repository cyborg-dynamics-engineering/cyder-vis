//! Structured DBC editing with syntax-aware preservation of ancillary statements.
use can_dbc::{
    ByteOrder, Dbc, MessageId, MultiplexIndicator, SignalExtendedValueType, Transmitter, ValueType,
};
use can_dbc_pest::{DbcParser, Pair, Parser, Rule};
use std::collections::{HashMap, HashSet};

mod editor;
mod form;
pub use editor::Editor;

type Result<T> = std::result::Result<T, String>;
const EMPTY: &str = "VERSION \"\"\nNS_ :\nBS_:\nBU_: Vector__XXX\n";

#[derive(Clone, PartialEq)]
struct Document {
    version: String,
    nodes: Vec<String>,
    messages: Vec<Message>,
}
#[derive(Clone, PartialEq)]
struct Message {
    origin: Option<u32>,
    id: u32,
    extended: bool,
    name: String,
    size: u64,
    transmitter: String,
    comment: String,
    signals: Vec<Signal>,
}
impl Message {
    fn raw_id(&self) -> u32 {
        self.id | if self.extended { 0x8000_0000 } else { 0 }
    }
}
#[derive(Clone, PartialEq)]
struct Signal {
    origin: Option<String>,
    name: String,
    start_bit: u64,
    size: u64,
    little_endian: bool,
    signed: bool,
    factor: f64,
    offset: f64,
    min: f64,
    max: f64,
    unit: String,
    receivers: Vec<String>,
    multiplex: String,
    value_type: String,
    comment: String,
    values: Vec<ValueLabel>,
}

impl Signal {
    /// DBC Motorola fields continue at the high bit of the following byte.
    fn bits(&self) -> impl Iterator<Item = u64> + '_ {
        std::iter::successors(Some(self.start_bit), |&bit| {
            if self.little_endian {
                bit.checked_add(1)
            } else if bit % 8 == 0 {
                bit.checked_add(15)
            } else {
                Some(bit - 1)
            }
        })
        .take(self.size as usize)
    }
}

#[derive(Clone, PartialEq)]
struct ValueLabel {
    value: String,
    label: String,
}

fn parse(text: &str) -> Result<Document> {
    let dbc = Dbc::try_from(text).map_err(|e| format!("Invalid DBC: {e}"))?;
    let document = Document {
        version: unquote(&dbc.version.0),
        nodes: dbc.nodes.iter().map(|node| node.0.clone()).collect(),
        messages: dbc
            .messages
            .iter()
            .map(|message| Message {
                origin: Some(message.id.raw()),
                id: message.id.raw() & 0x1fff_ffff,
                extended: matches!(message.id, MessageId::Extended(_)),
                name: message.name.clone(),
                size: message.size,
                transmitter: match &message.transmitter {
                    Transmitter::NodeName(name) => name.clone(),
                    Transmitter::VectorXXX => "Vector__XXX".into(),
                },
                comment: unquote(dbc.message_comment(message.id).unwrap_or_default()),
                signals: message
                    .signals
                    .iter()
                    .map(|signal| Signal {
                        origin: Some(signal.name.clone()),
                        name: signal.name.clone(),
                        start_bit: signal.start_bit,
                        size: signal.size,
                        little_endian: signal.byte_order == ByteOrder::LittleEndian,
                        signed: signal.value_type == ValueType::Signed,
                        factor: signal.factor,
                        offset: signal.offset,
                        min: signal.min,
                        max: signal.max,
                        unit: unquote(&signal.unit),
                        receivers: signal.receivers.clone(),
                        multiplex: match signal.multiplexer_indicator {
                            MultiplexIndicator::Plain => String::new(),
                            MultiplexIndicator::Multiplexor => "M".into(),
                            MultiplexIndicator::MultiplexedSignal(value) => format!("m{value}"),
                            MultiplexIndicator::MultiplexorAndMultiplexedSignal(value) => {
                                format!("m{value}M")
                            }
                        },
                        value_type: match dbc
                            .extended_value_type_for_signal(message.id, &signal.name)
                        {
                            Some(SignalExtendedValueType::IEEEfloat32Bit) => "float32",
                            Some(SignalExtendedValueType::IEEEdouble64bit) => "float64",
                            _ => "integer",
                        }
                        .into(),
                        comment: unquote(
                            dbc.signal_comment(message.id, &signal.name)
                                .unwrap_or_default(),
                        ),
                        values: dbc
                            .value_descriptions_for_signal(message.id, &signal.name)
                            .unwrap_or_default()
                            .iter()
                            .map(|value| ValueLabel {
                                value: value.id.to_string(),
                                label: unquote(&value.description),
                            })
                            .collect(),
                    })
                    .collect(),
            })
            .collect(),
    };
    // Semantic checks are separate from syntax so raw files remain inspectable.
    Ok(document)
}

fn identifier(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        && bytes.all(|c| c.is_ascii_alphanumeric() || c == b'_')
}
fn validate(document: &Document) -> Result<()> {
    let mut nodes = HashSet::new();
    for node in &document.nodes {
        if !identifier(node) || !nodes.insert(node) {
            return Err(format!(
                "Node '{node}' must have a unique identifier (letters, numbers and underscores)."
            ));
        }
    }
    let known =
        |node: &str| node == "Vector__XXX" || document.nodes.iter().any(|name| name == node);
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    let mut origins = HashSet::new();
    for message in &document.messages {
        if !identifier(&message.name) || !names.insert(&message.name) {
            return Err(format!(
                "Message '{}' must have a unique identifier.",
                message.name
            ));
        }
        if message.id > if message.extended { 0x1fff_ffff } else { 0x7ff }
            || !ids.insert(message.raw_id())
        {
            return Err(format!(
                "{}: duplicate or out-of-range CAN ID.",
                message.name
            ));
        }
        if message.origin.is_some_and(|origin| !origins.insert(origin)) {
            return Err("Duplicate original message identity.".into());
        }
        if message.size > 64 {
            return Err(format!(
                "{}: payload must be between 0 and 64 bytes.",
                message.name
            ));
        }
        if !known(&message.transmitter) {
            return Err(format!(
                "{}: transmitter '{}' is not listed in Nodes.",
                message.name, message.transmitter
            ));
        }
        let mut signals = HashSet::new();
        let mut signal_origins = HashSet::new();
        if message
            .signals
            .iter()
            .any(|signal| signal.multiplex.starts_with('m'))
            && !message
                .signals
                .iter()
                .any(|signal| signal.multiplex.ends_with('M'))
        {
            return Err(format!(
                "{}: multiplexed signals need a selector (M).",
                message.name
            ));
        }
        let mut occupied: HashMap<u64, Vec<&Signal>> = HashMap::new();
        for signal in &message.signals {
            let error = |text: &str| format!("{}.{}: {text}", message.name, signal.name);
            let mut values = HashSet::new();
            for value in &signal.values {
                let number = value
                    .value
                    .parse::<i64>()
                    .map_err(|_| error("value label keys must be signed 64-bit integers."))?;
                if !values.insert(number) {
                    return Err(error("value label keys must be unique."));
                }
            }
            if !identifier(&signal.name) || !signals.insert(&signal.name) {
                return Err(error("signal names must be unique identifiers."));
            }
            if signal
                .origin
                .as_ref()
                .is_some_and(|origin| !signal_origins.insert(origin))
            {
                return Err(error("duplicate original signal identity."));
            }
            if signal.size == 0 || signal.size > 64 {
                return Err(error("signal length must be 1–64 bits."));
            }
            if ![signal.factor, signal.offset, signal.min, signal.max]
                .iter()
                .all(|value| value.is_finite())
                || signal.factor == 0.0
                || signal.min > signal.max
            {
                return Err(error(
                    "use finite scaling/ranges, a nonzero factor, and minimum ≤ maximum.",
                ));
            }
            if !["integer", "float32", "float64"].contains(&signal.value_type.as_str())
                || signal.value_type == "float32" && signal.size != 32
                || signal.value_type == "float64" && signal.size != 64
            {
                return Err(error("float32 requires 32 bits; float64 requires 64 bits."));
            }
            if signal.receivers.is_empty()
                || signal.receivers.iter().any(|receiver| !known(receiver))
            {
                return Err(error("receivers must be listed in Nodes (or Vector__XXX)."));
            }
            if !signal.multiplex.is_empty() {
                MultiplexIndicator::try_from(signal.multiplex.as_str())
                    .map_err(|_| error("multiplexing must be M, m<number> or m<number>M."))?;
            }
            for bit in signal.bits() {
                if bit >= message.size * 8 {
                    return Err(error("signal extends beyond the message payload."));
                }
                // Simple multiplex alternatives may share bits. Extended mappings
                // are preserved and validated by the DBC parser on serialization.
                let occupants = occupied.entry(bit).or_default();
                for other in occupants.iter() {
                    let alternatives = signal.multiplex.starts_with('m')
                        && other.multiplex.starts_with('m')
                        && signal.multiplex != other.multiplex;
                    if !alternatives {
                        return Err(error(&format!("overlaps signal '{}'.", other.name)));
                    }
                }
                occupants.push(signal);
            }
        }
    }
    Ok(())
}

fn quote(text: &str) -> String {
    format!(
        "\"{}\"",
        text.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
    )
}
fn unquote(text: &str) -> String {
    let mut result = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => result.push('\n'),
                Some('r') => result.push('\r'),
                Some('"') => result.push('"'),
                Some('\\') => result.push('\\'),
                Some(other) => {
                    result.push('\\');
                    result.push(other);
                }
                None => result.push('\\'),
            }
        } else {
            result.push(c);
        }
    }
    result
}

fn tokens<'a>(
    pair: Pair<'a, Rule>,
    parent: Rule,
    result: &mut Vec<(Rule, Rule, usize, usize, &'a str)>,
) {
    let rule = pair.as_rule();
    let span = pair.as_span();
    if matches!(
        rule,
        Rule::message_id | Rule::signal_name | Rule::multiplexer_name | Rule::node_name
    ) || rule == Rule::ident && parent == Rule::signal_var
    {
        result.push((rule, parent, span.start(), span.end(), pair.as_str()));
    } else {
        for child in pair.into_inner() {
            tokens(child, rule, result);
        }
    }
}

fn generate(document: &Document, original: &str) -> Result<String> {
    if parse(original).is_ok_and(|old| old == *document) {
        return Ok(original.into());
    }
    validate(document)?;
    let file = DbcParser::parse(Rule::file, original)
        .map_err(|e| format!("Invalid original DBC: {e}"))?
        .next()
        .unwrap();
    let statements: Vec<_> = file.into_inner().collect();
    let mut text = format!("VERSION {}\n", quote(&document.version));
    for (rule, default) in [(Rule::new_symbols, "NS_ :"), (Rule::bit_timing, "BS_:")] {
        text.push_str(
            statements
                .iter()
                .find(|statement| statement.as_rule() == rule)
                .map_or(default, |statement| statement.as_str()),
        );
        text.push('\n');
    }
    text.push_str(&format!("BU_: {}\n\n", document.nodes.join(" ")));
    for message in &document.messages {
        text.push_str(&format!(
            "BO_ {} {}: {} {}\n",
            message.raw_id(),
            message.name,
            message.size,
            message.transmitter
        ));
        for signal in &message.signals {
            text.push_str(&format!(
                " SG_ {}{} : {}|{}@{}{} ({},{}) [{}|{}] {} {}\n",
                signal.name,
                if signal.multiplex.is_empty() {
                    String::new()
                } else {
                    format!(" {}", signal.multiplex)
                },
                signal.start_bit,
                signal.size,
                if signal.little_endian { 1 } else { 0 },
                if signal.signed { "-" } else { "+" },
                signal.factor,
                signal.offset,
                signal.min,
                signal.max,
                quote(&signal.unit),
                signal.receivers.join(",")
            ));
        }
        text.push('\n');
    }
    let by_origin: HashMap<_, _> = document
        .messages
        .iter()
        .filter_map(|message| message.origin.map(|origin| (origin, message)))
        .collect();
    for statement in statements {
        if matches!(
            statement.as_rule(),
            Rule::version
                | Rule::new_symbols
                | Rule::bit_timing
                | Rule::nodes
                | Rule::message
                | Rule::signal_value_type
                | Rule::EOI
        ) {
            continue;
        }
        let mut references = Vec::new();
        tokens(statement.clone(), Rule::file, &mut references);
        // These comments are editable in the form and regenerated below.
        if statement.as_rule() == Rule::comment
            && references
                .iter()
                .any(|(rule, _, _, _, _)| *rule == Rule::message_id)
        {
            continue;
        }
        if statement.as_rule() == Rule::value_table_def
            && references
                .iter()
                .any(|(rule, _, _, _, _)| *rule == Rule::message_id)
        {
            continue;
        }
        let old_id = references
            .iter()
            .find(|(rule, _, _, _, _)| *rule == Rule::message_id)
            .map(|(_, _, _, _, value)| value.parse::<u32>())
            .transpose()
            .map_err(|_| "Invalid metadata message ID.")?;
        let message = old_id.and_then(|id| by_origin.get(&id).copied());
        if old_id.is_some() && message.is_none() {
            continue;
        }
        let mut replacements = Vec::new();
        let mut deleted = false;
        for (rule, _, start, end, value) in references {
            let replacement = if rule == Rule::message_id {
                message.map(|message| message.raw_id().to_string())
            } else if rule == Rule::node_name {
                if value != "Vector__XXX" && !document.nodes.iter().any(|node| node == value) {
                    deleted = true;
                }
                None
            } else if let Some(message) = message {
                match message
                    .signals
                    .iter()
                    .find(|signal| signal.origin.as_deref() == Some(value))
                {
                    Some(signal) => Some(signal.name.clone()),
                    None if statement.as_rule() == Rule::signal_group => Some(String::new()),
                    None => {
                        deleted = true;
                        None
                    }
                }
            } else {
                None
            };
            if let Some(value) = replacement {
                replacements.push((
                    start - statement.as_span().start(),
                    end - statement.as_span().start(),
                    value,
                ));
            }
        }
        if deleted {
            continue;
        }
        let mut preserved = statement.as_str().to_owned();
        for (start, end, value) in replacements.into_iter().rev() {
            preserved.replace_range(start..end, &value);
        }
        text.push_str(&preserved);
        text.push('\n');
    }
    for message in &document.messages {
        let id = message.raw_id();
        if !message.comment.is_empty() {
            text.push_str(&format!("CM_ BO_ {id} {};\n", quote(&message.comment)));
        }
        for signal in &message.signals {
            if !signal.values.is_empty() {
                text.push_str(&format!(
                    "VAL_ {id} {} {};\n",
                    signal.name,
                    signal
                        .values
                        .iter()
                        .map(|value| format!("{} {}", value.value, quote(&value.label)))
                        .collect::<Vec<_>>()
                        .join(" ")
                ));
            }
            if !signal.comment.is_empty() {
                text.push_str(&format!(
                    "CM_ SG_ {id} {} {};\n",
                    signal.name,
                    quote(&signal.comment)
                ));
            }
            if signal.value_type != "integer" {
                text.push_str(&format!(
                    "SIG_VALTYPE_ {id} {} : {};\n",
                    signal.name,
                    if signal.value_type == "float32" { 1 } else { 2 }
                ));
            }
        }
    }
    Dbc::try_from(text.as_str()).map_err(|e| format!("Generated DBC is invalid: {e}"))?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    const SOURCE: &str = include_str!("../tests/transmit.dbc");

    #[test]
    fn fd_layout_round_trips_to_last_byte() {
        let original = include_str!("../tests/fd.dbc");
        let doc = parse(original).unwrap();
        validate(&doc).unwrap();
        assert!(generate(&doc, original).unwrap().contains("496|16@1+"));
    }

    #[test]
    fn unedited_dbc_round_trips_exactly_and_float_types_are_readable() {
        let document = parse(SOURCE).unwrap();
        assert_eq!(document.messages[0].id, 0x10302);
        assert!(document.messages[0].extended);
        assert_eq!(document.messages[0].signals[0].value_type, "float32");
        assert_eq!(generate(&document, SOURCE).unwrap(), SOURCE);
        assert!(parse(EMPTY).unwrap().messages.is_empty());
        assert!(parse("not a DBC").is_err());
    }

    fn rich_source() -> String {
        format!(
            "{SOURCE}\nBA_DEF_ BO_ \"GenMsgCycleTime\" INT 0 10000;\nBA_ \"GenMsgCycleTime\" BO_ 2147549954 10;\nBA_DEF_ SG_ \"Initial\" INT 0 100;\nBA_ \"Initial\" SG_ 2147549954 odr 1;\nVAL_ 2147549954 odr 0 \"Off\" 1 \"On\";\nSIG_GROUP_ 2147549954 Controls 1 : odr output_type;\nCM_ BO_ 2147549954 \"Configure \\\"filter\\\"\";\nCM_ SG_ 2147549954 odr \"Rate\\nselection\";\n"
        )
    }

    #[test]
    fn edits_remap_ids_and_signal_names_without_losing_metadata() {
        let source = rich_source();
        let mut document = parse(&source).unwrap();
        document.messages[0].id = 0x123;
        document.messages[0].extended = false;
        document.messages[0].name = "Config".into();
        document.messages[0].signals[1].name = "Rate".into();
        document.messages[0].signals[1].factor = 0.5;
        let text = generate(&document, &source).unwrap();
        assert!(text.contains("BA_ \"GenMsgCycleTime\" BO_ 291 10;"));
        assert!(text.contains("BA_ \"Initial\" SG_ 291 Rate 1;"));
        assert!(text.contains("VAL_ 291 Rate 0 \"Off\" 1 \"On\";"));
        assert!(text.contains("SIG_GROUP_ 291 Controls 1 : Rate output_type;"));
        assert!(text.contains("SIG_VALTYPE_ 291 alpha : 1;"));
        let parsed = parse(&text).unwrap();
        assert_eq!(parsed.messages[0].comment, "Configure \"filter\"");
        assert_eq!(parsed.messages[0].signals[1].comment, "Rate\nselection");
        assert_eq!(parsed.messages[0].signals[1].factor, 0.5);
    }

    #[test]
    fn deletion_removes_only_metadata_referencing_the_deleted_definition() {
        let source = rich_source();
        let mut document = parse(&source).unwrap();
        document.messages[0].signals.remove(1);
        let text = generate(&document, &source).unwrap();
        assert!(!text.contains("VAL_ 2147549954 odr"));
        assert!(!text.contains("BA_ \"Initial\" SG_"));
        assert!(text.contains("SIG_GROUP_ 2147549954 Controls 1 :  output_type;"));
        assert!(text.contains("BA_ \"GenMsgCycleTime\" BO_"));
        document.messages.clear();
        let text = generate(&document, &source).unwrap();
        assert!(!text.contains("BO_ 2147549954"));
        assert!(!text.contains("SIG_VALTYPE_ 2147549954"));
        assert!(text.contains("BA_DEF_ BO_ \"GenMsgCycleTime\""));
        assert!(parse(&text).unwrap().messages.is_empty());
    }

    #[test]
    fn validates_layouts_ids_scaling_and_multiplexing() {
        let mut document = parse(SOURCE).unwrap();
        document.messages[0].extended = false;
        assert!(validate(&document).unwrap_err().contains("CAN ID"));
        document.messages[0].id = 0x123;
        document.messages[0].signals[1].start_bit = 0;
        assert!(validate(&document).unwrap_err().contains("overlaps"));
        document.messages[0].signals[1].start_bit = 510;
        assert!(validate(&document).unwrap_err().contains("beyond"));
        document.messages[0].signals[1].start_bit = 32;
        document.messages[0].signals[0].size = 16;
        assert!(validate(&document).unwrap_err().contains("float32"));
        document.messages[0].signals[0].value_type = "integer".into();
        document.messages[0].signals[0].little_endian = false;
        document.messages[0].signals[0].start_bit = 7;
        document.messages[0].signals[0].signed = true;
        document.messages[0].signals[0].factor = -0.5;
        document.messages[0].signals[0].offset = 10.0;
        let text = generate(&document, SOURCE).unwrap();
        assert!(text.contains("7|16@0- (-0.5,10)"));
        document.messages[0].signals[0].factor = 0.0;
        assert!(validate(&document).unwrap_err().contains("nonzero"));
        let mux = "VERSION \"\"\nNS_ :\nBS_:\nBU_: ECU\nBO_ 291 Mux: 8 ECU\n SG_ Mode M : 0|8@1+ (1,0) [0|1] \"\" ECU\n SG_ A m0 : 8|8@1+ (1,0) [0|255] \"\" ECU\n SG_ B m1 : 8|8@1+ (1,0) [0|255] \"\" ECU\n";
        validate(&parse(mux).unwrap()).unwrap();
    }
}
