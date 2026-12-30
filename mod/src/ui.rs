//! Custom Pipez Extract GUI using `host.mod_screen_open("pipez")`.

use mod_api::{ClientHost, DrawContext};
use pipez_core::{
    Dir, Distribution, FilterMode, FilterRule, MOD_ID, PipeKind, PipeType, RedstoneMode, Upgrade,
    can_change_distribution_mode, can_change_filter, can_change_redstone_mode,
};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

pub const PIPE_SCREEN_ID: &str = MOD_ID;

pub const ACT_CYCLE_REDSTONE: u8 = 1;
pub const ACT_CYCLE_DIST: u8 = 2;
pub const ACT_TOGGLE_FILTER_MODE: u8 = 3;
pub const ACT_SELECT_TYPE: u8 = 4;
pub const ACT_SWAP_UPGRADE: u8 = 5;
pub const ACT_ADD_FILTER_FROM_HAND: u8 = 6;
pub const ACT_REMOVE_FILTER: u8 = 7;
pub const ACT_TOGGLE_FILTER_INVERT: u8 = 8;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExtractSnapshot {
    pub dim: String,
    pub pos: [i32; 3],
    pub dir: Dir,
    pub kind: PipeKind,
    pub active_type: PipeType,
    pub upgrade: Option<Upgrade>,
    pub redstone_mode: RedstoneMode,
    pub distribution: Distribution,
    pub filter_mode: FilterMode,
    pub filters: Vec<FilterRule>,
}

#[derive(Default)]
pub struct ClientUiState {
    pub open_requested: bool,
    pub close_requested: bool,
    pub screen_active: bool,
    pub last_gui_size: [f32; 2],
    pub snapshot: Option<ExtractSnapshot>,
}

static CLIENT_UI: Mutex<Option<ClientUiState>> = Mutex::new(None);

pub fn with_client_ui<R>(f: impl FnOnce(&mut ClientUiState) -> R) -> R {
    let mut g = CLIENT_UI.lock().unwrap_or_else(|e| e.into_inner());
    let st = g.get_or_insert_with(ClientUiState::default);
    f(st)
}

pub fn reset_client_ui() {
    let mut g = CLIENT_UI.lock().unwrap_or_else(|e| e.into_inner());
    *g = None;
}

pub fn encode_snapshot(s: &ExtractSnapshot) -> Vec<u8> {
    serde_json::to_vec(s).unwrap_or_default()
}

pub fn decode_snapshot(bytes: &[u8]) -> Option<ExtractSnapshot> {
    serde_json::from_slice(bytes).ok()
}

#[derive(Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(self, p: [f32; 2]) -> bool {
        p[0] >= self.x && p[0] <= self.x + self.w && p[1] >= self.y && p[1] <= self.y + self.h
    }
}

pub struct Layout {
    pub panel: Rect,
    pub tabs: Vec<(PipeType, Rect)>,
    pub redstone_btn: Rect,
    pub dist_btn: Rect,
    pub filter_mode_btn: Rect,
    pub upgrade_btn: Rect,
    pub add_filter_btn: Rect,
    pub filter_rows: Vec<(Rect, Rect)>, // (invert_btn, remove_btn)
}

pub fn compute_layout(gui_size: [f32; 2], snap: &ExtractSnapshot) -> Layout {
    let pw = 236.0;
    let ph = 186.0;
    let px = (gui_size[0] - pw) * 0.5;
    let py = (gui_size[1] - ph) * 0.5;

    let mut tabs = Vec::new();
    let types = snap.kind.types();
    if types.len() > 1 {
        let tw = 56.0;
        for (i, &ty) in types.iter().enumerate() {
            tabs.push((
                ty,
                Rect {
                    x: px + 8.0 + (i as f32) * (tw + 4.0),
                    y: py - 20.0,
                    w: tw,
                    h: 20.0,
                },
            ));
        }
    }

    let upgrade_btn = Rect {
        x: px + 10.0,
        y: py + 28.0,
        w: 216.0,
        h: 20.0,
    };
    let redstone_btn = Rect {
        x: px + 10.0,
        y: py + 54.0,
        w: 105.0,
        h: 20.0,
    };
    let dist_btn = Rect {
        x: px + 121.0,
        y: py + 54.0,
        w: 105.0,
        h: 20.0,
    };
    let filter_mode_btn = Rect {
        x: px + 10.0,
        y: py + 80.0,
        w: 105.0,
        h: 20.0,
    };
    let add_filter_btn = Rect {
        x: px + 121.0,
        y: py + 80.0,
        w: 105.0,
        h: 20.0,
    };

    let mut filter_rows = Vec::new();
    let visible = snap.filters.len().min(4);
    for i in 0..visible {
        let ry = py + 110.0 + (i as f32) * 16.0;
        filter_rows.push((
            Rect {
                x: px + 186.0,
                y: ry,
                w: 18.0,
                h: 14.0,
            },
            Rect {
                x: px + 208.0,
                y: ry,
                w: 18.0,
                h: 14.0,
            },
        ));
    }

    Layout {
        panel: Rect {
            x: px,
            y: py,
            w: pw,
            h: ph,
        },
        tabs,
        redstone_btn,
        dist_btn,
        filter_mode_btn,
        upgrade_btn,
        add_filter_btn,
        filter_rows,
    }
}

fn fill_rect(draw: &mut dyn DrawContext, r: Rect, argb: u32) {
    draw.fill([r.x, r.y, r.w, r.h], argb);
}

fn draw_button(
    draw: &mut dyn DrawContext,
    r: Rect,
    label: &str,
    enabled: bool,
    mouse: [f32; 2],
    accent: u32,
) {
    let hover = enabled && r.contains(mouse);
    let bg = if !enabled {
        0xFF2B2F3A
    } else if hover {
        accent
    } else {
        0xFF3E4657
    };
    let border = if !enabled {
        0xFF1D2028
    } else if hover {
        0xFF9AC9F5
    } else {
        0xFF63708A
    };
    fill_rect(
        draw,
        Rect {
            x: r.x - 1.0,
            y: r.y - 1.0,
            w: r.w + 2.0,
            h: r.h + 2.0,
        },
        border,
    );
    fill_rect(draw, r, bg);
    let text_col = if enabled { 0xFFFFFFFF } else { 0xFF8A92A6 };
    draw.text(label, [r.x + 6.0, r.y + 6.0], text_col, false);
}

pub fn draw_extract_screen(
    _host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    mouse: [f32; 2],
    snap: &ExtractSnapshot,
) {
    let size = draw.size();
    let lay = compute_layout(size, snap);

    // Subtle dim background
    fill_rect(
        draw,
        Rect {
            x: 0.0,
            y: 0.0,
            w: size[0],
            h: size[1],
        },
        0x88000000,
    );

    // Channel tabs for Universal Pipe
    for &(ty, rect) in &lay.tabs {
        let active = ty == snap.active_type;
        draw_button(
            draw,
            rect,
            ty.label(),
            true,
            mouse,
            if active { 0xFF3B82C4 } else { 0xFF4A5568 },
        );
        if active {
            fill_rect(
                draw,
                Rect {
                    x: rect.x,
                    y: rect.y + rect.h - 2.0,
                    w: rect.w,
                    h: 2.0,
                },
                0xFF7DD3FC,
            );
        }
    }

    // Main panel frame
    let p = lay.panel;
    fill_rect(
        draw,
        Rect {
            x: p.x - 2.0,
            y: p.y - 2.0,
            w: p.w + 4.0,
            h: p.h + 4.0,
        },
        0xFF1A202C,
    );
    fill_rect(draw, p, 0xFF283142);

    // Header bar
    fill_rect(
        draw,
        Rect {
            x: p.x,
            y: p.y,
            w: p.w,
            h: 22.0,
        },
        0xFF1F2735,
    );
    let title = format!(
        "{} ({}) — {}",
        snap.active_type.label(),
        snap.dir.label(),
        snap.active_type.transfer_summary(snap.upgrade)
    );
    draw.text(&title, [p.x + 8.0, p.y + 7.0], 0xFFE2E8F0, false);

    // Upgrade swap row
    let upg_text = match snap.upgrade {
        Some(u) => format!("Upgrade: {}  [Click: Swap w/ Hand]", u.label()),
        None => "Upgrade: None  [Click: Insert from Hand]".to_string(),
    };
    draw_button(draw, lay.upgrade_btn, &upg_text, true, mouse, 0xFF3B82C4);

    // Redstone & Distribution buttons
    let can_rs = can_change_redstone_mode(snap.upgrade);
    let can_dist = can_change_distribution_mode(snap.upgrade);
    let can_filt = can_change_filter(snap.upgrade) && snap.active_type.has_filter();

    draw_button(
        draw,
        lay.redstone_btn,
        &format!("RS: {}", snap.redstone_mode.label()),
        can_rs,
        mouse,
        0xFF4A6FA5,
    );
    draw_button(
        draw,
        lay.dist_btn,
        &format!("Dist: {}", snap.distribution.label()),
        can_dist,
        mouse,
        0xFF4A6FA5,
    );

    // Filter mode & Add button
    draw_button(
        draw,
        lay.filter_mode_btn,
        &format!("Filter: {}", snap.filter_mode.label()),
        can_filt,
        mouse,
        0xFF4A6FA5,
    );
    draw_button(
        draw,
        lay.add_filter_btn,
        "+ Add Held Item",
        can_filt,
        mouse,
        0xFF2F855A,
    );

    // Filter rows box
    fill_rect(
        draw,
        Rect {
            x: p.x + 10.0,
            y: p.y + 106.0,
            w: p.w - 20.0,
            h: 72.0,
        },
        0xFF1B2230,
    );
    if !snap.active_type.has_filter() {
        draw.text(
            "Energy pipes do not support filters.",
            [p.x + 16.0, p.y + 136.0],
            0xFF94A3B8,
            false,
        );
    } else if !can_filt {
        draw.text(
            "Install Advanced+ Upgrade for filters.",
            [p.x + 16.0, p.y + 136.0],
            0xFF94A3B8,
            false,
        );
    } else if snap.filters.is_empty() {
        draw.text(
            "No filters (allowing all items).",
            [p.x + 16.0, p.y + 136.0],
            0xFF94A3B8,
            false,
        );
    } else {
        for (i, rule) in snap.filters.iter().take(4).enumerate() {
            let (inv_r, rem_r) = lay.filter_rows[i];
            let ry = p.y + 112.0 + (i as f32) * 16.0;
            let mut label = rule.display_text();
            if label.len() > 26 {
                label.truncate(26);
            }
            draw.text(&label, [p.x + 14.0, ry + 1.0], 0xFFE2E8F0, false);
            draw_button(
                draw,
                inv_r,
                "!",
                true,
                mouse,
                if rule.invert { 0xFFD97706 } else { 0xFF475569 },
            );
            draw_button(draw, rem_r, "x", true, mouse, 0xFFDC2626);
        }
    }
}
