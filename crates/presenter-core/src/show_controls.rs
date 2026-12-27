//! Live message and prop lifetimes belong to the presentation process, even
//! when the operator is closed. Saved presets never modify a live instance.
use super::*;
use chrono::{DateTime, Local};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MessagePreset {
    pub id: String,
    pub name: String,
    pub body: String,
    pub room: String,
    pub value: String,
    pub seconds: Option<u32>,
    pub until_timer: bool,
    pub theme: Option<String>,
    pub timers: Vec<ShowTimer>,
    pub formats: BTreeMap<String, StageTimerFormat>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MessageRun {
    pub preset: MessagePreset,
    pub remaining: Option<f64>,
    pub theme: Option<Slide>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PropRun {
    pub remaining: Option<f64>,
    pub fade: f64,
    pub age: f64,
}

impl MessagePreset {
    pub fn new(name: &str) -> Self {
        Self {
            id: new_id(),
            name: name.to_owned(),
            ..Default::default()
        }
    }
    pub fn timer_key(id: &str) -> String {
        format!("{{timer:{id}}}")
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty()
            || self.id.len() > 256
            || self.name.trim().is_empty()
            || self.name.len() > 1024
            || self.body.len() > 65536
            || self.value.len() > 4096
            || self.room.len() > 1024
            || self.theme.as_ref().is_some_and(|t| t.len() > 256)
            || self.seconds.is_some_and(|t| t == 0 || t > 86400)
            || self.timers.len() > 32
            || self.formats.len() > 32
            || self.formats.keys().any(|s| s.len() > 256)
            || self
                .timers
                .iter()
                .any(|t| t.validate_timer().is_err() || t.id.contains(['{', '}']))
        {
            return Err("Invalid message preset".into());
        }
        Ok(())
    }
    pub fn resolve(&self, timers: &[ShowTimer], now: DateTime<Local>) -> String {
        let mut rest = self.body.as_str();
        let mut value = String::new();
        // Interpolate once. Neither typed values nor clock text become tokens.
        while let Some((before, suffix)) = rest.split_once('{') {
            value.push_str(before);
            let Some((token, after)) = suffix.split_once('}') else {
                value.push('{');
                rest = suffix;
                break;
            };
            match token {
                "name" => value.push_str(&self.name),
                "room" => value.push_str(&self.room),
                "message" => value.push_str(&self.value),
                "clock" => value.push_str(&now.format("%H:%M:%S").to_string()),
                key if key.starts_with("timer:") => {
                    let id = &key[6..];
                    if let Some(timer) = timers.iter().find(|t| t.id == id) {
                        value.push_str(&format_stage_timer(
                            timer,
                            self.formats
                                .get(id)
                                .copied()
                                .unwrap_or(StageTimerFormat::HoursMinutesSeconds),
                        ));
                    }
                }
                _ => {
                    value.push('{');
                    value.push_str(token);
                    value.push('}');
                }
            }
            rest = after;
            if value.len() > 65536 {
                rest = "";
                break;
            }
        }
        value.push_str(rest);
        if value.len() > 65536 {
            value.truncate(value.floor_char_boundary(65536));
        }
        value
    }
    pub fn command(&self, workspace: &Workspace) -> Command {
        let theme = self
            .theme
            .as_ref()
            .and_then(|id| workspace.look_slide(id, "Theme"))
            .cloned();
        Command::PresentMessage {
            preset: self.clone(),
            theme,
        }
    }
}

impl LiveState {
    pub(crate) fn present_message(
        &mut self,
        preset: MessagePreset,
        theme: Option<Slide>,
    ) -> Result<(), String> {
        preset.validate()?;
        if let Some(s) = &theme {
            validate_graphic(s)?;
        }
        let now = Local::now();
        let mut timers = self.timers.clone();
        for source in &preset.timers {
            if !preset.body.contains(&MessagePreset::timer_key(&source.id)) {
                continue;
            }
            let timer = timers
                .iter_mut()
                .find(|v| v.id == source.id)
                .ok_or("Timer is missing")?;
            timer.control(TimerAction::StartConfigured, source, now)?;
        }
        self.timers = timers;
        self.message = preset.resolve(&self.timers, now);
        self.message_run = Some(MessageRun {
            remaining: preset.seconds.map(f64::from),
            theme,
            preset,
        });
        Ok(())
    }
    pub fn message_slide(&self) -> Option<Slide> {
        let mut template = self.message_run.as_ref()?.theme.clone()?;
        let mut first = true;
        for o in &mut template.objects {
            if let ObjectContent::Text { text } = &mut o.content {
                text.text = if first {
                    self.message.clone()
                } else {
                    String::new()
                };
                text.spans.clear();
                first = false;
            }
        }
        (!first).then_some(template)
    }
    pub(crate) fn hide_message(&mut self) {
        self.message_run = None;
        self.message.clear();
    }
    pub(crate) fn toggle_prop(
        &mut self,
        slide: Slide,
        single: bool,
        seconds: Option<u32>,
        fade_ms: u32,
    ) -> Result<(), String> {
        validate_graphic(&slide)?;
        if fade_ms > 60000 || seconds.is_some_and(|s| s == 0 || s > 86400) {
            return Err("Invalid overlay timing".into());
        }
        let stack = self.overlays.entry(Layer::Props).or_default();
        if stack.iter().any(|s| s.id == slide.id) {
            stack.retain(|s| s.id != slide.id);
            self.prop_runs.remove(&slide.id);
            if stack.is_empty() {
                self.overlays.remove(&Layer::Props);
            }
        } else {
            if single {
                stack.clear();
                self.prop_runs.clear();
            }
            if stack.len() >= 128 {
                return Err("Too many overlays".into());
            }
            if seconds.is_some() || fade_ms > 0 {
                self.prop_runs.insert(
                    slide.id.clone(),
                    PropRun {
                        remaining: seconds.map(f64::from),
                        fade: fade_ms as f64 / 1000.,
                        age: 0.,
                    },
                );
            }
            stack.push(slide);
        }
        Ok(())
    }
    pub fn prop_opacity(&self, id: &str) -> f32 {
        self.prop_runs.get(id).map_or(1., |run| {
            if run.fade <= 0. {
                return 1.;
            }
            (run.remaining.unwrap_or(run.fade).min(run.age) / run.fade).clamp(0., 1.) as f32
        })
    }
    pub fn prop_animating(&self) -> bool {
        self.prop_runs
            .values()
            .any(|r| r.age < r.fade || r.remaining.is_some_and(|left| left <= r.fade))
    }
    /// Returns (visual change, durable boundary). A changing timestamp does
    /// not require writing a full recovery file every second.
    pub fn advance_controls(&mut self, dt: f64) -> (bool, bool) {
        if !dt.is_finite() || dt < 0. {
            return (false, false);
        }
        let mut changed = false;
        let mut boundary = false;
        if let Some(run) = &mut self.message_run {
            let expired = run.remaining.as_mut().is_some_and(|s| {
                *s -= dt;
                *s <= 0.
            }) || (run.preset.until_timer
                && run.preset.timers.iter().any(|source| {
                    run.preset
                        .body
                        .contains(&MessagePreset::timer_key(&source.id))
                        && self
                            .timers
                            .iter()
                            .find(|t| t.id == source.id)
                            .is_none_or(|t| t.finished() || t.overrun())
                }));
            if expired {
                self.hide_message();
                boundary = true;
            } else if run.preset.body.contains('{') {
                let text = run.preset.resolve(&self.timers, Local::now());
                if self.message != text {
                    self.message = text;
                    changed = true;
                }
            }
        }
        if !self.prop_runs.is_empty() {
            let mut empty = false;
            self.prop_runs.retain(|id, run| {
                let was = run.age < run.fade;
                run.age = (run.age + dt).min(run.fade);
                changed |= was && run.age >= run.fade;
                if run.remaining.as_mut().is_some_and(|s| {
                    *s -= dt;
                    *s <= 0.
                }) {
                    if let Some(slides) = self.overlays.get_mut(&Layer::Props) {
                        slides.retain(|slide| &slide.id != id);
                        empty = slides.is_empty();
                    }
                    boundary = true;
                    return false;
                }
                run.remaining.is_some() || run.age < run.fade
            });
            if empty {
                self.overlays.remove(&Layer::Props);
            }
        }
        (changed || boundary, boundary)
    }
}

fn validate_graphic(s: &Slide) -> Result<(), String> {
    Workspace {
        presentations: vec![Presentation {
            id: new_id(),
            name: s.name.clone(),
            category: String::new(),
            slides: vec![s.clone()],
            source_path: None,
            selected_arrangement: None,
            arrangements: vec![],
            announcement: false,
            copyright: Default::default(),
        }],
        ..Default::default()
    }
    .validate()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn token_timer_and_message_lifetimes_survive_operator_disconnect() {
        let mut t = ShowTimer::countdown("Countdown", 5.);
        t.timing.allow_overrun = true;
        let mut msg = MessagePreset::new("Reminder");
        msg.body = format!("{{room}} • {{message}} {}", MessagePreset::timer_key(&t.id));
        msg.room = "B6".into();
        msg.value = "{name}".into();
        msg.until_timer = true;
        msg.timers.push(t.clone());
        let mut live = LiveState {
            timers: vec![t],
            ..Default::default()
        };
        live.apply(msg.command(&Workspace::default())).unwrap();
        assert_eq!(live.message, "B6 • {name} 00:00:05");
        assert!(live.timers[0].running);
        live.timers[0].advance(2.1);
        assert_eq!(live.advance_controls(2.1), (true, false));
        assert_eq!(live.message, "B6 • {name} 00:00:03");
        live.timers[0].advance(3.);
        assert_eq!(live.advance_controls(3.), (true, true));
        assert!(live.message.is_empty() && live.timers[0].running);
        msg.seconds = Some(5);
        msg.until_timer = false;
        live.apply(msg.command(&Workspace::default())).unwrap();
        live.apply(Command::SetMessage { text: "New".into() })
            .unwrap();
        live.advance_controls(7.);
        assert_eq!(live.message, "New");
    }
    #[test]
    fn overlay_stack_single_and_auto_clear_remain_independent() {
        let mut live = LiveState::default();
        let a = Slide::text("First", "One", "");
        let b = Slide::text("Second", "Two", "");
        let toggle = |s: &Slide, single, seconds| Command::ToggleProp {
            slide: s.clone(),
            single,
            seconds,
            fade_ms: 500,
        };
        live.apply(toggle(&a, false, Some(5))).unwrap();
        live.apply(toggle(&b, false, None)).unwrap();
        assert_eq!(live.overlays[&Layer::Props].len(), 2);
        live.advance_controls(0.25);
        assert_eq!(live.prop_opacity(&a.id), 0.5);
        live.advance_controls(5.);
        assert_eq!(live.overlays[&Layer::Props], vec![b.clone()]);
        live.apply(toggle(&a, true, None)).unwrap();
        assert_eq!(live.overlays[&Layer::Props], vec![a.clone()]);
        live.apply(toggle(&a, false, None)).unwrap();
        assert!(live.overlays.is_empty() && live.prop_runs.is_empty());
    }
}
