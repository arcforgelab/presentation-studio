//! Ordered, named collections of references. Items may be shared; removal
//! from one collection must never remove an item still owned by another.
use super::*;
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlCollection {
    pub id: String,
    pub name: String,
    pub items: Vec<String>,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControlCollections {
    pub groups: Vec<ControlCollection>,
    pub selected: String,
    pub single: bool,
    pub grid: Option<bool>,
    pub attributes: BTreeMap<String, ControlAppearance>,
    pub fade_ms: u32,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControlAppearance {
    pub color: Option<[u8; 3]>,
    pub icon: u8,
    pub clear_seconds: Option<u32>,
    pub fade_ms: Option<u32>,
    pub startup: bool,
}
impl ControlCollections {
    pub fn empty(&self) -> bool {
        self == &Self::default()
    }
    pub fn validate(&self) -> Result<(), String> {
        let mut ids = HashSet::new();
        let valid =
            |s: &str| !s.trim().is_empty() && s.len() <= 512 && !s.chars().any(char::is_control);
        if self.groups.len() > 128
            || self.attributes.len() > 4096
            || self.fade_ms > 60000
            || self.groups.iter().any(|c| {
                let mut seen = HashSet::new();
                !valid(&c.id)
                    || !ids.insert(&c.id)
                    || !valid(&c.name)
                    || c.items.len() > 4096
                    || c.items.iter().any(|v| !valid(v) || !seen.insert(v))
            })
            || self.attributes.iter().any(|(k, a)| {
                !valid(k)
                    || a.fade_ms.is_some_and(|v| v > 60000)
                    || a.clear_seconds.is_some_and(|s| s > 86400 || s == 0)
            })
            || !self.selected.is_empty() && !ids.contains(&self.selected)
        {
            return Err("Invalid collection or item settings".into());
        }
        Ok(())
    }
    /// Attach legacy items once, preserving display order and stable ids.
    pub fn reconcile<'a>(&mut self, items: impl IntoIterator<Item = &'a str>) {
        if self.groups.is_empty() {
            self.groups.push(ControlCollection {
                id: "default".into(),
                name: "Default Collection".into(),
                items: vec![],
            });
        }
        let ordered = items.into_iter().collect::<Vec<_>>();
        let valid: HashSet<_> = ordered.iter().copied().collect();
        let mut assigned = HashSet::new();
        for group in &mut self.groups {
            group.items.retain(|id| valid.contains(id.as_str()));
            assigned.extend(group.items.iter().cloned());
        }
        self.attributes.retain(|id, _| valid.contains(id.as_str()));
        for id in ordered {
            if assigned.insert(id.to_owned()) {
                self.groups[0].items.push(id.to_owned());
            }
        }
        self.selected.clone_from(&self.groups[self.index()].id);
    }
    fn index(&self) -> usize {
        self.groups
            .iter()
            .position(|g| g.id == self.selected)
            .unwrap_or(0)
    }
    pub fn active(&self) -> &ControlCollection {
        &self.groups[self.index()]
    }
    pub fn active_mut(&mut self) -> &mut ControlCollection {
        let i = self.index();
        &mut self.groups[i]
    }
    pub fn create(&mut self, name: &str, source: Option<&str>) -> String {
        let items = self
            .groups
            .iter()
            .find(|g| Some(g.id.as_str()) == source)
            .map(|g| g.items.clone())
            .unwrap_or_default();
        let id = new_id();
        let mut title = name.to_owned();
        // A duplicate retains its display name and receives an independent id.
        for n in 2..=130 {
            if source.is_some() || !self.groups.iter().any(|g| g.name == title) {
                break;
            }
            title = format!("{name} {n}");
        }
        self.groups.push(ControlCollection {
            id: id.clone(),
            name: title,
            items,
        });
        self.selected.clone_from(&id);
        id
    }
    pub fn link(&mut self, item: &str, target: &str, move_item: bool) {
        if target == self.selected || !self.groups.iter().any(|g| g.id == target) {
            return;
        }
        if move_item {
            self.active_mut().items.retain(|s| s != item);
        }
        if let Some(group) = self.groups.iter_mut().find(|g| g.id == target)
            && !group.items.iter().any(|s| s == item)
        {
            group.items.push(item.to_owned());
        }
    }
    pub fn remove_group(&mut self, id: &str) -> Vec<String> {
        if self.groups.len() <= 1 {
            return Vec::new();
        }
        let Some(i) = self.groups.iter().position(|g| g.id == id) else {
            return Vec::new();
        };
        let old = self.groups.remove(i);
        if self.selected == id {
            self.selected = self.groups[0].id.clone();
        }
        old.items
            .into_iter()
            .filter(|item| !self.groups.iter().any(|g| g.items.contains(item)))
            .collect()
    }
    /// Returns true only if the last reference was removed.
    pub fn unlink(&mut self, id: &str) -> bool {
        self.active_mut().items.retain(|s| s != id);
        !self.groups.iter().any(|g| g.items.iter().any(|s| s == id))
    }
    pub fn forget(&mut self, id: &str) {
        self.attributes.remove(id);
        for group in &mut self.groups {
            group.items.retain(|s| s != id);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicated_group_keeps_its_label_and_removing_it_returns_to_first() {
        let mut lib = ControlCollections::default();
        lib.reconcile(["one"]);
        let first = lib.selected.clone();
        let original = lib.create("Demo", None);
        lib.active_mut().items.push("one".into());
        let copy = lib.create("Demo", Some(&original));
        assert_ne!(copy, original);
        assert_eq!(lib.active().name, "Demo");
        assert!(lib.remove_group(&copy).is_empty());
        assert_eq!(lib.selected, first);
        assert_eq!(lib.groups[1].items, ["one"]);
    }

    #[test]
    fn shared_collections_preserve_ids_order_and_clear_unlinked_items() {
        let mut lib = ControlCollections::default();
        lib.reconcile(["one", "two"]);
        let second = lib.create("Other", None);
        lib.selected = "default".into();
        lib.link("one", &second, false);
        lib.link("two", &second, true);
        assert_eq!(lib.active().items, ["one"]);
        assert!(!lib.unlink("one"));
        assert!(lib.remove_group("default").is_empty());
        assert_eq!(lib.active().items, ["one", "two"]);
        assert!(lib.remove_group(&second).is_empty());
        lib.attributes.insert(
            "two".into(),
            ControlAppearance {
                startup: true,
                ..Default::default()
            },
        );
        lib.reconcile(["two", "three"]);
        assert_eq!(lib.active().items, ["two", "three"]);
        assert!(lib.attributes["two"].startup);
        let copy = lib.create("Other", Some(&second));
        assert_ne!(copy, second);
        assert_eq!(lib.active().items, ["two", "three"]);
        assert!(lib.validate().is_ok());
        lib.active_mut().items.push("three".to_owned());
        assert!(lib.validate().is_err());
    }
}
