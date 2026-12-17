// SPDX-License-Identifier: Apache-2.0
// Copyright 2022 Siphalor
// Copyright 2026 TerminalMC
// Ported from ClientSort by TerminalMC (https://github.com/TerminalMC/ClientSort), Apache-2.0:
// the sort orders (SortOrder, StackComparison) and the client operator's click plans
// (ClientSurvivalOperator), translated from Java to Rust.

//! What the mod does to an inventory, without the game: the sort orders and the clicks that sort,
//! fill stacks, restock and transfer. The client reads the menu into [`Stack`]s, asks for a plan
//! here and sends the plan's [`Click`]s one by one, as the original's client operator does.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

/// One stack, as much of it as sorting and stacking look at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stack {
    /// The item id, `minecraft:stone`.
    pub item: String,
    pub count: u32,
    /// The most of this item one slot holds (`Item.getDefaultMaxStackSize`, or its component).
    pub max: u32,
    /// The stack's component patch, by component, each value in the canonical text form
    /// (`tables.rs`), sorted by component.
    pub comps: Vec<(String, String)>,
    /// The shown name (`ItemStack.getHoverName`).
    pub name: String,
    /// Whether it has a custom name (`minecraft:custom_name`).
    pub custom_name: bool,
    /// Its dye colour, `0xRRGGBB`, for an item that can be dyed (`minecraft:dyed_color`).
    pub color: Option<u32>,
    pub damage: u32,
    /// A bundle (`#minecraft:bundles`).
    pub bundle: bool,
}

impl Stack {
    /// `ItemStack.isSameItemSameComponents`.
    pub fn same(&self, other: &Stack) -> bool {
        self.item == other.item && self.comps == other.comps
    }
}

/// A slot's stack: none for an empty slot.
pub type Slot = Option<Stack>;

/// One left (0) or right (1) click on a menu slot, by menu index, as `ContainerInput.PICKUP`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Click {
    pub slot: usize,
    pub button: u8,
    /// Whether this click plays the interaction sound.
    pub sound: bool,
}

/// The slots one operation works on: menu indices, what each holds, and how much each holds of a
/// stack (`Slot.getMaxStackSize`, 99 for most).
#[derive(Clone, Debug, Default)]
pub struct Scope {
    pub slots: Vec<usize>,
    pub stacks: Vec<Slot>,
    pub caps: Vec<u32>,
}

impl Scope {
    fn limit(&self, i: usize, stack: &Stack) -> u32 {
        self.caps[i].min(stack.max).max(1)
    }
}

/// The sort orders (`SortOrder`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    None,
    /// The creative inventory's search tab.
    Creative,
    /// Most items of a kind first.
    Quantity,
    /// By name.
    Alphabet,
    /// By raw item id.
    RawId,
}

impl Order {
    pub const ALL: [Order; 5] = [Order::None, Order::Creative, Order::Quantity, Order::Alphabet, Order::RawId];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|o| *o == self).unwrap_or(0)
    }

    pub fn from_index(i: usize) -> Order {
        Self::ALL.get(i).copied().unwrap_or(Order::Creative)
    }
}

/// What the sort orders look things up in.
pub struct Ordering_<'a> {
    /// The creative search tab's index.
    pub creative: &'a CreativeIndex,
    /// Raw item ids.
    pub raw: &'a HashMap<String, i32>,
    /// Items always sorted first, by their place in the list (`startOverrideItems`).
    pub start: Option<&'a HashMap<String, usize>>,
    /// Items always sorted last (`endOverrideItems`).
    pub end: Option<&'a HashMap<String, usize>>,
}

/// The creative search tab by item: each entry's place and its components.
#[derive(Default)]
pub struct CreativeIndex {
    by_item: HashMap<String, Vec<(i32, Vec<(String, String)>)>>,
}

impl CreativeIndex {
    pub fn new<'a>(entries: impl IntoIterator<Item = (&'a str, &'a [(&'a str, &'a str)])>) -> Self {
        let mut by_item: HashMap<String, Vec<(i32, Vec<(String, String)>)>> = HashMap::new();
        for (i, (item, comps)) in entries.into_iter().enumerate() {
            let comps = comps.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            by_item.entry(item.to_string()).or_default().push((i as i32, comps));
        }
        Self { by_item }
    }

    /// The stack's place: an entry with the same components, otherwise the item's last entry
    /// (the original's plain match), otherwise after every listed item.
    pub fn position(&self, stack: &Stack) -> i32 {
        let Some(entries) = self.by_item.get(&stack.item) else { return i32::MAX };
        entries
            .iter()
            .find(|(_, comps)| *comps == stack.comps)
            .or_else(|| entries.last())
            .map_or(i32::MAX, |(i, _)| *i)
    }
}

/// `SortOrder.comparePresetPriority`: empties last, then the start list, then the end list.
fn preset(a: &Slot, b: &Slot, cx: &Ordering_) -> Ordering {
    let (a, b) = match (a, b) {
        (None, None) => return Ordering::Equal,
        (None, Some(_)) => return Ordering::Greater,
        (Some(_), None) => return Ordering::Less,
        (Some(a), Some(b)) => (a, b),
    };
    if let Some(start) = cx.start {
        match (start.get(&a.item), start.get(&b.item)) {
            (Some(x), Some(y)) => return x.cmp(y),
            (Some(_), None) => return Ordering::Less,
            (None, Some(_)) => return Ordering::Greater,
            (None, None) => {}
        }
    }
    if let Some(end) = cx.end {
        match (end.get(&a.item), end.get(&b.item)) {
            (Some(x), Some(y)) => return x.cmp(y),
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (None, None) => {}
        }
    }
    Ordering::Equal
}

/// `Color.RGBtoHSB`.
fn hsb(rgb: u32) -> [f32; 3] {
    let r = ((rgb >> 16) & 0xFF) as f32;
    let g = ((rgb >> 8) & 0xFF) as f32;
    let b = (rgb & 0xFF) as f32;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let brightness = max / 255.0;
    let saturation = if max != 0.0 { (max - min) / max } else { 0.0 };
    let hue = if saturation == 0.0 {
        0.0
    } else {
        let rc = (max - r) / (max - min);
        let gc = (max - g) / (max - min);
        let bc = (max - b) / (max - min);
        let mut h = if r == max {
            bc - gc
        } else if g == max {
            2.0 + rc - bc
        } else {
            4.0 + gc - rc
        } / 6.0;
        if h < 0.0 {
            h += 1.0;
        }
        h
    };
    [hue, saturation, brightness]
}

/// `StackComparison.compareEqualItems`: more first, a custom name first, then by what the
/// tooltip shows (the name, then the components), the dye colour and the damage.
pub fn compare_equal(a: &Stack, b: &Stack, with_count: bool) -> Ordering {
    if with_count {
        let c = b.count.cmp(&a.count);
        if c != Ordering::Equal {
            return c;
        }
    }
    match (a.custom_name, b.custom_name) {
        (true, false) => return Ordering::Less,
        (false, true) => return Ordering::Greater,
        _ => {}
    }
    let c = a.name.to_lowercase().cmp(&b.name.to_lowercase());
    if c != Ordering::Equal {
        return c;
    }
    let c = a.comps.cmp(&b.comps);
    if c != Ordering::Equal {
        return c;
    }
    if a.color.is_some() || b.color.is_some() {
        // Leather's default colour, as `DyedItemColor.getOrDefault(stack, -6265536)`.
        let ha = hsb(a.color.unwrap_or(0xA06540));
        let hb = hsb(b.color.unwrap_or(0xA06540));
        for k in 0..3 {
            let c = ha[k].partial_cmp(&hb[k]).unwrap_or(Ordering::Equal);
            if c != Ordering::Equal {
                return c;
            }
        }
    }
    a.damage.cmp(&b.damage)
}

fn by_values(ids: &mut [usize], values: &[i32], stacks: &[Slot], cx: &Ordering_) {
    ids.sort_by(|&a, &b| {
        preset(&stacks[a], &stacks[b], cx)
            .then_with(|| values[a].cmp(&values[b]))
            .then_with(|| match (&stacks[a], &stacks[b]) {
                (Some(x), Some(y)) => compare_equal(x, y, true),
                _ => Ordering::Equal,
            })
    });
}

/// Sorts positions `0..stacks.len()` (`SortOrder.sort`): position `i` of the result is where the
/// stack that goes to place `i` is now.
pub fn sort(order: Order, stacks: &[Slot], cx: &Ordering_) -> Vec<usize> {
    let mut ids: Vec<usize> = (0..stacks.len()).collect();
    match order {
        Order::None => {}
        Order::Creative => {
            let values: Vec<i32> = stacks
                .iter()
                .map(|s| s.as_ref().map_or(i32::MAX, |s| cx.creative.position(s)))
                .collect();
            by_values(&mut ids, &values, stacks, cx);
        }
        Order::RawId => {
            let values: Vec<i32> = stacks
                .iter()
                .map(|s| s.as_ref().map_or(i32::MAX, |s| cx.raw.get(&s.item).copied().unwrap_or(i32::MAX - 1)))
                .collect();
            by_values(&mut ids, &values, stacks, cx);
        }
        Order::Alphabet => {
            ids.sort_by(|&a, &b| {
                preset(&stacks[a], &stacks[b], cx).then_with(|| match (&stacks[a], &stacks[b]) {
                    (Some(x), Some(y)) => x
                        .name
                        .to_lowercase()
                        .cmp(&y.name.to_lowercase())
                        .then_with(|| compare_equal(x, y, true)),
                    (None, None) => Ordering::Equal,
                    (None, Some(_)) => Ordering::Greater,
                    (Some(_), None) => Ordering::Less,
                })
            });
        }
        Order::Quantity => {
            let mut totals: HashMap<&str, u64> = HashMap::new();
            for s in stacks.iter().flatten() {
                *totals.entry(s.item.as_str()).or_default() += u64::from(s.count);
            }
            ids.sort_by(|&a, &b| {
                preset(&stacks[a], &stacks[b], cx).then_with(|| match (&stacks[a], &stacks[b]) {
                    (None, None) => Ordering::Equal,
                    (None, Some(_)) => Ordering::Greater,
                    (Some(_), None) => Ordering::Less,
                    (Some(x), Some(y)) => {
                        let tx = totals.get(x.item.as_str()).copied().unwrap_or(0);
                        let ty = totals.get(y.item.as_str()).copied().unwrap_or(0);
                        ty.cmp(&tx).then_with(|| compare_equal(x, y, x.same(y)))
                    }
                })
            });
        }
    }
    ids
}

fn click(slot: usize, button: u8, sound: bool) -> Click {
    Click { slot, button, sound }
}

/// Merges partial stacks within the scope, last into first (`ClientSurvivalOperator.collect`).
/// Updates `scope.stacks` to what the clicks leave.
pub fn collect(scope: &mut Scope, out: &mut Vec<Click>) {
    let n = scope.slots.len();
    for i in (0..n).rev() {
        let Some(mut src) = scope.stacks[i].clone() else { continue };
        if src.count >= scope.limit(i, &src) {
            continue;
        }
        let mut events = vec![click(scope.slots[i], 0, false)];
        for j in 0..i {
            let Some(dst) = scope.stacks[j].as_mut() else { continue };
            let cap = scope.caps[j].min(dst.max).max(1);
            if dst.count >= cap || !src.same(dst) {
                continue;
            }
            let delta = (cap - dst.count).min(src.count);
            src.count -= delta;
            dst.count += delta;
            events.push(click(scope.slots[j], 0, false));
            if src.count == 0 {
                break;
            }
        }
        if events.len() > 1 {
            out.extend(events);
            if src.count > 0 {
                out.push(click(scope.slots[i], 0, false));
                scope.stacks[i] = Some(src);
            } else {
                scope.stacks[i] = None;
            }
        }
    }
}

/// Moves the stacks to the order `key` gives (`ClientSurvivalOperator.sort(int[], boolean)`):
/// each cycle of the permutation is walked with the stack on the cursor.
pub fn permute(scope: &mut Scope, key: &[usize], sound: bool, bundles_right_click: bool, out: &mut Vec<Click>) {
    let n = scope.stacks.len();
    if key.len() != n {
        return;
    }
    let mut src_to_dst = vec![0usize; n];
    for (i, &k) in key.iter().enumerate() {
        src_to_dst[k] = i;
    }
    let mut done = vec![false; n];
    let mut empty = vec![false; n];
    for i in 0..n {
        if key[i] == i {
            done[i] = true;
        }
        if scope.stacks[i].is_none() {
            empty[i] = true;
        }
    }
    let stacks = &mut scope.stacks;
    for i in 0..n {
        if done[i] {
            continue;
        }
        if empty[key[i]] {
            done[key[i]] = true;
            continue;
        }
        out.push(click(scope.slots[key[i]], 0, sound));
        let mut carried = stacks[key[i]].take();
        empty[key[i]] = true;
        let working = scope.slots[key[i]];
        let mut dst = i;
        let mut guard = 0;
        loop {
            guard += 1;
            if guard > 4 * n + 8 {
                break;
            }
            if !empty[dst] {
                if let (Some(c), Some(d)) = (&carried, &stacks[dst]) {
                    if c.same(d) {
                        if c.count == d.count {
                            done[dst] = true;
                            dst = src_to_dst[dst];
                            if done[dst] {
                                break;
                            }
                            continue;
                        }
                        if c.count < d.count {
                            let s = scope.slots[dst];
                            out.push(click(working, 0, sound));
                            out.push(click(s, 0, sound));
                            out.push(click(working, 0, sound));
                            out.push(click(s, 0, sound));
                            out.push(click(working, 0, sound));
                            std::mem::swap(&mut carried, &mut stacks[dst]);
                            done[dst] = true;
                            dst = src_to_dst[dst];
                            if done[dst] {
                                break;
                            }
                            continue;
                        }
                    }
                }
            }
            let on_bundle = stacks[dst].as_ref().is_some_and(|s| s.bundle) && carried.is_some();
            let with_bundle = carried.as_ref().is_some_and(|s| s.bundle) && stacks[dst].is_some();
            let button = if !bundles_right_click && (on_bundle || with_bundle) { 1 } else { 0 };
            out.push(click(scope.slots[dst], button, sound));
            std::mem::swap(&mut carried, &mut stacks[dst]);
            done[dst] = true;
            if empty[dst] {
                break;
            }
            dst = src_to_dst[dst];
            if done[dst] {
                break;
            }
        }
    }
}

/// Sorts the scope: merges its partial stacks, then orders them (`ClientOperator.sort`).
pub fn plan_sort(scope: &Scope, order: Order, cx: &Ordering_, sound: bool, bundles_right_click: bool) -> Vec<Click> {
    let mut out = Vec::new();
    if order == Order::None || scope.slots.is_empty() {
        return out;
    }
    let mut scope = scope.clone();
    collect(&mut scope, &mut out);
    let key = sort(order, &scope.stacks, cx);
    permute(&mut scope, &key, sound, bundles_right_click, &mut out);
    out
}

/// Tops up the other scope's partial stacks from the origin (`fillStacks`).
pub fn plan_fill(origin: &Scope, other: &Scope, sound: bool) -> Vec<Click> {
    let mut out = Vec::new();
    if origin.slots.is_empty() || other.slots.is_empty() {
        return out;
    }
    let mut other = other.clone();
    for i in (0..origin.slots.len()).rev() {
        let Some(mut src) = origin.stacks[i].clone() else { continue };
        let mut events = vec![click(origin.slots[i], 0, false)];
        for j in 0..other.slots.len() {
            let cap_j = other.caps[j];
            let Some(dst) = other.stacks[j].as_mut() else { continue };
            let cap = cap_j.min(dst.max).max(1);
            if dst.count >= cap || !src.same(dst) {
                continue;
            }
            let delta = (cap - dst.count).min(src.count);
            src.count -= delta;
            dst.count += delta;
            events.push(click(other.slots[j], 0, sound));
            if src.count == 0 {
                break;
            }
        }
        if events.len() > 1 {
            out.extend(events);
            if src.count > 0 {
                out.push(click(origin.slots[i], 0, false));
            }
        }
    }
    out
}

/// `SingleUseOperator.stacksMatch`: same item and components, or same item for the items matched
/// by type.
pub fn stacks_match(a: &Stack, b: &Stack, by_type: bool, type_items: &HashSet<String>) -> bool {
    a.same(b) || (a.item == b.item && (by_type || type_items.contains(&a.item)))
}

/// Moves the origin's stacks into the other scope: everything (`transfer`), or only what the other
/// scope already holds (`matchTransfer`, `only_matching`).
pub fn plan_transfer(
    origin: &Scope,
    other: &Scope,
    only_matching: Option<(bool, &HashSet<String>)>,
    reverse: bool,
    sound: bool,
) -> Vec<Click> {
    let mut out = Vec::new();
    if origin.slots.is_empty() || other.slots.is_empty() {
        return out;
    }
    let picked: Vec<usize> = (0..origin.slots.len())
        .filter(|&i| match (only_matching, &origin.stacks[i]) {
            (None, _) => true,
            (Some(_), None) => false,
            (Some((by_type, items)), Some(s)) => {
                other.stacks.iter().flatten().any(|o| stacks_match(o, s, by_type, items))
            }
        })
        .collect();
    if picked.is_empty() {
        return out;
    }
    let mut other = other.clone();
    let order: Vec<usize> = if reverse { picked.iter().rev().copied().collect() } else { picked };
    for i in order {
        let Some(mut src) = origin.stacks[i].clone() else { continue };
        let mut events = vec![click(origin.slots[i], 0, false)];
        let mut first_empty = None;
        for j in 0..other.slots.len() {
            let cap_j = other.caps[j];
            match other.stacks[j].as_mut() {
                None => {
                    if first_empty.is_none() {
                        first_empty = Some(j);
                    }
                }
                Some(dst) => {
                    let cap = cap_j.min(dst.max).max(1);
                    if dst.count >= cap || !src.same(dst) {
                        continue;
                    }
                    let delta = (cap - dst.count).min(src.count);
                    src.count -= delta;
                    dst.count += delta;
                    events.push(click(other.slots[j], 0, sound));
                    if src.count == 0 {
                        break;
                    }
                }
            }
        }
        if src.count > 0 {
            if let Some(j) = first_empty {
                other.stacks[j] = Some(src.clone());
                src.count = 0;
                events.push(click(other.slots[j], 0, sound));
            }
        }
        if events.len() > 1 {
            out.extend(events);
            if src.count > 0 {
                out.push(click(origin.slots[i], 0, false));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(item: &str, count: u32) -> Slot {
        Some(Stack { item: format!("minecraft:{item}"), count, max: 64, name: item.into(), ..Default::default() })
    }

    fn scope(stacks: Vec<Slot>, first: usize) -> Scope {
        let n = stacks.len();
        Scope { slots: (first..first + n).collect(), stacks, caps: vec![99; n] }
    }

    /// The game's left click (`PICKUP`) on a slot, with the cursor.
    fn apply(menu: &mut [Slot], cursor: &mut Slot, c: Click) {
        let slot = &mut menu[c.slot];
        match (cursor.take(), slot.take()) {
            (None, s) => *cursor = s,
            (Some(cur), None) => *slot = Some(cur),
            (Some(mut cur), Some(mut s)) => {
                if cur.same(&s) {
                    let room = s.max - s.count;
                    let moved = room.min(cur.count);
                    s.count += moved;
                    cur.count -= moved;
                    *slot = Some(s);
                    *cursor = if cur.count > 0 { Some(cur) } else { None };
                } else {
                    *slot = Some(cur);
                    *cursor = Some(s);
                }
            }
        }
    }

    fn run(menu: &mut Vec<Slot>, clicks: &[Click]) {
        let mut cursor = None;
        for c in clicks {
            apply(menu, &mut cursor, *c);
        }
        assert!(cursor.is_none(), "the cursor must end empty: {cursor:?}");
    }

    fn cx_parts() -> (CreativeIndex, HashMap<String, i32>) {
        let entries: Vec<(&str, &[(&str, &str)])> = vec![
            ("minecraft:dirt", &[]),
            ("minecraft:stone", &[]),
            ("minecraft:apple", &[]),
            ("minecraft:diamond", &[]),
        ];
        let raw = ["minecraft:air", "minecraft:stone", "minecraft:diamond", "minecraft:dirt", "minecraft:apple"]
            .iter()
            .enumerate()
            .map(|(i, s)| (s.to_string(), i as i32))
            .collect();
        (CreativeIndex::new(entries), raw)
    }

    fn items(menu: &[Slot]) -> Vec<(String, u32)> {
        menu.iter().map(|s| s.as_ref().map_or((String::new(), 0), |s| (s.name.clone(), s.count))).collect()
    }

    #[test]
    fn sorts_in_creative_order_and_merges() {
        let (creative, raw) = cx_parts();
        let cx = Ordering_ { creative: &creative, raw: &raw, start: None, end: None };
        let mut menu = vec![st("diamond", 3), None, st("dirt", 10), st("apple", 5), st("dirt", 20), None, st("stone", 64)];
        let sc = scope(menu.clone(), 0);
        let plan = plan_sort(&sc, Order::Creative, &cx, false, false);
        run(&mut menu, &plan);
        assert_eq!(
            items(&menu),
            vec![
                ("dirt".into(), 30),
                ("stone".into(), 64),
                ("apple".into(), 5),
                ("diamond".into(), 3),
                (String::new(), 0),
                (String::new(), 0),
                (String::new(), 0)
            ]
        );
    }

    #[test]
    fn other_orders() {
        let (creative, raw) = cx_parts();
        let cx = Ordering_ { creative: &creative, raw: &raw, start: None, end: None };
        let base = vec![st("apple", 5), st("dirt", 3), st("stone", 64), st("dirt", 64), st("diamond", 1)];
        for (order, want) in [
            (Order::Alphabet, vec!["apple", "diamond", "dirt", "dirt", "stone"]),
            (Order::RawId, vec!["stone", "diamond", "dirt", "dirt", "apple"]),
            (Order::Quantity, vec!["dirt", "dirt", "stone", "apple", "diamond"]),
        ] {
            let mut menu = base.clone();
            let plan = plan_sort(&scope(menu.clone(), 0), order, &cx, false, false);
            run(&mut menu, &plan);
            let got: Vec<String> = menu.iter().flatten().map(|s| s.name.clone()).collect();
            assert_eq!(got, want, "{order:?}");
        }
    }

    #[test]
    fn start_and_end_overrides() {
        let (creative, raw) = cx_parts();
        let start: HashMap<String, usize> = [("minecraft:diamond".to_string(), 0)].into();
        let end: HashMap<String, usize> = [("minecraft:dirt".to_string(), 0)].into();
        let cx = Ordering_ { creative: &creative, raw: &raw, start: Some(&start), end: Some(&end) };
        let mut menu = vec![st("dirt", 1), st("apple", 1), st("diamond", 1), st("stone", 1)];
        let plan = plan_sort(&scope(menu.clone(), 0), Order::Creative, &cx, false, false);
        run(&mut menu, &plan);
        let got: Vec<String> = menu.iter().flatten().map(|s| s.name.clone()).collect();
        assert_eq!(got, vec!["diamond", "stone", "apple", "dirt"]);
    }

    #[test]
    fn equal_items_of_different_counts_sort_without_losing_any() {
        let (creative, raw) = cx_parts();
        let cx = Ordering_ { creative: &creative, raw: &raw, start: None, end: None };
        let mut menu = vec![st("stone", 64), st("dirt", 64), st("stone", 64), st("dirt", 64), st("stone", 64)];
        let plan = plan_sort(&scope(menu.clone(), 0), Order::Creative, &cx, false, false);
        run(&mut menu, &plan);
        let got: Vec<String> = menu.iter().flatten().map(|s| s.name.clone()).collect();
        assert_eq!(got, vec!["dirt", "dirt", "stone", "stone", "stone"]);
        assert_eq!(menu.iter().flatten().map(|s| s.count).sum::<u32>(), 320);
    }

    #[test]
    fn many_random_layouts_keep_every_item() {
        let (creative, raw) = cx_parts();
        let cx = Ordering_ { creative: &creative, raw: &raw, start: None, end: None };
        let names = ["dirt", "stone", "apple", "diamond"];
        let mut seed: u64 = 12345;
        for _ in 0..300 {
            let mut menu = Vec::new();
            for _ in 0..27 {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let r = (seed >> 33) as usize;
                menu.push(if r % 3 == 0 { None } else { st(names[r % 4], 1 + (r / 7 % 64) as u32) });
            }
            let total = |m: &[Slot], n: &str| m.iter().flatten().filter(|s| s.name == n).map(|s| s.count).sum::<u32>();
            let before: Vec<u32> = names.iter().map(|n| total(&menu, n)).collect();
            for order in [Order::Creative, Order::Quantity, Order::Alphabet, Order::RawId] {
                let mut m = menu.clone();
                let plan = plan_sort(&scope(m.clone(), 5), order, &cx, false, false);
                let mut full = vec![None; 5];
                full.extend(m.drain(..));
                run(&mut full, &plan);
                let m: Vec<Slot> = full[5..].to_vec();
                let after: Vec<u32> = names.iter().map(|n| total(&m, n)).collect();
                assert_eq!(before, after, "{order:?}");
                // Sorted: re-planning the result needs no permutation clicks.
                let again = plan_sort(&scope(m.clone(), 0), order, &cx, false, false);
                assert!(again.is_empty(), "{order:?} not stable: {again:?}");
            }
        }
    }

    #[test]
    fn fill_tops_up_partial_stacks_only() {
        let origin = scope(vec![st("dirt", 40), st("stone", 10), st("apple", 3)], 3);
        let other = scope(vec![st("dirt", 50), None, st("stone", 64)], 0);
        let mut menu: Vec<Slot> = other.stacks.iter().cloned().chain(origin.stacks.iter().cloned()).collect();
        let plan = plan_fill(&origin, &other, false);
        run(&mut menu, &plan);
        assert_eq!(
            items(&menu),
            vec![
                ("dirt".into(), 64),
                (String::new(), 0),
                ("stone".into(), 64),
                ("dirt".into(), 26),
                ("stone".into(), 10),
                ("apple".into(), 3)
            ]
        );
    }

    #[test]
    fn transfer_and_restock() {
        let origin = scope(vec![st("dirt", 40), st("stone", 10), st("apple", 3)], 3);
        let other = scope(vec![st("dirt", 50), None, None], 0);
        // Restock: only what the other side holds.
        let mut menu: Vec<Slot> = other.stacks.iter().cloned().chain(origin.stacks.iter().cloned()).collect();
        let none = HashSet::new();
        let plan = plan_transfer(&origin, &other, Some((false, &none)), true, false);
        run(&mut menu, &plan);
        assert_eq!(
            items(&menu),
            vec![
                ("dirt".into(), 64),
                ("dirt".into(), 26),
                (String::new(), 0),
                (String::new(), 0),
                ("stone".into(), 10),
                ("apple".into(), 3)
            ]
        );
        // Transfer: everything that fits, last slot first.
        let mut menu: Vec<Slot> = other.stacks.iter().cloned().chain(origin.stacks.iter().cloned()).collect();
        let plan = plan_transfer(&origin, &other, None, true, false);
        run(&mut menu, &plan);
        assert_eq!(
            items(&menu),
            vec![
                ("dirt".into(), 64),
                ("apple".into(), 3),
                ("stone".into(), 10),
                ("dirt".into(), 26),
                (String::new(), 0),
                (String::new(), 0)
            ]
        );
    }

    #[test]
    fn creative_index_prefers_same_components() {
        let comps: &[(&str, &str)] = &[("minecraft:potion_contents", "{potion:\"minecraft:water\"}")];
        let comps2: &[(&str, &str)] = &[("minecraft:potion_contents", "{potion:\"minecraft:swiftness\"}")];
        let index = CreativeIndex::new(vec![("minecraft:potion", comps), ("minecraft:potion", comps2)]);
        let mut s = Stack { item: "minecraft:potion".into(), count: 1, max: 1, ..Default::default() };
        s.comps = vec![("minecraft:potion_contents".into(), "{potion:\"minecraft:water\"}".into())];
        assert_eq!(index.position(&s), 0);
        s.comps.clear();
        assert_eq!(index.position(&s), 1);
    }

    #[test]
    fn hsb_matches_java() {
        let [h, s, b] = hsb(0xFF0000);
        assert!((h - 0.0).abs() < 1e-6 && (s - 1.0).abs() < 1e-6 && (b - 1.0).abs() < 1e-6);
        let [h, _, _] = hsb(0x00FF00);
        assert!((h - 1.0 / 3.0).abs() < 1e-6);
    }
}
