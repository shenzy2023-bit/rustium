//! Sekme modeli ve askıya alma politikası.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TabId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TabState {
    /// Yükleniyor.
    Loading,
    /// Motor kaynağı ayrılmış, canlı.
    Live,
    /// Motor kaynağı serbest bırakılmış; adres duruyor, RAM yok.
    Suspended,
}

#[derive(Clone, Debug)]
pub struct Tab {
    pub id: TabId,
    pub url: String,
    pub title: String,
    pub state: TabState,
    pub pinned: bool,
    /// Kullanıcı bu sekmeyi askıya alınmaktan korudu (ör. müzik çalan sekme).
    pub protected: bool,
    pub created: Instant,
    pub last_active: Instant,
}

impl Tab {
    fn new(id: TabId, url: String, now: Instant) -> Self {
        Self {
            id,
            url,
            title: String::new(),
            state: TabState::Loading,
            pinned: false,
            protected: false,
            created: now,
            last_active: now,
        }
    }
}

/// Ne zaman askıya alınacağını belirleyen eşikler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SuspendPolicy {
    /// Bu süre dokunulmayan arka plan sekmesi askıya alınır.
    pub idle: Duration,
    /// Aynı anda canlı tutulacak en fazla sekme (aktif dahil).
    pub max_live: usize,
    /// Toplam PSS bu sınırı aşarsa en eski sekmeler askıya alınır.
    pub memory_budget: Option<u64>,
}

impl Default for SuspendPolicy {
    fn default() -> Self {
        Self {
            idle: Duration::from_secs(10 * 60),
            max_live: 6,
            memory_budget: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuspendReason {
    /// `idle` süresini aştı.
    Idle,
    /// `max_live` sınırı aşıldı.
    Capacity,
    /// Bellek bütçesi aşıldı.
    Budget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Suspension {
    pub id: TabId,
    pub reason: SuspendReason,
}

pub struct TabManager {
    tabs: Vec<Tab>,
    active: Option<TabId>,
    next_id: u64,
    policy: SuspendPolicy,
}

impl TabManager {
    pub fn new(policy: SuspendPolicy) -> Self {
        Self {
            tabs: Vec::new(),
            active: None,
            next_id: 1,
            policy,
        }
    }

    pub fn policy(&self) -> SuspendPolicy {
        self.policy
    }

    pub fn set_policy(&mut self, policy: SuspendPolicy) {
        self.policy = policy;
    }

    pub fn open(&mut self, url: impl Into<String>, now: Instant) -> TabId {
        let id = TabId(self.next_id);
        self.next_id += 1;
        self.tabs.push(Tab::new(id, url.into(), now));
        self.active = Some(id);
        id
    }

    pub fn close(&mut self, id: TabId) -> bool {
        let len = self.tabs.len();
        self.tabs.retain(|t| t.id != id);
        let removed = self.tabs.len() != len;
        if removed && self.active == Some(id) {
            self.active = self.tabs.last().map(|t| t.id);
        }
        removed
    }

    pub fn activate(&mut self, id: TabId, now: Instant) -> bool {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
            return false;
        };
        tab.last_active = now;
        if tab.state == TabState::Suspended {
            tab.state = TabState::Live;
        }
        self.active = Some(id);
        true
    }

    pub fn active(&self) -> Option<TabId> {
        self.active
    }

    pub fn get(&self, id: TabId) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn get_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    pub fn live_count(&self) -> usize {
        self.tabs
            .iter()
            .filter(|t| t.state != TabState::Suspended)
            .count()
    }

    /// Aktif olmayan, sabitlenmemiş ve korunmayan canlı sekmeler; en eski önce.
    fn candidates(&self) -> Vec<TabId> {
        let mut v: Vec<&Tab> = self
            .tabs
            .iter()
            .filter(|t| {
                t.state != TabState::Suspended
                    && Some(t.id) != self.active
                    && !t.pinned
                    && !t.protected
            })
            .collect();
        v.sort_by_key(|t| (t.last_active, t.id));
        v.into_iter().map(|t| t.id).collect()
    }

    /// Politika gereği askıya alınması gerekenleri askıya alır ve döndürür.
    ///
    /// `total_pss`: ölçülen toplam fiziksel bellek; `None` ise bütçe kuralı atlanır.
    pub fn tick(&mut self, now: Instant, total_pss: Option<u64>) -> Vec<Suspension> {
        let mut suspended: Vec<Suspension> = Vec::new();
        let idle = self.policy.idle;

        // 1) Boşta kalanlar.
        let mut candidates = Vec::new();
        for id in self.candidates() {
            let is_idle = self
                .get(id)
                .is_some_and(|t| now.saturating_duration_since(t.last_active) >= idle);
            if is_idle {
                self.suspend_tab(id, SuspendReason::Idle, &mut suspended);
            } else {
                candidates.push(id);
            }
        }

        // 2) Bellek bütçesi. Askıya alınan sekmenin payı, canlı sekme sayısına
        //    bölünerek kaba biçimde düşülür; kesin ölçüm motor tarafından gelir.
        if let (Some(budget), Some(pss)) = (self.policy.memory_budget, total_pss) {
            let per_tab = (pss / self.live_count().max(1) as u64).max(1);
            let mut estimate = pss;
            while estimate > budget && !candidates.is_empty() {
                let id = candidates.remove(0);
                self.suspend_tab(id, SuspendReason::Budget, &mut suspended);
                estimate = estimate.saturating_sub(per_tab);
            }
        }

        // 3) Eşzamanlı canlı sekme sınırı.
        while self.live_count() > self.policy.max_live && !candidates.is_empty() {
            let id = candidates.remove(0);
            self.suspend_tab(id, SuspendReason::Capacity, &mut suspended);
        }

        suspended
    }

    fn suspend_tab(&mut self, id: TabId, reason: SuspendReason, out: &mut Vec<Suspension>) {
        let Some(tab) = self.get_mut(id) else { return };
        if tab.state == TabState::Suspended {
            return;
        }
        tab.state = TabState::Suspended;
        out.push(Suspension { id, reason });
    }

    pub fn resume(&mut self, id: TabId, now: Instant) -> bool {
        let Some(tab) = self.get_mut(id) else {
            return false;
        };
        if tab.state != TabState::Suspended {
            return false;
        }
        tab.state = TabState::Live;
        tab.last_active = now;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Instant {
        Instant::now()
    }

    fn mgr() -> TabManager {
        TabManager::new(SuspendPolicy {
            idle: Duration::from_secs(60),
            max_live: 10,
            memory_budget: None,
        })
    }

    #[test]
    fn open_activates_and_close_falls_back() {
        let t0 = base();
        let mut m = mgr();
        let a = m.open("https://a.example", t0);
        let b = m.open("https://b.example", t0);
        assert_eq!(m.active(), Some(b));
        assert!(m.close(b));
        assert_eq!(m.active(), Some(a));
        assert!(!m.close(b));
    }

    #[test]
    fn idle_background_tab_is_suspended_not_active() {
        let t0 = base();
        let mut m = mgr();
        let a = m.open("https://a.example", t0);
        let b = m.open("https://b.example", t0);
        let out = m.tick(t0 + Duration::from_secs(61), None);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, a);
        assert_eq!(out[0].reason, SuspendReason::Idle);
        assert_eq!(m.get(a).unwrap().state, TabState::Suspended);
        assert_eq!(m.get(b).unwrap().state, TabState::Loading);
    }

    #[test]
    fn pinned_tab_is_never_suspended() {
        let t0 = base();
        let mut m = mgr();
        let a = m.open("https://a.example", t0);
        let b = m.open("https://b.example", t0);
        m.open("https://c.example", t0);
        m.get_mut(a).unwrap().pinned = true;
        let out = m.tick(t0 + Duration::from_secs(3600), None);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, b);
        assert_eq!(m.get(a).unwrap().state, TabState::Loading);
    }

    #[test]
    fn protected_tab_is_never_suspended() {
        let t0 = base();
        let mut m = mgr();
        let a = m.open("https://a.example", t0);
        let b = m.open("https://b.example", t0);
        m.open("https://c.example", t0);
        m.get_mut(a).unwrap().protected = true;
        let out = m.tick(t0 + Duration::from_secs(3600), None);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, b);
        assert_eq!(m.get(a).unwrap().state, TabState::Loading);
        // Korumalı sekme bütçe ve kapasite kurallarından da muaf.
        let out = m.tick(t0 + Duration::from_secs(3601), None);
        assert!(!out.iter().any(|s| s.id == a));
    }

    #[test]
    fn capacity_keeps_live_tabs_bounded() {
        let t0 = base();
        let mut m = TabManager::new(SuspendPolicy {
            idle: Duration::from_secs(3600),
            max_live: 2,
            memory_budget: None,
        });
        for i in 0..5 {
            m.open(format!("https://{i}.example"), t0);
        }
        let out = m.tick(t0 + Duration::from_secs(1), None);
        assert_eq!(m.live_count(), 2);
        assert_eq!(out.len(), 3);
        assert!(out.iter().all(|s| s.reason == SuspendReason::Capacity));
    }

    #[test]
    fn budget_suspends_oldest_background_tabs() {
        let t0 = base();
        let mut m = TabManager::new(SuspendPolicy {
            idle: Duration::from_secs(3600),
            max_live: 100,
            memory_budget: Some(100),
        });
        let a = m.open("https://a.example", t0);
        let b = m.open("https://b.example", t0);
        m.open("https://c.example", t0);
        let out = m.tick(t0 + Duration::from_secs(1), Some(1_000));
        assert!(out.iter().any(|s| s.reason == SuspendReason::Budget));
        assert_eq!(m.get(a).unwrap().state, TabState::Suspended);
        assert_eq!(m.get(b).unwrap().state, TabState::Suspended);
    }

    #[test]
    fn resume_brings_tab_back() {
        let t0 = base();
        let mut m = mgr();
        let a = m.open("https://a.example", t0);
        m.open("https://b.example", t0);
        m.tick(t0 + Duration::from_secs(120), None);
        assert!(m.resume(a, t0 + Duration::from_secs(121)));
        assert!(!m.resume(a, t0 + Duration::from_secs(122)));
        assert_eq!(m.get(a).unwrap().state, TabState::Live);
    }
}
