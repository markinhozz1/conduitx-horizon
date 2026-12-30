//! Per-world persistence for Pipez (`<save>/horizon-mod-data/pipez/pipes.json`).

use mod_api::{ConfigFileError, ConfigPath, ServerHost};
use pipez_core::{Dir, PipeData, PipeKind, PipeStore};
use std::sync::Mutex;

const STORE_FILE: &str = "pipes.json";

#[derive(Default)]
struct State {
    loaded: bool,
    dirty: bool,
    tick: u64,
    store: PipeStore,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let st = guard.get_or_insert_with(State::default);
    f(st)
}

pub fn ensure_loaded(host: &mut dyn ServerHost) {
    let need = with_state(|st| !st.loaded);
    if !need {
        return;
    }
    let files = host.world_data_files();
    let parsed = ConfigPath::new(STORE_FILE)
        .ok()
        .and_then(|path| match files.read(&path) {
            Ok(bytes) => String::from_utf8(bytes).ok(),
            Err(ConfigFileError::NotFound) | Err(_) => None,
        })
        .and_then(|raw| PipeStore::from_json(&raw).ok())
        .unwrap_or_default();

    with_state(|st| {
        st.loaded = true;
        st.dirty = false;
        st.store = parsed;
    });
}

pub fn advance_tick(host: &mut dyn ServerHost) -> u64 {
    ensure_loaded(host);
    with_state(|st| {
        st.tick = st.tick.wrapping_add(1);
        st.tick
    })
}

pub fn flush_if_dirty(host: &mut dyn ServerHost, force: bool) {
    let payload = with_state(|st| {
        if !st.loaded || (!st.dirty && !force) {
            return None;
        }
        st.store.prune_empty();
        let json = st.store.to_json().ok()?;
        st.dirty = false;
        Some(json)
    });
    if let Some(json) = payload {
        if let Ok(path) = ConfigPath::new(STORE_FILE) {
            let _ = host.world_data_files().write(&path, json.as_bytes());
        }
    }
}

pub fn close_world(host: &mut dyn ServerHost) {
    flush_if_dirty(host, false);
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    *guard = None;
}

pub fn with_store<R>(f: impl FnOnce(&PipeStore) -> R) -> R {
    with_state(|st| f(&st.store))
}

pub fn with_store_mut<R>(f: impl FnOnce(&mut PipeStore) -> R) -> R {
    with_state(|st| {
        st.dirty = true;
        f(&mut st.store)
    })
}

pub fn get_pipe(dim: &str, pos: [i32; 3]) -> Option<PipeData> {
    with_store(|s| s.get(dim, pos).cloned())
}

pub fn get_or_init_pipe(dim: &str, pos: [i32; 3], kind: PipeKind) -> PipeData {
    with_store_mut(|s| s.get_or_insert(dim, pos, kind).clone())
}

pub fn set_pipe_data(dim: &str, pos: [i32; 3], data: PipeData) {
    with_store_mut(|s| {
        let key = pipez_core::pos_key(dim, pos);
        if data.has_any_data() {
            s.pipes.insert(key, data);
        } else {
            s.pipes.remove(&key);
        }
    });
}

pub fn remove_pipe(dim: &str, pos: [i32; 3]) -> Option<PipeData> {
    with_store_mut(|s| s.remove(dim, pos))
}

pub fn all_extracting_pipes() -> Vec<(String, [i32; 3], PipeData)> {
    with_store(|s| {
        s.pipes
            .iter()
            .filter(|(_, d)| d.has_any_extracting())
            .filter_map(|(k, d)| {
                let (dim, pos) = pipez_core::parse_pos_key(k)?;
                Some((dim.to_string(), pos, d.clone()))
            })
            .collect()
    })
}

pub fn pipe_count() -> usize {
    with_store(|s| s.pipes.len())
}

pub fn is_disconnected(dim: &str, pos: [i32; 3], dir: Dir) -> bool {
    with_store(|s| s.get(dim, pos).is_some_and(|d| d.side(dir).disconnected))
}

pub fn is_extracting(dim: &str, pos: [i32; 3], dir: Dir) -> bool {
    with_store(|s| s.get(dim, pos).is_some_and(|d| d.side(dir).extracting))
}
