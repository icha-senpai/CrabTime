use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pane {
    Layers,
    Library,
    Editor,
    Inspector,
    Activity,
}
impl Pane {
    pub const ALL: [Self; 5] = [
        Self::Layers,
        Self::Library,
        Self::Editor,
        Self::Inspector,
        Self::Activity,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::Layers => "Layers",
            Self::Library => "Insert",
            Self::Editor => "Canvas",
            Self::Inspector => "Inspector",
            Self::Activity => "Activity",
        }
    }
    pub fn width(self) -> f32 {
        match self {
            Self::Editor => 320.,
            Self::Inspector => 238.,
            _ => 184.,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Tree {
    Tabs {
        items: Vec<Pane>,
        active: Pane,
    },
    Split {
        vertical: bool,
        ratio: f32,
        first: Box<Tree>,
        second: Box<Tree>,
    },
}

impl Tree {
    fn leaf(pane: Pane) -> Self {
        Self::Tabs {
            items: vec![pane],
            active: pane,
        }
    }
    fn split(self, other: Self, vertical: bool, ratio: f32) -> Self {
        Self::Split {
            vertical,
            ratio,
            first: Box::new(self),
            second: Box::new(other),
        }
    }
    fn collect(&self, panes: &mut Vec<Pane>) -> bool {
        match self {
            Self::Tabs { items, active } => {
                panes.extend_from_slice(items);
                items.contains(active)
            }
            Self::Split {
                ratio,
                first,
                second,
                ..
            } => (0.05..=0.95).contains(ratio) && first.collect(panes) && second.collect(panes),
        }
    }
    pub fn contains(&self, pane: Pane) -> bool {
        match self {
            Self::Tabs { items, .. } => items.contains(&pane),
            Self::Split { first, second, .. } => first.contains(pane) || second.contains(pane),
        }
    }
    fn group(&mut self, pane: Pane) -> Option<&mut Self> {
        match self {
            Self::Tabs { items, .. } if !items.contains(&pane) => None,
            Self::Tabs { .. } => Some(self),
            Self::Split { first, second, .. } => first.group(pane).or_else(|| second.group(pane)),
        }
    }
    fn take(self, pane: Pane) -> Option<Self> {
        match self {
            Self::Tabs { mut items, active } => {
                items.retain(|p| *p != pane);
                let active = if active == pane {
                    *items.first()?
                } else {
                    active
                };
                Some(Self::Tabs { items, active })
            }
            Self::Split {
                vertical,
                ratio,
                first,
                second,
            } => match (first.take(pane), second.take(pane)) {
                (Some(a), Some(b)) => Some(a.split(b, vertical, ratio)),
                (a, b) => a.or(b),
            },
        }
    }
    pub fn minimum(&self) -> [f32; 2] {
        match self {
            Self::Tabs { active, .. } => [
                active.width(),
                if *active == Pane::Editor { 200. } else { 118. },
            ],
            Self::Split {
                vertical,
                first,
                second,
                ..
            } => {
                let a = first.minimum();
                let b = second.minimum();
                std::array::from_fn(|i| {
                    if i == *vertical as usize {
                        a[i] + b[i] + 6.
                    } else {
                        a[i].max(b[i])
                    }
                })
            }
        }
    }
    pub fn resize(&mut self, index: usize, value: f32) {
        let mut current = self;
        for shift in (0..index.ilog2()).rev() {
            let Self::Split { first, second, .. } = current else {
                return;
            };
            current = if (index >> shift) & 1 == 0 {
                first
            } else {
                second
            };
        }
        if let Self::Split { ratio, .. } = current
            && value.is_finite()
        {
            *ratio = value.clamp(0.05, 0.95);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dock {
    pub root: Tree,
    pub hidden: Vec<Pane>,
    pub floating: Option<Pane>,
    pub position: [u16; 2],
}

impl Default for Dock {
    fn default() -> Self {
        use Pane::*;
        let explorer = Tree::Tabs {
            items: vec![Layers, Library],
            active: Layers,
        };
        Self {
            root: explorer.split(Tree::leaf(Editor), false, 0.24).split(
                Tree::leaf(Inspector),
                false,
                0.76,
            ),
            hidden: vec![Activity],
            floating: None,
            position: [45, 80],
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Place {
    Hide,
    Float,
    Tab(Pane),
    Split(Pane, bool),
    Left,
}

impl Dock {
    pub fn valid(&self) -> bool {
        let mut ids = self.hidden.clone();
        ids.extend(self.floating);
        self.root.collect(&mut ids)
            && self.root.contains(Pane::Editor)
            && ids.len() == Pane::ALL.len()
            && Pane::ALL.iter().all(|p| ids.contains(p))
    }
    pub fn activate(&mut self, pane: Pane) {
        if let Some(Tree::Tabs { active, .. }) = self.root.group(pane) {
            *active = pane;
        }
    }
    pub fn place(&mut self, pane: Pane, place: Place) -> bool {
        if pane == Pane::Editor {
            return false;
        }
        let mut next = self.clone();
        next.hidden.retain(|p| *p != pane);
        if next.floating == Some(pane) {
            next.floating = None;
        }
        let Some(root) = next.root.take(pane) else {
            return false;
        };
        next.root = root;
        match place {
            Place::Hide => next.hidden.push(pane),
            Place::Float => {
                if let Some(old) = next.floating.replace(pane) {
                    next.hidden.push(old);
                }
            }
            Place::Tab(target) => {
                let Some(Tree::Tabs { items, active }) = next.root.group(target) else {
                    return false;
                };
                items.push(pane);
                *active = pane;
            }
            Place::Left => next.root = Tree::leaf(pane).split(next.root, false, 0.22),
            Place::Split(target, vertical) => {
                let Some(group) = next.root.group(target) else {
                    return false;
                };
                *group = group.clone().split(Tree::leaf(pane), vertical, 0.7);
            }
        }
        if !next.valid() {
            return false;
        }
        *self = next;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout_round_trip_keeps_ratio_and_rejects_malformed_tabs() {
        let mut dock = Dock::default();
        dock.root.resize(1, 0.66);
        assert!(dock.place(Pane::Library, Place::Tab(Pane::Editor)));
        let wire = serde_json::to_string(&dock).unwrap();
        let restored: Dock = serde_json::from_str(&wire).unwrap();
        assert_eq!(restored, dock);
        assert!(restored.valid());
        if let Tree::Split { ref mut ratio, .. } = dock.root {
            *ratio = f32::NAN;
        }
        assert!(!dock.valid());
        dock.root = Tree::Tabs {
            items: vec![Pane::Editor],
            active: Pane::Activity,
        };
        assert!(!dock.valid());
    }
    #[test]
    fn panel_moves_are_atomic_and_normalize_the_tree() {
        let mut dock = Dock::default();
        assert!(dock.valid());
        assert!(dock.place(Pane::Activity, Place::Split(Pane::Editor, true)));
        let saved = dock.clone();
        assert!(!dock.place(Pane::Inspector, Place::Tab(Pane::Inspector)));
        assert!(!dock.place(Pane::Editor, Place::Hide));
        assert_eq!(dock, saved);
        for pane in [Pane::Activity, Pane::Layers, Pane::Inspector, Pane::Library] {
            assert!(dock.place(pane, Place::Float));
            assert!(dock.place(pane, Place::Hide));
        }
        assert_eq!(dock.root, Tree::leaf(Pane::Editor));
        dock.hidden.push(Pane::Layers);
        assert!(!dock.valid());
    }
}
