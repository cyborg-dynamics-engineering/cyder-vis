mod adapter_discovery;
mod can_io;
mod can_parser;
mod dbc_transmit;
mod deadline_timer;
mod frequency;
mod interface_manager;
mod interface_registry;
mod recording;
#[cfg(windows)]
mod service_can;
mod system_tools;
mod timestamps;
mod trace_filter;

use crate::can_parser::CanParser;
use crate::trace_filter::TraceFilter;
use crosscan::CanInterface;
use crosscan::can::CanFrame;
use godot::classes::{Node, ResourceLoader, Script};
use godot::prelude::*;
use std::collections::HashMap;
use std::collections::VecDeque;
use std::collections::hash_map::Entry;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::runtime::Builder;
use tokio::sync::Mutex;
use tokio::sync::mpsc;

struct CanGDExtension;

// Assigns this file as the GDExtension entry-point
#[gdextension]
unsafe impl ExtensionLibrary for CanGDExtension {}

// Implement the GodotCanBridge as a Node for use inside Godot
#[derive(GodotClass)]
#[class(base=Node)]
struct GodotCanBridge {
    /// Abstracted tool for parsing semantic data from a CAN frame (using a DBC file if provided)
    can_parser: CanParser,
    /// A thread handle for the CAN 'read' task
    read_handle: Option<tokio::task::JoinHandle<()>>,
    /// The OS interface handle of the CAN bus
    interface: String,
    /// The bitrate of the CAN bus
    bitrate: Arc<Mutex<u32>>,
    /// Holds the estimated number of bits sent over the bus. Should be reset every time its read
    bit_counter: Arc<Mutex<usize>>,
    /// A table containing the parsed CAN messages as entries for a given CAN ID. New messages with a given CAN ID should replace the existing data in the old entry
    can_entries: Arc<Mutex<HashMap<CanId, CanEntry>>>,
    /// Commands wake the CAN worker without blocking the Godot thread.
    io_commands: Option<mpsc::UnboundedSender<can_io::Command>>,
    /// The threading runtime environment
    runtime: tokio::runtime::Runtime,
    /// The time that the CAN bridge started running
    start_time: Arc<Mutex<Instant>>,
    /// Holds the recent can frames with timestamps for trace
    trace_history: Arc<Mutex<VecDeque<CanFrame>>>,
    trace_filter: Arc<Mutex<TraceFilter>>,
    interface_manager: interface_manager::InterfaceManager,
    adapter_discovery: adapter_discovery::AdapterDiscovery,
    interface_registry: interface_registry::InterfaceRegistry,
    recorder: Arc<Mutex<Option<recording::Recorder>>>,
    timeline: timestamps::Timeline,
    hardware_timestamp_status: Arc<Mutex<i32>>,

    /// Base Godot class (Rust module will be implemented as a Node in Godot)
    base: Base<Node>,
}

struct CanEntry {
    timestamps: VecDeque<u128>,
    freq_hz: f32,
    frame: CanFrame,
}

type CanId = u32;

#[godot_api]
impl INode for GodotCanBridge {
    // 'init' is called in Godot everytime the extension is loaded into the editor
    fn init(base: Base<Node>) -> Self {
        godot_print!("RUST CAN module loaded");

        Self {
            can_parser: CanParser::new(),
            read_handle: None,
            interface: "".to_string(),
            bitrate: Arc::new(Mutex::new(0)),
            bit_counter: Arc::new(Mutex::new(0)),
            can_entries: Arc::new(Mutex::new(HashMap::<CanId, CanEntry>::new())),
            io_commands: None,
            // This is serial CAN I/O, not CPU-parallel work. A small pool avoids
            // moving 1 kHz timer/pipe wakeups across every core on large hosts.
            runtime: Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .unwrap(),
            start_time: Arc::new(Mutex::new(Instant::now())),
            trace_history: Arc::new(Mutex::new(VecDeque::new())),
            trace_filter: Arc::new(Mutex::new(TraceFilter::default())),
            interface_manager: interface_manager::InterfaceManager::default(),
            adapter_discovery: adapter_discovery::AdapterDiscovery::default(),
            interface_registry: interface_registry::InterfaceRegistry::default(),
            recorder: Arc::new(Mutex::new(None)),
            timeline: timestamps::Timeline::new(
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos()
                    .min(u64::MAX as u128) as u64,
            ),
            hardware_timestamp_status: Arc::new(Mutex::new(0)),
            base,
        }
    }
}

#[godot_api]
impl GodotCanBridge {
    /// Origin selection changes display/output only, never the receive clock.
    #[func]
    fn set_timestamp_epoch(&mut self, mode: i32) -> String {
        if self.is_recording() {
            return "Stop recording before changing the time origin.".into();
        }
        match timestamps::Epoch::try_from(mode) {
            Ok(epoch) => {
                self.timeline.epoch = epoch;
                String::new()
            }
            Err(error) => error.into(),
        }
    }

    #[func]
    fn get_timestamp_epoch(&self) -> i32 {
        self.timeline.epoch as i32
    }

    /// Only verified transceiver capabilities are eligible for a visible badge.
    #[func]
    fn get_hardware_timestamp_status(&mut self) -> i32 {
        if self.is_alive() {
            *self.runtime.block_on(self.hardware_timestamp_status.lock())
        } else {
            0
        }
    }

    #[func]
    fn start_recording(&mut self, directory: String, mode: i32, format: String) -> String {
        if !self.is_alive() {
            return "Connect to a CAN interface before starting a recording.".into();
        }
        let mut recorder = self.runtime.block_on(self.recorder.lock());
        if recorder.is_some() {
            return "A recording is already running.".into();
        }
        // Commit the new recording origin only after the files open successfully.
        let mut timeline = self.timeline;
        timeline.start_recording(
            self.runtime
                .block_on(self.start_time.lock())
                .elapsed()
                .as_micros()
                .min(u64::MAX as u128) as u64,
        );
        match recording::Recorder::start(
            std::path::Path::new(&directory),
            mode,
            &format,
            self.can_parser.clone(),
            timeline.origin(),
        ) {
            Ok(value) => {
                *recorder = Some(value);
                self.timeline = timeline;
                String::new()
            }
            Err(error) => error,
        }
    }

    #[func]
    fn stop_recording(&mut self) -> String {
        if let Some(mut recorder) = self.runtime.block_on(self.recorder.lock()).take() {
            return recorder.finish().err().unwrap_or_default();
        }
        String::new()
    }

    #[func]
    fn is_recording(&self) -> bool {
        self.runtime.block_on(self.recorder.lock()).is_some()
    }

    #[func]
    fn recording_files(&self) -> String {
        self.runtime
            .block_on(self.recorder.lock())
            .as_ref()
            .map(|recorder| {
                recorder
                    .paths
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default()
    }

    #[func]
    fn dbc_transmit_definitions(&self) -> String {
        self.can_parser
            .dbc()
            .map(|dbc| serde_json::to_string(&dbc_transmit::definitions(dbc)).unwrap())
            .unwrap_or_else(|| "[]".into())
    }

    #[func]
    fn encode_dbc_frame(&self, id: u32, extended: bool, inputs_json: String) -> String {
        let result = (|| {
            let dbc = self.can_parser.dbc().ok_or("Load a DBC file first")?;
            let inputs: Vec<String> =
                serde_json::from_str(&inputs_json).map_err(|e| e.to_string())?;
            dbc_transmit::encode(dbc, id, extended, &inputs)
        })();
        match result {
            Ok(data) => serde_json::json!({"data": data}).to_string(),
            Err(error) => serde_json::json!({"error": error}).to_string(),
        }
    }

    #[func]
    fn check_dependencies(&self) -> String {
        system_tools::can_utils_warning()
    }

    #[func]
    fn scan_adapters(&mut self, driver: String) -> String {
        self.adapter_discovery
            .start(driver)
            .err()
            .unwrap_or_default()
    }

    #[func]
    fn poll_adapter_scan(&mut self) -> String {
        self.adapter_discovery.poll()
    }

    #[func]
    fn running_interfaces(&mut self) -> String {
        serde_json::to_string(&self.interface_registry.snapshot(&self.runtime)).unwrap()
    }

    #[func]
    fn interface_service_name(&mut self, display_name: String, identity: String) -> String {
        let mut occupied = self
            .interface_registry
            .snapshot(&self.runtime)
            .into_iter()
            .map(|interface| interface.name)
            .collect::<Vec<_>>();
        occupied.extend(self.interface_manager.owned_names());
        interface_registry::service_name(&display_name, &identity, &occupied)
    }

    #[func]
    fn is_interface_managed(&self, name: String) -> bool {
        self.interface_manager.owned_names().contains(&name)
    }

    #[func]
    fn stop_interface(&mut self, name: String) -> String {
        if self.is_alive() && self.interface == name {
            self.close_bus();
        }
        self.interface_manager
            .stop_named(&name)
            .err()
            .unwrap_or_default()
    }

    #[func]
    fn resume_interface(&mut self, name: String, bitrate: u32) -> String {
        #[cfg(windows)]
        {
            self.interface_manager
                .set_up(&name, true, Some(bitrate))
                .err()
                .unwrap_or_default()
        }
        #[cfg(not(windows))]
        {
            let _ = (name, bitrate);
            "Use Start to bring this interface up.".into()
        }
    }

    #[func]
    fn manage_interface(
        &mut self,
        interface: String,
        bitrate: u32,
        virtual_bus: bool,
        create: bool,
        driver: String,
        channel: String,
        log: String,
    ) -> String {
        self.interface_manager
            .start(
                &interface,
                bitrate,
                virtual_bus,
                create,
                &driver,
                &channel,
                &log,
            )
            .err()
            .unwrap_or_default()
    }

    #[func]
    fn interface_operation_status(&mut self) -> String {
        self.interface_manager.poll()
    }

    #[func]
    fn stop_managed_server(&mut self) -> String {
        if self.is_alive() {
            return "Pause the CAN connection before stopping its server.".into();
        }
        self.interface_manager
            .stop_server()
            .err()
            .unwrap_or_default()
    }

    #[func]
    fn load_dbc_file(&mut self, dbc_filepath: String) -> bool {
        // Empty filepath, assume user does not have a DBC file
        if dbc_filepath.trim().is_empty() {
            self.can_parser.clear_dbc();
            return true;
        }

        match self.can_parser.open_dbc(dbc_filepath.clone()) {
            Ok(_) => {
                godot_print!("Loaded DBC file from [{:?}]", dbc_filepath);
                true
            }
            Err(e) => {
                match e {
                    can_parser::Error::Io(error) => {
                        error_alert_godot(format!(
                            "Error trying to open DBC file at {dbc_filepath:?}"
                        ));
                        godot_error!("{error:?}");
                    }
                    can_parser::Error::CanDbc(error) => error_alert_godot(format!(
                        "DBC File failed to parse: \n{}",
                        error.to_string()
                    )),
                }
                false
            }
        }
    }

    #[func]
    fn configure_bus(&mut self, interface_name: String) -> bool {
        if self.is_alive() {
            return false;
        }
        if let Some(handle) = self.read_handle.take() {
            let _ = self.runtime.block_on(handle);
        }
        if self.interface != interface_name {
            self.runtime.block_on(self.can_entries.lock()).clear();
            self.runtime.block_on(self.trace_history.lock()).clear();
        }
        let warning = self.check_dependencies();
        if !warning.is_empty() {
            error_alert_godot(warning);
            return false;
        }
        // Check if multithreading is functional in this godot-rust version
        if let Err(err) = std::thread::spawn(|| {
            godot_print!("RUST threading successful");
        })
        .join()
        {
            let msg = match err.downcast_ref::<&'static str>() {
                Some(s) => *s,
                None => match err.downcast_ref::<String>() {
                    Some(s) => &s[..],
                    None => "Sorry, unknown payload type",
                },
            };
            error_alert_godot(format!("Error when attempting to thread: {:?}", msg));
        }

        self.interface = interface_name.clone();
        let (commands, receiver) = mpsc::unbounded_channel();
        self.io_commands = Some(commands);

        // Create the CAN read/write thread
        let _guard = self.runtime.enter();
        let bitrate = Arc::clone(&self.bitrate);
        let bit_counter = Arc::clone(&self.bit_counter);
        let can_entries = Arc::clone(&self.can_entries);
        let start_time = Arc::clone(&self.start_time);
        let trace_history = Arc::clone(&self.trace_history);
        let trace_filter = Arc::clone(&self.trace_filter);
        let recorder = Arc::clone(&self.recorder);
        let hardware_timestamp_status = Arc::clone(&self.hardware_timestamp_status);
        *self.runtime.block_on(hardware_timestamp_status.lock()) = 0;
        self.read_handle = Some(tokio::spawn(async {
            read_can(
                interface_name,
                bitrate,
                bit_counter,
                can_entries,
                receiver,
                start_time,
                trace_history,
                trace_filter,
                recorder,
                hardware_timestamp_status,
            )
            .await;
        }));

        godot_print!("CAN bus opened");
        return true;
    }

    #[func]
    fn get_can_table(&mut self) -> VarArray {
        self.can_parser
            .parse_can_table(&self.runtime.block_on(self.can_entries.lock()))
    }

    #[func]
    fn clear_can_table(&mut self) {
        self.runtime.block_on(self.can_entries.lock()).clear();
    }

    #[func]
    fn clear_can_entry(&mut self, can_id_value: u32) {
        self.runtime
            .block_on(self.can_entries.lock())
            .remove_entry(&can_id_value);
    }

    #[func]
    fn send_can_frame(&mut self, can_id_value: u32, is_extended: bool, data: VarArray) {
        // Convert from Godot Variant to typed u8 vector
        let packed_bytes = data
            .to_variant()
            .try_to_relaxed::<PackedByteArray>()
            .expect("CAN frame data must be convertible to bytes");
        let byte_slice_data: &[u8] = packed_bytes.as_slice();

        // Create a CAN data frame with the ID and some data (up to 8 bytes for a standard CAN frame)
        let frame = if is_extended {
            CanFrame::new_eff(can_id_value, &byte_slice_data).unwrap()
        } else {
            CanFrame::new(can_id_value, &byte_slice_data).unwrap()
        };

        self.queue_command(can_io::Command::Send(frame));
    }

    #[func]
    fn schedule_can_frame(
        &mut self,
        key: u64,
        cycle_ms: u32,
        can_id_value: u32,
        is_extended: bool,
        data: VarArray,
    ) {
        if cycle_ms == 0 {
            self.send_can_frame(can_id_value, is_extended, data);
            return;
        }
        let bytes = data
            .to_variant()
            .try_to_relaxed::<PackedByteArray>()
            .expect("CAN frame data must be convertible to bytes");
        let frame = if is_extended {
            CanFrame::new_eff(can_id_value, bytes.as_slice()).unwrap()
        } else {
            CanFrame::new(can_id_value, bytes.as_slice()).unwrap()
        };
        self.queue_command(can_io::Command::Schedule {
            key,
            frame,
            period: Duration::from_millis(cycle_ms.into()),
        });
    }

    #[func]
    fn cancel_can_frame(&mut self, key: u64) {
        self.queue_command(can_io::Command::Cancel(key));
    }

    fn queue_command(&self, command: can_io::Command) {
        if let Some(sender) = &self.io_commands {
            let _ = sender.send(command);
        }
    }

    #[func]
    fn close_bus(&mut self) {
        if let Some(handle) = self.read_handle.take() {
            self.queue_command(can_io::Command::Close);
            self.io_commands = None;

            // Wait for thread to complete
            self.runtime.block_on(handle).unwrap();

            godot_print!("CAN bus closed");
        } else {
            error_alert_godot("Attempted to close a nonexistent CAN connection".to_string());
        }
        let error = self.stop_recording();
        if !error.is_empty() {
            error_alert_godot(format!("Recording finalization failed: {error}"));
        }
    }

    #[func]
    fn is_alive(&mut self) -> bool {
        if let Some(handle) = &self.read_handle {
            return !handle.is_finished();
        }
        false
    }

    #[func]
    fn get_interface(&mut self) -> String {
        if self.is_alive() {
            return self.interface.clone();
        }
        "".to_string()
    }

    #[func]
    fn get_bitrate(&mut self) -> u32 {
        if self.is_alive() {
            return *self.runtime.block_on(self.bitrate.lock());
        }
        0
    }

    /// Returns the number of bits sent/received over the bus since the last time this function was called
    #[func]
    fn get_bus_bits(&mut self) -> u64 {
        if self.is_alive() {
            let mut bit_counter_mutex = self.runtime.block_on(self.bit_counter.lock());
            let count = (*bit_counter_mutex).try_into().unwrap();

            // Reset the counter before returning the old count value
            *bit_counter_mutex = 0;
            return count;
        }
        0
    }

    #[func]
    fn set_trace_filter(&mut self, input: String) -> String {
        match TraceFilter::parse(&input) {
            Ok(filter) => {
                *self.runtime.block_on(self.trace_filter.lock()) = filter;
                String::new()
            }
            Err(error) => error,
        }
    }

    #[func]
    fn get_recent_can_msgs(&mut self) -> GString {
        {
            let trace_history_lock = self.runtime.block_on(self.trace_history.lock());
            let filter = self.runtime.block_on(self.trace_filter.lock());
            let mut gd_can_history = String::new();
            for frame in trace_history_lock.iter() {
                if !filter.matches(frame, &self.interface) {
                    continue;
                }
                // Push the raw CAN frame as a formatted String
                gd_can_history.push_str(&format_can_frame(frame, self.timeline.origin()));
                gd_can_history.push_str("\n");

                // Push the deserialised CAN data as a String
                if let Some(parsed_data) = self.can_parser.parse_frame_as_string(frame) {
                    gd_can_history.push_str(&parsed_data);
                }
            }
            return GString::from(&gd_can_history);
        }
    }
}

async fn read_can(
    interface_name: String,
    bitrate: Arc<Mutex<u32>>,
    bit_counter: Arc<Mutex<usize>>,
    can_entries: Arc<Mutex<HashMap<CanId, CanEntry>>>,
    commands: mpsc::UnboundedReceiver<can_io::Command>,
    start_time: Arc<Mutex<Instant>>,
    trace_history: Arc<Mutex<VecDeque<CanFrame>>>,
    trace_filter: Arc<Mutex<TraceFilter>>,
    recorder: Arc<Mutex<Option<recording::Recorder>>>,
    hardware_timestamp_status: Arc<Mutex<i32>>,
) {
    // Select a specific CAN Socket implementation for the supported operating systems
    #[cfg(target_os = "linux")]
    use crosscan::lin_can::LinuxCan as CanSocket;

    #[cfg(target_os = "windows")]
    use crate::service_can::ServiceCan as CanSocket;

    // Open async CAN socket
    let mut socket = match CanSocket::open(&interface_name).await {
        Ok(sock) => sock,
        Err(err) => {
            error_alert_godot(format!(
                "Failed to open CAN device, check that {interface_name:?} is up"
            ));
            godot_error!("{err:?}");
            finish_recording(&recorder).await;
            return;
        }
    };

    // Save the bitrate
    *bitrate.lock().await = match socket.get_bitrate().await {
        Ok(br) => br.unwrap_or(0),
        Err(err) => {
            error_alert_godot(format!("Failed to read bitrate on {interface_name:?}"));
            godot_error!("{err:?}");
            0
        }
    };

    let mut io = can_io::CanIo::new(commands);
    #[cfg(target_os = "windows")]
    {
        *hardware_timestamp_status.lock().await = socket.hardware_timestamp_status();
    }
    let mut receive_clock = timestamps::Clock::default();
    loop {
        {
            let mut recording = recorder.lock().await;
            if let Some(active) = recording.as_mut() {
                if let Err(error) = active.flush_if_due() {
                    recording.take();
                    error_alert_godot(format!("Recording stopped: {error}"));
                }
            }
        }
        let res = match io.next(&mut socket).await {
            can_io::Event::Received(result) => result,
            can_io::Event::Sent(frame) => {
                *bit_counter.lock().await += can_frame_bits(&frame);
                continue;
            }
            can_io::Event::Maintenance => continue,
            can_io::Event::Closed => break,
            can_io::Event::WriteError(error) => {
                error_alert_godot(format!("Error when transmitting CAN frame: {error}"));
                break;
            }
        };

        // Process the incoming CanFrame
        match res {
            Ok(mut frame) => {
                #[cfg(target_os = "windows")]
                {
                    *hardware_timestamp_status.lock().await = socket.hardware_timestamp_status();
                }
                *bit_counter.lock().await += can_frame_bits(&frame);

                let host_timestamp_us =
                    u64::try_from(start_time.lock().await.elapsed().as_micros())
                        .unwrap_or(u64::MAX);
                let current_timestamp_us =
                    receive_clock.timestamp(frame.timestamp(), host_timestamp_us);
                frame.set_timestamp(Some(current_timestamp_us));
                let current_timestamp_us = u128::from(current_timestamp_us);

                // Add to the recent CAN history
                let frame_with_timestamp = frame.clone();

                {
                    let filter = trace_filter.lock().await.clone();
                    let mut recording = recorder.lock().await;
                    if let Some(active) = recording.as_mut() {
                        if let Err(error) =
                            active.record(&frame_with_timestamp, &interface_name, &filter)
                        {
                            recording.take();
                            error_alert_godot(format!("Recording stopped: {error}"));
                        }
                    }
                }

                let mut trace_history_lock = trace_history.lock().await;
                trace_history_lock.push_back(frame_with_timestamp);
                const MAX_TRACE_LENGTH: usize = 100;
                if trace_history_lock.len() > MAX_TRACE_LENGTH {
                    trace_history_lock.pop_front();
                }

                // Check if this msg's CAN ID is in the CanEntry table
                let mut can_entries = can_entries.lock().await;
                match can_entries.entry(frame.id()) {
                    Entry::Occupied(mut occupied_entry) => {
                        let can_entry = occupied_entry.get_mut();

                        // Keep hardware event times in the trace/recording, but
                        // do not feed reordered samples into interval arithmetic.
                        if can_entry
                            .timestamps
                            .back()
                            .is_some_and(|&previous| current_timestamp_us < previous)
                        {
                            continue;
                        }

                        can_entry.freq_hz = frequency::update(
                            &mut can_entry.timestamps,
                            can_entry.freq_hz,
                            current_timestamp_us,
                        );

                        // Update
                        can_entry.frame = frame;
                    }

                    Entry::Vacant(entry) => {
                        let mut timestamps = VecDeque::new();
                        timestamps.push_back(current_timestamp_us);

                        entry.insert(CanEntry {
                            timestamps,
                            freq_hz: 0.0,
                            frame,
                        });
                    }
                }
            }
            Err(err) => {
                error_alert_godot(format!("Received CAN error: {:?}", err));
                break;
            }
        }
    }
    *hardware_timestamp_status.lock().await = 0;
    finish_recording(&recorder).await;
}

async fn finish_recording(recorder: &Mutex<Option<recording::Recorder>>) {
    if let Some(mut active) = recorder.lock().await.take() {
        if let Err(error) = active.finish() {
            error_alert_godot(format!("Recording finalization failed: {error}"));
        }
    }
}

/// Sends an error popup to the user in Godot and logs the error to the Godot standard output
fn error_alert_godot(msg: String) {
    let mut script = ResourceLoader::singleton()
        .load("res://assets/alert_handler.gd")
        .unwrap()
        .cast::<Script>();

    let args = &[msg.to_variant()];
    script.call_deferred("display_error", args);

    godot_error!("{:?}", msg);
}

/// Returns the size in bytes of a given CanFrame when it is on the CAN bus
fn can_frame_bits(frame: &CanFrame) -> usize {
    let base = if frame.is_extended() { 67 } else { 47 }; // All non-data fields
    let data_bits = frame.dlc() * 8;
    let est_stuff = ((base + data_bits) as f32 * 0.2) as usize; // Estimate 20% bit stuffing on average

    base + data_bits + est_stuff
}

/// Converts a CanFrame into a String representation
fn format_can_frame(frame: &CanFrame, origin: timestamps::Origin) -> String {
    let mut frame_string = String::new();

    let us: u64 = match frame.timestamp() {
        Some(timestamp) => timestamp,
        None => 0,
    };
    frame_string.push_str(&timestamps::format_seconds(origin.timestamp_us(us)));
    frame_string.push_str("  ");

    if frame.is_extended() {
        frame_string.push_str(&format!("{:08X}   ", frame.id()));
    } else {
        frame_string.push_str(&format!("{:03X}   ", frame.id()));
    }

    frame_string.push_str(&format!("[{:?}]  ", frame.dlc()));

    for byte in frame.data() {
        frame_string.push_str(&format!("{:02X} ", byte));
    }

    frame_string
}
