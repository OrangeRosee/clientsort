// SPDX-License-Identifier: Apache-2.0
// Copyright 2021 Evan Steinkerchner (Roundaround)
// Copyright 2022 Siphalor
// Copyright 2026 TerminalMC
// A port to Horizon of ClientSort by TerminalMC (https://github.com/TerminalMC/ClientSort),
// Apache License 2.0. The sort orders, the inventory operations, the policies, the button
// textures and the translations are TerminalMC's; this Rust code is a port of them.

//! ClientSort: sorting and moving items in inventories, from the client alone.
//!
//! `logic` plans an operation as slot clicks, `policy` says which operations each inventory
//! allows, `settings` is the mod's page on Options > Mods and `client` draws the buttons, reads
//! the keys and sends the clicks.
mod client;
mod logic;
mod policy;
mod settings;
mod tables;

use mod_api::*;
use std::sync::Mutex;

#[derive(Default)]
struct ClientSort {
    state: Mutex<client::ClientState>,
}

#[mod_api::horizon_mod]
impl Hooks for ClientSort {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        settings::register(r);
        client::register_keys(r);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        client::tick(&self.state, host);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        client::render(&self.state, host, event);
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        client::mouse_pressed(&self.state, host, event)
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        client::mouse_released(&self.state, host, event)
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        client::mouse_dragged(&self.state, host, event)
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        client::key_pressed(&self.state, host, event)
    }

    fn register_client_commands(&self, _host: &mut dyn ClientHost, event: &mut RegisterClientCommandsEvent<'_>) {
        event.commands.extend(client::command_usages());
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        if client::command(&self.state, host, event.command) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }
}
