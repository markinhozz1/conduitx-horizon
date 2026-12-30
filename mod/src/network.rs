//! Live Horizon world integration for Pipez networks.
//!
//! Uses Horizon's native `ITEMS`, `FLUIDS`, and `ENERGY` block capabilities so
//! pipes connect seamlessly to vanilla chests, barrels, hoppers, furnaces,
//! cauldrons, and modded machines across the entire modpack.

use crate::world_store;
use mod_api::{
    BlockMetadata, BlockUpdateFlags, Direction, ENERGY, FLUIDS, HostBlockStates, HostTransaction,
    ITEMS, ItemResource, LevelRef, ServerHost, move_energy, move_resources,
    move_resources_with_host,
};
use pipez_core::{
    Dir, Distribution, PipeData, PipeKind, PipeType, compute_blockstate_flags, filter_allows,
    sort_destinations,
};

pub const fn to_api_dir(d: Dir) -> Direction {
    match d {
        Dir::Down => Direction::Down,
        Dir::Up => Direction::Up,
        Dir::North => Direction::North,
        Dir::South => Direction::South,
        Dir::West => Direction::West,
        Dir::East => Direction::East,
    }
}

pub const fn from_api_dir(d: Direction) -> Dir {
    match d {
        Direction::Down => Dir::Down,
        Direction::Up => Dir::Up,
        Direction::North => Dir::North,
        Direction::South => Dir::South,
        Direction::West => Dir::West,
        Direction::East => Dir::East,
    }
}

pub fn block_kind_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<PipeKind> {
    let block = level.block(host, pos)?;
    PipeKind::from_block_id(&block.id(host))
}

pub fn can_connect_block(
    host: &mut dyn ServerHost,
    level: LevelRef,
    kind: PipeKind,
    neighbor: [i32; 3],
    face: Direction,
) -> bool {
    for &ty in kind.types() {
        match ty {
            PipeType::Item => {
                if level.capability(host, &ITEMS, neighbor, Some(face)).is_some() {
                    return true;
                }
            }
            PipeType::Fluid => {
                if level.capability(host, &FLUIDS, neighbor, Some(face)).is_some() {
                    return true;
                }
            }
            PipeType::Energy => {
                if level.capability(host, &ENERGY, neighbor, Some(face)).is_some() {
                    return true;
                }
            }
            PipeType::Gas => {}
        }
    }
    false
}

/// Synchronizes a pipe's `north/east/south/west/up/down` and `extract_*` blockstate properties.
pub fn update_pipe_blockstate(host: &mut dyn ServerHost, dim: &str, level: LevelRef, pos: [i32; 3]) {
    let Some(kind) = block_kind_at(host, level, pos) else {
        return;
    };
    let data = world_store::get_pipe(dim, pos).unwrap_or_else(|| PipeData::new(kind));

    let mut same_pipe = [false; 6];
    let mut can_conn = [false; 6];
    for dir in Dir::ALL {
        let i = dir.index();
        let npos = dir.step(pos);
        if block_kind_at(host, level, npos) == Some(kind) {
            same_pipe[i] = true;
        } else {
            can_conn[i] = can_connect_block(host, level, kind, npos, to_api_dir(dir.opposite()));
        }
    }

    let (connected, extracting) = compute_blockstate_flags(&data, same_pipe, can_conn);
    let Some(state) = level.block_state(host, pos) else {
        return;
    };
    let mut rec = mod_api::BlockStateRecord::from(&state);
    let bs = host.block_states();
    let mut changed = false;
    for dir in Dir::ALL {
        let i = dir.index();
        let conn_key = dir.name();
        let conn_val = if connected[i] { "true" } else { "false" };
        let cur_conn = bs.property(rec, conn_key).ok().flatten();
        if cur_conn != Some(conn_val) {
            if let Ok(next) = bs.with(rec, conn_key, conn_val) {
                rec = next;
                changed = true;
            }
        }
        let ext_key = match dir {
            Dir::North => "extract_north",
            Dir::East => "extract_east",
            Dir::South => "extract_south",
            Dir::West => "extract_west",
            Dir::Up => "extract_up",
            Dir::Down => "extract_down",
        };
        let ext_val = if extracting[i] { "true" } else { "false" };
        let cur_ext = bs.property(rec, ext_key).ok().flatten();
        if cur_ext != Some(ext_val) {
            if let Ok(next) = bs.with(rec, ext_key, ext_val) {
                rec = next;
                changed = true;
            }
        }
    }
    drop(bs);
    if changed {
        let _ = level.set_block(host, pos, rec.into(), BlockUpdateFlags::CLIENTS);
    }
}

pub fn update_pipe_and_neighbors(
    host: &mut dyn ServerHost,
    dim: &str,
    level: LevelRef,
    pos: [i32; 3],
) {
    update_pipe_blockstate(host, dim, level, pos);
    for dir in Dir::ALL {
        let npos = dir.step(pos);
        if block_kind_at(host, level, npos).is_some() {
            update_pipe_blockstate(host, dim, level, npos);
        }
    }
}

/// Runs one server tick for every extracting pipe in the world store.
pub fn tick_all_pipes(host: &mut dyn ServerHost, tick: u64) {
    let extracting = world_store::all_extracting_pipes();
    for (dim, pos, data) in extracting {
        let Some(level) = host.level(&dim) else {
            continue;
        };
        if block_kind_at(host, level, pos) != Some(data.kind) {
            continue;
        }
        let powered = level.has_neighbor_signal(host, pos);

        for dir in Dir::ALL {
            let side_state = data.side(dir);
            if !side_state.extracting {
                continue;
            }
            for &ty in data.kind.types() {
                if ty == PipeType::Gas {
                    continue;
                }
                let speed = ty.speed_ticks(side_state.upgrade);
                if speed > 1 && tick % speed != 0 {
                    continue;
                }
                if !side_state.effective_redstone(ty).should_work(powered) {
                    continue;
                }
                match ty {
                    PipeType::Item => tick_item_extract(host, &dim, level, pos, dir, &data, tick),
                    PipeType::Fluid => tick_fluid_extract(host, &dim, level, pos, dir, &data, tick),
                    PipeType::Energy => tick_energy_extract(host, &dim, level, pos, dir, &data, tick),
                    PipeType::Gas => {}
                }
            }
        }
    }
}

fn find_dests(
    host: &mut dyn ServerHost,
    dim: &str,
    level: LevelRef,
    pos: [i32; 3],
    extract_dir: Dir,
    kind: PipeKind,
    ty: PipeType,
    dist: Distribution,
    rng_seed: u64,
) -> Vec<pipez_core::NetworkDest> {
    let mut visited: std::collections::BTreeSet<[i32; 3]> = std::collections::BTreeSet::new();
    let mut seen_dest: std::collections::BTreeSet<([i32; 3], Dir)> =
        std::collections::BTreeSet::new();
    let mut queue: std::collections::VecDeque<([i32; 3], u32)> = std::collections::VecDeque::new();
    let mut dests: Vec<pipez_core::NetworkDest> = Vec::new();
    let source_pos = extract_dir.step(pos);

    visited.insert(pos);
    queue.push_back((pos, 0));

    while let Some((pipe_pos, d0)) = queue.pop_front() {
        for dir in Dir::ALL {
            if pipe_pos == pos && dir == extract_dir {
                continue;
            }
            if world_store::is_disconnected(dim, pipe_pos, dir) {
                continue;
            }
            let neighbor = dir.step(pipe_pos);
            let opp = dir.opposite();
            if block_kind_at(host, level, neighbor) == Some(kind) {
                if !world_store::is_disconnected(dim, neighbor, opp)
                    && visited.len() < pipez_core::MAX_NETWORK_PIPES
                    && visited.insert(neighbor)
                {
                    queue.push_back((neighbor, d0 + 1));
                }
            } else {
                if neighbor == source_pos && opp == extract_dir.opposite() {
                    continue;
                }
                if world_store::is_extracting(dim, pipe_pos, dir) {
                    continue;
                }
                if seen_dest.insert((neighbor, opp)) {
                    let face = Some(to_api_dir(opp));
                    let valid = match ty {
                        PipeType::Item => level.capability(host, &ITEMS, neighbor, face).is_some(),
                        PipeType::Fluid => level.capability(host, &FLUIDS, neighbor, face).is_some(),
                        PipeType::Energy => level.capability(host, &ENERGY, neighbor, face).is_some(),
                        PipeType::Gas => false,
                    };
                    if valid {
                        dests.push(pipez_core::NetworkDest {
                            pos: neighbor,
                            side: opp,
                            distance: d0 + 1,
                        });
                    }
                }
            }
        }
    }

    sort_destinations(&mut dests, dist, rng_seed);
    dests
}

fn tick_item_extract(
    host: &mut dyn ServerHost,
    dim: &str,
    level: LevelRef,
    pos: [i32; 3],
    dir: Dir,
    data: &PipeData,
    tick: u64,
) {
    let src_pos = dir.step(pos);
    let Some(src_cap) = level.capability(host, &ITEMS, src_pos, Some(to_api_dir(dir.opposite())))
    else {
        return;
    };

    let side_state = data.side(dir);
    let dist_mode = side_state.effective_distribution(PipeType::Item);
    let filter_mode = side_state.effective_filter_mode(PipeType::Item);
    let filters = side_state.effective_filters(PipeType::Item);
    let budget = PipeType::Item.rate(side_state.upgrade).min(64 * 9);

    let dests = find_dests(
        host,
        dim,
        level,
        pos,
        dir,
        data.kind,
        PipeType::Item,
        dist_mode,
        tick ^ ((pos[0] as u64).wrapping_mul(31) ^ (pos[2] as u64)),
    );
    if dests.is_empty() {
        return;
    }

    let mut remaining = budget;
    if dist_mode == Distribution::RoundRobin {
        let mut idx = side_state.channels[PipeType::Item.index()].rr_index % dests.len();
        let mut attempts = 0usize;
        while remaining > 0 && attempts < dests.len() {
            let dst = dests[idx];
            let mut moved_any = false;
            if let Some(dst_cap) =
                level.capability(host, &ITEMS, dst.pos, Some(to_api_dir(dst.side)))
            {
                let dpos = dst.as_directional_pos();
                let res = host.transaction(|host, tx| {
                    move_resources_with_host(
                        host,
                        &src_cap,
                        &dst_cap,
                        |h, r: &ItemResource| {
                            let id = r.as_stack().item().id(h);
                            filter_allows(filter_mode, filters, dpos, &id, |_, _| false)
                        },
                        1,
                        tx,
                    )
                    .map_err(|_| ())
                });
                if let Ok(n) = res {
                    if n > 0 {
                        remaining = remaining.saturating_sub(n);
                        moved_any = true;
                    }
                }
            }
            if moved_any {
                attempts = 0;
            } else {
                attempts += 1;
            }
            idx = (idx + 1) % dests.len();
        }
        world_store::with_store_mut(|s| {
            if let Some(p) = s.get_mut(dim, pos) {
                p.side_mut(dir).channels[PipeType::Item.index()].rr_index = idx;
            }
        });
    } else {
        for dst in dests {
            if remaining == 0 {
                break;
            }
            let Some(dst_cap) =
                level.capability(host, &ITEMS, dst.pos, Some(to_api_dir(dst.side)))
            else {
                continue;
            };
            let dpos = dst.as_directional_pos();
            let res = host.transaction(|host, tx| {
                move_resources_with_host(
                    host,
                    &src_cap,
                    &dst_cap,
                    |h, r: &ItemResource| {
                        let id = r.as_stack().item().id(h);
                        filter_allows(filter_mode, filters, dpos, &id, |_, _| false)
                    },
                    remaining,
                    tx,
                )
                .map_err(|_| ())
            });
            if let Ok(n) = res {
                remaining = remaining.saturating_sub(n);
            }
        }
    }
}

fn tick_fluid_extract(
    host: &mut dyn ServerHost,
    dim: &str,
    level: LevelRef,
    pos: [i32; 3],
    dir: Dir,
    data: &PipeData,
    tick: u64,
) {
    let src_pos = dir.step(pos);
    let Some(src_cap) = level.capability(host, &FLUIDS, src_pos, Some(to_api_dir(dir.opposite())))
    else {
        return;
    };

    let side_state = data.side(dir);
    let dist_mode = side_state.effective_distribution(PipeType::Fluid);
    let budget = PipeType::Fluid.rate(side_state.upgrade);

    let dests = find_dests(
        host,
        dim,
        level,
        pos,
        dir,
        data.kind,
        PipeType::Fluid,
        dist_mode,
        tick ^ ((pos[1] as u64).wrapping_mul(17)),
    );
    if dests.is_empty() {
        return;
    }

    let mut remaining = budget;
    let start_idx = if dist_mode == Distribution::RoundRobin {
        side_state.channels[PipeType::Fluid.index()].rr_index % dests.len()
    } else {
        0
    };
    let mut next_idx = start_idx;
    for offset in 0..dests.len() {
        if remaining == 0 {
            break;
        }
        let i = (start_idx + offset) % dests.len();
        let dst = dests[i];
        let Some(dst_cap) =
            level.capability(host, &FLUIDS, dst.pos, Some(to_api_dir(dst.side)))
        else {
            continue;
        };
        let share = if dist_mode == Distribution::RoundRobin {
            (budget / dests.len() as u32).max(1).min(remaining)
        } else {
            remaining
        };
        let res = host.transaction(|host, tx| {
            move_resources(host, &src_cap, &dst_cap, |_| true, share, tx).map_err(|_| ())
        });
        if let Ok(n) = res {
            if n > 0 {
                remaining = remaining.saturating_sub(n);
                next_idx = (i + 1) % dests.len();
            }
        }
    }
    if dist_mode == Distribution::RoundRobin {
        world_store::with_store_mut(|s| {
            if let Some(p) = s.get_mut(dim, pos) {
                p.side_mut(dir).channels[PipeType::Fluid.index()].rr_index = next_idx;
            }
        });
    }
}

fn tick_energy_extract(
    host: &mut dyn ServerHost,
    dim: &str,
    level: LevelRef,
    pos: [i32; 3],
    dir: Dir,
    data: &PipeData,
    tick: u64,
) {
    let src_pos = dir.step(pos);
    let Some(src_cap) = level.capability(host, &ENERGY, src_pos, Some(to_api_dir(dir.opposite())))
    else {
        return;
    };

    let side_state = data.side(dir);
    let dist_mode = side_state.effective_distribution(PipeType::Energy);
    let budget = PipeType::Energy.rate(side_state.upgrade);

    let dests = find_dests(
        host,
        dim,
        level,
        pos,
        dir,
        data.kind,
        PipeType::Energy,
        dist_mode,
        tick ^ ((pos[2] as u64).wrapping_mul(13)),
    );
    if dests.is_empty() {
        return;
    }

    let mut remaining = budget;
    let start_idx = if dist_mode == Distribution::RoundRobin {
        side_state.channels[PipeType::Energy.index()].rr_index % dests.len()
    } else {
        0
    };
    let mut next_idx = start_idx;
    for offset in 0..dests.len() {
        if remaining == 0 {
            break;
        }
        let i = (start_idx + offset) % dests.len();
        let dst = dests[i];
        let Some(dst_cap) =
            level.capability(host, &ENERGY, dst.pos, Some(to_api_dir(dst.side)))
        else {
            continue;
        };
        let share = if dist_mode == Distribution::RoundRobin {
            (budget / dests.len() as u32).max(1).min(remaining)
        } else {
            remaining
        };
        let res = host
            .transaction(|host, tx| move_energy(host, &src_cap, &dst_cap, share, tx).map_err(|_| ()));
        if let Ok(n) = res {
            if n > 0 {
                remaining = remaining.saturating_sub(n);
                next_idx = (i + 1) % dests.len();
            }
        }
    }
    if dist_mode == Distribution::RoundRobin {
        world_store::with_store_mut(|s| {
            if let Some(p) = s.get_mut(dim, pos) {
                p.side_mut(dir).channels[PipeType::Energy.index()].rr_index = next_idx;
            }
        });
    }
}
