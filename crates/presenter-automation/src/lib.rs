//! Local command automation driven by a caller-supplied monotonic clock.
//!
//! The engine returns ordinary core commands. It never opens devices, performs
//! network requests or applies commands to live state. The runtime owns validation,
//! atomic application, diagnostics and persistence of a returned command batch.
use presenter_core::{Command, LiveState};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, time::Duration};

pub const MAX_MACROS: usize = 1024;
pub const MAX_TIMELINES: usize = 256;
pub const MAX_SCHEDULES: usize = 1024;
pub const MAX_MACRO_COMMANDS: usize = 256;
pub const MAX_CUE_COMMANDS: usize = 64;
pub const MAX_CUES: usize = 2048;
pub const MAX_TIMELINE_COMMANDS: usize = 4096;
pub const MAX_CATALOG_COMMANDS: usize = 16384;
pub const MAX_TIMELINE_DURATION_MS: u64 = 7 * 24 * 60 * 60 * 1000;
/// A delayed tick emits at most four recent timeline cycles. Older pending
/// cycles are skipped explicitly and counted in `EngineStatus::skipped_loops`.
pub const MAX_CATCH_UP_LOOPS: u64 = 4;
/// Due calendar entries beyond this bound remain queued for the following tick.
pub const MAX_CALENDAR_PER_TICK: usize = 32;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Macro {
    pub id: String,
    pub name: String,
    pub commands: Vec<Command>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cue {
    pub id: String,
    pub at_ms: u64,
    pub commands: Vec<Command>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Timeline {
    pub id: String,
    pub name: String,
    pub duration_ms: u64,
    pub looping: bool,
    pub cues: Vec<Cue>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduledMacro {
    pub id: String,
    pub macro_id: String,
    pub at_unix_millis: u64,
    /// Default false: an entry already in the past on the first calendar tick
    /// is skipped. Set true only to request explicit startup catch-up.
    #[serde(default)]
    pub fire_if_past: bool,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Catalog {
    #[serde(
        default,
        skip_serializing_if = "presenter_core::ControlCollections::empty"
    )]
    pub collections: presenter_core::ControlCollections,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub calendar_disabled: bool,
    #[serde(default)]
    pub macros: Vec<Macro>,
    #[serde(default)]
    pub timelines: Vec<Timeline>,
    #[serde(default)]
    pub schedules: Vec<ScheduledMacro>,
}

#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum AutomationError {
    #[error("Invalid automation catalog: {0}")]
    InvalidCatalog(String),
    #[error("Macro was not found: {0}")]
    UnknownMacro(String),
    #[error("Timeline was not found: {0}")]
    UnknownTimeline(String),
}
impl Catalog {
    pub fn validate(&self) -> Result<(), AutomationError> {
        self.collections
            .validate()
            .map_err(AutomationError::InvalidCatalog)?;
        validate_limit("macros", self.macros.len(), MAX_MACROS)?;
        validate_limit("timelines", self.timelines.len(), MAX_TIMELINES)?;
        validate_limit("schedules", self.schedules.len(), MAX_SCHEDULES)?;
        let mut macro_ids = HashSet::new();
        let mut timeline_ids = HashSet::new();
        let mut schedule_ids = HashSet::new();
        let mut total_commands = 0usize;
        for item in &self.macros {
            validate_id("macro", &item.id)?;
            validate_name(&item.name)?;
            if !macro_ids.insert(item.id.as_str()) {
                return invalid("Duplicate macro identifier");
            }
            validate_limit(
                "commands in a macro",
                item.commands.len(),
                MAX_MACRO_COMMANDS,
            )?;
            validate_commands(&item.commands)?;
            total_commands += item.commands.len();
        }
        for timeline in &self.timelines {
            validate_id("timeline", &timeline.id)?;
            validate_name(&timeline.name)?;
            if !timeline_ids.insert(timeline.id.as_str()) {
                return invalid("Duplicate timeline identifier");
            }
            if timeline.duration_ms == 0 || timeline.duration_ms > MAX_TIMELINE_DURATION_MS {
                return invalid("Timeline duration must be between 1 millisecond and 7 days");
            }
            validate_limit("cues in a timeline", timeline.cues.len(), MAX_CUES)?;
            let mut cue_ids = HashSet::new();
            let mut timeline_commands = 0usize;
            for cue in &timeline.cues {
                validate_id("cue", &cue.id)?;
                if !cue_ids.insert(cue.id.as_str()) {
                    return invalid("Duplicate cue identifier in a timeline");
                }
                if cue.at_ms > timeline.duration_ms {
                    return invalid("Cue lies beyond the timeline duration");
                }
                validate_limit("commands in a cue", cue.commands.len(), MAX_CUE_COMMANDS)?;
                validate_commands(&cue.commands)?;
                timeline_commands += cue.commands.len();
            }
            validate_limit(
                "commands in a timeline",
                timeline_commands,
                MAX_TIMELINE_COMMANDS,
            )?;
            total_commands += timeline_commands;
        }
        validate_limit(
            "commands in the catalog",
            total_commands,
            MAX_CATALOG_COMMANDS,
        )?;
        for schedule in &self.schedules {
            validate_id("schedule", &schedule.id)?;
            if !schedule_ids.insert(schedule.id.as_str()) {
                return invalid("Duplicate schedule identifier");
            }
            if !macro_ids.contains(schedule.macro_id.as_str()) {
                return invalid("Schedule references a missing macro");
            }
        }
        Ok(())
    }
}
fn invalid<T>(message: &str) -> Result<T, AutomationError> {
    Err(AutomationError::InvalidCatalog(message.into()))
}
fn validate_id(kind: &str, id: &str) -> Result<(), AutomationError> {
    if id.trim().is_empty() || id.len() > 128 || id.chars().any(char::is_control) {
        return invalid(&format!("Invalid {kind} identifier"));
    }
    Ok(())
}
fn validate_name(name: &str) -> Result<(), AutomationError> {
    if name.len() > 512 {
        return invalid("Name exceeds 512 bytes");
    }
    Ok(())
}
fn validate_limit(name: &str, count: usize, maximum: usize) -> Result<(), AutomationError> {
    if count > maximum {
        return invalid(&format!("Too many {name}; maximum is {maximum}"));
    }
    Ok(())
}
fn validate_commands(commands: &[Command]) -> Result<(), AutomationError> {
    for (index, command) in commands.iter().enumerate() {
        if serde_json::to_vec(command)
            .map_err(|_| AutomationError::InvalidCatalog("Command cannot be serialized".into()))?
            .len()
            > 1024 * 1024
        {
            return invalid("Command payload exceeds 1 MiB");
        }
        let mut staged = LiveState::default();
        if let Command::PresentMessage { preset, .. } = command {
            staged.timers.clone_from(&preset.timers);
        }
        staged.apply(command.clone()).map_err(|error| {
            AutomationError::InvalidCatalog(format!("Command {} is invalid: {error}", index + 1))
        })?;
    }
    Ok(())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct EngineStatus {
    pub timeline_id: Option<String>,
    pub running: bool,
    pub paused: bool,
    pub position_ms: u64,
    pub completed_loops: u64,
    pub skipped_loops: u64,
}
struct Playback {
    timeline: Timeline,
    elapsed: Duration,
    last_now: Duration,
    paused: bool,
    finished: bool,
    next_cycle: u64,
    next_cue: usize,
    skipped_loops: u64,
}
impl Playback {
    fn advance_clock(&mut self, now: Duration) {
        if now < self.last_now {
            return;
        }
        if !self.paused && !self.finished {
            self.elapsed = self.elapsed.saturating_add(now - self.last_now);
        }
        self.last_now = now;
    }
    fn elapsed_ms(&self) -> u64 {
        self.elapsed.as_millis().min(u128::from(u64::MAX)) as u64
    }
    fn emit_due(&mut self) -> Vec<Command> {
        if self.finished {
            return vec![];
        }
        let now = self.elapsed_ms();
        let duration = self.timeline.duration_ms;
        let mut output = vec![];
        if !self.timeline.looping {
            while let Some(cue) = self.timeline.cues.get(self.next_cue) {
                if cue.at_ms > now {
                    break;
                }
                output.extend(cue.commands.iter().cloned());
                self.next_cue += 1;
            }
            if now >= duration {
                self.finished = true;
                self.paused = false;
            }
            return output;
        }
        let cycle = now / duration;
        if self.timeline.cues.is_empty() {
            self.next_cycle = cycle;
            return output;
        }
        if cycle.saturating_sub(self.next_cycle) >= MAX_CATCH_UP_LOOPS {
            let keep_from = cycle - (MAX_CATCH_UP_LOOPS - 1);
            self.skipped_loops = self
                .skipped_loops
                .saturating_add(keep_from - self.next_cycle);
            self.next_cycle = keep_from;
            self.next_cue = 0;
        }
        while self.next_cycle <= cycle {
            while let Some(cue) = self.timeline.cues.get(self.next_cue) {
                let at = u128::from(self.next_cycle) * u128::from(duration) + u128::from(cue.at_ms);
                if at > u128::from(now) {
                    return output;
                }
                output.extend(cue.commands.iter().cloned());
                self.next_cue += 1;
            }
            if self.next_cycle == u64::MAX {
                // Leave the completed cursor at the end of the last representable
                // cycle so repeated saturated clocks cannot replay it.
                return output;
            }
            self.next_cycle += 1;
            self.next_cue = 0;
        }
        output
    }
}

pub struct Engine {
    catalog: Catalog,
    playback: Option<Playback>,
    calendar_started: bool,
    last_calendar_now: u64,
    handled_schedules: HashSet<String>,
}
impl Engine {
    pub fn new(catalog: Catalog) -> Result<Self, AutomationError> {
        catalog.validate()?;
        Ok(Self {
            catalog,
            playback: None,
            calendar_started: false,
            last_calendar_now: 0,
            handled_schedules: HashSet::new(),
        })
    }
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }
    /// UI changes must not re-arm a past scheduled cue on a rename or filter change.
    pub fn edit_catalog(&mut self, catalog: Catalog) -> Result<(), AutomationError> {
        catalog.validate()?;
        if self.status().running || self.status().paused {
            return invalid("Stop the timeline before editing the catalog");
        }
        self.handled_schedules.retain(|id| {
            let old = self.catalog.schedules.iter().find(|s| &s.id == id);
            catalog.schedules.iter().any(|s| {
                &s.id == id
                    && old.is_some_and(|prev| {
                        prev.at_unix_millis == s.at_unix_millis && prev.macro_id == s.macro_id
                    })
            })
        });
        self.catalog = catalog;
        self.calendar_started = false;
        self.last_calendar_now = 0;
        Ok(())
    }
    /// Catalog replacement is explicit configuration reload: it stops the active
    /// timeline and resets one-shot calendar guards, applying startup policy anew.
    /// Validation failure leaves the existing catalog and playback unchanged.
    pub fn replace_catalog(&mut self, catalog: Catalog) -> Result<(), AutomationError> {
        catalog.validate()?;
        self.catalog = catalog;
        self.playback = None;
        self.calendar_started = false;
        self.last_calendar_now = 0;
        self.handled_schedules.clear();
        Ok(())
    }
    pub fn trigger_macro(&self, id: &str) -> Result<Vec<Command>, AutomationError> {
        self.catalog
            .macros
            .iter()
            .find(|item| item.id == id)
            .map(|item| item.commands.clone())
            .ok_or_else(|| AutomationError::UnknownMacro(id.into()))
    }
    pub fn start_timeline(&mut self, id: &str, now: Duration) -> Result<(), AutomationError> {
        let mut timeline = self
            .catalog
            .timelines
            .iter()
            .find(|timeline| timeline.id == id)
            .cloned()
            .ok_or_else(|| AutomationError::UnknownTimeline(id.into()))?;
        // Stable sorting preserves author order for cues with equal timestamps.
        timeline.cues.sort_by_key(|cue| cue.at_ms);
        self.playback = Some(Playback {
            timeline,
            elapsed: Duration::ZERO,
            last_now: now,
            paused: false,
            finished: false,
            next_cycle: 0,
            next_cue: 0,
            skipped_loops: 0,
        });
        Ok(())
    }
    /// Freezes elapsed show time. Already-due cues remain queued for the next tick.
    pub fn pause(&mut self, now: Duration) {
        if let Some(playback) = &mut self.playback {
            playback.advance_clock(now);
            if !playback.finished {
                playback.paused = true;
            }
        }
    }
    pub fn resume(&mut self, now: Duration) {
        if let Some(playback) = &mut self.playback
            && playback.paused
            && !playback.finished
        {
            playback.last_now = playback.last_now.max(now);
            playback.paused = false;
        }
    }
    pub fn stop(&mut self) {
        self.playback = None;
    }
    pub fn tick(&mut self, now: Duration) -> Vec<Command> {
        if let Some(playback) = &mut self.playback {
            if now < playback.last_now {
                return vec![];
            }
            playback.advance_clock(now);
            playback.emit_due()
        } else {
            vec![]
        }
    }
    /// Monotonic timeline output precedes calendar commands. Wall-clock schedules
    /// are one-shot per catalog load. A backwards wall-clock adjustment never
    /// replays an entry. Past-at-startup entries are skipped unless fire_if_past.
    pub fn tick_with_calendar(&mut self, now: Duration, unix_millis: u64) -> Vec<Command> {
        let mut output = self.tick(now);
        if self.catalog.calendar_disabled {
            return output;
        }
        if !self.calendar_started {
            self.calendar_started = true;
            for schedule in &self.catalog.schedules {
                if schedule.at_unix_millis < unix_millis && !schedule.fire_if_past {
                    self.handled_schedules.insert(schedule.id.clone());
                }
            }
        }
        self.last_calendar_now = self.last_calendar_now.max(unix_millis);
        let mut due: Vec<_> = self
            .catalog
            .schedules
            .iter()
            .filter(|schedule| {
                schedule.at_unix_millis <= self.last_calendar_now
                    && !self.handled_schedules.contains(&schedule.id)
            })
            .collect();
        due.sort_by_key(|schedule| schedule.at_unix_millis);
        for schedule in due.into_iter().take(MAX_CALENDAR_PER_TICK) {
            self.handled_schedules.insert(schedule.id.clone());
            // Catalog validation guarantees that the referenced macro exists.
            if let Some(item) = self
                .catalog
                .macros
                .iter()
                .find(|item| item.id == schedule.macro_id)
            {
                output.extend(item.commands.iter().cloned());
            }
        }
        output
    }
    pub fn status(&self) -> EngineStatus {
        let Some(playback) = &self.playback else {
            return EngineStatus::default();
        };
        let elapsed = playback.elapsed_ms();
        let duration = playback.timeline.duration_ms;
        EngineStatus {
            timeline_id: Some(playback.timeline.id.clone()),
            running: !playback.paused && !playback.finished,
            paused: playback.paused && !playback.finished,
            position_ms: if playback.timeline.looping {
                elapsed % duration
            } else {
                elapsed.min(duration)
            },
            completed_loops: if playback.timeline.looping {
                elapsed / duration
            } else {
                u64::from(playback.finished)
            },
            skipped_loops: playback.skipped_loops,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }
    fn message(text: &str) -> Command {
        Command::SetMessage { text: text.into() }
    }
    fn cue(id: &str, ms: u64) -> Cue {
        Cue {
            id: id.into(),
            at_ms: ms,
            commands: vec![message(id)],
        }
    }
    fn timeline(looping: bool) -> Timeline {
        Timeline {
            id: "timeline".into(),
            name: "Timeline".into(),
            duration_ms: 1000,
            looping,
            cues: vec![cue("start", 0), cue("middle", 500), cue("end", 1000)],
        }
    }
    fn engine(looping: bool) -> Engine {
        Engine::new(Catalog {
            timelines: vec![timeline(looping)],
            ..Default::default()
        })
        .unwrap()
    }
    fn messages(commands: Vec<Command>) -> Vec<String> {
        commands
            .into_iter()
            .map(|command| match command {
                Command::SetMessage { text } => text,
                _ => panic!("Expected a message command"),
            })
            .collect()
    }
    fn macro_catalog() -> Catalog {
        Catalog {
            macros: vec![Macro {
                id: "macro".into(),
                name: "Macro".into(),
                commands: vec![message("first"), message("second")],
            }],
            ..Default::default()
        }
    }
    fn scheduled(id: &str, when: u64, fire_if_past: bool) -> ScheduledMacro {
        ScheduledMacro {
            id: id.into(),
            macro_id: "macro".into(),
            at_unix_millis: when,
            fire_if_past,
        }
    }

    #[test]
    fn macro_returns_an_ordered_owned_batch_and_unknown_id_is_an_error() {
        let engine = Engine::new(macro_catalog()).unwrap();
        let mut first = engine.trigger_macro("macro").unwrap();
        first.clear();
        assert_eq!(
            messages(engine.trigger_macro("macro").unwrap()),
            ["first", "second"]
        );
        assert!(matches!(
            engine.trigger_macro("missing"),
            Err(AutomationError::UnknownMacro(_))
        ));
    }

    #[test]
    fn nonloop_timeline_emits_late_cues_once_in_stable_chronological_order() {
        let mut entry = timeline(false);
        entry.cues = vec![
            cue("end", 1000),
            cue("same-a", 500),
            cue("start", 0),
            cue("same-b", 500),
        ];
        let mut engine = Engine::new(Catalog {
            timelines: vec![entry],
            ..Default::default()
        })
        .unwrap();
        engine.start_timeline("timeline", at(10000)).unwrap();
        assert_eq!(messages(engine.tick(at(10000))), ["start"]);
        assert!(engine.tick(at(10001)).is_empty());
        assert_eq!(messages(engine.tick(at(10750))), ["same-a", "same-b"]);
        assert!(engine.tick(at(10750)).is_empty());
        assert_eq!(messages(engine.tick(at(12000))), ["end"]);
        assert_eq!(engine.status().position_ms, 1000);
        assert!(!engine.status().running);
        assert_eq!(engine.status().completed_loops, 1);
        assert!(engine.tick(at(13000)).is_empty());
    }

    #[test]
    fn first_delayed_frame_includes_start_and_end_once() {
        let mut engine = engine(false);
        engine.start_timeline("timeline", at(0)).unwrap();
        assert_eq!(messages(engine.tick(at(1500))), ["start", "middle", "end"]);
        assert!(engine.tick(at(1500)).is_empty());
    }

    #[test]
    fn looping_end_precedes_next_start_at_the_same_boundary() {
        let mut engine = engine(true);
        engine.start_timeline("timeline", at(0)).unwrap();
        assert_eq!(messages(engine.tick(at(0))), ["start"]);
        assert_eq!(messages(engine.tick(at(1000))), ["middle", "end", "start"]);
        assert!(engine.tick(at(1000)).is_empty());
        assert_eq!(messages(engine.tick(at(2000))), ["middle", "end", "start"]);
        assert_eq!(engine.status().completed_loops, 2);
        assert_eq!(engine.status().position_ms, 0);
    }

    #[test]
    fn ordinary_late_frames_catch_up_without_dropping_or_duplicating_cues() {
        let mut engine = engine(true);
        engine.start_timeline("timeline", at(0)).unwrap();
        engine.tick(at(0));
        assert_eq!(
            messages(engine.tick(at(3500))),
            [
                "middle", "end", "start", "middle", "end", "start", "middle", "end", "start",
                "middle"
            ]
        );
        assert_eq!(engine.status().skipped_loops, 0);
        assert!(engine.tick(at(3500)).is_empty());
    }

    #[test]
    fn huge_loop_delay_is_bounded_and_reports_skipped_cycles() {
        let mut entry = timeline(true);
        entry.cues.pop();
        let mut engine = Engine::new(Catalog {
            timelines: vec![entry],
            ..Default::default()
        })
        .unwrap();
        engine.start_timeline("timeline", at(0)).unwrap();
        assert_eq!(engine.tick(at(100000)).len(), 7);
        assert_eq!(engine.status().skipped_loops, 97);
        assert_eq!(engine.status().completed_loops, 100);
        assert!(engine.tick(at(100000)).is_empty());
    }

    #[test]
    fn saturated_duration_and_empty_loop_do_not_spin_or_repeat() {
        let mut entry = timeline(true);
        entry.duration_ms = 1;
        entry.cues = vec![cue("start", 0)];
        let mut engine = Engine::new(Catalog {
            timelines: vec![entry],
            ..Default::default()
        })
        .unwrap();
        engine.start_timeline("timeline", Duration::ZERO).unwrap();
        assert_eq!(
            engine.tick(Duration::MAX).len(),
            MAX_CATCH_UP_LOOPS as usize
        );
        assert!(engine.tick(Duration::MAX).is_empty());
        let mut entry = timeline(true);
        entry.cues.clear();
        engine
            .replace_catalog(Catalog {
                timelines: vec![entry],
                ..Default::default()
            })
            .unwrap();
        engine.start_timeline("timeline", Duration::ZERO).unwrap();
        assert!(engine.tick(Duration::MAX).is_empty());
        assert!(engine.tick(Duration::MAX).is_empty());
    }

    #[test]
    fn pause_retains_due_cues_and_resume_excludes_the_paused_interval() {
        let mut engine = engine(false);
        engine.start_timeline("timeline", at(0)).unwrap();
        engine.tick(at(0));
        engine.pause(at(700));
        assert!(engine.status().paused);
        assert_eq!(engine.status().position_ms, 700);
        assert_eq!(messages(engine.tick(at(10000))), ["middle"]);
        assert!(engine.tick(at(20000)).is_empty());
        assert_eq!(engine.status().position_ms, 700);
        engine.resume(at(20000));
        assert!(engine.status().running);
        assert_eq!(messages(engine.tick(at(20300))), ["end"]);
        assert!(!engine.status().running);
    }

    #[test]
    fn backwards_monotonic_ticks_do_not_advance_or_consume_cues() {
        let mut engine = engine(false);
        engine.start_timeline("timeline", at(1000)).unwrap();
        assert!(engine.tick(at(900)).is_empty());
        assert_eq!(messages(engine.tick(at(1000))), ["start"]);
        assert_eq!(messages(engine.tick(at(1600))), ["middle"]);
        assert!(engine.tick(at(1500)).is_empty());
        assert_eq!(engine.status().position_ms, 600);
        assert!(engine.tick(at(1900)).is_empty());
        assert_eq!(engine.status().position_ms, 900);
    }

    #[test]
    fn unknown_start_or_invalid_catalog_cannot_interrupt_current_playback() {
        let mut engine = engine(false);
        engine.start_timeline("timeline", at(0)).unwrap();
        engine.tick(at(0));
        assert!(engine.start_timeline("missing", at(0)).is_err());
        assert!(engine.status().running);
        let mut bad = macro_catalog();
        bad.macros[0].commands = vec![Command::SetTransition {
            milliseconds: 60001,
        }];
        assert!(engine.replace_catalog(bad).is_err());
        assert_eq!(messages(engine.tick(at(500))), ["middle"]);
        engine.stop();
        assert_eq!(engine.status(), EngineStatus::default());
        assert!(engine.tick(at(1000)).is_empty());
    }

    #[test]
    fn validation_rejects_duplicate_ids_bad_cues_and_missing_schedule_macros() {
        let mut catalog = macro_catalog();
        catalog.macros.push(catalog.macros[0].clone());
        assert!(catalog.validate().is_err());
        let mut catalog = Catalog {
            timelines: vec![timeline(false)],
            ..Default::default()
        };
        catalog.timelines[0].duration_ms = 0;
        assert!(catalog.validate().is_err());
        catalog.timelines[0].duration_ms = 1000;
        catalog.timelines[0].cues.push(cue("outside", 1001));
        assert!(catalog.validate().is_err());
        catalog.timelines[0].cues.pop();
        catalog.timelines[0].cues.push(cue("start", 200));
        assert!(catalog.validate().is_err());
        assert!(
            Catalog {
                schedules: vec![scheduled("missing", 0, false)],
                ..Default::default()
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn command_and_catalog_limits_prevent_unbounded_tick_batches() {
        let mut catalog = macro_catalog();
        catalog.macros[0].commands = vec![message("x"); MAX_MACRO_COMMANDS + 1];
        assert!(catalog.validate().is_err());
        catalog.macros[0].commands = vec![message(&"x".repeat(1024 * 1024))];
        assert!(catalog.validate().is_err());
        let mut entry = timeline(false);
        entry.duration_ms = MAX_TIMELINE_DURATION_MS + 1;
        assert!(
            Catalog {
                timelines: vec![entry],
                ..Default::default()
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn calendar_skips_past_at_startup_unless_explicitly_requested() {
        let mut catalog = macro_catalog();
        catalog.schedules = vec![
            scheduled("skip", 99, false),
            scheduled("catch-up", 90, true),
            scheduled("exact", 100, false),
            scheduled("later", 101, false),
        ];
        let mut engine = Engine::new(catalog).unwrap();
        assert_eq!(engine.tick_with_calendar(at(0), 100).len(), 4);
        assert_eq!(engine.tick_with_calendar(at(1), 101).len(), 2);
        assert!(engine.tick_with_calendar(at(2), 101).is_empty());
    }

    #[test]
    fn calendar_crossings_are_one_shot_even_when_wall_clock_moves_backwards() {
        let mut catalog = macro_catalog();
        catalog.schedules = vec![scheduled("entry", 200, false)];
        let mut engine = Engine::new(catalog).unwrap();
        assert!(engine.tick_with_calendar(at(0), 100).is_empty());
        assert_eq!(engine.tick_with_calendar(at(1), 300).len(), 2);
        assert!(engine.tick_with_calendar(at(2), 50).is_empty());
        assert!(engine.tick_with_calendar(at(3), 300).is_empty());
    }

    #[test]
    fn calendar_catchup_is_bounded_and_remaining_entries_are_not_lost() {
        let mut catalog = macro_catalog();
        catalog.schedules = (0..MAX_CALENDAR_PER_TICK + 5)
            .map(|index| scheduled(&format!("entry-{index}"), 200, false))
            .collect();
        let mut engine = Engine::new(catalog).unwrap();
        engine.tick_with_calendar(at(0), 100);
        assert_eq!(
            engine.tick_with_calendar(at(1), 200).len(),
            MAX_CALENDAR_PER_TICK * 2
        );
        assert_eq!(engine.tick_with_calendar(at(2), 200).len(), 10);
        assert!(engine.tick_with_calendar(at(3), 200).is_empty());
    }

    #[test]
    fn rename_does_not_repeat_calendar_events_but_reschedule_rearms_them() {
        let mut catalog = macro_catalog();
        catalog.schedules.push(scheduled("one-shot", 120, true));
        catalog.timelines.push(timeline(false));
        let mut engine = Engine::new(catalog.clone()).unwrap();
        assert_eq!(engine.tick_with_calendar(at(0), 121).len(), 2);
        catalog.macros[0].name = "Renamed".into();
        engine.edit_catalog(catalog.clone()).unwrap();
        assert!(engine.tick_with_calendar(at(1), 122).is_empty());
        catalog.schedules[0].at_unix_millis = 140;
        engine.edit_catalog(catalog.clone()).unwrap();
        assert!(engine.tick_with_calendar(at(2), 139).is_empty());
        assert_eq!(engine.tick_with_calendar(at(3), 140).len(), 2);
        engine.start_timeline("timeline", at(4)).unwrap();
        assert!(engine.edit_catalog(Catalog::default()).is_err());
        engine.pause(at(5));
        assert!(engine.edit_catalog(Catalog::default()).is_err());
        assert_eq!(engine.catalog().macros[0].name, "Renamed");
        assert!(engine.status().paused);
    }

    #[test]
    fn calendar_reload_reapplies_explicit_startup_policy_and_stops_timeline() {
        let mut catalog = macro_catalog();
        catalog.timelines = vec![timeline(false)];
        catalog.schedules = vec![scheduled("entry", 200, false)];
        let mut engine = Engine::new(catalog.clone()).unwrap();
        engine.start_timeline("timeline", at(0)).unwrap();
        engine.tick_with_calendar(at(0), 100);
        engine.tick_with_calendar(at(1), 200);
        engine.replace_catalog(catalog).unwrap();
        assert_eq!(engine.status(), EngineStatus::default());
        assert!(engine.tick_with_calendar(at(2), 300).is_empty());
    }

    #[test]
    fn timeline_commands_precede_calendar_commands_in_the_same_tick() {
        let mut catalog = macro_catalog();
        catalog.timelines = vec![timeline(false)];
        catalog.schedules = vec![scheduled("entry", 100, false)];
        let mut engine = Engine::new(catalog).unwrap();
        engine.start_timeline("timeline", at(0)).unwrap();
        assert_eq!(
            messages(engine.tick_with_calendar(at(0), 100)),
            ["start", "first", "second"]
        );
    }

    #[test]
    fn serde_defaults_keep_optional_calendar_behavior_safe() {
        let catalog:Catalog=serde_json::from_str(r#"{"macros":[{"id":"macro","name":"Macro","commands":[]}],"schedules":[{"id":"entry","macro_id":"macro","at_unix_millis":1}]}"#).unwrap();
        assert!(catalog.timelines.is_empty());
        assert!(!catalog.schedules[0].fire_if_past);
        catalog.validate().unwrap();
        let mut engine = Engine::new(catalog).unwrap();
        assert!(engine.tick_with_calendar(at(0), 2).is_empty());
        let status = serde_json::to_string(&engine.status()).unwrap();
        let _: EngineStatus = serde_json::from_str(&status).unwrap();
    }
}
