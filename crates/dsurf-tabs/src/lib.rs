//! Tab lifecycle for dsurf: the RAM governor.
//!
//! RAM savings come from fewer live renderers (PLAN.md §3), so the governor
//! moves idle tabs down the lifecycle ladder:
//!
//! ```text
//! Active ──(hidden)──▶ Hidden ──(freeze_after)──▶ Frozen ──(sleep_after)──▶ Discarded
//! ```
//!
//! and escalates under system memory pressure ([`Pressure`]). It never touches
//! a protected tab: visible, playing audio, holding unsaved form input, in
//! use by the agent, in split view, or explicitly kept awake.
//!
//! [`plan`] is a pure function (easy to test); [`Governor`] tracks activity
//! from engine events and applies plans to an [`Engine`].

#![deny(unsafe_code)]

use std::collections::HashMap;
use std::time::{Duration, Instant};

use dsurf_engine::{Engine, EngineEvent, Lifecycle, TabId};

pub mod bookmarks;
pub mod feeds;
pub mod history;
pub mod model;
pub mod omnibox;
pub mod probe;
pub mod session;
pub mod sysmem;
pub use sysmem::Pressure;

/// Timing policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    /// Hidden tabs are frozen after this long without activity.
    pub freeze_after: Duration,
    /// Hidden tabs are put to sleep (renderer destroyed) after this long.
    pub sleep_after: Duration,
    /// Naps: only this many background tabs keep running; older hidden
    /// tabs are frozen after [`NAP_AFTER`]. 0 = off.
    pub keep_running: usize,
    /// The most recently used background tabs stay ready for instant
    /// switching: timers never pause or unload them (critical memory
    /// pressure still may).
    pub warm: usize,
    /// Tab sleep on: idle timers and high memory pressure pause and unload
    /// background tabs. Off (the default, like Firefox and Safari): tabs
    /// keep running; only critical memory pressure unloads any.
    pub timers: bool,
}

/// Under high memory pressure a background tab is frozen (kept loaded, not
/// reloaded) once it has been hidden this long. Moderate pressure does
/// nothing: on small machines it is the normal state.
pub const PRESSURE_GRACE: Duration = Duration::from_secs(5 * 60);

/// A paused tab is unloaded after this many times the pause delay.
pub const SLEEP_FACTOR: u64 = 3;

/// Background tabs kept ready by default (see [`Policy::warm`]).
pub const WARM_TABS: usize = 2;

/// How long a background tab past [`Policy::keep_running`] runs before its nap.
pub const NAP_AFTER: Duration = Duration::from_secs(60);

impl Default for Policy {
    fn default() -> Self {
        Self {
            // No early step: a background tab keeps running for 30 min. Then
            // it is paused (WebView2 suspends it: memory freed, wakes
            // instantly without a reload) and unloaded only much later.
            freeze_after: Duration::from_secs(30 * 60),
            sleep_after: Duration::from_secs(SLEEP_FACTOR * 30 * 60),
            keep_running: 0,
            warm: WARM_TABS,
            timers: false,
        }
    }
}

/// Reasons a tab must not be frozen or slept.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Protection {
    pub playing_audio: bool,
    pub unsaved_form: bool,
    pub agent_active: bool,
    pub in_split_view: bool,
    /// User chose "keep awake" for this tab or its site.
    pub keep_awake: bool,
    /// Picture in picture, or a site allowed to send notifications.
    pub live: bool,
    /// The engine hears sound from the page (calls in frames, Web Audio).
    pub audible: bool,
}

impl Protection {
    pub fn any(&self) -> bool {
        self.playing_audio
            || self.unsaved_form
            || self.agent_active
            || self.in_split_view
            || self.keep_awake
            || self.live
            || self.audible
    }
}

/// What the governor knows about one tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabInfo {
    pub tab: TabId,
    pub lifecycle: Lifecycle,
    /// Last time the tab was active/visible or interacted with.
    pub last_active: Instant,
    pub protection: Protection,
}

/// A lifecycle change to apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Freeze(TabId),
    Sleep(TabId),
}

/// Decide lifecycle changes. Pure: same inputs, same output.
///
/// Order of the result: freezes first, then sleeps; within each, least
/// recently used first.
pub fn plan(now: Instant, tabs: &[TabInfo], pressure: Pressure, policy: &Policy) -> Vec<Action> {
    // Candidates: hidden or frozen tabs without protection, LRU first.
    let mut idle: Vec<&TabInfo> = tabs
        .iter()
        .filter(|t| matches!(t.lifecycle, Lifecycle::Hidden | Lifecycle::Frozen))
        .filter(|t| !t.protection.any())
        .collect();
    idle.sort_by_key(|t| t.last_active);

    let idle_for = |t: &TabInfo| now.saturating_duration_since(t.last_active);
    // The most recent few background tabs stay ready (not under critical
    // pressure, where the alternative is Windows killing renderers).
    let warm: Vec<TabId> = idle
        .iter()
        .rev()
        .filter(|t| t.lifecycle == Lifecycle::Hidden)
        .take(policy.warm)
        .map(|t| t.tab)
        .collect();
    let timers = |t: &TabInfo| policy.timers && !warm.contains(&t.tab);

    let mut sleep: Vec<TabId> = idle
        .iter()
        .filter(|t| timers(t) && idle_for(t) >= policy.sleep_after)
        .map(|t| t.tab)
        .collect();
    // Tab sleep off means off: nothing is unloaded, however full memory is.
    if policy.timers && pressure == Pressure::Critical {
        // Sleep the least recently used half (rounded up).
        let n = idle.len().div_ceil(2);
        for t in &idle[..n] {
            if !sleep.contains(&t.tab) {
                sleep.push(t.tab);
            }
        }
    }

    // Naps: the most recently used background tabs keep running.
    let napping = |t: &TabInfo| {
        policy.keep_running > 0
            && idle_for(t) >= NAP_AFTER
            && idle
                .iter()
                .filter(|o| o.last_active > t.last_active)
                .count()
                >= policy.keep_running
    };
    let freeze: Vec<TabId> = idle
        .iter()
        .filter(|t| t.lifecycle == Lifecycle::Hidden)
        .filter(|t| !sleep.contains(&t.tab))
        .filter(|t| {
            // Naps are their own opt-in, so they work with tab sleep off.
            napping(t)
                || (timers(t)
                    && ((pressure >= Pressure::High && idle_for(t) >= PRESSURE_GRACE)
                        || idle_for(t) >= policy.freeze_after))
        })
        .map(|t| t.tab)
        .collect();

    // Keep LRU order for sleeps.
    sleep.sort_by_key(|id| idle.iter().position(|t| t.tab == *id));
    freeze
        .into_iter()
        .map(Action::Freeze)
        .chain(sleep.into_iter().map(Action::Sleep))
        .collect()
}

/// Stateful governor: tracks activity and protections, applies plans.
#[derive(Debug, Default)]
pub struct Governor {
    pub policy: Policy,
    last_active: HashMap<TabId, Instant>,
    protection: HashMap<TabId, Protection>,
}

impl Governor {
    pub fn new(policy: Policy) -> Self {
        Self {
            policy,
            ..Self::default()
        }
    }

    /// Feed every engine event through here.
    pub fn observe(&mut self, event: &EngineEvent, now: Instant) {
        match event {
            EngineEvent::TabOpened { tab, .. } | EngineEvent::NavigationCommitted { tab, .. } => {
                self.last_active.insert(*tab, now);
            }
            EngineEvent::LifecycleChanged {
                tab,
                lifecycle: Lifecycle::Active,
            } => {
                self.last_active.insert(*tab, now);
            }
            EngineEvent::TabClosed { tab } => {
                self.last_active.remove(tab);
                self.protection.remove(tab);
            }
            _ => {}
        }
    }

    /// Record user interaction (click, keypress, scroll) in a tab.
    pub fn touch(&mut self, tab: TabId, now: Instant) {
        self.last_active.insert(tab, now);
    }

    pub fn set_protection(&mut self, tab: TabId, protection: Protection) {
        self.protection.insert(tab, protection);
    }

    /// Tabs seen via [`Governor::observe`] and not closed since.
    pub fn known_tabs(&self) -> Vec<TabId> {
        let mut tabs: Vec<_> = self.last_active.keys().copied().collect();
        tabs.sort();
        tabs
    }

    pub fn protection(&self, tab: TabId) -> Protection {
        self.protection.get(&tab).copied().unwrap_or_default()
    }

    /// Plan and apply one round. Returns the actions that succeeded.
    pub fn tick(
        &mut self,
        engine: &mut dyn Engine,
        tabs: &[TabId],
        now: Instant,
        pressure: Pressure,
    ) -> Vec<Action> {
        let infos: Vec<TabInfo> = tabs
            .iter()
            .filter_map(|&tab| {
                let state = engine.tab_state(tab).ok()?;
                Some(TabInfo {
                    tab,
                    lifecycle: state.lifecycle,
                    last_active: *self.last_active.entry(tab).or_insert(now),
                    protection: self.protection(tab),
                })
            })
            .collect();
        plan(now, &infos, pressure, &self.policy)
            .into_iter()
            .filter(|action| {
                let (tab, target) = match *action {
                    Action::Freeze(t) => (t, Lifecycle::Frozen),
                    Action::Sleep(t) => (t, Lifecycle::Discarded),
                };
                engine.set_lifecycle(tab, target).is_ok()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsurf_engine::{ProfileSpec, TabOptions};
    use dsurf_engine_mock::MockEngine;

    const MIN: Duration = Duration::from_secs(60);

    fn tab(id: u64, lifecycle: Lifecycle, idle_min: u64, now: Instant) -> TabInfo {
        TabInfo {
            tab: TabId(id),
            lifecycle,
            last_active: now - MIN * idle_min as u32,
            protection: Protection::default(),
        }
    }

    /// A policy with a separate freeze step (the default has none).
    fn ladder() -> Policy {
        Policy {
            freeze_after: Duration::from_secs(2 * 60),
            sleep_after: Duration::from_secs(10 * 60),
            keep_running: 0,
            warm: 0,
            timers: true,
        }
    }

    #[test]
    fn the_most_recent_background_tabs_stay_ready() {
        let now = Instant::now() + MIN * 600;
        let p = Policy {
            timers: true,
            ..Policy::default()
        };
        let tabs = [
            tab(1, Lifecycle::Hidden, 40, now),  // warm (most recent)
            tab(2, Lifecycle::Hidden, 50, now),  // warm
            tab(3, Lifecycle::Hidden, 60, now),  // paused
            tab(4, Lifecycle::Frozen, 80, now),  // stays paused
            tab(5, Lifecycle::Frozen, 200, now), // unloaded
        ];
        assert_eq!(
            plan(now, &tabs, Pressure::None, &p),
            vec![Action::Freeze(TabId(3)), Action::Sleep(TabId(5))]
        );
        // High memory pressure keeps them ready too.
        assert!(
            !plan(now, &tabs, Pressure::High, &p)
                .iter()
                .any(|a| matches!(a, Action::Freeze(TabId(1 | 2))))
        );
    }

    #[test]
    fn naps_freeze_tabs_past_the_most_recent_few() {
        let now = Instant::now() + MIN * 60;
        let p = Policy {
            keep_running: 2,
            ..Policy::default()
        };
        let tabs = [
            tab(1, Lifecycle::Hidden, 2, now), // 1st most recent: runs
            tab(2, Lifecycle::Hidden, 3, now), // 2nd: runs
            tab(3, Lifecycle::Hidden, 4, now), // 3rd: naps
            tab(4, Lifecycle::Hidden, 5, now), // 4th: naps
            tab(5, Lifecycle::Frozen, 6, now), // already frozen
        ];
        assert_eq!(
            plan(now, &tabs, Pressure::None, &p),
            vec![Action::Freeze(TabId(4)), Action::Freeze(TabId(3))]
        );
        // Off: nothing before freeze_after.
        assert!(plan(now, &tabs, Pressure::None, &Policy::default()).is_empty());
    }

    #[test]
    fn default_pauses_at_30_min_and_unloads_later() {
        let p = Policy::default();
        assert_eq!(p.freeze_after, Duration::from_secs(30 * 60));
        assert_eq!(p.sleep_after, p.freeze_after * SLEEP_FACTOR as u32);
        assert!(!p.timers, "tab sleep is off unless the user turns it on");
    }

    #[test]
    fn sleep_off_never_unloads() {
        let now = Instant::now() + MIN * 6000;
        let p = Policy::default();
        let tabs: Vec<_> = (1..=4)
            .map(|i| tab(i, Lifecycle::Hidden, 500 * i, now))
            .collect();
        assert!(plan(now, &tabs, Pressure::None, &p).is_empty());
        assert!(plan(now, &tabs, Pressure::High, &p).is_empty());
        assert!(plan(now, &tabs, Pressure::Critical, &p).is_empty());
    }

    #[test]
    fn idle_ladder_freeze_then_sleep() {
        let now = Instant::now() + MIN * 60;
        let p = ladder();
        let tabs = [
            tab(1, Lifecycle::Active, 30, now), // visible: untouched
            tab(2, Lifecycle::Hidden, 1, now),  // too fresh
            tab(3, Lifecycle::Hidden, 3, now),  // freeze
            tab(4, Lifecycle::Frozen, 11, now), // sleep
            tab(5, Lifecycle::Hidden, 20, now), // sleep directly
            tab(6, Lifecycle::Discarded, 50, now),
        ];
        assert_eq!(
            plan(now, &tabs, Pressure::None, &p),
            vec![
                Action::Freeze(TabId(3)),
                Action::Sleep(TabId(5)),
                Action::Sleep(TabId(4))
            ]
        );
    }

    #[test]
    fn protected_tabs_are_never_touched() {
        let now = Instant::now() + MIN * 60;
        let mut t = tab(1, Lifecycle::Hidden, 50, now);
        for p in [
            Protection {
                playing_audio: true,
                ..Default::default()
            },
            Protection {
                unsaved_form: true,
                ..Default::default()
            },
            Protection {
                agent_active: true,
                ..Default::default()
            },
            Protection {
                in_split_view: true,
                ..Default::default()
            },
            Protection {
                keep_awake: true,
                ..Default::default()
            },
            Protection {
                live: true,
                ..Default::default()
            },
        ] {
            t.protection = p;
            assert!(
                plan(now, &[t], Pressure::Critical, &Policy::default()).is_empty(),
                "{p:?}"
            );
        }
    }

    #[test]
    fn pressure_escalates() {
        let now = Instant::now() + MIN * 60;
        let p = Policy {
            timers: true,
            ..Policy::default()
        };
        let tabs: Vec<_> = (1..=4)
            .map(|i| tab(i, Lifecycle::Hidden, 2 * i, now))
            .collect();
        // Moderate: nothing (normal on small machines).
        assert!(plan(now, &tabs, Pressure::Moderate, &p).is_empty());
        // High: freeze tabs hidden for 5+ minutes (tabs 4, 3); none sleep.
        assert_eq!(
            plan(now, &tabs, Pressure::High, &p),
            vec![Action::Freeze(TabId(4)), Action::Freeze(TabId(3))]
        );
        // Critical: sleep the LRU half.
        assert_eq!(
            plan(now, &tabs, Pressure::Critical, &p),
            vec![Action::Sleep(TabId(4)), Action::Sleep(TabId(3))]
        );
    }

    #[test]
    fn governor_drives_engine() {
        let mut engine = MockEngine::new();
        let p = engine.load_profile(&ProfileSpec::user_default()).unwrap();
        let w = engine.open_window(p).unwrap();
        let start = Instant::now();
        let mut gov = Governor::new(ladder());
        let visible = engine
            .open_tab(w, "https://a.test/", TabOptions::default())
            .unwrap();
        let bg = engine
            .open_tab(
                w,
                "https://b.test/",
                TabOptions {
                    background: true,
                    lite_mode: false,
                    overlay: false,
                    profile: None,
                    ui: false,
                    popup: None,
                },
            )
            .unwrap();
        let music = engine
            .open_tab(
                w,
                "https://c.test/",
                TabOptions {
                    background: true,
                    lite_mode: false,
                    overlay: false,
                    profile: None,
                    ui: false,
                    popup: None,
                },
            )
            .unwrap();
        for t in [visible, bg, music] {
            gov.observe(&EngineEvent::TabOpened { tab: t, window: w }, start);
        }
        gov.set_protection(
            music,
            Protection {
                playing_audio: true,
                ..Default::default()
            },
        );
        let tabs = [visible, bg, music];

        assert!(
            gov.tick(&mut engine, &tabs, start + MIN, Pressure::None)
                .is_empty()
        );
        assert_eq!(
            gov.tick(&mut engine, &tabs, start + MIN * 3, Pressure::None),
            vec![Action::Freeze(bg)]
        );
        assert_eq!(engine.tab_state(bg).unwrap().lifecycle, Lifecycle::Frozen);
        assert_eq!(
            gov.tick(&mut engine, &tabs, start + MIN * 11, Pressure::None),
            vec![Action::Sleep(bg)]
        );
        assert_eq!(
            engine.tab_state(bg).unwrap().lifecycle,
            Lifecycle::Discarded
        );
        assert_eq!(
            engine.tab_state(music).unwrap().lifecycle,
            Lifecycle::Hidden
        );
        assert_eq!(
            engine.tab_state(visible).unwrap().lifecycle,
            Lifecycle::Active
        );

        // Activity resets the clock.
        engine.set_lifecycle(bg, Lifecycle::Active).unwrap();
        gov.observe(
            &EngineEvent::LifecycleChanged {
                tab: bg,
                lifecycle: Lifecycle::Active,
            },
            start + MIN * 12,
        );
        engine.set_lifecycle(bg, Lifecycle::Hidden).unwrap();
        assert!(
            gov.tick(&mut engine, &tabs, start + MIN * 13, Pressure::None)
                .is_empty()
        );
    }
}
