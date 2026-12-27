//! Timer configuration is distinct from the live value. Editing a preset while
//! it is running, paused or complete only affects the next reset.
use super::{Command, ShowTimer};
use chrono::{DateTime, Local, TimeZone};
use serde::{Deserialize, Serialize};

pub const MAX_TIMER_SECONDS: f64 = 315_576_000.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerPhase {
    #[default]
    Ready,
    Active,
    Finished,
}

impl TimerPhase {
    fn ready(&self) -> bool {
        *self == Self::Ready
    }
}

/// Backward compatible with saved countdowns, including older minute-only deadlines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimerTiming {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub elapsed: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub allow_overrun: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_seconds: Option<f64>,
    #[serde(skip_serializing_if = "zero")]
    pub local_second: u8,
    #[serde(skip_serializing_if = "TimerPhase::ready")]
    pub phase: TimerPhase,
}

impl TimerTiming {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

fn zero(value: &u8) -> bool {
    *value == 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerKind {
    Countdown,
    Clock,
    Elapsed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerAction {
    Start,
    Pause,
    Reset,
    Configure,
    Restart,
    StartConfigured,
    // Stop with configuration installs a preset and goes to the ready
    // value. Preserve the command separately from a configured reset so the
    // editor can reopen the correct choice even though the result is equal.
    PauseConfigured,
    ResetConfigured,
}

/// Use the next actual occurrence, including a repeated local time or a skipped
/// wall-clock hour. The target is resolved again on resume, never during a tick.
pub fn seconds_to_target<T: TimeZone>(minute: u16, second: u8, now: DateTime<T>) -> Option<f64> {
    if minute >= 1440 || second >= 60 {
        return None;
    }
    let mut date = now.date_naive();
    for _ in 0..3 {
        let t = date.and_hms_opt(
            u32::from(minute) / 60,
            u32::from(minute) % 60,
            u32::from(second),
        )?;
        let time = now.timezone().from_local_datetime(&t);
        for candidate in [time.clone().earliest(), time.latest()]
            .into_iter()
            .flatten()
        {
            if candidate > now {
                return Some(
                    candidate.signed_duration_since(now).num_microseconds()? as f64 / 1_000_000.,
                );
            }
        }
        date = date.succ_opt()?;
    }
    None
}

impl ShowTimer {
    pub fn countdown(name: impl Into<String>, duration_seconds: f64) -> Self {
        Self {
            id: super::new_id(),
            name: name.into(),
            duration_seconds,
            remaining_seconds: duration_seconds,
            local_minute: None,
            running: false,
            timing: Default::default(),
        }
    }
    pub fn kind(&self) -> TimerKind {
        if self.timing.elapsed {
            TimerKind::Elapsed
        } else if self.local_minute.is_some() {
            TimerKind::Clock
        } else {
            TimerKind::Countdown
        }
    }
    pub fn select_kind(&mut self, kind: TimerKind) {
        if self.kind() == kind {
            return;
        }
        self.local_minute = (kind == TimerKind::Clock).then_some(0);
        self.timing = TimerTiming {
            elapsed: kind == TimerKind::Elapsed,
            allow_overrun: self.timing.allow_overrun,
            ..Default::default()
        };
        self.duration_seconds = 0.;
        self.reset();
    }
    pub fn validate_timer(&self) -> Result<(), String> {
        if !self.duration_seconds.is_finite()
            || !self.remaining_seconds.is_finite()
            || self.duration_seconds < 0.
            || self.local_minute.is_some_and(|v| v >= 1440)
            || self.timing.local_second >= 60
            || self.local_minute.is_none() && self.timing.local_second != 0
            || self.timing.elapsed && self.local_minute.is_some()
            || self
                .timing
                .end_seconds
                .is_some_and(|t| !t.is_finite() || t < 0. || !self.timing.elapsed)
            || self.timing.elapsed && self.remaining_seconds < 0.
            || self.name.len() > 1024
            || self.id.is_empty()
            || self.id.len() > 256
        {
            return Err("Invalid timer".into());
        }
        Ok(())
    }
    pub fn ready(&self) -> bool {
        !self.running && self.timing.phase == TimerPhase::Ready
    }
    pub fn finished(&self) -> bool {
        self.timing.phase == TimerPhase::Finished
    }
    pub fn overrun(&self) -> bool {
        if self.timing.elapsed {
            self.timing
                .end_seconds
                .is_some_and(|end| self.remaining_seconds > end)
        } else {
            self.remaining_seconds < 0.
        }
    }
    pub fn reset(&mut self) {
        self.running = false;
        self.remaining_seconds = self.duration_seconds;
        self.timing.phase = TimerPhase::Ready;
    }
    pub fn normalize(&mut self) {
        if self.running {
            self.timing.phase = TimerPhase::Active;
            self.advance(0.);
        } else if self.remaining_seconds < 0. && !self.timing.allow_overrun {
            self.remaining_seconds = 0.;
        }
    }
    /// Returns true for a boundary crossing that needs an immediate repaint,
    /// including the last tick when the timer is no longer running.
    pub fn advance(&mut self, elapsed: f64) -> bool {
        if !self.running || !elapsed.is_finite() || elapsed < 0. {
            return false;
        }
        let previous_overrun = self.overrun();
        let stop = if self.timing.elapsed {
            self.remaining_seconds = (self.remaining_seconds + elapsed).min(f64::MAX);
            self.timing
                .end_seconds
                .filter(|&end| self.remaining_seconds >= end)
        } else {
            self.remaining_seconds = (self.remaining_seconds - elapsed).max(f64::MIN);
            (self.remaining_seconds <= 0.).then_some(0.)
        };
        if let Some(limit) = stop
            && !self.timing.allow_overrun
        {
            self.remaining_seconds = limit;
            self.running = false;
            self.timing.phase = TimerPhase::Finished;
            return true;
        }
        self.timing.phase = TimerPhase::Active;
        previous_overrun != self.overrun()
    }
    fn start(&mut self, now: DateTime<Local>) -> Result<(), String> {
        if self.running || self.finished() {
            return Ok(());
        }
        if let Some(minute) = self.local_minute {
            self.remaining_seconds = seconds_to_target(minute, self.timing.local_second, now)
                .ok_or_else(|| "Invalid local timer target".to_owned())?;
        }
        self.running = true;
        self.normalize();
        Ok(())
    }
    pub fn control(
        &mut self,
        action: TimerAction,
        preset: &ShowTimer,
        now: DateTime<Local>,
    ) -> Result<(), String> {
        preset.validate_timer()?;
        match action {
            TimerAction::Configure => {
                let mut edited = preset.clone();
                if self.kind() != edited.kind() || self.ready() {
                    edited.reset();
                } else {
                    edited.running = self.running;
                    edited.timing.phase = self.timing.phase;
                    edited.remaining_seconds = self.remaining_seconds;
                }
                *self = edited;
            }
            TimerAction::Start => self.start(now)?,
            TimerAction::Pause => self.running = false,
            TimerAction::Reset => self.reset(),
            TimerAction::Restart => {
                self.reset();
                self.start(now)?;
            }
            TimerAction::StartConfigured
            | TimerAction::PauseConfigured
            | TimerAction::ResetConfigured => {
                // The timer binding follows its stable id. A previously saved
                // action may contain the name it had before a rename.
                let name = self.name.clone();
                self.clone_from(preset);
                self.name = name;
                self.reset();
                if action == TimerAction::StartConfigured {
                    self.start(now)?;
                }
            }
        }
        Ok(())
    }
    pub fn command(&self, action: TimerAction) -> Command {
        Command::ControlTimer {
            timer: self.clone(),
            action,
        }
    }

    /// Minutes are the unit when no separator is supplied. Overflowing minutes
    /// or seconds carry naturally (e.g. "1:75" becomes two minutes, 15 seconds).
    pub fn parse_duration(text: &str) -> Option<f64> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let mut parts = text.split(':');
        let mut total: u64 = 0;
        let mut fields = 0;
        for part in &mut parts {
            if fields >= 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let v = if part.is_empty() {
                0
            } else {
                part.parse::<u64>().ok()?
            };
            total = total.checked_mul(60)?.checked_add(v)?;
            fields += 1;
        }
        if fields == 1 {
            total = total.checked_mul(60)?;
        }
        (text.bytes().any(|b| b.is_ascii_digit()) && total <= MAX_TIMER_SECONDS as u64)
            .then_some(total as f64)
    }
    pub fn parse_clock(text: &str, pm: bool) -> Option<(u16, u8)> {
        let raw = text.trim();
        let mut fields = raw.split(':');
        let h = fields.next()?.parse::<u16>().ok()?;
        let m = fields.next().unwrap_or("0").parse::<u16>().ok()?;
        let s = fields.next().unwrap_or("0").parse::<u8>().ok()?;
        if fields.next().is_some() || h > 23 || m > 59 || s > 59 {
            return None;
        }
        let hour = if (1..=12).contains(&h) {
            h % 12 + if pm { 12 } else { 0 }
        } else {
            h
        };
        Some((hour * 60 + m, s))
    }
    pub fn display_seconds(&self) -> u64 {
        let t = self.remaining_seconds.abs();
        (if self.timing.elapsed {
            t.floor()
        } else {
            t.ceil()
        })
        .min(MAX_TIMER_SECONDS) as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    #[test]
    fn configured_stop_installs_the_macro_duration_and_plain_stop_keeps_the_remainder() {
        let mut timer = ShowTimer::countdown("Original", 60.);
        let mut action = timer.clone();
        action.duration_seconds = 120.;
        timer.name = "Renamed".into();
        let now = Local::now();
        timer.control(TimerAction::Start, &action, now).unwrap();
        timer.advance(8.);
        timer.control(TimerAction::Pause, &action, now).unwrap();
        assert_eq!(timer.remaining_seconds, 52.);
        assert_eq!(timer.duration_seconds, 60.);
        timer.control(TimerAction::Start, &action, now).unwrap();
        timer
            .control(TimerAction::PauseConfigured, &action, now)
            .unwrap();
        assert!(timer.ready());
        assert_eq!(timer.remaining_seconds, 120.);
        assert_eq!(timer.duration_seconds, 120.);
        assert_eq!(timer.name, "Renamed");
        let json = serde_json::to_string(&timer.command(TimerAction::PauseConfigured)).unwrap();
        assert!(matches!(
            serde_json::from_str::<Command>(&json).unwrap(),
            Command::ControlTimer {
                action: TimerAction::PauseConfigured,
                ..
            }
        ));
    }

    #[test]
    fn timer_input_matches_short_forms_and_rejects_garbage() {
        for (s, n) in [
            ("5", 300.),
            ("003", 180.),
            ("135", 8100.),
            ("1:25", 85.),
            ("1:75", 135.),
            ("0:05", 5.),
            ("1:02:03", 3723.),
        ] {
            assert_eq!(ShowTimer::parse_duration(s), Some(n), "{s}");
        }
        for s in [
            "",
            "::",
            "-1",
            "1:2:3:4",
            "not time",
            "99999999999999999",
            "1:x",
        ] {
            assert_eq!(ShowTimer::parse_duration(s), None);
        }
        assert_eq!(ShowTimer::parse_clock("12:01:05", false), Some((1, 5)));
        assert_eq!(ShowTimer::parse_clock("12:01:05", true), Some((721, 5)));
        assert_eq!(ShowTimer::parse_clock("5:21:09", true), Some((1041, 9)));
        assert_eq!(ShowTimer::parse_clock("24:00", false), None);
    }
    #[test]
    fn deadline_honours_seconds_and_rollover() {
        let now = Utc.with_ymd_and_hms(2026, 12, 21, 23, 59, 58).unwrap();
        assert_eq!(seconds_to_target(0, 2, now), Some(4.));
        assert_eq!(seconds_to_target(1439, 56, now), Some(86398.));
        assert_eq!(seconds_to_target(1440, 0, now), None);
    }
    #[test]
    fn pause_edit_reset_complete_and_overrun_are_independent() {
        let mut timer = ShowTimer::countdown("Speech", 4.);
        let start = Local::now();
        timer
            .control(TimerAction::Start, &timer.clone(), start)
            .unwrap();
        timer.advance(2.);
        let mut preset = timer.clone();
        preset.duration_seconds = 8.;
        timer
            .control(TimerAction::Configure, &preset, start)
            .unwrap();
        assert_eq!(timer.remaining_seconds, 2.);
        timer.control(TimerAction::Pause, &preset, start).unwrap();
        timer.advance(3.);
        assert_eq!(timer.remaining_seconds, 2.);
        preset.duration_seconds = 9.;
        timer
            .control(TimerAction::Configure, &preset, start)
            .unwrap();
        assert_eq!(timer.remaining_seconds, 2.);
        timer.control(TimerAction::Start, &preset, start).unwrap();
        assert!(timer.advance(2.2));
        assert_eq!(timer.remaining_seconds, 0.);
        assert!(timer.finished());
        timer.control(TimerAction::Start, &preset, start).unwrap();
        assert!(!timer.running);
        timer.reset();
        assert_eq!(timer.remaining_seconds, 9.);
        timer.timing.allow_overrun = true;
        timer.control(TimerAction::Start, &preset, start).unwrap();
        assert!(timer.advance(12.5));
        assert_eq!(timer.remaining_seconds, -3.5);
        timer.control(TimerAction::Pause, &preset, start).unwrap();
        assert!(timer.overrun());
        timer.control(TimerAction::Start, &preset, start).unwrap();
        timer.advance(1.);
        assert_eq!(timer.remaining_seconds, -4.5);
    }
    #[test]
    fn elapsed_counts_up_to_end_and_beyond_or_runs_without_limit() {
        let mut timer = ShowTimer::countdown("Timer", 15.);
        timer.select_kind(TimerKind::Elapsed);
        timer.start(Local::now()).unwrap();
        timer.advance(3601.2);
        assert_eq!(timer.display_seconds(), 3601);
        timer.duration_seconds = 2.;
        timer.timing.end_seconds = Some(6.);
        timer.reset();
        timer.start(Local::now()).unwrap();
        timer.advance(4.2);
        assert_eq!(timer.remaining_seconds, 6.);
        assert!(timer.finished());
        timer.timing.allow_overrun = true;
        timer.reset();
        timer.start(Local::now()).unwrap();
        timer.advance(6.);
        assert_eq!(timer.remaining_seconds, 8.);
        assert!(timer.overrun() && timer.running);
    }
    #[test]
    fn pause_clock_restarts_from_next_wall_clock_occurrence() {
        let now = Local.with_ymd_and_hms(2026, 12, 22, 5, 20, 24).unwrap();
        let mut timer = ShowTimer::countdown("Event", 0.);
        timer.local_minute = Some(5 * 60 + 21);
        timer.start(now).unwrap();
        assert_eq!(timer.remaining_seconds, 36.);
        timer.advance(1.);
        timer
            .control(TimerAction::Pause, &timer.clone(), now)
            .unwrap();
        assert_eq!(timer.remaining_seconds, 35.);
        timer.start(now + chrono::Duration::seconds(8)).unwrap();
        assert_eq!(timer.remaining_seconds, 28.);
        timer.advance(28.);
        assert!(timer.finished());
        timer.reset();
        timer.start(now + chrono::Duration::seconds(47)).unwrap();
        assert_eq!(timer.remaining_seconds, 86389.);
    }
}
