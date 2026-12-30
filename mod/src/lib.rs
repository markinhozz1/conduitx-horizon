//! Horizon WASM entry point for Pipez (`pipez` 1.21.1+26.3).

mod network;
mod ui;
mod world_store;

use mod_api::{
    BlockMetadata, BlockPart, BlockStateProperty, BlocksEvent, ClientHost, ClientTickPostEvent,
    Command, CommandArgumentValue, CommandEvent, Flow, Hand, HandlerThread, Hooks, HostBlockStates,
    IPayloadContext, IPayloadHandler, InteractionResult, ItemKey, ItemPart, ItemStack, ItemsEvent,
    PayloadBytes, PayloadDeclaration, PayloadDirection, PayloadHandleError, PayloadId,
    PayloadProtocol, PlayerRef, RegisterClientCommandsEvent, RegisterCommandsEvent, Registrar,
    RegistrationContext, RenderShape, RunModCommandEvent, ScreenKeyPressedPreEvent,
    ScreenMouseButtonPressedPreEvent, ScreenRenderPostEvent, ServerHost, ServerStoppingEvent,
    ServerTickEvent, ServerTickPhase, Text, UseItemOnEvent, UseOnEvent, UseWithoutItemEvent,
    WorldLifecycleEvent, WorldPhase,
};
use network::update_pipe_and_neighbors;
use pipez_core::{
    Dir, FilterRule, MOD_VERSION, PipeData, PipeKind, PipeType, Upgrade,
    can_change_distribution_mode, can_change_filter, can_change_redstone_mode, hit_to_pipe_side,
};
use std::sync::{Arc, Mutex};
use ui::{
    ACT_ADD_FILTER_FROM_HAND, ACT_CYCLE_DIST, ACT_CYCLE_REDSTONE, ACT_REMOVE_FILTER,
    ACT_SELECT_TYPE, ACT_SWAP_UPGRADE, ACT_TOGGLE_FILTER_INVERT, ACT_TOGGLE_FILTER_MODE,
    ExtractSnapshot, PIPE_SCREEN_ID, compute_layout, decode_snapshot, draw_extract_screen,
    encode_snapshot, reset_client_ui, with_client_ui,
};

pub const ACTION_PAYLOAD_ID: &str = "conduitx:action";
pub const SYNC_PAYLOAD_ID: &str = "conduitx:sync";

static UPGRADE_KEYS: Mutex<Vec<(Upgrade, ItemKey)>> = Mutex::new(Vec::new());

#[derive(Default)]
struct Mod;
struct PipeBlockPart(PipeKind);
struct FilterToolItemPart;
struct ActionHandler;
struct SyncHandler;

fn dir_from_normal(n: [i32; 3]) -> Dir {
    match n {
        [0, -1, 0] => Dir::Down,
        [0, 1, 0] => Dir::Up,
        [0, 0, -1] => Dir::North,
        [0, 0, 1] => Dir::South,
        [-1, 0, 0] => Dir::West,
        _ => Dir::East,
    }
}

fn held_slot_and_stack(host: &dyn ServerHost, player: PlayerRef, hand: Hand) -> (Option<u32>, Option<ItemStack>) {
    let slot = match hand {
        Hand::Main => player.selected_slot(host).map(|s| s as u32),
        Hand::Off => Some(40),
    };
    let Some(s) = slot else {
        return (None, None);
    };
    let stack = player
        .inventory_slots(host)
        .and_then(|inv| inv.into_iter().find(|(idx, _)| *idx == s).map(|(_, st)| st));
    (Some(s), stack)
}

fn send_action(host: &dyn ClientHost, bytes: Vec<u8>) {
    let _ = host.queue_payload_to_server(
        &PayloadId(ACTION_PAYLOAD_ID.to_string()),
        PayloadBytes(bytes),
    );
}

fn send_sync(host: &mut dyn ServerHost, player_uuid: u128, snap: &ExtractSnapshot) {
    let Some(player) = host.player(player_uuid) else {
        return;
    };
    let bytes = encode_snapshot(snap);
    let _ = player.send_payload(
        host,
        &PayloadId(SYNC_PAYLOAD_ID.to_string()),
        PayloadBytes(bytes),
    );
}

fn build_snapshot(
    dim: &str,
    pos: [i32; 3],
    dir: Dir,
    data: &PipeData,
    active_ty: PipeType,
) -> ExtractSnapshot {
    let s = data.side(dir);
    let ch = &s.channels[active_ty.index()];
    ExtractSnapshot {
        dim: dim.to_string(),
        pos,
        dir,
        kind: data.kind,
        active_type: active_ty,
        upgrade: s.upgrade,
        redstone_mode: ch.redstone_mode,
        distribution: ch.distribution,
        filter_mode: ch.filter_mode,
        filters: ch.filters.clone(),
    }
}

fn encode_action_header(action: u8, dim: &str, pos: [i32; 3], dir: Dir, ty: PipeType) -> Vec<u8> {
    let mut buf = Vec::with_capacity(64);
    buf.push(action);
    buf.push(dir as u8);
    buf.push(ty as u8);
    buf.extend_from_slice(&pos[0].to_le_bytes());
    buf.extend_from_slice(&pos[1].to_le_bytes());
    buf.extend_from_slice(&pos[2].to_le_bytes());
    let db = dim.as_bytes();
    buf.push(db.len().min(255) as u8);
    buf.extend_from_slice(&db[..db.len().min(255)]);
    buf
}

fn decode_action(bytes: &[u8]) -> Option<(u8, Dir, PipeType, [i32; 3], String, &[u8])> {
    if bytes.len() < 16 {
        return None;
    }
    let action = bytes[0];
    let dir = Dir::from_index(bytes[1] as usize)?;
    let ty = PipeType::from_index(bytes[2] as usize)?;
    let x = i32::from_le_bytes([bytes[3], bytes[4], bytes[5], bytes[6]]);
    let y = i32::from_le_bytes([bytes[7], bytes[8], bytes[9], bytes[10]]);
    let z = i32::from_le_bytes([bytes[11], bytes[12], bytes[13], bytes[14]]);
    let dlen = bytes[15] as usize;
    if bytes.len() < 16 + dlen {
        return None;
    }
    let dim = std::str::from_utf8(&bytes[16..16 + dlen]).ok()?.to_string();
    Some((action, dir, ty, [x, y, z], dim, &bytes[16 + dlen..]))
}

fn drop_upgrade_if_any(host: &mut dyn ServerHost, player_uuid: u128, upgrade: Option<Upgrade>) {
    let Some(u) = upgrade else {
        return;
    };
    let key = {
        let g = UPGRADE_KEYS.lock().unwrap_or_else(|e| e.into_inner());
        g.iter().find(|(up, _)| *up == u).map(|(_, k)| *k)
    };
    let Some(key) = key else {
        return;
    };
    let Some(player) = host.player(player_uuid) else {
        return;
    };
    if let Some(stack) = ItemStack::new(key, 1) {
        let _ = player.give_stack(host, stack);
    }
}

fn handle_pipe_interaction(
    kind: PipeKind,
    host: &mut dyn ServerHost,
    player_uuid: u128,
    pos: [i32; 3],
    hit_location: [f64; 3],
    face_normal: [i32; 3],
    hand: Hand,
) -> Option<InteractionResult> {
    let actor = host.player(player_uuid)?;
    let lvl_ref = actor.level(host)?;
    let dim = actor
        .dimension(host)
        .map(|id| id.to_string())
        .unwrap_or_else(|| host.dimension().to_string());

    let (held_slot, held) = held_slot_and_stack(host, actor, hand);
    let held_id = held.as_ref().map(|s| s.item().id(host));
    let sneaking = actor.entity().is_shift_key_down(host).unwrap_or(false);

    let local_hit = [
        hit_location[0] - pos[0] as f64,
        hit_location[1] - pos[1] as f64,
        hit_location[2] - pos[2] as f64,
    ];

    let mut connected = [false; 6];
    if let Some(state) = lvl_ref.block_state(host, pos) {
        let rec = mod_api::BlockStateRecord::from(&state);
        for d in Dir::ALL {
            connected[d.index()] =
                host.block_states().property(rec, d.name()).ok().flatten() == Some("true");
        }
    }
    let clicked_side = hit_to_pipe_side(local_hit, connected);

    // 1. Wrench interaction (Shift + Right Click)
    if held_id.as_deref() == Some("conduitx:wrench") && sneaking {
        let mut data = world_store::get_or_init_pipe(&dim, pos, kind);
        if let Some(side) = clicked_side {
            let npos = side.step(pos);
            let same_pipe = network::block_kind_at(host, lvl_ref, npos) == Some(kind);
            if same_pipe {
                data.side_mut(side).disconnected = true;
            } else if data.side(side).extracting {
                let old_upg = data.side_mut(side).upgrade.take();
                data.side_mut(side).extracting = false;
                data.side_mut(side).disconnected = true;
                drop_upgrade_if_any(host, player_uuid, old_upg);
            } else {
                data.side_mut(side).extracting = true;
                data.side_mut(side).disconnected = false;
            }
        } else {
            let fdir = dir_from_normal(face_normal);
            let npos = fdir.step(pos);
            let same_pipe = network::block_kind_at(host, lvl_ref, npos) == Some(kind);
            if same_pipe {
                data.side_mut(fdir).disconnected = false;
                world_store::set_pipe_data(&dim, pos, data);
                let mut ndata = world_store::get_or_init_pipe(&dim, npos, kind);
                ndata.side_mut(fdir.opposite()).disconnected = false;
                world_store::set_pipe_data(&dim, npos, ndata);
                update_pipe_and_neighbors(host, &dim, lvl_ref, pos);
                return Some(InteractionResult::SuccessServer);
            } else {
                let old_upg = data.side_mut(fdir).upgrade.take();
                data.side_mut(fdir).extracting = false;
                data.side_mut(fdir).disconnected = false;
                drop_upgrade_if_any(host, player_uuid, old_upg);
            }
        }
        world_store::set_pipe_data(&dim, pos, data);
        update_pipe_and_neighbors(host, &dim, lvl_ref, pos);
        return Some(InteractionResult::SuccessServer);
    }

    // 2. Shift + Right Click with an Upgrade on an extracting side -> insert/swap
    if sneaking {
        if let (Some(side), Some(id)) = (clicked_side, held_id.as_deref()) {
            if let Some(new_upg) = Upgrade::from_item_id(id) {
                let mut data = world_store::get_or_init_pipe(&dim, pos, kind);
                if data.side(side).extracting {
                    let old_upg = data.side_mut(side).upgrade.replace(new_upg);
                    world_store::set_pipe_data(&dim, pos, data);
                    let creative = actor.has_infinite_materials(host).unwrap_or(false);
                    if !creative {
                        if let (Some(slot), Some(cur)) = (held_slot, held) {
                            let _ = actor.set_inventory_slot(host, slot, cur.shrink(1));
                        }
                    }
                    drop_upgrade_if_any(host, player_uuid, old_upg);
                    return Some(InteractionResult::SuccessServer);
                }
            }
        }
    }

    // 3. Right click an extracting side -> open Pipez Extract GUI
    if let Some(side) = clicked_side {
        if world_store::is_extracting(&dim, pos, side) {
            let data = world_store::get_or_init_pipe(&dim, pos, kind);
            let active_ty = kind.types()[0];
            let snap = build_snapshot(&dim, pos, side, &data, active_ty);
            send_sync(host, player_uuid, &snap);
            return Some(InteractionResult::SuccessServer);
        }
    }

    None
}

#[mod_api::horizon_part]
impl BlockPart for PipeBlockPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let hit_loc = [
            click.pos[0] as f64 + 0.5,
            click.pos[1] as f64 + 0.5,
            click.pos[2] as f64 + 0.5,
        ];
        handle_pipe_interaction(
            self.0,
            host,
            click.player,
            click.pos,
            hit_loc,
            click.hit.face,
            Hand::Main,
        )
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let hit_loc = [
            click.pos[0] as f64 + 0.5,
            click.pos[1] as f64 + 0.5,
            click.pos[2] as f64 + 0.5,
        ];
        handle_pipe_interaction(
            self.0,
            host,
            click.player,
            click.pos,
            hit_loc,
            click.hit.face,
            click.hand,
        )
    }
}

#[mod_api::horizon_part]
impl ItemPart for FilterToolItemPart {
    fn use_on(
        &self,
        side: mod_api::HostSide<'_>,
        _event: &mut UseOnEvent<'_>,
    ) -> Option<InteractionResult> {
        match side {
            mod_api::HostSide::Server(_) => Some(InteractionResult::SuccessServer),
            mod_api::HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }
}

impl IPayloadHandler for ActionHandler {
    fn handle(
        &self,
        payload: PayloadBytes,
        ctx: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let Some((action, dir, ty, pos, dim, rest)) = decode_action(&payload.0) else {
            return Ok(());
        };
        let Ok(player) = ctx.player() else {
            return Ok(());
        };
        let player_uuid = player.uuid();
        let Ok(host) = ctx.server_host() else {
            return Ok(());
        };
        let Some(lvl_ref) = host.level(&dim) else {
            return Ok(());
        };
        let Some(kind) = network::block_kind_at(host, lvl_ref, pos) else {
            return Ok(());
        };
        let mut data = world_store::get_or_init_pipe(&dim, pos, kind);
        if !data.side(dir).extracting {
            return Ok(());
        }
        let mut active_ty = if kind.supports(ty) {
            ty
        } else {
            kind.types()[0]
        };
        let s = data.side_mut(dir);
        let upg = s.upgrade;

        match action {
            ACT_SELECT_TYPE => {
                if kind.supports(ty) {
                    active_ty = ty;
                }
            }
            ACT_CYCLE_REDSTONE => {
                if can_change_redstone_mode(upg) {
                    let ch = &mut s.channels[active_ty.index()];
                    ch.redstone_mode = ch.redstone_mode.next();
                }
            }
            ACT_CYCLE_DIST => {
                if can_change_distribution_mode(upg) {
                    let ch = &mut s.channels[active_ty.index()];
                    ch.distribution = ch.distribution.next();
                }
            }
            ACT_TOGGLE_FILTER_MODE => {
                if can_change_filter(upg) && active_ty.has_filter() {
                    let ch = &mut s.channels[active_ty.index()];
                    ch.filter_mode = ch.filter_mode.toggle();
                }
            }
            ACT_SWAP_UPGRADE => {
                let old_upg = s.upgrade;
                let mut inserted = None;
                if let Some(player) = host.player(player_uuid) {
                    let (slot_opt, held_opt) = held_slot_and_stack(host, player, Hand::Main);
                    if let Some(held) = held_opt {
                        let hid = held.item().id(host);
                        if let Some(new_u) = Upgrade::from_item_id(&hid) {
                            inserted = Some(new_u);
                            if !player.has_infinite_materials(host).unwrap_or(false) {
                                if let Some(slot) = slot_opt {
                                    let _ = player.set_inventory_slot(host, slot, held.shrink(1));
                                }
                            }
                        }
                    }
                }
                s.upgrade = inserted;
                world_store::set_pipe_data(&dim, pos, data.clone());
                drop_upgrade_if_any(host, player_uuid, old_upg);
                let snap = build_snapshot(&dim, pos, dir, &data, active_ty);
                send_sync(host, player_uuid, &snap);
                return Ok(());
            }
            ACT_ADD_FILTER_FROM_HAND => {
                if can_change_filter(upg) && active_ty.has_filter() {
                    if let Some(player) = host.player(player_uuid) {
                        let (_, held_opt) = held_slot_and_stack(host, player, Hand::Main);
                        if let Some(held) = held_opt {
                            let hid = held.item().id(host);
                            let ch = &mut s.channels[active_ty.index()];
                            if !ch.filters.iter().any(|f| f.target == hid) && ch.filters.len() < 16
                            {
                                ch.filters.push(FilterRule {
                                    target: hid,
                                    destination: None,
                                    invert: false,
                                });
                            }
                        }
                    }
                }
            }
            ACT_REMOVE_FILTER => {
                if can_change_filter(upg) && !rest.is_empty() {
                    let idx = rest[0] as usize;
                    let ch = &mut s.channels[active_ty.index()];
                    if idx < ch.filters.len() {
                        ch.filters.remove(idx);
                    }
                }
            }
            ACT_TOGGLE_FILTER_INVERT => {
                if can_change_filter(upg) && !rest.is_empty() {
                    let idx = rest[0] as usize;
                    let ch = &mut s.channels[active_ty.index()];
                    if let Some(rule) = ch.filters.get_mut(idx) {
                        rule.invert = !rule.invert;
                    }
                }
            }
            _ => {}
        }

        world_store::set_pipe_data(&dim, pos, data.clone());
        let snap = build_snapshot(&dim, pos, dir, &data, active_ty);
        send_sync(host, player_uuid, &snap);
        Ok(())
    }
}

impl IPayloadHandler for SyncHandler {
    fn handle(
        &self,
        payload: PayloadBytes,
        _ctx: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if let Some(snap) = decode_snapshot(&payload.0) {
            with_client_ui(|ui| {
                ui.snapshot = Some(snap);
                ui.open_requested = true;
            });
        }
        Ok(())
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn blocks(&self, _: &RegistrationContext, event: &mut BlocksEvent<'_>) {
        for kind in PipeKind::ALL {
            let mut block = mod_api::Block::new(kind.path(), "minecraft:chorus_plant");
            block.properties.hardness = Some(0.5);
            block.properties.explosion_resistance = Some(0.5);
            block.properties.sounds = Some("minecraft:iron_block".to_string());
            block.properties.render_shape = Some(RenderShape::Model);
            block.properties.occludes = Some(false);
            block.thickness = Some(6.0);
            for ext in [
                "extract_north",
                "extract_east",
                "extract_south",
                "extract_west",
                "extract_up",
                "extract_down",
            ] {
                block
                    .state_properties
                    .insert(ext.to_string(), BlockStateProperty::Boolean);
                block
                    .default_state
                    .insert(ext.to_string(), "false".to_string());
            }
            event.blocks.push(block);
        }
    }

    fn items(&self, _: &RegistrationContext, event: &mut ItemsEvent<'_>) {
        for u in Upgrade::ALL {
            let name = format!("{}_upgrade", u.name());
            let mut item = mod_api::Item::new(&name, "minecraft:iron_ingot");
            item.max_stack_size = Some(64);
            event.items.push(item);
        }
        let mut wrench = mod_api::Item::new("wrench", "minecraft:iron_ingot");
        wrench.max_stack_size = Some(1);
        event.items.push(wrench);

        let mut tool = mod_api::Item::new("filter_destination_tool", "minecraft:iron_ingot");
        tool.max_stack_size = Some(1);
        event.items.push(tool);
    }

    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        for kind in PipeKind::ALL {
            let key = registrar.block_key(kind.id());
            registrar.block_part(key, PipeBlockPart(kind));
        }

        {
            let mut keys = UPGRADE_KEYS.lock().unwrap_or_else(|e| e.into_inner());
            keys.clear();
            for u in Upgrade::ALL {
                keys.push((u, registrar.item_key(u.item_id())));
            }
        }

        let tool_key = registrar.item_key("conduitx:filter_destination_tool");
        registrar.item_part(tool_key, FilterToolItemPart);

        registrar.add_payload(
            PayloadDeclaration::new(
                PayloadId(ACTION_PAYLOAD_ID.to_string()),
                "1".to_string(),
                PayloadProtocol::Play,
                PayloadDirection::ToServer,
                true,
                HandlerThread::Main,
            ),
            Some(Arc::new(ActionHandler)),
            None,
        );
        registrar.add_payload(
            PayloadDeclaration::new(
                PayloadId(SYNC_PAYLOAD_ID.to_string()),
                "1".to_string(),
                PayloadProtocol::Play,
                PayloadDirection::ToClient,
                true,
                HandlerThread::Main,
            ),
            None,
            Some(Arc::new(SyncHandler)),
        );
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(
            event.phase,
            ServerTickPhase::ServerTickEnd {
                world_running: true
            }
        ) {
            return;
        }
        let tick = world_store::advance_tick(host);
        network::tick_all_pipes(host, tick);
        if tick % 200 == 0 {
            world_store::flush_if_dirty(host, false);
        }
    }

    fn server_stopping(&self, host: &mut dyn ServerHost, _: &mut ServerStoppingEvent) {
        world_store::flush_if_dirty(host, true);
    }

    fn world_lifecycle(&self, host: &mut dyn ServerHost, event: &mut WorldLifecycleEvent) {
        if matches!(
            event.phase,
            WorldPhase::WorldCloseFinal | WorldPhase::WorldCloseFailed
        ) {
            world_store::close_world(host);
            reset_client_ui();
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        let (want_open, want_close, was_active) =
            with_client_ui(|ui| (ui.open_requested, ui.close_requested, ui.screen_active));

        if want_close {
            if host.mod_screen() == Some(PIPE_SCREEN_ID) {
                host.mod_screen_close(PIPE_SCREEN_ID);
            }
            with_client_ui(|ui| {
                ui.close_requested = false;
                ui.screen_active = false;
            });
            return;
        }
        if want_open {
            if host.mod_screen() == Some(PIPE_SCREEN_ID) || host.mod_screen_open(PIPE_SCREEN_ID) {
                with_client_ui(|ui| {
                    ui.open_requested = false;
                    ui.screen_active = true;
                });
            }
            return;
        }
        if was_active && host.mod_screen() != Some(PIPE_SCREEN_ID) {
            with_client_ui(|ui| {
                ui.screen_active = false;
                ui.open_requested = false;
                ui.close_requested = false;
                ui.snapshot = None;
            });
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if host.mod_screen() != Some(PIPE_SCREEN_ID) {
            return;
        }
        let size = event.draw.size();
        let snap = with_client_ui(|ui| {
            ui.last_gui_size = size;
            ui.snapshot.clone()
        });
        if let Some(s) = snap {
            draw_extract_screen(host, event.draw, event.screen.mouse, &s);
        }
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(PIPE_SCREEN_ID) {
            return Flow::Continue;
        }
        if event.button != 0 {
            return Flow::Cancel;
        }
        let mouse = event.screen.mouse;
        let payload = with_client_ui(|ui| {
            let snap = ui.snapshot.as_ref()?;
            let lay = compute_layout(ui.last_gui_size, snap);
            for &(ty, r) in &lay.tabs {
                if r.contains(mouse) {
                    return Some(encode_action_header(
                        ACT_SELECT_TYPE,
                        &snap.dim,
                        snap.pos,
                        snap.dir,
                        ty,
                    ));
                }
            }
            if lay.upgrade_btn.contains(mouse) {
                return Some(encode_action_header(
                    ACT_SWAP_UPGRADE,
                    &snap.dim,
                    snap.pos,
                    snap.dir,
                    snap.active_type,
                ));
            }
            if lay.redstone_btn.contains(mouse) {
                return Some(encode_action_header(
                    ACT_CYCLE_REDSTONE,
                    &snap.dim,
                    snap.pos,
                    snap.dir,
                    snap.active_type,
                ));
            }
            if lay.dist_btn.contains(mouse) {
                return Some(encode_action_header(
                    ACT_CYCLE_DIST,
                    &snap.dim,
                    snap.pos,
                    snap.dir,
                    snap.active_type,
                ));
            }
            if lay.filter_mode_btn.contains(mouse) {
                return Some(encode_action_header(
                    ACT_TOGGLE_FILTER_MODE,
                    &snap.dim,
                    snap.pos,
                    snap.dir,
                    snap.active_type,
                ));
            }
            if lay.add_filter_btn.contains(mouse) {
                return Some(encode_action_header(
                    ACT_ADD_FILTER_FROM_HAND,
                    &snap.dim,
                    snap.pos,
                    snap.dir,
                    snap.active_type,
                ));
            }
            for (i, &(inv_r, rem_r)) in lay.filter_rows.iter().enumerate() {
                if inv_r.contains(mouse) {
                    let mut buf = encode_action_header(
                        ACT_TOGGLE_FILTER_INVERT,
                        &snap.dim,
                        snap.pos,
                        snap.dir,
                        snap.active_type,
                    );
                    buf.push(i as u8);
                    return Some(buf);
                }
                if rem_r.contains(mouse) {
                    let mut buf = encode_action_header(
                        ACT_REMOVE_FILTER,
                        &snap.dim,
                        snap.pos,
                        snap.dir,
                        snap.active_type,
                    );
                    buf.push(i as u8);
                    return Some(buf);
                }
            }
            None
        });
        if let Some(bytes) = payload {
            send_action(host, bytes);
        }
        Flow::Cancel
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(PIPE_SCREEN_ID) {
            return Flow::Continue;
        }
        if event.key == "key.keyboard.escape" || event.key == "key.keyboard.e" {
            with_client_ui(|ui| ui.close_requested = true);
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn register_commands(
        &self,
        _: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        event.commands.push(Command::new("conduitx"));
        event.commands.push(Command::new("conduitx list"));
        event.commands.push(Command::new("conduitx info <pos:block_pos>"));
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        if event.command.literals.first().map(String::as_str) != Some("conduitx") {
            return Flow::Continue;
        }
        match event.command.literals.get(1).map(String::as_str) {
            Some("list") => {
                let pipes = world_store::all_extracting_pipes();
                let _ = host.commands().feedback(Text::literal(format!(
                    "ConduitX {MOD_VERSION} — {} extracting conduit(s), {} total tracked",
                    pipes.len(),
                    world_store::pipe_count()
                )));
                for (dim, pos, data) in pipes.into_iter().take(20) {
                    let sides: Vec<&str> = Dir::ALL
                        .iter()
                        .filter(|&&d| data.side(d).extracting)
                        .map(|d| d.name())
                        .collect();
                    let _ = host.commands().feedback(Text::literal(format!(
                        "{dim} [{},{},{}] {} extract={}",
                        pos[0],
                        pos[1],
                        pos[2],
                        data.kind.id(),
                        sides.join(",")
                    )));
                }
            }
            Some("info") => {
                if let Some(CommandArgumentValue::BlockPos(pos)) = event.command.argument("pos") {
                    let dim = host.dimension().to_string();
                    if let Some(data) = world_store::get_pipe(&dim, *pos) {
                        let _ = host.commands().feedback(Text::literal(format!(
                            "{dim} [{},{},{}] {}",
                            pos[0],
                            pos[1],
                            pos[2],
                            data.kind.id()
                        )));
                    } else {
                        let _ = host.commands().feedback(Text::literal(format!(
                            "{dim} [{},{},{}] no tracked pipe data",
                            pos[0], pos[1], pos[2]
                        )));
                    }
                }
            }
            _ => {
                let _ = host.commands().feedback(Text::literal(format!(
                    "ConduitX {MOD_VERSION} — 5 conduits, 5 modules, wrench, route tool | tracked={}",
                    world_store::pipe_count()
                )));
            }
        }
        Flow::Cancel
    }

    fn register_client_commands(
        &self,
        _: &mut dyn ClientHost,
        event: &mut RegisterClientCommandsEvent<'_>,
    ) {
        event.commands.push(Command::new("conduitx_client"));
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        if event.command != "conduitx_client" {
            return Flow::Continue;
        }
        let scr = host.mod_screen().unwrap_or("none");
        let _ = host.chat_line(Text::literal(format!("ConduitX client: screen={scr}")));
        Flow::Cancel
    }
}
