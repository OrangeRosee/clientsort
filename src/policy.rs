// SPDX-License-Identifier: Apache-2.0
// Copyright 2021 Evan Steinkerchner (Roundaround)
// Copyright 2026 TerminalMC
// Ported from ClientSort by TerminalMC (https://github.com/TerminalMC/ClientSort), Apache-2.0:
// the per-inventory policies (ClassPolicy, Policy, PolicyManager) and their defaults.

//! What the mod may do in each kind of inventory, and where its buttons go.
//!
//! The original keys a policy by the Java class of the container or menu. A Horizon client knows
//! the menu's type id instead (`minecraft:generic_9x3`, `minecraft:shulker_box`), so a policy here
//! is keyed by that id, and `player` stands for the player's own inventory (the original's
//! `Inventory`). As in the original, a policy may also name the inventory's title, and then wins
//! over the one without.

use std::collections::BTreeSet;

/// One of the four operations (`Operation`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Op {
    Sort,
    Fill,
    Match,
    Transfer,
}

impl Op {
    pub const ALL: [Op; 4] = [Op::Sort, Op::Fill, Op::Match, Op::Transfer];

    pub fn index(self) -> usize {
        match self {
            Op::Sort => 0,
            Op::Fill => 1,
            Op::Match => 2,
            Op::Transfer => 3,
        }
    }

    pub fn from_index(i: usize) -> Option<Op> {
        Self::ALL.get(i).copied()
    }

    /// Whether it moves items from one inventory into the other (`isDirectional`).
    pub fn directional(self) -> bool {
        self != Op::Sort
    }

    /// The lang key of its name.
    pub fn key(self) -> &'static str {
        match self {
            Op::Sort => "key.clientsort.op.sort",
            Op::Fill => "key.clientsort.op.stackFill",
            Op::Match => "key.clientsort.op.matchTransfer",
            Op::Transfer => "key.clientsort.op.transfer",
        }
    }
}

/// How an operation may be used here (`Policy`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// Not at all.
    None,
    /// By its key only.
    Key,
    /// By its key and its button.
    KeyButton,
}

impl Use {
    pub fn allowed(self) -> bool {
        self != Use::None
    }

    pub fn button(self) -> bool {
        self == Use::KeyButton
    }

    fn code(self) -> char {
        match self {
            Use::None => '0',
            Use::Key => '1',
            Use::KeyButton => '2',
        }
    }

    fn from_code(c: char) -> Option<Use> {
        match c {
            '0' => Some(Use::None),
            '1' => Some(Use::Key),
            '2' => Some(Use::KeyButton),
            _ => None,
        }
    }
}

/// One inventory kind's policy (`ClassPolicy`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Policy {
    /// The menu type id, or `player`.
    pub menu: String,
    /// The inventory's title this policy is only for.
    pub title: Option<String>,
    /// Where the buttons go, from the panel's edge (or the reference slot); none for the default.
    pub offset: Option<(i32, i32)>,
    /// The offset is from the reference slot rather than the panel's edge.
    pub from_slot: bool,
    /// Sort, fill stacks, restock, transfer.
    pub ops: [Use; 4],
    /// The operation run on opening.
    pub auto: Option<Op>,
    /// The auto operation runs from the other inventory into this one.
    pub auto_other: bool,
    /// Slots (by their index in the inventory) left alone.
    pub ignored: BTreeSet<usize>,
}

pub const PLAYER: &str = "player";

impl Policy {
    pub fn new(menu: &str, title: Option<&str>, ops: [Use; 4]) -> Self {
        Policy {
            menu: menu.to_string(),
            title: title.map(str::to_string),
            offset: None,
            from_slot: false,
            ops,
            auto: None,
            auto_other: false,
            ignored: BTreeSet::new(),
        }
    }

    pub fn key(&self) -> String {
        key(&self.menu, self.title.as_deref())
    }

    pub fn get(&self, op: Op) -> Use {
        self.ops[op.index()]
    }

    /// One line, in the original's data form with the menu id for the class:
    /// `menu/title,(x,y)/fromSlot,sort,fill,match,transfer,auto/autoOther,(ignored,...)`.
    pub fn to_line(&self) -> String {
        let offset = self.offset.map_or(String::new(), |(x, y)| format!("{x},{y}"));
        let ignored: Vec<String> = self.ignored.iter().map(usize::to_string).collect();
        format!(
            "{}/{},({})/{},{},{},{},{},{}/{},({})",
            self.menu,
            self.title.as_deref().unwrap_or(""),
            offset,
            u8::from(self.from_slot),
            self.ops[0].code(),
            self.ops[1].code(),
            self.ops[2].code(),
            self.ops[3].code(),
            self.auto.map_or(0, |o| o.index() + 1),
            u8::from(self.auto_other),
            ignored.join(",")
        )
    }

    /// Reads [`Policy::to_line`]'s form back.
    pub fn from_line(line: &str) -> Option<Policy> {
        let line = line.trim();
        let (menu, rest) = line.split_once('/')?;
        if menu.is_empty() {
            return None;
        }
        // Read from the end, so the title may hold anything.
        let (rest, ignored) = rest.strip_suffix(')')?.rsplit_once(",(")?;
        let (rest, auto_other) = rest.rsplit_once('/')?;
        let (rest, flags) = rest.rsplit_once('/')?;
        let (title, offset) = rest.strip_suffix(')')?.rsplit_once(",(")?;
        let f: Vec<&str> = flags.split(',').collect();
        if f.len() != 6 {
            return None;
        }
        let offset = if offset.is_empty() {
            None
        } else {
            let (x, y) = offset.split_once(',')?;
            Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
        };
        let use_of = |s: &str| s.chars().next().and_then(Use::from_code);
        let auto = match f[5].parse::<usize>().ok()? {
            0 => None,
            n => Some(Op::from_index(n - 1)?),
        };
        let ignored = if ignored.is_empty() {
            BTreeSet::new()
        } else {
            ignored.split(',').map(|s| s.trim().parse::<usize>().ok()).collect::<Option<BTreeSet<_>>>()?
        };
        Some(Policy {
            menu: menu.to_string(),
            title: (!title.is_empty()).then(|| title.to_string()),
            offset,
            from_slot: f[0] == "1",
            ops: [use_of(f[1])?, use_of(f[2])?, use_of(f[3])?, use_of(f[4])?],
            auto,
            auto_other: auto_other == "1",
            ignored,
        })
    }
}

/// A policy's key: the menu id, and the title after a `/` when it names one.
pub fn key(menu: &str, title: Option<&str>) -> String {
    match title {
        Some(t) => format!("{menu}/{t}"),
        None => menu.to_string(),
    }
}

/// The original's default policies (`classPoliciesDefaultList`), by the menus those classes open.
pub fn defaults() -> Vec<Policy> {
    use Use::{Key as K, KeyButton as B, None as N};
    let mut v = vec![
        // Inventory
        Policy::new(PLAYER, None, [B, K, B, B]),
        // HopperMenu
        Policy::new("minecraft:hopper", None, [K, K, B, B]),
        // ShulkerBoxMenu
        Policy::new("minecraft:shulker_box", None, [B, B, B, B]),
    ];
    // ChestMenu (chests, barrels, the ender chest, minecarts and boats with chests), and the
    // other RandomizableContainerBlockEntity menus (dispensers, droppers, the crafter).
    for m in [
        "minecraft:generic_9x1",
        "minecraft:generic_9x2",
        "minecraft:generic_9x3",
        "minecraft:generic_9x4",
        "minecraft:generic_9x5",
        "minecraft:generic_9x6",
        "minecraft:generic_3x3",
        "minecraft:crafter_3x3",
    ] {
        v.push(Policy::new(m, None, [B, B, B, B]));
    }
    // HorseInventoryMenu: a mount's inventory, `horizon:mount<n>`, matched by prefix.
    v.push(Policy::new("horizon:mount", None, [B, K, K, B]));
    let _ = N;
    v
}

/// Every policy, as the player keeps them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Policies {
    pub list: Vec<Policy>,
}

impl Default for Policies {
    fn default() -> Self {
        Policies { list: defaults() }
    }
}

impl Policies {
    /// The policy for menu `menu` titled `title` (`PolicyManager.getPolicy`): the one for this
    /// title, else the one for the menu, else, for a mount, the mounts' one.
    pub fn find(&self, menu: &str, title: Option<&str>) -> Option<&Policy> {
        let exact = |m: &str| {
            let mut secondary = None;
            for p in &self.list {
                if p.menu == m {
                    match (&p.title, title) {
                        (Some(t), Some(want)) if t == want => return Some(p),
                        (None, _) => secondary = Some(p),
                        _ => {}
                    }
                }
            }
            secondary
        };
        exact(menu).or_else(|| if menu.starts_with("horizon:mount") { exact("horizon:mount") } else { None })
    }

    #[cfg(test)]
    pub fn find_mut(&mut self, key_: &str) -> Option<&mut Policy> {
        self.list.iter_mut().find(|p| p.key() == key_)
    }

    /// The policy to edit for this inventory: the one in use, or a new one for its menu.
    pub fn edit(&mut self, menu: &str, title: Option<&str>) -> &mut Policy {
        let k = self.find(menu, title).map(Policy::key);
        let idx = match k.and_then(|k| self.list.iter().position(|p| p.key() == k)) {
            Some(i) => i,
            None => {
                self.list.push(Policy::new(menu, None, [Use::KeyButton; 4]));
                self.list.len() - 1
            }
        };
        &mut self.list[idx]
    }

    /// A policy for this title alone, copied from the menu's (the editor's "split by title").
    pub fn split_title(&mut self, menu: &str, title: &str) -> &mut Policy {
        let base = self.find(menu, None).cloned().unwrap_or_else(|| Policy::new(menu, None, [Use::KeyButton; 4]));
        if let Some(i) = self.list.iter().position(|p| p.menu == menu && p.title.as_deref() == Some(title)) {
            return &mut self.list[i];
        }
        let mut p = base;
        p.menu = menu.to_string();
        p.title = Some(title.to_string());
        self.list.push(p);
        let n = self.list.len() - 1;
        &mut self.list[n]
    }

    pub fn to_text(&self) -> String {
        let mut s = String::from("# ClientSort policies: menu/title,(x,y)/fromSlot,sort,fill,restock,transfer,auto/autoOther,(ignored slots)\n");
        for p in &self.list {
            s.push_str(&p.to_line());
            s.push('\n');
        }
        s
    }

    /// Reads [`Policies::to_text`]; lines it can't read are skipped.
    pub fn from_text(text: &str) -> Policies {
        let list = text
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
            .filter_map(Policy::from_line)
            .collect();
        Policies { list }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_round_trip() {
        let mut p = Policy::new("minecraft:generic_9x3", Some("Loot, (old)/new"), [Use::KeyButton, Use::Key, Use::None, Use::KeyButton]);
        p.offset = Some((-4, 12));
        p.from_slot = true;
        p.auto = Some(Op::Match);
        p.auto_other = true;
        p.ignored = [0, 5, 26].into();
        let line = p.to_line();
        assert_eq!(Policy::from_line(&line), Some(p));
        for d in defaults() {
            assert_eq!(Policy::from_line(&d.to_line()), Some(d));
        }
        let all = Policies::default();
        assert_eq!(Policies::from_text(&all.to_text()), all);
    }

    #[test]
    fn finds_title_first_then_menu_then_mounts() {
        let mut all = Policies::default();
        all.split_title("minecraft:generic_9x3", "Ender Chest").ops = [Use::None; 4];
        assert_eq!(all.find("minecraft:generic_9x3", Some("Ender Chest")).unwrap().ops, [Use::None; 4]);
        assert_eq!(all.find("minecraft:generic_9x3", Some("Chest")).unwrap().title, None);
        assert_eq!(all.find("horizon:mount3", None).unwrap().menu, "horizon:mount");
        assert!(all.find("minecraft:furnace", None).is_none());
        all.edit("minecraft:furnace", None).ignored.insert(2);
        assert!(all.find("minecraft:furnace", None).unwrap().ignored.contains(&2));
    }
}
