// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 TerminalMC
// Ported from ClientSort by TerminalMC (https://github.com/TerminalMC/ClientSort), Apache-2.0:
// the options of its config (Config.Options) with their defaults, on Horizon's mod page.

//! The mod's page on Options > Mods: the original's options, with its own lang keys. The lists
//! (start and end items, type match tags) and the per-inventory policies are text, which the page
//! can't edit: they live in the mod's data files and in the in-screen editor and `/clientsort`.

use crate::logic::Order;
use crate::policy::Op;
use mod_api::*;

/// Where the hotbar goes (`HotbarScope`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotbarScope {
    Hotbar,
    Inventory,
    None,
}

/// Where the armour and off-hand slots go (`ExtraSlotScope`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtraScope {
    Extra,
    Hotbar,
    Inventory,
    None,
}

/// The interaction sounds to choose from (the original takes any sound id).
pub const SOUNDS: [&str; 8] = [
    "minecraft:block.note_block.xylophone",
    "minecraft:block.note_block.pling",
    "minecraft:block.note_block.bell",
    "minecraft:block.note_block.harp",
    "minecraft:block.note_block.hat",
    "minecraft:block.note_block.chime",
    "minecraft:ui.button.click",
    "minecraft:entity.item.pickup",
];

/// The options, as the hooks read them.
#[derive(Clone, Debug)]
pub struct Options {
    pub interaction_interval: u32,
    pub auto_delay_player: u32,
    pub auto_delay_container: u32,
    pub hotbar: HotbarScope,
    pub extra: ExtraScope,
    pub bundles_right_click: bool,
    pub transfer_reverse: bool,
    pub orders: [Order; 4],
    pub use_start: bool,
    pub use_end: bool,
    pub always_by_type: bool,
    pub play_sort: bool,
    pub play_other: bool,
    pub sound: &'static str,
    pub sound_interval: u32,
    pub pitch_min: f32,
    pub pitch_max: f32,
    pub volume: f32,
    pub overlap: bool,
    pub show_buttons: bool,
    pub tooltips: bool,
    pub anchor_left: bool,
    pub justify_top_left: bool,
    pub horizontal: bool,
    pub button_ops: [Option<Op>; 4],
    pub offset: (i32, i32),
}

impl Default for Options {
    fn default() -> Self {
        Options {
            interaction_interval: 10,
            auto_delay_player: 2,
            auto_delay_container: 2,
            hotbar: HotbarScope::Hotbar,
            extra: ExtraScope::None,
            bundles_right_click: false,
            transfer_reverse: true,
            orders: [Order::Creative, Order::Quantity, Order::Alphabet, Order::RawId],
            use_start: true,
            use_end: true,
            always_by_type: false,
            play_sort: false,
            play_other: false,
            sound: SOUNDS[0],
            sound_interval: 1,
            pitch_min: 0.5,
            pitch_max: 2.0,
            volume: 0.2,
            overlap: true,
            show_buttons: true,
            tooltips: false,
            anchor_left: false,
            justify_top_left: true,
            horizontal: false,
            button_ops: [Some(Op::Sort), Some(Op::Fill), Some(Op::Match), Some(Op::Transfer)],
            offset: (-4, 0),
        }
    }
}

const ORDER_NAMES: [&str; 5] = [
    "sortOrder.clientsort.none",
    "sortOrder.clientsort.creative",
    "sortOrder.clientsort.quantity",
    "sortOrder.clientsort.alphabet",
    "sortOrder.clientsort.rawId",
];

const BUTTON_NAMES: [&str; 5] = [
    "triggerButton.clientsort.SORT",
    "triggerButton.clientsort.STACK_FILL",
    "triggerButton.clientsort.MATCH_TRANSFER",
    "triggerButton.clientsort.TRANSFER",
    "triggerButton.clientsort.NONE",
];

fn specs() -> Vec<SettingSpec> {
    let d = Options::default();
    let toggle = |k: &str, label: &str, v: bool, tip: Option<&str>| {
        let s = SettingSpec::toggle(k, label, v);
        match tip {
            Some(t) => s.tooltip(t),
            None => s,
        }
    };
    let mut v = vec![
        SettingSpec::range("interaction_interval", "option.clientsort.interactionInterval", 0.0, 1000.0, 1.0, 10.0)
            .tooltip("option.clientsort.interactionInterval.tooltip"),
        SettingSpec::range("auto_op_delay_player", "option.clientsort.autoOpDelayPlayer", 0.0, 100.0, 1.0, 2.0)
            .tooltip("option.clientsort.autoOpDelayPlayer.tooltip"),
        SettingSpec::range("auto_op_delay_container", "option.clientsort.autoOpDelayContainer", 0.0, 100.0, 1.0, 2.0)
            .tooltip("option.clientsort.autoOpDelayContainer.tooltip"),
        SettingSpec::choice(
            "hotbar_scope",
            "option.clientsort.hotbarScope",
            ["hotbarScope.clientsort.HOTBAR", "hotbarScope.clientsort.INVENTORY", "hotbarScope.clientsort.NONE"],
            0,
        ),
        SettingSpec::choice(
            "extra_slot_scope",
            "option.clientsort.extraSlotScope",
            [
                "extraSlotScope.clientsort.EXTRA",
                "extraSlotScope.clientsort.HOTBAR",
                "extraSlotScope.clientsort.INVENTORY",
                "extraSlotScope.clientsort.NONE",
            ],
            3,
        ),
        toggle(
            "bundles_use_right_click",
            "option.clientsort.bundlesUseRightClick",
            d.bundles_right_click,
            Some("option.clientsort.bundlesUseRightClick.tooltip"),
        ),
        toggle(
            "transfer_reverse_order",
            "option.clientsort.transferReverseOrder",
            d.transfer_reverse,
            Some("option.clientsort.transferReverseOrder.tooltip"),
        ),
    ];
    for (key, label, def) in [
        ("sort_order", "option.clientsort.sortOrder", Order::Creative),
        ("shift_sort_order", "option.clientsort.shiftSortOrder", Order::Quantity),
        ("ctrl_sort_order", "option.clientsort.ctrlSortOrder", Order::Alphabet),
        ("alt_sort_order", "option.clientsort.altSortOrder", Order::RawId),
    ] {
        v.push(SettingSpec::choice(key, label, ORDER_NAMES, def.index()));
    }
    v.extend([
        toggle("use_start_overrides", "option.clientsort.useStartOverrides", true, Some("clientsort.setting.start.tooltip")),
        toggle("use_end_overrides", "option.clientsort.useEndOverrides", true, Some("clientsort.setting.end.tooltip")),
        toggle(
            "always_match_by_type",
            "option.clientsort.alwaysMatchByType",
            false,
            Some("option.clientsort.alwaysMatchByType.tooltip"),
        ),
        toggle("play_sound_sort", "option.clientsort.playSoundSort", false, Some("option.clientsort.playSoundSort.tooltip")),
        toggle("play_sound_other", "option.clientsort.playSoundOther", false, Some("option.clientsort.playSoundOther.tooltip")),
        SettingSpec::choice(
            "interaction_sound",
            "option.clientsort.interactionSound",
            [
                "clientsort.sound.xylophone",
                "clientsort.sound.pling",
                "clientsort.sound.bell",
                "clientsort.sound.harp",
                "clientsort.sound.hat",
                "clientsort.sound.chime",
                "clientsort.sound.click",
                "clientsort.sound.pickup",
            ],
            0,
        ),
        SettingSpec::range("sound_interval", "option.clientsort.soundInterval", 0.0, 1000.0, 1.0, 1.0)
            .tooltip("option.clientsort.soundInterval.tooltip"),
        SettingSpec::range("sound_pitch_min", "option.clientsort.soundPitchMin", 0.5, 2.0, 0.05, 0.5)
            .tooltip("option.clientsort.soundPitchMin.tooltip"),
        SettingSpec::range("sound_pitch_max", "option.clientsort.soundPitchMax", 0.5, 2.0, 0.05, 2.0)
            .tooltip("option.clientsort.soundPitchMax.tooltip"),
        SettingSpec::range("sound_volume", "option.clientsort.soundVolume", 0.0, 1.0, 0.05, 0.2),
        toggle("allow_sound_overlap", "option.clientsort.allowSoundOverlap", true, Some("option.clientsort.allowSoundOverlap.tooltip")),
        toggle("show_buttons", "option.clientsort.showButtons", true, Some("option.clientsort.showButtons.tooltip")),
        toggle(
            "show_button_tooltips",
            "option.clientsort.showButtonTooltips",
            false,
            Some("option.clientsort.showButtonTooltips.tooltip"),
        ),
        toggle("anchor_buttons_left", "option.clientsort.anchorButtonsLeft", false, Some("option.clientsort.anchorButtonsLeft.tooltip")),
        toggle(
            "justify_buttons_top_left",
            "option.clientsort.justifyButtonsTopLeft",
            true,
            Some("option.clientsort.justifyButtonsTopLeft.tooltip"),
        ),
        toggle("buttons_horizontal", "option.clientsort.buttonsHorizontal", false, Some("option.clientsort.buttonsHorizontal.tooltip")),
    ]);
    for (key, label, def) in [
        ("first_button_op", "option.clientsort.firstButtonOp", 0),
        ("second_button_op", "option.clientsort.secondButtonOp", 1),
        ("third_button_op", "option.clientsort.thirdButtonOp", 2),
        ("fourth_button_op", "option.clientsort.fourthButtonOp", 3),
    ] {
        v.push(SettingSpec::choice(key, label, BUTTON_NAMES, def));
    }
    v.push(
        SettingSpec::range("layout_offset_x", "option.clientsort.layoutOffset.x", -500.0, 500.0, 1.0, -4.0)
            .tooltip("option.clientsort.layoutDefaults.tooltip"),
    );
    v.push(
        SettingSpec::range("layout_offset_y", "option.clientsort.layoutOffset.y", -500.0, 500.0, 1.0, 0.0)
            .tooltip("option.clientsort.layoutDefaults.tooltip"),
    );
    v
}

pub fn register(r: &mut dyn Registrar) {
    for spec in specs() {
        let _ = r.register_setting(spec);
    }
}

fn num(host: &dyn ClientHost, key: &str, def: f64, lo: f64, hi: f64) -> f64 {
    host.setting_f64(key).filter(|v| v.is_finite()).unwrap_or(def).clamp(lo, hi)
}

/// Reads the options; anything unset is its default.
pub fn read(host: &dyn ClientHost) -> Options {
    let d = Options::default();
    let b = |k: &str, def: bool| host.setting_bool(k).unwrap_or(def);
    let c = |k: &str| host.setting_choice(k).map(|v| v as usize);
    let order = |k: &str, def: Order| c(k).map_or(def, Order::from_index);
    let mut button_ops = d.button_ops;
    for (i, k) in ["first_button_op", "second_button_op", "third_button_op", "fourth_button_op"].iter().enumerate() {
        if let Some(v) = c(k) {
            button_ops[i] = Op::from_index(v);
        }
    }
    // Each operation once (`validateUniqueOp`): a repeat is dropped.
    for i in 1..4 {
        if button_ops[i].is_some() && button_ops[..i].contains(&button_ops[i]) {
            button_ops[i] = None;
        }
    }
    let pitch_min = num(host, "sound_pitch_min", 0.5, 0.5, 2.0) as f32;
    let pitch_max = (num(host, "sound_pitch_max", 2.0, 0.5, 2.0) as f32).max(pitch_min);
    Options {
        interaction_interval: num(host, "interaction_interval", 10.0, 0.0, 1000.0) as u32,
        auto_delay_player: num(host, "auto_op_delay_player", 2.0, 0.0, 100.0) as u32,
        auto_delay_container: num(host, "auto_op_delay_container", 2.0, 0.0, 100.0) as u32,
        hotbar: match c("hotbar_scope") {
            Some(1) => HotbarScope::Inventory,
            Some(2) => HotbarScope::None,
            _ => HotbarScope::Hotbar,
        },
        extra: match c("extra_slot_scope") {
            Some(0) => ExtraScope::Extra,
            Some(1) => ExtraScope::Hotbar,
            Some(2) => ExtraScope::Inventory,
            _ => ExtraScope::None,
        },
        bundles_right_click: b("bundles_use_right_click", d.bundles_right_click),
        transfer_reverse: b("transfer_reverse_order", d.transfer_reverse),
        orders: [
            order("sort_order", Order::Creative),
            order("shift_sort_order", Order::Quantity),
            order("ctrl_sort_order", Order::Alphabet),
            order("alt_sort_order", Order::RawId),
        ],
        use_start: b("use_start_overrides", true),
        use_end: b("use_end_overrides", true),
        always_by_type: b("always_match_by_type", false),
        play_sort: b("play_sound_sort", false),
        play_other: b("play_sound_other", false),
        sound: c("interaction_sound").and_then(|i| SOUNDS.get(i).copied()).unwrap_or(SOUNDS[0]),
        sound_interval: num(host, "sound_interval", 1.0, 0.0, 1000.0) as u32,
        pitch_min,
        pitch_max,
        volume: num(host, "sound_volume", 0.2, 0.0, 1.0) as f32,
        overlap: b("allow_sound_overlap", true),
        show_buttons: b("show_buttons", true),
        tooltips: b("show_button_tooltips", false),
        anchor_left: b("anchor_buttons_left", false),
        justify_top_left: b("justify_buttons_top_left", true),
        horizontal: b("buttons_horizontal", false),
        button_ops,
        offset: (
            num(host, "layout_offset_x", -4.0, -500.0, 500.0).round() as i32,
            num(host, "layout_offset_y", 0.0, -500.0, 500.0).round() as i32,
        ),
    }
}
