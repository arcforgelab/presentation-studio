//! Bounded MIDI note input. A saved workspace cannot arm a controller.
//! Only an explicit Connect in the current operator session opens ports.
use super::*;
use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};
use presenter_media::transport::{Channel, TransportAction};
use std::sync::mpsc::{self, Receiver};
use ui::{LibraryScope, ShowControl};

pub(crate) const DEFAULT_NOTES: [u8; 32] = [
    0, 1, 2, 30, 3, 28, 4, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 32,
    24, 31, 29, 25, 26, 27,
];

pub(crate) fn note_name(number: u8) -> String {
    let note = [
        "C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B",
    ][(number % 12) as usize];
    format!("{note}{}", number as i16 / 12 - 2)
}
pub(crate) fn ports() -> Vec<(String, String)> {
    let mut list = vec![];
    if let Ok(input) = MidiInput::new("Ekkya device discovery") {
        for p in input.ports() {
            if let Ok(name) = input.port_name(&p) {
                list.push(("midi-in".into(), name));
            }
        }
    }
    if let Ok(output) = MidiOutput::new("Ekkya device discovery") {
        for p in output.ports() {
            if let Ok(name) = output.port_name(&p) {
                list.push(("midi-out".into(), name));
            }
        }
    }
    list
}
struct Link {
    device: MidiDevice,
    rx: Receiver<(u8, u8)>,
    _source: Option<MidiInputConnection<()>>,
    _sink: Option<MidiOutputConnection>,
}
fn decode(bytes: &[u8]) -> Option<(u8, u8)> {
    match *bytes {
        [0x90..=0x9f, key @ 0..=127, velocity @ 1..=127] => Some((key, velocity)),
        _ => None,
    }
}
impl Link {
    fn open(ctx: &egui::Context, d: &MidiDevice) -> Result<Self, String> {
        let (tx, rx) = mpsc::sync_channel(64);
        if d.source.is_none() && d.target.is_none() {
            return Err("Select a MIDI port".into());
        }
        let source = if let Some(name) = &d.source {
            let mut input = MidiInput::new("Ekkya Studio").map_err(|e| e.to_string())?;
            input.ignore(Ignore::Sysex | Ignore::Time | Ignore::ActiveSense);
            let port = input
                .ports()
                .into_iter()
                .find(|p| input.port_name(p).ok().as_ref() == Some(name))
                .ok_or("MIDI input unavailable")?;
            let ctx = ctx.clone();
            Some(
                input
                    .connect(
                        &port,
                        "Ekkya Studio input",
                        move |_, bytes, _| {
                            if let Some(note) = decode(bytes)
                                && tx.try_send(note).is_ok()
                            {
                                ctx.request_repaint();
                            }
                        },
                        (),
                    )
                    .map_err(|e| e.to_string())?,
            )
        } else {
            None
        };
        let sink = if let Some(name) = &d.target {
            let output = MidiOutput::new("Ekkya Studio").map_err(|e| e.to_string())?;
            let port = output
                .ports()
                .into_iter()
                .find(|p| output.port_name(p).ok().as_ref() == Some(name))
                .ok_or("MIDI output unavailable")?;
            Some(
                output
                    .connect(&port, "Ekkya Studio output")
                    .map_err(|e| e.to_string())?,
            )
        } else {
            None
        };
        Ok(Self {
            device: d.clone(),
            rx,
            _source: source,
            _sink: sink,
        })
    }
}

#[derive(Default)]
pub(crate) struct Inputs {
    links: HashMap<usize, Link>,
    retry: HashMap<usize, MidiDevice>,
    probe: Option<Instant>,
}
impl Inputs {
    pub fn active(&self, index: usize) -> bool {
        self.links.contains_key(&index)
    }
    pub fn toggle(
        &mut self,
        ctx: &egui::Context,
        index: usize,
        d: &MidiDevice,
    ) -> Result<(), String> {
        self.retry.remove(&index);
        if self.links.remove(&index).is_some() {
            return Ok(());
        }
        let link = Link::open(ctx, d)?;
        self.links.insert(index, link);
        self.probe = Some(Instant::now());
        Ok(())
    }
    fn poll(&mut self, ctx: &egui::Context, devices: &[MidiDevice]) -> Vec<(u8, u8)> {
        if self.links.is_empty() && self.retry.is_empty() {
            return Vec::new();
        }
        self.retry.retain(|&k, d| devices.get(k) == Some(d));
        self.links
            .retain(|&k, link| devices.get(k) == Some(&link.device));
        if self
            .probe
            .is_none_or(|at| at.elapsed() > Duration::from_secs(3))
        {
            self.probe = Some(Instant::now());
            let visible = ports();
            let present = |d: &MidiDevice| {
                [("midi-in", &d.source), ("midi-out", &d.target)]
                    .iter()
                    .all(|(direction, port)| {
                        port.as_ref().is_none_or(|name| {
                            visible
                                .iter()
                                .any(|(kind, n)| kind == direction && n == name)
                        })
                    })
            };
            self.links.retain(|&index, link| {
                if present(&link.device) {
                    return true;
                }
                if link.device.reconnect {
                    self.retry.insert(index, link.device.clone());
                }
                false
            });
            self.retry.retain(|&index, d| {
                if present(d)
                    && let Ok(link) = Link::open(ctx, d)
                {
                    self.links.insert(index, link);
                    false
                } else {
                    true
                }
            });
        }
        self.links
            .values()
            .flat_map(|l| l.rx.try_iter())
            .take(32)
            .collect()
    }
}

impl App {
    pub(crate) fn midi_tick(&mut self, ctx: &egui::Context) {
        for (note, velocity) in self.midi.poll(ctx, &self.workspace.settings.midi) {
            if !self.client.connected() || self.mode != Mode::Show || self.show_stage_editor {
                continue;
            }
            let map = &self.workspace.settings.midi_notes;
            let notes = if map.len() == DEFAULT_NOTES.len() {
                map.as_slice()
            } else {
                &DEFAULT_NOTES
            };
            if let Some(pos) = notes.iter().position(|&key| key == note) {
                self.midi_note(DEFAULT_NOTES[pos], usize::from(velocity - 1));
            }
        }
    }
    fn midi_item(&mut self, index: usize) {
        if let LibraryScope::Playlist(list) = &self.ui_state.library_scope {
            let list = list.clone();
            if let Some(id) = self
                .workspace
                .playlists
                .iter()
                .find(|l| l.id == list)
                .and_then(|l| l.presentation_ids.get(index))
                && let Some(i) = self
                    .workspace
                    .presentations
                    .iter()
                    .position(|p| p.id == *id)
            {
                self.select_document(i);
                self.ui_state.library_occurrence = Some((list, index));
            }
        } else if let Some((i, _)) = self
            .workspace
            .presentations
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                !matches!(p.category.as_str(), "Props" | "Mask" | "Theme" | "CCLI")
                    && match &self.ui_state.library_scope {
                        LibraryScope::All => true,
                        LibraryScope::Category(cat) => p.category == *cat,
                        LibraryScope::Library(id) => self.workspace.library_of(&p.id) == Some(id),
                        _ => false,
                    }
            })
            .nth(index)
        {
            self.select_document(i);
        }
    }
    fn midi_note(&mut self, note: u8, index: usize) {
        match note {
            0 => self.clear_selected_layers(),
            1 | 2 | 3 | 28 | 30 => {
                let layer = match note {
                    1 => Layer::Slide,
                    2 => Layer::Media,
                    3 => Layer::Props,
                    28 => Layer::Messages,
                    _ => Layer::Announcements,
                };
                self.client.command(Command::Clear { layer: Some(layer) });
            }
            4 => self.client.command(Command::ClearAudio),
            6..=9 => {
                let conn = self.client.snapshot();
                let channel = Channel::Background;
                let status = conn.transport(channel);
                if let Some(id) = &status.media_id
                    && status.available
                {
                    let transport = match note {
                        6 => TransportAction::Seek { seconds: 0. },
                        9 => TransportAction::Pause,
                        7 if status.playing => TransportAction::Pause,
                        _ => TransportAction::Play,
                    };
                    let mut payload = serde_json::to_value(transport).unwrap();
                    payload["media_id"] = id.clone().into();
                    self.client.put_json(channel.transport(), payload);
                }
            }
            10 | 11 => {
                let pos = self
                    .ui_state
                    .library_occurrence
                    .as_ref()
                    .map_or(self.selected_presentation, |v| v.1);
                if let Some(i) = if note == 10 {
                    pos.checked_add(1)
                } else {
                    pos.checked_sub(1)
                } {
                    self.midi_item(i);
                }
            }
            12 => self.next(1),
            13 => self.next(-1),
            14..=16 => {
                let state = self.client.snapshot();
                let running = state.automation_status["engine"]["running"] == true;
                let paused = state.automation_status["engine"]["paused"] == true;
                if note == 14 && paused {
                    self.client.post("/automation/resume");
                } else if note == 15 && running {
                    self.client.post("/automation/pause");
                } else if note == 16 {
                    self.client.post("/automation/stop");
                } else if note == 14
                    && !running
                    && let Some(id) = state.automation["timelines"][0]["id"].as_str()
                    && safe_id(id)
                {
                    self.client
                        .post(&format!("/automation/timelines/{id}/start"));
                }
            }
            17 => {
                if let Some(l) = self.workspace.playlists.get(index) {
                    self.focus_source(LibraryScope::Playlist(l.id.clone()));
                }
            }
            18 => self.midi_item(index),
            19 => self.take_order_position(index),
            20 | 22 => {
                let audio = note == 22;
                if let Some(c) = self
                    .workspace
                    .media_collections
                    .iter()
                    .filter(|c| !c.folder && (c.kind == MediaCollectionKind::Audio) == audio)
                    .nth(index)
                {
                    if audio {
                        self.media_ui.audio_collection = Some(c.id.clone());
                        self.ui_state.show_control = ShowControl::Audio;
                    } else {
                        self.media_ui.selected_collection = Some(c.id.clone());
                        self.media_ui.source = ui::media::MediaSource::Collection;
                        self.ui_state.media_visible = true;
                    }
                }
            }
            21 | 23 => {
                let audio = note == 23;
                let selected = if audio {
                    &self.media_ui.audio_collection
                } else {
                    &self.media_ui.selected_collection
                };
                let asset = if let Some(id) = selected {
                    self.workspace
                        .media_collections
                        .iter()
                        .find(|c| &c.id == id)
                        .and_then(|c| c.asset_ids.get(index))
                        .and_then(|id| self.workspace.media.iter().find(|a| &a.id == id))
                } else {
                    self.workspace
                        .media
                        .iter()
                        .filter(|a| audio == (a.kind == MediaKind::Audio))
                        .nth(index)
                };
                if let Some(asset) = asset.cloned() {
                    self.take_media(&asset);
                }
            }
            24 | 32 => {
                let mut groups = self.workspace.settings.prop_collections.clone();
                groups.reconcile(
                    self.workspace
                        .presentations
                        .iter()
                        .filter(|p| p.category == "Props")
                        .flat_map(|p| &p.slides)
                        .map(|s| s.id.as_str()),
                );
                if note == 32 {
                    if let Some(g) = groups.groups.get(index) {
                        groups.selected = g.id.clone();
                        self.checkpoint();
                        self.workspace.settings.prop_collections = groups;
                    }
                } else if let Some(slide) = groups
                    .active()
                    .items
                    .get(index)
                    .and_then(|id| self.workspace.look_slide(id, "Props"))
                {
                    self.client.command(Self::prop_command(&groups, slide));
                }
            }
            25..=27 => {
                if let Some(timer) = self.client.snapshot().state.timers.get(index) {
                    let action = match note {
                        25 => TimerAction::Start,
                        26 => TimerAction::Pause,
                        _ => TimerAction::Reset,
                    };
                    self.client.command(timer.command(action));
                }
            }
            29 | 31 => {
                let conn = self.client.snapshot();
                if let Ok(mut cat) =
                    serde_json::from_value::<presenter_automation::Catalog>(conn.automation.clone())
                {
                    cat.collections
                        .reconcile(cat.macros.iter().map(|v| v.id.as_str()));
                    if note == 31 {
                        if let Some(group) = cat.collections.groups.get(index) {
                            cat.collections.selected = group.id.clone();
                            self.client.put_json(
                                "/automation/edit",
                                serde_json::json!({"before":conn.automation,"after":cat}),
                            );
                        }
                    } else if let Some(id) = cat.collections.active().items.get(index)
                        && safe_id(id)
                    {
                        self.client
                            .post(&format!("/automation/macros/{id}/trigger"));
                    }
                }
            }
            _ => {}
        }
    }
}

fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_note_off_zero_velocity_and_incomplete_messages() {
        assert_eq!(decode(&[0x9f, 25, 2]), Some((25, 2)));
        for bytes in [
            &[0x80, 25, 2][..],
            &[0x90, 25, 0],
            &[0x90, 25],
            &[0x90, 128, 3],
            &[0xf0, 3, 20],
        ] {
            assert!(decode(bytes).is_none());
        }
        assert_eq!(note_name(0), "C-2");
        assert_eq!(note_name(127), "G8");
        assert_eq!(
            DEFAULT_NOTES
                .into_iter()
                .collect::<std::collections::HashSet<_>>()
                .len(),
            32
        );
    }
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "requires isolated ALSA sequencer port"]
    fn virtual_midi_delivers_only_an_explicit_note_to_the_selected_port() {
        use midir::os::unix::VirtualOutput;
        let name = format!("Ekkya-{}", std::process::id());
        let mut source = MidiOutput::new(&name)
            .unwrap()
            .create_virtual(&name)
            .unwrap();
        let port = ports()
            .into_iter()
            .find(|(kind, n)| kind == "midi-in" && n.contains(&name))
            .expect("virtual input")
            .1;
        let config = MidiDevice {
            name: name.clone(),
            source: Some(port),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let link = Link::open(&ctx, &config).unwrap();
        source.send(&[0x91, 25, 2]).unwrap();
        assert_eq!(
            link.rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            (25, 2)
        );
        source.send(&[0x91, 25, 0]).unwrap();
        assert!(link.rx.recv_timeout(Duration::from_millis(100)).is_err());
        drop(link);
        drop(source);
    }
}
