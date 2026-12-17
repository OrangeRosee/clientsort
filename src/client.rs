// SPDX-License-Identifier: Apache-2.0
// Copyright 2021 Evan Steinkerchner (Roundaround)
// Copyright 2022 Siphalor
// Copyright 2026 TerminalMC
// The button and editor parts come from Roundaround's Inventory Management (MIT, see NOTICE).
// Ported from ClientSort by TerminalMC (https://github.com/TerminalMC/ClientSort), Apache-2.0:
// the trigger buttons and their layout (TriggerButtonManager, TriggerButton), the keybinds
// (KeybindManager), the scopes (ContainerScreenHelper, SingleUseOperator), the paced clicks
// (InteractionManager), the sounds (SoundManager) and the editor (EditorScreen).

//! The client half: it reads the open container screen's menu, draws the buttons beside it,
//! takes their clicks and the keys, plans an operation with `logic` and sends its clicks a few a
//! tick, as the original's client operator does.

use crate::logic::{self, Click, CreativeIndex, Order, Scope, Stack};
use crate::policy::{Op, Policies, Policy, Use, PLAYER};
use crate::settings::{self, ExtraScope, HotbarScope, Options};
use crate::tables;
use mod_api::*;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

pub const MOD_ID: &str = "clientsort_hmod";
const W: f32 = 13.0;
const H: f32 = 13.0;
const SPACING: f32 = 1.0;

/// The mod's key mappings: id, label, default key.
pub const KEYS: [(&str, &str, &str); 6] = [
    ("sort", "key.clientsort.op.sort", "key.keyboard.unknown"),
    ("stack_fill", "key.clientsort.op.stackFill", "key.keyboard.unknown"),
    ("match_transfer", "key.clientsort.op.matchTransfer", "key.keyboard.unknown"),
    ("transfer", "key.clientsort.op.transfer", "key.keyboard.unknown"),
    ("edit", "key.clientsort.edit", "key.keyboard.unknown"),
    ("cancel_auto", "key.clientsort.cancelAuto", "key.keyboard.unknown"),
];

pub fn register_keys(r: &mut dyn Registrar) {
    for (id, label, key) in KEYS {
        r.register_key_mapping(
            KeyRegistration::new(id, key).label(label).category("key.category.clientsort.main").context(KeyConflictContext::Gui),
        );
    }
}

/// Which inventory of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Player,
    Container,
}

/// The slots that work together (`Scope`): the player's main inventory, hotbar or extra slots, or
/// one run of a container's slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScopeKey {
    Invalid,
    Main,
    Hotbar,
    Extra,
    Container(u32),
}

/// Where an operation starts: a slot (a key over it) or one side's buttons.
#[derive(Clone, Copy, Debug)]
enum Origin {
    Slot(usize),
    Side(Side),
}

#[derive(Clone, Copy, Debug)]
struct Request {
    op: Op,
    origin: Origin,
    order: Order,
    /// From the other side into this one (an auto operation's reverse direction).
    reverse: bool,
}

/// A drawn button, for the mouse hooks.
#[derive(Clone, Debug)]
struct Btn {
    side: Side,
    op: Op,
    rect: [f32; 4],
    /// Where it would be with no offset: the offset is its position minus this.
    base: [f32; 2],
    /// Shown outside the editor (`Use::KeyButton`).
    shown: bool,
    /// The operation is allowed here.
    allowed: bool,
}

/// The in-screen editor (the original's `EditorScreen`), on the open screen itself.
#[derive(Clone, Debug)]
struct Edit {
    side: Side,
    dragging: Option<(Side, [f32; 2])>,
    /// The policies when the editor opened, for "Undo Changes".
    before: Policies,
}

/// One control of the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Control {
    Done,
    Auto,
    AutoReverse,
    OffsetType,
    MoveToDefault,
    ToggleVisibility,
    ToggleIgnore,
    SplitTitle,
    Undo,
}

const CONTROLS: [Control; 9] = [
    Control::Done,
    Control::Auto,
    Control::AutoReverse,
    Control::OffsetType,
    Control::MoveToDefault,
    Control::ToggleVisibility,
    Control::ToggleIgnore,
    Control::SplitTitle,
    Control::Undo,
];

/// The interaction sounds of one operation (`SoundManager`).
#[derive(Default)]
struct Sounds {
    total: u32,
    played: u32,
    last_ms: u64,
    last: Option<SoundRef>,
}

/// The start and end lists and the type match tags (`startOverrideItems`, `endOverrideItems`,
/// `typeMatchTags`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lists {
    pub start: Vec<String>,
    pub end: Vec<String>,
    pub tags: Vec<String>,
}

impl Default for Lists {
    fn default() -> Self {
        Lists {
            start: Vec::new(),
            end: Vec::new(),
            tags: vec!["enchantable/weapon".into(), "enchantable/mining".into(), "enchantable/armor".into()],
        }
    }
}

impl Lists {
    fn to_text(&self) -> String {
        format!(
            "# ClientSort lists: item and tag ids, comma-separated\nstart={}\nend={}\ntype_match_tags={}\n",
            self.start.join(","),
            self.end.join(","),
            self.tags.join(",")
        )
    }

    fn from_text(text: &str) -> Lists {
        let mut l = Lists::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let items: Vec<String> = v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            match k.trim() {
                "start" => l.start = items,
                "end" => l.end = items,
                "type_match_tags" => l.tags = items,
                _ => {}
            }
        }
        l
    }
}

#[derive(Default)]
pub struct ClientState {
    loaded: bool,
    policies: Policies,
    lists: Lists,
    creative: Option<CreativeIndex>,
    raw: HashMap<String, i32>,
    opts: Options,
    /// The mod's mappings' keys, by mapping id.
    binds: HashMap<String, (String, u32)>,
    requests: VecDeque<Request>,
    queue: VecDeque<Click>,
    /// Milliseconds of clicking allowed and not used yet (`interactionInterval`).
    allowance: f64,
    sounds: Sounds,
    /// The screen the queue belongs to: menu id, title, slot count.
    screen: Option<(Option<String>, Option<String>, usize)>,
    /// Auto operations waiting: ticks left, side, operation, reverse.
    autos: Vec<(u32, Side, Op, bool)>,
    layout: Vec<Btn>,
    controls: Vec<(Control, [f32; 4])>,
    edit: Option<Edit>,
    /// Which slots accept any item, for the current screen (`Slot.mayPlace(LIGHT)`).
    accepts: Option<(usize, Vec<bool>)>,
    tick: u64,
    /// A mouse button whose press the mod took: its drags and release are taken too, or the
    /// game would treat the release as a click outside the window and throw the cursor's stack.
    swallow: Option<i32>,
}

fn lock(m: &std::sync::Mutex<ClientState>) -> std::sync::MutexGuard<'_, ClientState> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------- files

fn read_file(host: &dyn Host, name: &str) -> Option<String> {
    let path = ConfigPath::new(name).ok()?;
    let bytes = host.data_files().read(&path).ok()?;
    String::from_utf8(bytes).ok()
}

fn write_file(host: &dyn Host, name: &str, text: &str) {
    if let Ok(path) = ConfigPath::new(name) {
        let _ = host.data_files().write(&path, text.as_bytes());
    }
}

impl ClientState {
    fn load(&mut self, host: &dyn Host) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        self.policies = match read_file(host, "policies.txt") {
            Some(t) => Policies::from_text(&t),
            None => Policies::default(),
        };
        self.lists = match read_file(host, "lists.txt") {
            Some(t) => Lists::from_text(&t),
            None => Lists::default(),
        };
        // Write them out so the player can find and edit them.
        self.save_policies(host);
        self.save_lists(host);
    }

    fn save_policies(&self, host: &dyn Host) {
        write_file(host, "policies.txt", &self.policies.to_text());
    }

    fn save_lists(&self, host: &dyn Host) {
        write_file(host, "lists.txt", &self.lists.to_text());
    }

    fn reload(&mut self, host: &dyn Host) {
        self.loaded = false;
        self.load(host);
    }
}

// ---------------------------------------------------------------- reading the menu

/// The canonical text of an NBT value, as `cs_tables.py` writes the creative tab's components.
fn sig(tag: &Tag, out: &mut String) {
    use std::fmt::Write;
    match tag {
        Tag::End => {}
        Tag::Byte(v) => {
            let _ = write!(out, "{v}");
        }
        Tag::Short(v) => {
            let _ = write!(out, "{v}");
        }
        Tag::Int(v) => {
            let _ = write!(out, "{v}");
        }
        Tag::Long(v) => {
            let _ = write!(out, "{v}");
        }
        Tag::Float(bits) => float(f64::from(f32::from_bits(*bits)), out),
        Tag::Double(bits) => float(f64::from_bits(*bits), out),
        Tag::ByteArray(v) => {
            out.push('[');
            for (i, b) in v.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{}", *b as i8);
            }
            out.push(']');
        }
        Tag::IntArray(v) => {
            out.push('[');
            for (i, b) in v.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{b}");
            }
            out.push(']');
        }
        Tag::LongArray(v) => {
            out.push('[');
            for (i, b) in v.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{b}");
            }
            out.push(']');
        }
        Tag::String(s) => {
            out.push('"');
            for c in s.to_string_lossy().chars() {
                if c == '"' || c == '\\' {
                    out.push('\\');
                }
                out.push(c);
            }
            out.push('"');
        }
        Tag::List(v) => {
            out.push('[');
            for (i, t) in v.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                sig(t, out);
            }
            out.push(']');
        }
        Tag::Compound(m) => {
            let mut entries: Vec<(String, &Tag)> = m.iter().map(|(k, v)| (k.to_string_lossy(), v)).collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            out.push('{');
            for (i, (k, v)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(k);
                out.push(':');
                sig(v, out);
            }
            out.push('}');
        }
    }
}

fn float(v: f64, out: &mut String) {
    use std::fmt::Write;
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 1e15 {
        let _ = write!(out, "{}", v as i64);
    } else {
        let _ = write!(out, "{v}");
    }
}

fn int_of(tag: &Tag) -> Option<i64> {
    match tag {
        Tag::Byte(v) => Some(i64::from(*v)),
        Tag::Short(v) => Some(i64::from(*v)),
        Tag::Int(v) => Some(i64::from(*v)),
        Tag::Long(v) => Some(*v),
        Tag::Compound(m) => m.iter().find(|(k, _)| k.to_string_lossy() == "rgb").and_then(|(_, v)| int_of(v)),
        _ => None,
    }
}

/// What sorting looks at of a game stack.
fn to_stack(host: &dyn ClientHost, stack: &ItemStack, bundles: Option<TagKey>) -> Stack {
    let key = stack.item();
    let item = key.id(host);
    let mut comps: Vec<(String, String)> = Vec::new();
    let mut raw: HashMap<String, &Tag> = HashMap::new();
    if let Some(c) = stack.components() {
        for (k, v) in c.as_nbt().iter() {
            let name = k.to_string_lossy();
            let mut s = String::new();
            sig(v, &mut s);
            raw.insert(name.clone(), v);
            comps.push((name, s));
        }
    }
    comps.sort();
    let max = raw
        .get("minecraft:max_stack_size")
        .and_then(|t| int_of(t))
        .map(|v| v.clamp(1, 99) as u32)
        .or_else(|| host.max_stack_size(key))
        .unwrap_or(64)
        .max(1);
    let dyeable = host.item_default_component(key, "minecraft:dyed_color").is_some();
    let color = if dyeable {
        Some(raw.get("minecraft:dyed_color").and_then(|t| int_of(t)).map_or(0xA06540, |v| (v as u32) & 0xFF_FFFF))
    } else {
        None
    };
    let bundle = bundles.is_some_and(|t| host.tags().is_in_tag(key, t) == Some(true));
    Stack {
        custom_name: raw.contains_key("minecraft:custom_name"),
        name: host.hover_name(stack),
        item,
        count: stack.count(),
        max,
        comps,
        color,
        damage: stack.damage(),
        bundle,
    }
}

/// The open menu, read once.
struct View {
    menu: MenuRef,
    kinds: Vec<MenuSlotKind>,
    boxes: Vec<Option<[f32; 4]>>,
    accepts: Vec<bool>,
}

fn container_kind(k: &MenuSlotKind) -> bool {
    matches!(k, MenuSlotKind::Storage | MenuSlotKind::CraftingGrid | MenuSlotKind::Other)
}

impl ClientState {
    fn view(&mut self, host: &dyn ClientHost) -> Option<View> {
        let menu = host.screen_menu()?;
        let n = menu.slot_count(host)?;
        let kinds = menu.slot_kinds(host)?;
        if kinds.len() != n {
            return None;
        }
        let boxes = menu.slot_boxes(host).unwrap_or_default();
        let accepts = match &self.accepts {
            Some((count, a)) if *count == n => a.clone(),
            _ => {
                let light = Identifier::parse("minecraft:light").ok().and_then(|id| host.item_key(&id)).map(ItemStack::of);
                let a: Vec<bool> = (0..n)
                    .map(|i| match &light {
                        Some(l) => menu.slot_holds(host, i, l).is_none_or(|c| c > 0),
                        None => true,
                    })
                    .collect();
                self.accepts = Some((n, a.clone()));
                a
            }
        };
        Some(View { menu, kinds, boxes, accepts })
    }
}

impl View {
    /// Each slot's scope (`ContainerScreenHelper.getScope`, with the slot groups of
    /// `getSlotGroups` numbered for the container's).
    fn scopes(&self, o: &Options) -> Vec<ScopeKey> {
        let mut group = 0u32;
        let mut prev: Option<MenuSlotKind> = None;
        self.kinds
            .iter()
            .enumerate()
            .map(|(i, k)| {
                let key = match k {
                    MenuSlotKind::Player(p) => {
                        prev = None;
                        let p = *p;
                        if p >= 36 {
                            // Armour accepts no light, as in the original; the off hand does.
                            match o.extra {
                                ExtraScope::None => ScopeKey::Invalid,
                                ExtraScope::Extra => ScopeKey::Extra,
                                ExtraScope::Inventory => ScopeKey::Main,
                                ExtraScope::Hotbar => match o.hotbar {
                                    HotbarScope::Hotbar => ScopeKey::Hotbar,
                                    HotbarScope::Inventory => ScopeKey::Main,
                                    HotbarScope::None => ScopeKey::Invalid,
                                },
                            }
                        } else if p < 9 {
                            match o.hotbar {
                                HotbarScope::Hotbar => ScopeKey::Hotbar,
                                HotbarScope::Inventory => ScopeKey::Main,
                                HotbarScope::None => ScopeKey::Invalid,
                            }
                        } else {
                            ScopeKey::Main
                        }
                    }
                    k if container_kind(k) => {
                        if prev.as_ref() != Some(k) {
                            group += 1;
                        }
                        prev = Some(*k);
                        ScopeKey::Container(group)
                    }
                    _ => {
                        prev = None;
                        ScopeKey::Invalid
                    }
                };
                if self.accepts.get(i).copied().unwrap_or(true) { key } else { ScopeKey::Invalid }
            })
            .collect()
    }

    fn side_of(&self, i: usize) -> Side {
        match self.kinds.get(i) {
            Some(MenuSlotKind::Player(_)) => Side::Player,
            _ => Side::Container,
        }
    }

    /// A slot's index in its own inventory, as policies name ignored slots.
    fn index_in_inventory(&self, i: usize) -> usize {
        match self.kinds.get(i) {
            Some(MenuSlotKind::Player(p)) => *p as usize,
            _ => i,
        }
    }

    /// The side's slots that buttons work on and are placed by (`getLargestSlotGroup`).
    fn largest(&self, scopes: &[ScopeKey], side: Side) -> Vec<usize> {
        let mut groups: Vec<(ScopeKey, Vec<usize>)> = Vec::new();
        for (i, s) in scopes.iter().enumerate() {
            let want = match side {
                Side::Player => *s == ScopeKey::Main,
                Side::Container => matches!(s, ScopeKey::Container(_)),
            };
            if !want {
                continue;
            }
            match groups.iter_mut().find(|(k, _)| k == s) {
                Some((_, v)) => v.push(i),
                None => groups.push((*s, vec![i])),
            }
        }
        groups.into_iter().map(|(_, v)| v).fold(Vec::new(), |best, v| if v.len() > best.len() { v } else { best })
    }

    /// The slot buttons are placed by (`getReferenceSlot`): the top right one, or the top left.
    fn reference(&self, slots: &[usize], rect: [f32; 4], gui: [f32; 2], left: bool) -> Option<usize> {
        let mut best = None;
        let mut best_score = 0.0f64;
        for &i in slots {
            let Some(b) = self.boxes.get(i).copied().flatten() else { continue };
            let x = f64::from(((b[0] - rect[0]).clamp(0.0, gui[0])) / gui[0].max(1.0));
            let y = f64::from(((b[1] - rect[1]).clamp(0.0, gui[1])) / gui[1].max(1.0));
            let x = if left { 1.0 - x } else { x };
            let score = x * 0.8 + (1.0 - y) * 0.2;
            if score > best_score || best.is_none() {
                best = Some(i);
                best_score = score;
            }
        }
        best
    }
}

/// The screen's menu id and title: `None` menu for the player's own inventory.
fn screen_ids(host: &dyn ClientHost) -> Option<(Option<String>, Option<String>)> {
    let s = host.current_screen()?;
    if s.id != "inventory" {
        return None;
    }
    Some((s.menu.clone(), if s.menu.is_some() { host.screen_title() } else { None }))
}

fn policy_for<'a>(p: &'a Policies, side: Side, menu: Option<&str>, title: Option<&str>) -> Option<&'a Policy> {
    match side {
        Side::Player => p.find(PLAYER, None),
        Side::Container => p.find(menu?, title),
    }
}

fn spectator(host: &dyn ClientHost) -> bool {
    host.local_player().and_then(|p| p.is_spectator(host)).unwrap_or(false)
}

// ---------------------------------------------------------------- layout

impl ClientState {
    /// The buttons of both sides (`TriggerButtonManager.afterScreenInit`).
    fn layout(&self, v: &View, rect: [f32; 4], gui: [f32; 2], menu: Option<&str>, title: Option<&str>) -> Vec<Btn> {
        let o = &self.opts;
        let editing = self.edit.is_some();
        let scopes = v.scopes(o);
        let mut ops: Vec<Op> = o.button_ops.iter().flatten().copied().collect();
        if !o.justify_top_left {
            ops.reverse();
        }
        let mut out = Vec::new();
        for side in [Side::Container, Side::Player] {
            if side == Side::Container && menu.is_none() {
                continue;
            }
            let slots = v.largest(&scopes, side);
            let Some(r) = v.reference(&slots, rect, gui, o.anchor_left) else { continue };
            let Some(rb) = v.boxes.get(r).copied().flatten() else { continue };
            let policy = policy_for(&self.policies, side, menu, title);
            let other = match side {
                Side::Player => Side::Container,
                Side::Container => Side::Player,
            };
            let other_policy = policy_for(&self.policies, other, menu, title);
            let other_exists = other == Side::Player || menu.is_some();
            let offset = policy.and_then(|p| p.offset).unwrap_or(o.offset);
            let from_slot = policy.is_some_and(|p| p.from_slot);
            let anchor_x = if from_slot {
                rb[0] + if o.anchor_left { -W } else { 16.0 }
            } else {
                rect[0] + if o.anchor_left { 0.0 } else { rect[2] }
            };
            let rel_y = (rb[1] - rect[1]).max(0.0);
            let mut index = 0.0f32;
            for &op in &ops {
                let allowed = policy.is_none_or(|p| p.get(op).allowed())
                    && (!op.directional() || other_policy.is_none_or(|p| p.get(op).allowed()));
                let mut shown = o.show_buttons && policy.is_some_and(|p| p.get(op).button());
                if op.directional() {
                    shown = shown && other_exists && other_policy.is_some_and(|p| p.get(op).button());
                }
                if !editing && (!allowed || !shown) {
                    continue;
                }
                let (sx, sy) = if o.horizontal { (1.0, 0.0) } else { (0.0, 1.0) };
                let sign = if o.justify_top_left { 1.0 } else { -1.0 };
                let shift = [sx * (W + SPACING) * index * sign, sy * (H + SPACING) * index * sign];
                index += 1.0;
                let base = [anchor_x + shift[0], rect[1] + rel_y + shift[1]];
                let x = (base[0] + offset.0 as f32).clamp(0.0, (gui[0] - W).max(0.0));
                let y = (base[1] + offset.1 as f32).clamp(0.0, (gui[1] - H).max(0.0));
                out.push(Btn { side, op, rect: [x, y, W, H], base, shown, allowed });
            }
        }
        out
    }
}

fn inside(r: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[1] >= r[1] && p[0] < r[0] + r[2] && p[1] < r[1] + r[3]
}

fn sprite_name(b: &Btn, hovered: bool, active: bool) -> String {
    let dir = if b.side == Side::Player { "up" } else { "down" };
    let base = match b.op {
        Op::Sort => "sort".to_string(),
        Op::Fill => format!("stack_fill_{dir}"),
        Op::Match => format!("match_transfer_{dir}"),
        Op::Transfer => format!("transfer_{dir}"),
    };
    let state = if !active {
        "_disabled"
    } else if hovered {
        "_highlighted"
    } else {
        ""
    };
    format!("{MOD_ID}:gui/sprites/widget/{base}{state}")
}

fn tr(key: &str) -> text::Text {
    text::Text::translate(key, Vec::new())
}

fn op_name(op: Option<Op>) -> text::Text {
    match op {
        Some(op) => tr(op.key()),
        None => tr("editor.clientsort.autoOp.none"),
    }
}

// ---------------------------------------------------------------- drawing

pub fn render(state: &std::sync::Mutex<ClientState>, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    let mut st = lock(state);
    st.layout.clear();
    st.controls.clear();
    if event.screen.id != "inventory" || spectator(host) {
        return;
    }
    let Some((menu, title)) = screen_ids(host) else { return };
    let Some(v) = st.view(host) else { return };
    let gui = event.draw.size();
    let rect = event.screen.rect;
    let mouse = event.screen.mouse;
    let buttons = st.layout(&v, rect, gui, menu.as_deref(), title.as_deref());
    let editing = st.edit.clone();
    let draw = &mut *event.draw;

    if let Some(edit) = &editing {
        // Ignored slots in red (`EditorScreen`), and the editor's header and controls.
        let o = st.opts.clone();
        let scopes = v.scopes(&o);
        for (i, b) in v.boxes.iter().enumerate() {
            let Some(b) = b else { continue };
            let side = v.side_of(i);
            let ignored = policy_for(&st.policies, side, menu.as_deref(), title.as_deref())
                .is_some_and(|p| p.ignored.contains(&v.index_in_inventory(i)));
            if ignored {
                draw.fill([b[0], b[1], 16.0, 16.0], 0x80FF0000);
            } else if scopes[i] == ScopeKey::Invalid {
                draw.fill([b[0], b[1], 16.0, 16.0], 0x40000000);
            }
        }
        let key = match edit.side {
            Side::Player => crate::policy::key(PLAYER, None),
            Side::Container => policy_for(&st.policies, Side::Container, menu.as_deref(), title.as_deref())
                .map(Policy::key)
                .unwrap_or_else(|| menu.clone().unwrap_or_default()),
        };
        let header = [
            tr("title.clientsort.positionEditor"),
            text::Text::translate("editor.clientsort.policyKey.current", vec![text::Text::literal(key)]),
        ];
        let mut y = 4.0;
        for line in header {
            let line = host.text_string(&line).unwrap_or_default();
            let w = draw.text_width(&line);
            draw.text(&line, [(gui[0] - w) / 2.0, y], 0xFFFFFFFF, true);
            y += 11.0;
        }
        for (i, k) in [1, 2, 3, 4, 5].iter().enumerate() {
            let t = tr(&format!("editor.clientsort.instructions.tooltip.{k}"));
            let t = host.text_string(&t).unwrap_or_default();
            let w = draw.text_width(&t);
            draw.text(&t, [(gui[0] - w) / 2.0, gui[1] - 12.0 - 10.0 * (4 - i) as f32], 0xFFDDDDDD, true);
        }
        let policy = match edit.side {
            Side::Player => st.policies.find(PLAYER, None).cloned(),
            Side::Container => policy_for(&st.policies, Side::Container, menu.as_deref(), title.as_deref()).cloned(),
        };
        let mut controls = Vec::new();
        let mut cy = 4.0;
        for c in CONTROLS {
            if c == Control::SplitTitle && (edit.side == Side::Player || title.is_none()) {
                continue;
            }
            let label = match c {
                Control::Done => tr("gui.done"),
                Control::Auto => tr("editor.clientsort.autoOp")
                    .append(text::Text::literal(": "))
                    .append(op_name(policy.as_ref().and_then(|p| p.auto))),
                Control::AutoReverse => tr("clientsort.editor.autoDirection").append(text::Text::literal(": ")).append(tr(
                    if policy.as_ref().is_some_and(|p| p.auto_other) {
                        "clientsort.editor.autoDirection.in"
                    } else {
                        "clientsort.editor.autoDirection.out"
                    },
                )),
                Control::OffsetType => tr("editor.clientsort.switchOffsetType").append(text::Text::literal(": ")).append(tr(
                    if policy.as_ref().is_some_and(|p| p.from_slot) {
                        "editor.clientsort.switchOffsetType.slot"
                    } else {
                        "editor.clientsort.switchOffsetType.edge"
                    },
                )),
                Control::MoveToDefault => tr("editor.clientsort.moveToDefault"),
                Control::ToggleVisibility => tr("editor.clientsort.toggleVisibility"),
                Control::ToggleIgnore => tr("editor.clientsort.toggleIgnoreSlots"),
                Control::SplitTitle => tr("editor.clientsort.splitPolicyTitle"),
                Control::Undo => tr("editor.clientsort.undoChanges"),
            };
            let r = [4.0, cy, 120.0, 18.0];
            let _ = draw.widget_button(r, &label, inside(r, mouse), true);
            controls.push((c, r));
            cy += 20.0;
        }
        st.controls = controls;
    }

    let tooltips = st.opts.tooltips;
    let mut tip: Option<Vec<text::Text>> = None;
    for b in &buttons {
        let hovered = inside(b.rect, mouse);
        let active = editing.is_none() || b.shown;
        let name = sprite_name(b, hovered, active);
        if !draw.sprite(&name, [0.0, 0.0, W, H], b.rect, None) {
            draw.fill(b.rect, if hovered { 0xFF8B8B8B } else { 0xFF5A5A5A });
        }
        if editing.is_some() && !b.allowed {
            // The original's red line through a button whose operation is off.
            draw.fill([b.rect[0], b.rect[1] + (H / 2.0).floor(), W, 1.0], 0xFFFF0000);
        }
        if editing.as_ref().is_some_and(|e| e.side == b.side) {
            draw.fill([b.rect[0], b.rect[1] + H, W, 1.0], 0xFFFFFF00);
        }
        if hovered {
            if editing.is_some() {
                let on = |v: bool| tr(if v { "editor.clientsort.enabled" } else { "editor.clientsort.disabled" });
                tip = Some(vec![tr(b.op.key()), text::Text::translate("editor.clientsort.visibility", vec![on(b.shown)]), text::Text::translate("editor.clientsort.operation", vec![on(b.allowed)])]);
            } else if tooltips {
                tip = Some(vec![tr(b.op.key())]);
            }
        }
    }
    if let Some(t) = tip {
        let _ = draw.gui_tooltip(&t, mouse);
    }
    st.layout = buttons;
}

// ---------------------------------------------------------------- input

fn mouse_key(button: i32) -> String {
    match button {
        0 => "key.mouse.left".into(),
        1 => "key.mouse.right".into(),
        2 => "key.mouse.middle".into(),
        n => format!("key.mouse.{}", n + 1),
    }
}

const SHIFT: u32 = 1;
const CTRL: u32 = 2;
const ALT: u32 = 4;

impl ClientState {
    fn order_for(&self, modifiers: u32) -> Order {
        let o = &self.opts.orders;
        if modifiers & SHIFT != 0 {
            o[1]
        } else if modifiers & CTRL != 0 {
            o[2]
        } else if modifiers & ALT != 0 {
            o[3]
        } else {
            o[0]
        }
    }

    /// The mapping bound to `key`, with its modifiers held.
    fn bound(&self, key: &str, modifiers: u32) -> Option<&str> {
        self.binds
            .iter()
            .find(|(_, (k, m))| k == key && (*m & modifiers) == *m)
            .map(|(id, _)| id.as_str())
    }

    fn handle_key(&mut self, host: &dyn ClientHost, key: &str, modifiers: u32) -> bool {
        let Some(id) = self.bound(key, modifiers).map(str::to_string) else { return false };
        match id.as_str() {
            "edit" => {
                self.toggle_edit(host, Side::Container);
                true
            }
            "cancel_auto" => {
                self.autos.clear();
                false
            }
            _ => {
                if self.edit.is_some() {
                    return false;
                }
                let op = match id.as_str() {
                    "sort" => Op::Sort,
                    "stack_fill" => Op::Fill,
                    "match_transfer" => Op::Match,
                    "transfer" => Op::Transfer,
                    _ => return false,
                };
                let Some(menu) = host.screen_menu() else { return false };
                let Some(slot) = menu.hovered_slot(host) else { return false };
                // A key works only where its policy lets it (`useSortKeybind` and the others).
                let Some((m, t)) = screen_ids(host) else { return false };
                let side = match self.view(host) {
                    Some(v) => v.side_of(slot),
                    None => return false,
                };
                if policy_for(&self.policies, side, m.as_deref(), t.as_deref()).is_some_and(|p| !p.get(op).allowed()) {
                    return false;
                }
                let order = self.order_for(modifiers);
                self.requests.push_back(Request { op, origin: Origin::Slot(slot), order, reverse: false });
                true
            }
        }
    }

    fn toggle_edit(&mut self, host: &dyn ClientHost, side: Side) {
        if self.edit.is_some() {
            self.edit = None;
            self.save_policies(host);
        } else {
            let side = if side == Side::Container && screen_ids(host).is_some_and(|(m, _)| m.is_none()) { Side::Player } else { side };
            self.edit = Some(Edit { side, dragging: None, before: self.policies.clone() });
        }
    }

    /// The policy the editor changes for `side`.
    fn edit_policy(&mut self, host: &dyn ClientHost, side: Side) -> Option<&mut Policy> {
        let (menu, title) = screen_ids(host)?;
        Some(match side {
            Side::Player => self.policies.edit(PLAYER, None),
            Side::Container => self.policies.edit(&menu?, title.as_deref()),
        })
    }
}

pub fn mouse_pressed(state: &std::sync::Mutex<ClientState>, host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    let flow = mouse_pressed_inner(state, host, event);
    if matches!(flow, Flow::Cancel) {
        lock(state).swallow = Some(event.button);
    }
    flow
}

fn mouse_pressed_inner(state: &std::sync::Mutex<ClientState>, host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    if event.screen.id != "inventory" {
        return Flow::Continue;
    }
    let mut st = lock(state);
    let mouse = event.screen.mouse;
    let button = event.button;
    let shift = event.modifiers & SHIFT != 0;
    if st.edit.is_some() {
        // Editor controls.
        if button == 0 {
            if let Some((c, _)) = st.controls.iter().find(|(_, r)| inside(*r, mouse)).copied() {
                st.control(host, c);
                host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click"), 0);
                event.cancelled = true;
                return Flow::Cancel;
            }
        }
        if let Some(b) = st.layout.iter().find(|b| inside(b.rect, mouse)).cloned() {
            if let Some(e) = st.edit.as_mut() {
                e.side = b.side;
            }
            if button == 0 {
                let grab = [mouse[0] - b.rect[0], mouse[1] - b.rect[1]];
                if let Some(e) = st.edit.as_mut() {
                    e.dragging = Some((b.side, grab));
                }
            } else if button == 1 {
                if let Some(p) = st.edit_policy(host, b.side) {
                    let u = p.ops[b.op.index()];
                    p.ops[b.op.index()] = if shift {
                        if u.allowed() { Use::None } else { Use::KeyButton }
                    } else {
                        match u {
                            Use::KeyButton => Use::Key,
                            _ => Use::KeyButton,
                        }
                    };
                }
                st.save_policies(host);
            }
            event.cancelled = true;
            return Flow::Cancel;
        }
        // A slot: ignore it or stop ignoring it.
        if button == 0 {
            if let Some(menu) = host.screen_menu() {
                if let Some(slot) = menu.hovered_slot(host) {
                    if let Some(v) = st.view(host) {
                        let side = v.side_of(slot);
                        let idx = v.index_in_inventory(slot);
                        if let Some(p) = st.edit_policy(host, side) {
                            if !p.ignored.remove(&idx) {
                                p.ignored.insert(idx);
                            }
                        }
                        if let Some(e) = st.edit.as_mut() {
                            e.side = side;
                        }
                        st.save_policies(host);
                    }
                }
            }
        }
        // Nothing else happens in the editor.
        event.cancelled = true;
        return Flow::Cancel;
    }
    // A button: left runs it, right opens the editor on its side.
    if let Some(b) = st.layout.iter().find(|b| inside(b.rect, mouse)).cloned() {
        if button == 0 && (!st.queue.is_empty() || !st.requests.is_empty()) {
            // The last operation is still clicking: the cursor may hold its stack.
        } else if button == 0 {
            let order = st.order_for(event.modifiers);
            st.requests.push_back(Request { op: b.op, origin: Origin::Side(b.side), order, reverse: false });
            host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click"), 0);
        } else if button == 1 {
            st.toggle_edit(host, b.side);
        }
        event.cancelled = true;
        return Flow::Cancel;
    }
    if st.handle_key(host, &mouse_key(button), event.modifiers) {
        event.cancelled = true;
        return Flow::Cancel;
    }
    Flow::Continue
}

pub fn mouse_dragged(state: &std::sync::Mutex<ClientState>, host: &dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
    let mut st = lock(state);
    let Some((side, grab)) = st.edit.as_ref().and_then(|e| e.dragging) else {
        if st.swallow == Some(event.button) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        return Flow::Continue;
    };
    let mouse = event.screen.mouse;
    // The dragged side's first button sets the offset; the others follow it.
    let Some(b) = st.layout.iter().find(|b| b.side == side).cloned() else { return Flow::Continue };
    let x = (mouse[0] - grab[0]).round();
    let y = (mouse[1] - grab[1]).round();
    let off = ((x - b.base[0]) as i32, (y - b.base[1]) as i32);
    if let Some(p) = st.edit_policy(host, side) {
        p.offset = Some(off);
    }
    event.cancelled = true;
    Flow::Cancel
}

pub fn mouse_released(state: &std::sync::Mutex<ClientState>, host: &dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
    let mut st = lock(state);
    let swallowed = st.swallow == Some(event.button);
    if swallowed {
        st.swallow = None;
    }
    let Some(e) = st.edit.as_mut() else {
        if swallowed {
            event.cancelled = true;
            return Flow::Cancel;
        }
        return Flow::Continue;
    };
    if e.dragging.take().is_some() {
        st.save_policies(host);
    }
    event.cancelled = true;
    Flow::Cancel
}

pub fn key_pressed(state: &std::sync::Mutex<ClientState>, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
    if event.screen.id != "inventory" {
        return Flow::Continue;
    }
    let mut st = lock(state);
    if let Some(side) = st.edit.as_ref().map(|e| e.side) {
        let step = if event.modifiers & SHIFT != 0 { 10 } else { 1 };
        let delta = match event.key {
            "key.keyboard.escape" => {
                st.toggle_edit(host, side);
                event.cancelled = true;
                return Flow::Cancel;
            }
            "key.keyboard.left" => Some((-step, 0)),
            "key.keyboard.right" => Some((step, 0)),
            "key.keyboard.up" => Some((0, -step)),
            "key.keyboard.down" => Some((0, step)),
            _ => None,
        };
        if let Some((dx, dy)) = delta {
            let def = st.opts.offset;
            if let Some(p) = st.edit_policy(host, side) {
                let (x, y) = p.offset.unwrap_or(def);
                p.offset = Some((x + dx, y + dy));
            }
            st.save_policies(host);
            event.cancelled = true;
            return Flow::Cancel;
        }
    }
    if event.repeat {
        return Flow::Continue;
    }
    if st.handle_key(host, event.key, event.modifiers) {
        event.cancelled = true;
        return Flow::Cancel;
    }
    Flow::Continue
}

impl ClientState {
    fn control(&mut self, host: &dyn ClientHost, c: Control) {
        let Some(side) = self.edit.as_ref().map(|e| e.side) else { return };
        let def = self.opts.offset;
        match c {
            Control::Done => {
                self.toggle_edit(host, side);
                return;
            }
            Control::Undo => {
                if let Some(e) = &self.edit {
                    self.policies = e.before.clone();
                }
            }
            Control::SplitTitle => {
                if let Some((Some(menu), Some(title))) = screen_ids(host) {
                    self.policies.split_title(&menu, &title);
                }
            }
            Control::ToggleIgnore => {
                let all: Option<BTreeSet<usize>> = self.view(host).map(|v| {
                    let o = self.opts.clone();
                    let scopes = v.scopes(&o);
                    (0..v.kinds.len())
                        .filter(|&i| v.side_of(i) == side && scopes[i] != ScopeKey::Invalid)
                        .map(|i| v.index_in_inventory(i))
                        .collect()
                });
                if let (Some(all), Some(p)) = (all, self.edit_policy(host, side)) {
                    p.ignored = if p.ignored.is_empty() { all } else { BTreeSet::new() };
                }
            }
            _ => {
                if let Some(p) = self.edit_policy(host, side) {
                    match c {
                        Control::Auto => {
                            p.auto = match p.auto {
                                None => Some(Op::Sort),
                                Some(Op::Sort) => Some(Op::Fill),
                                Some(Op::Fill) => Some(Op::Match),
                                Some(Op::Match) => Some(Op::Transfer),
                                Some(Op::Transfer) => None,
                            }
                        }
                        Control::AutoReverse => p.auto_other = !p.auto_other,
                        Control::OffsetType => p.from_slot = !p.from_slot,
                        Control::MoveToDefault => p.offset = None,
                        Control::ToggleVisibility => {
                            let any = p.ops.iter().any(|u| u.button());
                            for u in p.ops.iter_mut() {
                                if u.allowed() {
                                    *u = if any { Use::Key } else { Use::KeyButton };
                                }
                            }
                        }
                        _ => {}
                    }
                    let _ = def;
                }
            }
        }
        self.save_policies(host);
    }
}

// ---------------------------------------------------------------- the tick

impl ClientState {
    fn refresh_binds(&mut self, host: &dyn ClientHost) {
        self.binds = host
            .all_keybinds()
            .into_iter()
            .filter(|b| b.owner == MOD_ID && b.key != "key.keyboard.unknown")
            .map(|b| (b.id, (b.key, b.modifiers)))
            .collect();
    }

    fn ordering_parts(&mut self) {
        if self.creative.is_none() {
            self.creative = Some(CreativeIndex::new(tables::CREATIVE.iter().copied()));
            self.raw = tables::RAW_IDS.iter().enumerate().map(|(i, s)| (s.to_string(), i as i32)).collect();
        }
    }
}

pub fn tick(state: &std::sync::Mutex<ClientState>, host: &mut dyn ClientHost) {
    let mut st = lock(state);
    st.tick += 1;
    st.opts = settings::read(&*host);
    st.load(&*host);
    if st.tick % 20 == 1 {
        st.refresh_binds(&*host);
    }
    let ids = screen_ids(&*host);
    let Some((menu_id, title)) = ids.filter(|_| host.screen_menu().is_some() && !spectator(&*host)) else {
        if st.screen.is_some() || !st.queue.is_empty() {
            st.screen = None;
            st.queue.clear();
            st.requests.clear();
            st.autos.clear();
            st.accepts = None;
            if st.edit.take().is_some() {
                st.save_policies(&*host);
            }
        }
        return;
    };
    let count = host.screen_menu().and_then(|m| m.slot_count(&*host)).unwrap_or(0);
    let key = (menu_id.clone(), title.clone(), count);
    if st.screen.as_ref() != Some(&key) {
        // A new screen: forget the last one's work and schedule its auto operations.
        st.screen = Some(key);
        st.queue.clear();
        st.requests.clear();
        st.accepts = None;
        st.autos.clear();
        if st.edit.take().is_some() {
            st.save_policies(&*host);
        }
        for side in [Side::Container, Side::Player] {
            if side == Side::Container && menu_id.is_none() {
                continue;
            }
            if let Some(p) = policy_for(&st.policies, side, menu_id.as_deref(), title.as_deref()) {
                if let Some(op) = p.auto {
                    if p.get(op).allowed() {
                        let delay = if side == Side::Player { st.opts.auto_delay_player } else { st.opts.auto_delay_container };
                        let reverse = op.directional() && p.auto_other;
                        st.autos.push((delay, side, op, reverse));
                    }
                }
            }
        }
    }
    // Auto operations, unless the cancel key is held.
    let cancel = st.binds.get("cancel_auto").map(|(k, _)| k.clone());
    let mut due = Vec::new();
    st.autos.retain_mut(|a| {
        if a.0 == 0 {
            due.push(*a);
            false
        } else {
            a.0 -= 1;
            true
        }
    });
    for (_, side, op, reverse) in due {
        if cancel.as_deref().is_some_and(|k| host.is_key_down(k)) {
            continue;
        }
        let order = st.opts.orders[0];
        st.requests.push_back(Request { op, origin: Origin::Side(side), order, reverse });
    }
    // The next operation starts once the last one's clicks are sent (`clientOpQueue`).
    if st.queue.is_empty() {
        if let Some(req) = st.requests.pop_front() {
            st.plan(&*host, req, menu_id.as_deref(), title.as_deref());
        }
    }
    st.send(host);
}

impl ClientState {
    /// The slots of the scope `origin` is in, as the original's `collectSlots`.
    fn scope_of(&self, host: &dyn ClientHost, v: &View, scopes: &[ScopeKey], origin: usize, menu: Option<&str>, title: Option<&str>, bundles: Option<TagKey>) -> Scope {
        let key = scopes[origin];
        let mut scope = Scope::default();
        if key == ScopeKey::Invalid {
            return scope;
        }
        let side = v.side_of(origin);
        let ignored = policy_for(&self.policies, side, menu, title).map(|p| p.ignored.clone()).unwrap_or_default();
        for (i, s) in scopes.iter().enumerate() {
            if *s != key || ignored.contains(&v.index_in_inventory(i)) {
                continue;
            }
            let stack = v.menu.slot(host, i).flatten();
            let cap = stack.as_ref().and_then(|s| v.menu.slot_holds(host, i, s)).unwrap_or(99).max(1);
            scope.slots.push(i);
            scope.caps.push(cap);
            scope.stacks.push(stack.map(|s| to_stack(host, &s, bundles)));
        }
        scope
    }

    fn plan(&mut self, host: &dyn ClientHost, req: Request, menu: Option<&str>, title: Option<&str>) {
        let Some(v) = self.view(host) else { return };
        // The clicks assume an empty cursor.
        if v.menu.carried(host).flatten().is_some() {
            return;
        }
        let o = self.opts.clone();
        let scopes = v.scopes(&o);
        let gui_rect = [0.0, 0.0, 1.0, 1.0];
        let reference = |side: Side| {
            let slots = v.largest(&scopes, side);
            v.reference(&slots, gui_rect, [1e6, 1e6], o.anchor_left).or_else(|| slots.first().copied())
        };
        let mut origin = match req.origin {
            Origin::Slot(i) => i,
            Origin::Side(s) => match reference(s) {
                Some(i) => i,
                None => return,
            },
        };
        if origin >= scopes.len() || scopes[origin] == ScopeKey::Invalid {
            return;
        }
        let mut side = v.side_of(origin);
        if menu.is_none() && side == Side::Container && req.op.directional() {
            return;
        }
        if req.reverse {
            side = match side {
                Side::Player => Side::Container,
                Side::Container => Side::Player,
            };
            match reference(side) {
                Some(i) => origin = i,
                None => return,
            }
        }
        if policy_for(&self.policies, side, menu, title).is_some_and(|p| !p.get(req.op).allowed()) {
            return;
        }
        let bundles = Identifier::parse("minecraft:bundles").ok().and_then(|id| host.tags().key(&id));
        let origin_scope = self.scope_of(host, &v, &scopes, origin, menu, title, bundles);
        let other_scope = if req.op.directional() {
            let other = match side {
                Side::Player => Side::Container,
                Side::Container => Side::Player,
            };
            if other == Side::Container && menu.is_none() {
                return;
            }
            match reference(other) {
                Some(i) => self.scope_of(host, &v, &scopes, i, menu, title, bundles),
                None => return,
            }
        } else {
            Scope::default()
        };
        self.ordering_parts();
        let clicks = match req.op {
            Op::Sort => {
                let start: HashMap<String, usize> = self.lists.start.iter().enumerate().map(|(i, s)| (s.clone(), i)).collect();
                let end: HashMap<String, usize> = self.lists.end.iter().enumerate().map(|(i, s)| (s.clone(), i)).collect();
                let Some(creative) = self.creative.as_ref() else { return };
                let cx = logic::Ordering_ {
                    creative,
                    raw: &self.raw,
                    start: o.use_start.then_some(&start),
                    end: o.use_end.then_some(&end),
                };
                logic::plan_sort(&origin_scope, req.order, &cx, o.play_sort, o.bundles_right_click)
            }
            Op::Fill => logic::plan_fill(&origin_scope, &other_scope, o.play_other),
            Op::Match => {
                let items = self.type_match_items(host);
                logic::plan_transfer(&origin_scope, &other_scope, Some((o.always_by_type, &items)), o.transfer_reverse, o.play_other)
            }
            Op::Transfer => logic::plan_transfer(&origin_scope, &other_scope, None, o.transfer_reverse, o.play_other),
        };
        self.sounds = Sounds { total: clicks.iter().filter(|c| c.sound).count() as u32, ..Default::default() };
        self.allowance = 0.0;
        self.queue.extend(clicks);
    }

    /// The items of the type match tags (`typeMatchItemCache`).
    fn type_match_items(&self, host: &dyn ClientHost) -> HashSet<String> {
        let mut out = HashSet::new();
        for t in &self.lists.tags {
            let name = if t.contains(':') { t.clone() } else { format!("minecraft:{t}") };
            let Some(key) = Identifier::parse(&name).ok().and_then(|id| host.tags().key(&id)) else { continue };
            for item in host.tags().items(key).unwrap_or_default() {
                out.insert(item.id(host));
            }
        }
        out
    }

    /// Sends the clicks the interval allows this tick (`InteractionManager`).
    fn send(&mut self, host: &mut dyn ClientHost) {
        if self.queue.is_empty() {
            return;
        }
        let Some(menu) = host.screen_menu() else {
            self.queue.clear();
            return;
        };
        let interval = f64::from(self.opts.interaction_interval);
        let n = if interval <= 0.0 {
            self.queue.len()
        } else {
            self.allowance = (self.allowance + 50.0).min(interval.max(50.0) * 2.0);
            let n = (self.allowance / interval).floor() as usize;
            self.allowance -= n as f64 * interval;
            n
        };
        let clicks: Vec<Click> = (0..n).filter_map(|_| self.queue.pop_front()).collect();
        if clicks.is_empty() {
            return;
        }
        let batch: Vec<MenuClick> = clicks
            .iter()
            .map(|c| MenuClick::Pickup {
                slot: Some(c.slot),
                button: if c.button == 1 { MouseButton::Right } else { MouseButton::Left },
            })
            .collect();
        if !menu.click(host, &batch) {
            self.queue.clear();
            return;
        }
        for c in clicks.iter().filter(|c| c.sound) {
            self.play(&*host, c);
        }
    }

    /// One interaction sound, its pitch rising through the operation (`SoundManager.play`).
    fn play(&mut self, host: &dyn ClientHost, _c: &Click) {
        let now = host.millis();
        let o = &self.opts;
        let s = &mut self.sounds;
        s.played += 1;
        if s.last_ms != 0 && now.saturating_sub(s.last_ms) < u64::from(o.sound_interval) {
            return;
        }
        s.last_ms = now;
        let t = if s.total > 1 { (s.played - 1) as f32 / (s.total - 1) as f32 } else { 0.0 };
        let pitch = o.pitch_min + (o.pitch_max - o.pitch_min) * t.clamp(0.0, 1.0);
        if !o.overlap {
            if let Some(prev) = s.last.take() {
                prev.stop(host);
            }
        }
        s.last = host.play_local_sound(&SoundPlay::ui(o.sound).with_pitch(pitch).with_volume(o.volume), 0);
    }
}

// ---------------------------------------------------------------- commands

pub const COMMANDS: [&str; 13] = [
    "clientsort reload",
    "clientsort start add <item:text>",
    "clientsort start remove <item:text>",
    "clientsort start clear",
    "clientsort start list",
    "clientsort end add <item:text>",
    "clientsort end remove <item:text>",
    "clientsort end clear",
    "clientsort end list",
    "clientsort tags add <tag:text>",
    "clientsort tags remove <tag:text>",
    "clientsort tags clear",
    "clientsort tags list",
];

pub fn command(state: &std::sync::Mutex<ClientState>, host: &mut dyn ClientHost, line: &str) -> bool {
    let mut words = line.split_whitespace();
    if words.next() != Some("clientsort") {
        return false;
    }
    let mut st = lock(state);
    st.load(&*host);
    let reply = match (words.next(), words.next()) {
        (Some("reload"), _) => {
            st.reload(&*host);
            text::Text::translate("clientsort.command.reloaded", Vec::new())
        }
        (Some(list @ ("start" | "end" | "tags")), Some(action)) => {
            let value: String = words.collect::<Vec<_>>().join(" ");
            let value = value.trim().to_string();
            let items = match list {
                "start" => &mut st.lists.start,
                "end" => &mut st.lists.end,
                _ => &mut st.lists.tags,
            };
            let reply = match action {
                "add" if !value.is_empty() => {
                    if !items.contains(&value) {
                        items.push(value.clone());
                    }
                    text::Text::translate("clientsort.command.added", vec![text::Text::literal(value)])
                }
                "remove" if !value.is_empty() => {
                    items.retain(|v| *v != value);
                    text::Text::translate("clientsort.command.removed", vec![text::Text::literal(value)])
                }
                "clear" => {
                    items.clear();
                    text::Text::translate("clientsort.command.cleared", Vec::new())
                }
                "list" => text::Text::literal(if items.is_empty() { "-".to_string() } else { items.join(", ") }),
                _ => return false,
            };
            st.save_lists(&*host);
            reply
        }
        _ => return false,
    };
    drop(st);
    let _ = host.chat_line(text::Text::literal("[ClientSort] ").append(reply));
    true
}

/// The client commands' usages.
pub fn command_usages() -> Vec<Command> {
    COMMANDS.iter().map(|u| Command::new(u)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_round_trip() {
        let l = Lists { start: vec!["minecraft:diamond".into()], end: vec![], tags: vec!["enchantable/armor".into()] };
        assert_eq!(Lists::from_text(&l.to_text()), l);
    }
}
