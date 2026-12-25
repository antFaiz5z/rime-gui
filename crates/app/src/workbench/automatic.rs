use std::time::{Duration, Instant};

const MERGE_WINDOW: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(super) struct Automatic {
    pub enabled: bool,
    pub paused: Option<&'static str>,
    pub deadline: Option<Instant>,
    pub wake_pending: bool,
}

impl Automatic {
    pub fn set_enabled(&mut self, enabled: bool, has_drafts: bool) {
        if self.enabled == enabled {
            return;
        }
        self.enabled = enabled;
        self.deadline = None;
        self.paused = (enabled && has_drafts).then_some("请先处理开启前已有的草稿");
    }

    pub fn edited(&mut self, now: Instant, has_drafts: bool) {
        if !has_drafts && self.paused == Some("请先处理开启前已有的草稿") {
            self.paused = None;
        }
        self.deadline =
            (self.enabled && self.paused.is_none() && has_drafts).then_some(now + MERGE_WINDOW);
    }

    pub fn pause(&mut self, reason: &'static str) {
        self.deadline = None;
        if self.enabled {
            self.paused = Some(reason);
        }
    }

    pub fn status(&self, busy: bool) -> &str {
        if !self.enabled {
            ""
        } else if let Some(reason) = self.paused {
            reason
        } else if busy {
            "自动部署已开启 · 正在处理"
        } else if self.deadline.is_some() {
            "自动部署 · 等待合并"
        } else {
            "自动部署已开启"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_disabled_and_existing_drafts_require_an_explicit_resolution() {
        let mut auto = Automatic::default();
        let now = Instant::now();
        auto.edited(now, true);
        assert!(auto.deadline.is_none());
        auto.set_enabled(true, true);
        auto.edited(now, true);
        assert!(auto.paused.is_some() && auto.deadline.is_none());
        auto.edited(now, false);
        auto.edited(now, true);
        assert_eq!(auto.deadline, Some(now + MERGE_WINDOW));
    }

    #[test]
    fn continuous_changes_coalesce_and_pause_cancels_pending_work() {
        let mut auto = Automatic::default();
        let now = Instant::now();
        auto.set_enabled(true, false);
        auto.edited(now, true);
        let latest = now + Duration::from_millis(500);
        auto.edited(latest, true);
        assert_eq!(auto.deadline, Some(latest + MERGE_WINDOW));
        auto.pause("部署结果待确认");
        auto.edited(latest, true);
        assert!(auto.deadline.is_none());
        auto.set_enabled(false, true);
        assert_eq!(auto.status(false), "");
    }
}
