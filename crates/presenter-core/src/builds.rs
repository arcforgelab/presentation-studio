//! Per-object builds. Output clocks advance in the show process. The operator
//! edits original artwork and sends only a serializable cue or step command.
use super::*;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartBuild {
    #[default]
    OnClick,
    WithPrevious,
    AfterPrevious,
    WithSlide,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectBuild {
    pub id: String,
    pub order: u32,
    pub start: StartBuild,
    pub duration_ms: u32,
    pub delay_ms: u32,
}
impl ObjectBuild {
    pub fn new(order: u32) -> Self {
        Self {
            id: new_id(),
            order,
            start: StartBuild::OnClick,
            duration_ms: 600,
            delay_ms: 0,
        }
    }
}
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectBuilds {
    pub entrance: Option<ObjectBuild>,
    pub exit: Option<ObjectBuild>,
}
impl ObjectBuilds {
    pub fn empty(&self) -> bool {
        self.entrance.is_none() && self.exit.is_none()
    }
    pub fn iter(&self) -> impl Iterator<Item = &ObjectBuild> {
        self.entrance.iter().chain(&self.exit)
    }
    pub fn renew(&mut self) {
        for build in self.entrance.iter_mut().chain(&mut self.exit) {
            build.id = new_id();
        }
    }
}
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BuildPlayback {
    pub step: usize,
    pub time_ms: u64,
    pub starts: Vec<u64>,
}
impl BuildPlayback {
    pub fn advance(&mut self, by_ms: u64) {
        self.time_ms = self.time_ms.saturating_add(by_ms);
    }
    fn move_to(&mut self, idx: usize) {
        if idx > self.step {
            self.starts.push(self.time_ms);
        } else {
            self.starts.truncate(idx);
        }
        self.step = idx;
    }
}

impl SlideObject {
    pub fn renew_id(&mut self) {
        self.id = new_id();
        self.builds.renew();
    }
}
impl Slide {
    pub fn ordered_builds(&self) -> Vec<(usize, bool, &ObjectBuild)> {
        let mut builds = Vec::new();
        for (idx, o) in self.objects.iter().enumerate() {
            if let Some(b) = &o.builds.entrance {
                builds.push((idx, true, b));
            }
            if let Some(b) = &o.builds.exit {
                builds.push((idx, false, b));
            }
        }
        builds.sort_by_key(|(_, _, b)| b.order);
        builds
    }
    pub fn has_builds(&self) -> bool {
        self.objects.iter().any(|o| !o.builds.empty())
    }
    pub fn step_count(&self) -> usize {
        self.objects
            .iter()
            .flat_map(|o| o.builds.iter())
            .filter(|b| b.start == StartBuild::OnClick)
            .count()
    }
    /// Compute only the per-object alpha. This keeps identity, bitmap caching,
    /// slide transitions and the independent Stage text immutable during playback.
    pub fn build_factors(&self, play: &BuildPlayback) -> (Vec<f32>, bool) {
        if !self.has_builds() {
            return (vec![], false);
        }
        let mut opacity = vec![1.; self.objects.len()];
        let mut running = false;
        let mut click = 0;
        let mut previous_begin = Some(0_u64);
        let mut previous_end = Some(0_u64);
        for (idx, entrance, b) in self.ordered_builds() {
            let anchor = match b.start {
                StartBuild::OnClick => {
                    click += 1;
                    play.starts.get(click - 1).copied()
                }
                StartBuild::WithSlide => Some(0),
                StartBuild::AfterPrevious => previous_end,
                StartBuild::WithPrevious => previous_begin,
            };
            previous_begin = anchor.map(|t| t.saturating_add(u64::from(b.delay_ms)));
            previous_end = previous_begin.map(|t| t.saturating_add(u64::from(b.duration_ms)));
            let fraction = if let Some(begin) = previous_begin {
                running |= previous_end.is_some_and(|end| end > play.time_ms);
                if play.time_ms < begin {
                    0.
                } else if b.duration_ms == 0 {
                    1.
                } else {
                    ((play.time_ms - begin) as f32 / b.duration_ms as f32).min(1.)
                }
            } else {
                0.
            };
            opacity[idx] *= if entrance { fraction } else { 1. - fraction };
        }
        (opacity, running)
    }
}
impl LiveState {
    pub fn step_build(&mut self, backwards: bool) -> Result<(), String> {
        let Some(slide) = &self.current else {
            return Err("No slide on air".into());
        };
        let n = slide.step_count();
        let mut target = self.builds.step.min(n);
        if backwards && target > 0 {
            target -= 1;
        } else if !backwards && target < n {
            target += 1;
        } else {
            return Err("No further build on this slide".into());
        }
        self.builds.move_to(target);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timed_builds_share_clock_and_follow_clicks_without_mutating_source() {
        let mut s = Slide::text("One", "A", "");
        let mut o = s.objects[0].clone();
        o.renew_id();
        s.objects.push(o);
        s.objects[0].builds.entrance = Some(ObjectBuild::new(0));
        s.objects[1].builds.entrance = Some(ObjectBuild {
            start: StartBuild::AfterPrevious,
            delay_ms: 100,
            ..ObjectBuild::new(1)
        });
        s.objects[0].builds.exit = Some(ObjectBuild::new(2));
        let mut state = LiveState {
            current: Some(s.clone()),
            ..Default::default()
        };
        assert_eq!(s.build_factors(&state.builds), (vec![0., 0.], false));
        state.builds.advance(9000);
        state.step_build(false).unwrap();
        state.builds.advance(300);
        assert_eq!(s.build_factors(&state.builds), (vec![0.5, 0.], true));
        state.builds.advance(1000);
        assert_eq!(s.build_factors(&state.builds), (vec![1., 1.], false));
        state.step_build(false).unwrap();
        state.builds.advance(600);
        assert_eq!(s.build_factors(&state.builds), (vec![0., 1.], false));
        assert!(state.step_build(false).is_err());
        state.step_build(true).unwrap();
        assert_eq!(s.build_factors(&state.builds), (vec![1., 1.], false));
        assert_eq!(state.current.as_ref(), Some(&s));
    }
}
