//! Pure domain logic for Pipez (`pipez` 1.21.1+26.3).
//!
//! Mirrors `henkelmax/pipez` default `ServerConfig`, `Upgrade`, `RedstoneMode`,
//! `Distribution`, `FilterMode`, `Filter`, `DirectionalPosition`, and BFS network
//! discovery without any game/engine dependencies.

#[cfg(feature = "serde-support")]
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub const MOD_ID: &str = "conduitx";
pub const MOD_VERSION: &str = "1.0.0+26.3";

/// Canonical 6 directions matching Minecraft `Direction.get3DDataValue()` order:
/// Down(0), Up(1), North(2), South(3), West(4), East(5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde-support", derive(Serialize, Deserialize))]
#[repr(u8)]
pub enum Dir {
    Down = 0,
    Up = 1,
    North = 2,
    South = 3,
    West = 4,
    East = 5,
}

impl Dir {
    pub const ALL: [Dir; 6] = [
        Dir::Down,
        Dir::Up,
        Dir::North,
        Dir::South,
        Dir::West,
        Dir::East,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn from_index(i: usize) -> Option<Self> {
        match i {
            0 => Some(Dir::Down),
            1 => Some(Dir::Up),
            2 => Some(Dir::North),
            3 => Some(Dir::South),
            4 => Some(Dir::West),
            5 => Some(Dir::East),
            _ => None,
        }
    }

    pub const fn opposite(self) -> Self {
        match self {
            Dir::Down => Dir::Up,
            Dir::Up => Dir::Down,
            Dir::North => Dir::South,
            Dir::South => Dir::North,
            Dir::West => Dir::East,
            Dir::East => Dir::West,
        }
    }

    pub const fn offset(self) -> [i32; 3] {
        match self {
            Dir::Down => [0, -1, 0],
            Dir::Up => [0, 1, 0],
            Dir::North => [0, 0, -1],
            Dir::South => [0, 0, 1],
            Dir::West => [-1, 0, 0],
            Dir::East => [1, 0, 0],
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Dir::Down => "down",
            Dir::Up => "up",
            Dir::North => "north",
            Dir::South => "south",
            Dir::West => "west",
            Dir::East => "east",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Dir::Down => "Down",
            Dir::Up => "Up",
            Dir::North => "North",
            Dir::South => "South",
            Dir::West => "West",
            Dir::East => "East",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "down" => Some(Dir::Down),
            "up" => Some(Dir::Up),
            "north" => Some(Dir::North),
            "south" => Some(Dir::South),
            "west" => Some(Dir::West),
            "east" => Some(Dir::East),
            _ => None,
        }
    }

    pub fn step(self, pos: [i32; 3]) -> [i32; 3] {
        let [dx, dy, dz] = self.offset();
        [pos[0] + dx, pos[1] + dy, pos[2] + dz]
    }
}

/// Pipe block kind (matches `ModBlocks`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde-support", derive(Serialize, Deserialize))]
pub enum PipeKind {
    Item,
    Fluid,
    Energy,
    Universal,
    Gas,
}

impl PipeKind {
    pub const ALL: [PipeKind; 5] = [
        PipeKind::Item,
        PipeKind::Fluid,
        PipeKind::Energy,
        PipeKind::Universal,
        PipeKind::Gas,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            PipeKind::Item => "conduitx:item_pipe",
            PipeKind::Fluid => "conduitx:fluid_pipe",
            PipeKind::Energy => "conduitx:energy_pipe",
            PipeKind::Universal => "conduitx:universal_pipe",
            PipeKind::Gas => "conduitx:gas_pipe",
        }
    }

    pub const fn path(self) -> &'static str {
        match self {
            PipeKind::Item => "item_pipe",
            PipeKind::Fluid => "fluid_pipe",
            PipeKind::Energy => "energy_pipe",
            PipeKind::Universal => "universal_pipe",
            PipeKind::Gas => "gas_pipe",
        }
    }

    pub fn from_block_id(id: &str) -> Option<Self> {
        match id {
            "conduitx:item_pipe" => Some(PipeKind::Item),
            "conduitx:fluid_pipe" => Some(PipeKind::Fluid),
            "conduitx:energy_pipe" => Some(PipeKind::Energy),
            "conduitx:universal_pipe" => Some(PipeKind::Universal),
            "conduitx:gas_pipe" => Some(PipeKind::Gas),
            _ => None,
        }
    }

    pub fn types(self) -> &'static [PipeType] {
        match self {
            PipeKind::Item => &[PipeType::Item],
            PipeKind::Fluid => &[PipeType::Fluid],
            PipeKind::Energy => &[PipeType::Energy],
            PipeKind::Universal => &[PipeType::Item, PipeType::Fluid, PipeType::Energy],
            PipeKind::Gas => &[PipeType::Gas],
        }
    }

    pub fn supports(self, ty: PipeType) -> bool {
        self.types().contains(&ty)
    }
}

/// Transfer channel type (matches `PipeType` subclasses).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde-support", derive(Serialize, Deserialize))]
#[repr(u8)]
pub enum PipeType {
    Item = 0,
    Fluid = 1,
    Energy = 2,
    Gas = 3,
}

impl PipeType {
    pub const ALL: [PipeType; 4] = [
        PipeType::Item,
        PipeType::Fluid,
        PipeType::Energy,
        PipeType::Gas,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn from_index(i: usize) -> Option<Self> {
        match i {
            0 => Some(PipeType::Item),
            1 => Some(PipeType::Fluid),
            2 => Some(PipeType::Energy),
            3 => Some(PipeType::Gas),
            _ => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            PipeType::Item => "Items",
            PipeType::Fluid => "Fluid",
            PipeType::Energy => "Energy",
            PipeType::Gas => "Gas",
        }
    }

    pub const fn has_filter(self) -> bool {
        !matches!(self, PipeType::Energy)
    }

    pub const fn default_distribution(self) -> Distribution {
        match self {
            PipeType::Item => Distribution::Nearest,
            PipeType::Fluid | PipeType::Energy | PipeType::Gas => Distribution::RoundRobin,
        }
    }

    /// Interval in ticks between transfer pulses (from `ServerConfig.java`).
    pub const fn speed_ticks(self, upgrade: Option<Upgrade>) -> u64 {
        match self {
            PipeType::Item => match upgrade {
                None => 20,
                Some(Upgrade::Basic) => 15,
                Some(Upgrade::Improved) => 10,
                Some(Upgrade::Advanced) => 5,
                Some(Upgrade::Ultimate) | Some(Upgrade::Infinity) => 1,
            },
            PipeType::Fluid | PipeType::Energy | PipeType::Gas => 1,
        }
    }

    /// Transfer amount per pulse (from `ServerConfig.java`).
    pub const fn rate(self, upgrade: Option<Upgrade>) -> u32 {
        match self {
            PipeType::Item => match upgrade {
                None => 4,
                Some(Upgrade::Basic) => 8,
                Some(Upgrade::Improved) => 16,
                Some(Upgrade::Advanced) => 32,
                Some(Upgrade::Ultimate) => 64,
                Some(Upgrade::Infinity) => i32::MAX as u32,
            },
            PipeType::Fluid => match upgrade {
                None => 50,
                Some(Upgrade::Basic) => 100,
                Some(Upgrade::Improved) => 500,
                Some(Upgrade::Advanced) => 2_000,
                Some(Upgrade::Ultimate) => 10_000,
                Some(Upgrade::Infinity) => i32::MAX as u32,
            },
            PipeType::Energy => match upgrade {
                None => 256,
                Some(Upgrade::Basic) => 1_024,
                Some(Upgrade::Improved) => 8_192,
                Some(Upgrade::Advanced) => 32_768,
                Some(Upgrade::Ultimate) => 131_072,
                Some(Upgrade::Infinity) => i32::MAX as u32,
            },
            PipeType::Gas => match upgrade {
                None => 200,
                Some(Upgrade::Basic) => 400,
                Some(Upgrade::Improved) => 2_000,
                Some(Upgrade::Advanced) => 8_000,
                Some(Upgrade::Ultimate) => 40_000,
                Some(Upgrade::Infinity) => i32::MAX as u32,
            },
        }
    }

    pub fn transfer_summary(self, upgrade: Option<Upgrade>) -> String {
        let rate = self.rate(upgrade);
        let rate_str = if upgrade == Some(Upgrade::Infinity) {
            "∞".to_string()
        } else {
            rate.to_string()
        };
        match self {
            PipeType::Item => format!("{rate_str} items / {}t", self.speed_ticks(upgrade)),
            PipeType::Fluid => format!("{rate_str} mB / tick"),
            PipeType::Energy => format!("{rate_str} FE / tick"),
            PipeType::Gas => format!("{rate_str} mB gas / tick"),
        }
    }
}

/// Pipe upgrade tiers (matches `Upgrade.java`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde-support", derive(Serialize, Deserialize))]
pub enum Upgrade {
    Basic,
    Improved,
    Advanced,
    Ultimate,
    Infinity,
}

impl Upgrade {
    pub const ALL: [Upgrade; 5] = [
        Upgrade::Basic,
        Upgrade::Improved,
        Upgrade::Advanced,
        Upgrade::Ultimate,
        Upgrade::Infinity,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Upgrade::Basic => "basic",
            Upgrade::Improved => "improved",
            Upgrade::Advanced => "advanced",
            Upgrade::Ultimate => "ultimate",
            Upgrade::Infinity => "infinity",
        }
    }

    pub const fn item_id(self) -> &'static str {
        match self {
            Upgrade::Basic => "conduitx:basic_upgrade",
            Upgrade::Improved => "conduitx:improved_upgrade",
            Upgrade::Advanced => "conduitx:advanced_upgrade",
            Upgrade::Ultimate => "conduitx:ultimate_upgrade",
            Upgrade::Infinity => "conduitx:infinity_upgrade",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Upgrade::Basic => "Basic Upgrade",
            Upgrade::Improved => "Improved Upgrade",
            Upgrade::Advanced => "Advanced Upgrade",
            Upgrade::Ultimate => "Ultimate Upgrade",
            Upgrade::Infinity => "Infinity Upgrade",
        }
    }

    pub fn from_item_id(id: &str) -> Option<Self> {
        match id {
            "conduitx:basic_upgrade" => Some(Upgrade::Basic),
            "conduitx:improved_upgrade" => Some(Upgrade::Improved),
            "conduitx:advanced_upgrade" => Some(Upgrade::Advanced),
            "conduitx:ultimate_upgrade" => Some(Upgrade::Ultimate),
            "conduitx:infinity_upgrade" => Some(Upgrade::Infinity),
            _ => None,
        }
    }

    pub const fn can_change_redstone_mode(self) -> bool {
        true
    }

    pub const fn can_change_distribution_mode(self) -> bool {
        !matches!(self, Upgrade::Basic)
    }

    pub const fn can_change_filter(self) -> bool {
        matches!(self, Upgrade::Advanced | Upgrade::Ultimate | Upgrade::Infinity)
    }
}

pub fn can_change_redstone_mode(u: Option<Upgrade>) -> bool {
    u.is_some_and(Upgrade::can_change_redstone_mode)
}

pub fn can_change_distribution_mode(u: Option<Upgrade>) -> bool {
    u.is_some_and(Upgrade::can_change_distribution_mode)
}

pub fn can_change_filter(u: Option<Upgrade>) -> bool {
    u.is_some_and(Upgrade::can_change_filter)
}

/// Redstone activation mode (matches `UpgradeTileEntity.RedstoneMode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde-support", derive(Serialize, Deserialize))]
pub enum RedstoneMode {
    #[default]
    Ignored,
    OffWhenPowered,
    OnWhenPowered,
    AlwaysOff,
}

impl RedstoneMode {
    pub const fn next(self) -> Self {
        match self {
            RedstoneMode::Ignored => RedstoneMode::OffWhenPowered,
            RedstoneMode::OffWhenPowered => RedstoneMode::OnWhenPowered,
            RedstoneMode::OnWhenPowered => RedstoneMode::AlwaysOff,
            RedstoneMode::AlwaysOff => RedstoneMode::Ignored,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            RedstoneMode::Ignored => "Ignored",
            RedstoneMode::OffWhenPowered => "Off When Powered",
            RedstoneMode::OnWhenPowered => "On When Powered",
            RedstoneMode::AlwaysOff => "Always Off",
        }
    }

    pub const fn should_work(self, powered: bool) -> bool {
        match self {
            RedstoneMode::Ignored => true,
            RedstoneMode::OffWhenPowered => !powered,
            RedstoneMode::OnWhenPowered => powered,
            RedstoneMode::AlwaysOff => false,
        }
    }
}

/// Distribution strategy (matches `UpgradeTileEntity.Distribution`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde-support", derive(Serialize, Deserialize))]
pub enum Distribution {
    #[default]
    Nearest,
    Furthest,
    RoundRobin,
    Random,
}

impl Distribution {
    pub const fn next(self) -> Self {
        match self {
            Distribution::Nearest => Distribution::Furthest,
            Distribution::Furthest => Distribution::RoundRobin,
            Distribution::RoundRobin => Distribution::Random,
            Distribution::Random => Distribution::Nearest,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Distribution::Nearest => "Nearest First",
            Distribution::Furthest => "Furthest First",
            Distribution::RoundRobin => "Round Robin",
            Distribution::Random => "Random",
        }
    }
}

/// Filter polarity (matches `UpgradeTileEntity.FilterMode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde-support", derive(Serialize, Deserialize))]
pub enum FilterMode {
    #[default]
    Whitelist,
    Blacklist,
}

impl FilterMode {
    pub const fn toggle(self) -> Self {
        match self {
            FilterMode::Whitelist => FilterMode::Blacklist,
            FilterMode::Blacklist => FilterMode::Whitelist,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            FilterMode::Whitelist => "Whitelist",
            FilterMode::Blacklist => "Blacklist",
        }
    }
}

/// Target block face for filter routing (matches `DirectionalPosition`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde-support", derive(Serialize, Deserialize))]
pub struct DirectionalPos {
    pub pos: [i32; 3],
    pub dir: Dir,
}

impl DirectionalPos {
    pub const fn new(pos: [i32; 3], dir: Dir) -> Self {
        Self { pos, dir }
    }
}

/// A single filter entry matching an item/fluid ID or `#tag`, optional destination, and invert flag.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde-support", derive(Serialize, Deserialize))]
pub struct FilterRule {
    /// Item or fluid identifier (e.g. `"minecraft:cobblestone"` or `"#minecraft:logs"`). Empty = any.
    pub target: String,
    pub destination: Option<DirectionalPos>,
    pub invert: bool,
}

impl FilterRule {
    pub fn matches_destination(&self, dst: DirectionalPos) -> bool {
        match self.destination {
            None => true,
            Some(expected) => expected == dst,
        }
    }

    /// Returns true if `id` matches `self.target` (exact ID match, or tag membership via callback).
    pub fn matches_id<F>(&self, id: &str, in_tag: F) -> bool
    where
        F: Fn(&str, &str) -> bool,
    {
        let t = self.target.trim();
        if t.is_empty() || t == "*" {
            return true;
        }
        if let Some(tag) = t.strip_prefix('#') {
            in_tag(id, tag)
        } else {
            id == t
        }
    }

    pub fn display_text(&self) -> String {
        let base = if self.target.trim().is_empty() {
            "Any".to_string()
        } else if self.target.starts_with('#') {
            format!("Tag: {}", self.target)
        } else {
            self.target
                .split(':')
                .nth(1)
                .unwrap_or(&self.target)
                .to_string()
        };
        let mut s = if self.invert {
            format!("! {base}")
        } else {
            base
        };
        if let Some(dst) = self.destination {
            s.push_str(&format!(
                " -> {},{},{} {}",
                dst.pos[0],
                dst.pos[1],
                dst.pos[2],
                dst.dir.name()
            ));
        }
        s
    }
}

/// Evaluates Pipez filter rules for a single candidate `(dst, resource_id)`.
/// Mirrors `ItemPipeType.canInsert` / `FluidPipeType.canInsert`.
pub fn filter_allows<F>(
    mode: FilterMode,
    filters: &[FilterRule],
    dst: DirectionalPos,
    resource_id: &str,
    in_tag: F,
) -> bool
where
    F: Fn(&str, &str) -> bool,
{
    let raw_match = (|| {
        // Inverted rules block immediately if they match.
        for f in filters.iter().filter(|f| f.invert && f.matches_destination(dst)) {
            if f.matches_id(resource_id, &in_tag) {
                return false;
            }
        }
        // Regular rules: if none apply to this destination, allow; otherwise at least one must match.
        let mut has_regular = false;
        for f in filters.iter().filter(|f| !f.invert && f.matches_destination(dst)) {
            has_regular = true;
            if f.matches_id(resource_id, &in_tag) {
                return true;
            }
        }
        !has_regular
    })();

    match mode {
        FilterMode::Whitelist => raw_match,
        FilterMode::Blacklist => !raw_match,
    }
}

/// Per-channel configuration stored on an extracting pipe side.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde-support", derive(Serialize, Deserialize))]
pub struct ChannelConfig {
    pub redstone_mode: RedstoneMode,
    pub distribution: Distribution,
    pub filter_mode: FilterMode,
    pub filters: Vec<FilterRule>,
    pub rr_index: usize,
}

impl ChannelConfig {
    pub fn default_for(ty: PipeType) -> Self {
        Self {
            redstone_mode: RedstoneMode::Ignored,
            distribution: ty.default_distribution(),
            filter_mode: FilterMode::Whitelist,
            filters: Vec::new(),
            rr_index: 0,
        }
    }
}

/// Persisted state for one extracting side of a pipe block.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde-support", derive(Serialize, Deserialize))]
pub struct SideState {
    pub extracting: bool,
    pub disconnected: bool,
    pub upgrade: Option<Upgrade>,
    pub channels: [ChannelConfig; 4],
}

impl Default for SideState {
    fn default() -> Self {
        Self {
            extracting: false,
            disconnected: false,
            upgrade: None,
            channels: [
                ChannelConfig::default_for(PipeType::Item),
                ChannelConfig::default_for(PipeType::Fluid),
                ChannelConfig::default_for(PipeType::Energy),
                ChannelConfig::default_for(PipeType::Gas),
            ],
        }
    }
}

impl SideState {
    pub fn effective_redstone(&self, ty: PipeType) -> RedstoneMode {
        if can_change_redstone_mode(self.upgrade) {
            self.channels[ty.index()].redstone_mode
        } else {
            RedstoneMode::Ignored
        }
    }

    pub fn effective_distribution(&self, ty: PipeType) -> Distribution {
        if can_change_distribution_mode(self.upgrade) {
            self.channels[ty.index()].distribution
        } else {
            ty.default_distribution()
        }
    }

    pub fn effective_filter_mode(&self, ty: PipeType) -> FilterMode {
        if can_change_filter(self.upgrade) {
            self.channels[ty.index()].filter_mode
        } else {
            FilterMode::Whitelist
        }
    }

    pub fn effective_filters(&self, ty: PipeType) -> &[FilterRule] {
        if can_change_filter(self.upgrade) {
            &self.channels[ty.index()].filters
        } else {
            &[]
        }
    }

    pub fn has_data(&self) -> bool {
        self.extracting || self.disconnected || self.upgrade.is_some()
    }
}

/// Persisted data for a single pipe block entity.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde-support", derive(Serialize, Deserialize))]
pub struct PipeData {
    pub kind: PipeKind,
    pub sides: [SideState; 6],
}

impl PipeData {
    pub fn new(kind: PipeKind) -> Self {
        Self {
            kind,
            sides: std::array::from_fn(|_| SideState::default()),
        }
    }

    pub fn side(&self, dir: Dir) -> &SideState {
        &self.sides[dir.index()]
    }

    pub fn side_mut(&mut self, dir: Dir) -> &mut SideState {
        &mut self.sides[dir.index()]
    }

    pub fn has_any_extracting(&self) -> bool {
        self.sides.iter().any(|s| s.extracting)
    }

    pub fn has_any_data(&self) -> bool {
        self.sides.iter().any(SideState::has_data)
    }
}

/// A destination reached through a pipe network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetworkDest {
    /// Position of the target block (container/tank/energy storage).
    pub pos: [i32; 3],
    /// Face of the target block being inserted into (opposite of the pipe's outgoing direction).
    pub side: Dir,
    /// Pipe graph hop distance from the extracting pipe.
    pub distance: u32,
}

impl NetworkDest {
    pub const fn as_directional_pos(self) -> DirectionalPos {
        DirectionalPos::new(self.pos, self.side)
    }
}

/// Maximum number of pipe blocks explored in a single BFS (lag guard).
pub const MAX_NETWORK_PIPES: usize = 512;

/// Pure BFS over a pipe graph to discover all reachable non-pipe destination faces.
///
/// `is_same_pipe(pos)` returns true if `pos` holds a pipe of the same `PipeKind`.
/// `is_disconnected(pos, dir)` returns true if `pos` has disconnected its `dir` arm.
/// `is_extracting(pos, dir)` returns true if `pos` is extracting on its `dir` arm.
/// `is_valid_dest(pos, side)` returns true if the non-pipe block at `pos` accepts the pipe type from `side`.
pub fn discover_destinations<F1, F2, F3, F4>(
    origin: [i32; 3],
    origin_extract_side: Dir,
    mut is_same_pipe: F1,
    mut is_disconnected: F2,
    mut is_extracting: F3,
    mut is_valid_dest: F4,
) -> Vec<NetworkDest>
where
    F1: FnMut([i32; 3]) -> bool,
    F2: FnMut([i32; 3], Dir) -> bool,
    F3: FnMut([i32; 3], Dir) -> bool,
    F4: FnMut([i32; 3], Dir) -> bool,
{
    let mut visited: BTreeSet<[i32; 3]> = BTreeSet::new();
    let mut seen_dest: BTreeSet<([i32; 3], Dir)> = BTreeSet::new();
    let mut queue: VecDeque<([i32; 3], u32)> = VecDeque::new();
    let mut dests: Vec<NetworkDest> = Vec::new();

    let source_pos = origin_extract_side.step(origin);

    visited.insert(origin);
    queue.push_back((origin, 0));

    while let Some((pipe_pos, dist)) = queue.pop_front() {
        for dir in Dir::ALL {
            if pipe_pos == origin && dir == origin_extract_side {
                continue;
            }
            if is_disconnected(pipe_pos, dir) {
                continue;
            }
            let neighbor = dir.step(pipe_pos);
            let opp = dir.opposite();

            if is_same_pipe(neighbor) {
                if !is_disconnected(neighbor, opp) && visited.len() < MAX_NETWORK_PIPES && visited.insert(neighbor) {
                    queue.push_back((neighbor, dist + 1));
                }
            } else {
                // Never push back into the exact source face we are extracting from.
                if neighbor == source_pos && opp == origin_extract_side.opposite() {
                    continue;
                }
                // Never insert into an extracting face of another pipe.
                if is_extracting(pipe_pos, dir) {
                    continue;
                }
                if seen_dest.insert((neighbor, opp)) && is_valid_dest(neighbor, opp) {
                    dests.push(NetworkDest {
                        pos: neighbor,
                        side: opp,
                        distance: dist + 1,
                    });
                }
            }
        }
    }

    dests
}

/// Orders destinations according to `Distribution`.
pub fn sort_destinations(dests: &mut [NetworkDest], dist: Distribution, rng_seed: u64) {
    match dist {
        Distribution::Nearest => dests.sort_by_key(|d| (d.distance, d.pos, d.side)),
        Distribution::Furthest => dests.sort_by_key(|d| (std::cmp::Reverse(d.distance), d.pos, d.side)),
        Distribution::RoundRobin => dests.sort_by_key(|d| (d.distance, d.pos, d.side)),
        Distribution::Random => {
            let mut s = rng_seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
            for i in (1..dests.len()).rev() {
                s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let j = ((s >> 33) as usize) % (i + 1);
                dests.swap(i, j);
            }
        }
    }
}

/// Computes the 6-arm connection bitmask `(connected, extracting)` for blockstate updates.
pub fn compute_blockstate_flags(
    data: &PipeData,
    same_pipe: [bool; 6],
    can_connect_block: [bool; 6],
) -> ([bool; 6], [bool; 6]) {
    let mut connected = [false; 6];
    let mut extracting = [false; 6];
    for dir in Dir::ALL {
        let i = dir.index();
        let s = data.side(dir);
        if s.disconnected {
            connected[i] = false;
            extracting[i] = false;
        } else if same_pipe[i] {
            connected[i] = true;
            extracting[i] = false;
        } else if can_connect_block[i] {
            connected[i] = true;
            extracting[i] = s.extracting;
        } else {
            connected[i] = false;
            extracting[i] = false;
        }
    }
    (connected, extracting)
}

/// Maps a hit position inside a block `(0..1, 0..1, 0..1)` to the clicked pipe arm direction,
/// or `None` if the player clicked the central core `[5/16..11/16]^3`.
pub fn hit_to_pipe_side(hit_local: [f64; 3], connected: [bool; 6]) -> Option<Dir> {
    let [x, y, z] = hit_local;
    let lo = 5.0 / 16.0;
    let hi = 11.0 / 16.0;
    if x >= lo && x <= hi && y >= lo && y <= hi && z >= lo && z <= hi {
        return None;
    }
    let candidates = [
        (Dir::Down, y < lo),
        (Dir::Up, y > hi),
        (Dir::North, z < lo),
        (Dir::South, z > hi),
        (Dir::West, x < lo),
        (Dir::East, x > hi),
    ];
    for (dir, in_zone) in candidates {
        if in_zone && connected[dir.index()] {
            return Some(dir);
        }
    }
    // Fallback: closest face direction outside the core if connected.
    let mut best: Option<(Dir, f64)> = None;
    let dists = [
        (Dir::Down, lo - y),
        (Dir::Up, y - hi),
        (Dir::North, lo - z),
        (Dir::South, z - hi),
        (Dir::West, lo - x),
        (Dir::East, x - hi),
    ];
    for (dir, d) in dists {
        if connected[dir.index()] && d > 0.0 && best.is_none_or(|(_, bd)| d > bd) {
            best = Some((dir, d));
        }
    }
    best.map(|(d, _)| d)
}

/// Compact key string for world JSON persistence (`"dim|x,y,z"`).
pub fn pos_key(dim: &str, pos: [i32; 3]) -> String {
    format!("{dim}|{},{},{}", pos[0], pos[1], pos[2])
}

pub fn parse_pos_key(key: &str) -> Option<(&str, [i32; 3])> {
    let (dim, coords) = key.split_once('|')?;
    let mut it = coords.split(',');
    let x = it.next()?.parse().ok()?;
    let y = it.next()?.parse().ok()?;
    let z = it.next()?.parse().ok()?;
    if it.next().is_some() {
        return None;
    }
    Some((dim, [x, y, z]))
}

/// In-memory pipe store keyed by `(dimension, block_pos)`.
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "serde-support", derive(Serialize, Deserialize))]
pub struct PipeStore {
    pub pipes: BTreeMap<String, PipeData>,
}

impl PipeStore {
    pub fn get(&self, dim: &str, pos: [i32; 3]) -> Option<&PipeData> {
        self.pipes.get(&pos_key(dim, pos))
    }

    pub fn get_mut(&mut self, dim: &str, pos: [i32; 3]) -> Option<&mut PipeData> {
        self.pipes.get_mut(&pos_key(dim, pos))
    }

    pub fn get_or_insert(&mut self, dim: &str, pos: [i32; 3], kind: PipeKind) -> &mut PipeData {
        self.pipes
            .entry(pos_key(dim, pos))
            .or_insert_with(|| PipeData::new(kind))
    }

    pub fn remove(&mut self, dim: &str, pos: [i32; 3]) -> Option<PipeData> {
        self.pipes.remove(&pos_key(dim, pos))
    }

    pub fn prune_empty(&mut self) {
        self.pipes.retain(|_, data| data.has_any_data());
    }

    #[cfg(feature = "serde-support")]
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    #[cfg(feature = "serde-support")]
    pub fn from_json(raw: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(raw)
    }
}

/// All item IDs belonging to Pipez (for creative tab / validation).
pub const ALL_ITEMS: &[&str] = &[
    "conduitx:item_pipe",
    "conduitx:fluid_pipe",
    "conduitx:energy_pipe",
    "conduitx:universal_pipe",
    "conduitx:gas_pipe",
    "conduitx:basic_upgrade",
    "conduitx:improved_upgrade",
    "conduitx:advanced_upgrade",
    "conduitx:ultimate_upgrade",
    "conduitx:infinity_upgrade",
    "conduitx:wrench",
    "conduitx:filter_destination_tool",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_server_config_rates_and_speeds() {
        assert_eq!(PipeType::Item.speed_ticks(None), 20);
        assert_eq!(PipeType::Item.rate(None), 4);
        assert_eq!(PipeType::Item.speed_ticks(Some(Upgrade::Basic)), 15);
        assert_eq!(PipeType::Item.rate(Some(Upgrade::Basic)), 8);
        assert_eq!(PipeType::Item.speed_ticks(Some(Upgrade::Improved)), 10);
        assert_eq!(PipeType::Item.rate(Some(Upgrade::Improved)), 16);
        assert_eq!(PipeType::Item.speed_ticks(Some(Upgrade::Advanced)), 5);
        assert_eq!(PipeType::Item.rate(Some(Upgrade::Advanced)), 32);
        assert_eq!(PipeType::Item.speed_ticks(Some(Upgrade::Ultimate)), 1);
        assert_eq!(PipeType::Item.rate(Some(Upgrade::Ultimate)), 64);

        assert_eq!(PipeType::Fluid.rate(None), 50);
        assert_eq!(PipeType::Fluid.rate(Some(Upgrade::Ultimate)), 10_000);

        assert_eq!(PipeType::Energy.rate(None), 256);
        assert_eq!(PipeType::Energy.rate(Some(Upgrade::Ultimate)), 131_072);

        assert_eq!(PipeType::Gas.rate(None), 200);
        assert_eq!(PipeType::Gas.rate(Some(Upgrade::Ultimate)), 40_000);
    }

    #[test]
    fn upgrade_capabilities_match_upstream() {
        assert!(!can_change_redstone_mode(None));
        assert!(can_change_redstone_mode(Some(Upgrade::Basic)));
        assert!(!can_change_distribution_mode(Some(Upgrade::Basic)));
        assert!(can_change_distribution_mode(Some(Upgrade::Improved)));
        assert!(!can_change_filter(Some(Upgrade::Improved)));
        assert!(can_change_filter(Some(Upgrade::Advanced)));
        assert!(can_change_filter(Some(Upgrade::Ultimate)));
        assert!(can_change_filter(Some(Upgrade::Infinity)));
    }

    #[test]
    fn filter_whitelist_blacklist_and_invert() {
        let dst = DirectionalPos::new([1, 0, 0], Dir::West);
        let rules = vec![
            FilterRule {
                target: "#minecraft:logs".to_string(),
                destination: None,
                invert: false,
            },
            FilterRule {
                target: "minecraft:oak_log".to_string(),
                destination: None,
                invert: true,
            },
        ];
        let tag_fn = |id: &str, tag: &str| tag == "minecraft:logs" && id.ends_with("_log");
        assert!(filter_allows(
            FilterMode::Whitelist,
            &rules,
            dst,
            "minecraft:spruce_log",
            tag_fn
        ));
        assert!(!filter_allows(
            FilterMode::Whitelist,
            &rules,
            dst,
            "minecraft:oak_log",
            tag_fn
        ));
        assert!(!filter_allows(
            FilterMode::Whitelist,
            &rules,
            dst,
            "minecraft:stone",
            tag_fn
        ));
        assert!(filter_allows(
            FilterMode::Blacklist,
            &rules,
            dst,
            "minecraft:stone",
            tag_fn
        ));
        assert!(!filter_allows(
            FilterMode::Blacklist,
            &rules,
            dst,
            "minecraft:spruce_log",
            tag_fn
        ));
    }

    #[test]
    fn bfs_discovers_destinations_and_respects_disconnect() {
        let pipes: BTreeSet<[i32; 3]> = [[0, 0, 0], [1, 0, 0], [2, 0, 0]].into_iter().collect();
        let chests: BTreeSet<[i32; 3]> = [[-1, 0, 0], [3, 0, 0], [1, 1, 0]].into_iter().collect();

        let dests = discover_destinations(
            [0, 0, 0],
            Dir::West,
            |p| pipes.contains(&p),
            |p, d| p == [1, 0, 0] && d == Dir::Up,
            |p, d| p == [0, 0, 0] && d == Dir::West,
            |p, _| chests.contains(&p),
        );
        assert_eq!(dests.len(), 1);
        assert_eq!(dests[0].pos, [3, 0, 0]);
        assert_eq!(dests[0].side, Dir::West);
        assert_eq!(dests[0].distance, 3);
    }

    #[test]
    fn hit_to_pipe_side_detects_core_and_arms() {
        let conn = [true; 6];
        assert_eq!(hit_to_pipe_side([0.5, 0.5, 0.5], conn), None);
        assert_eq!(hit_to_pipe_side([0.1, 0.5, 0.5], conn), Some(Dir::West));
        assert_eq!(hit_to_pipe_side([0.9, 0.5, 0.5], conn), Some(Dir::East));
        assert_eq!(hit_to_pipe_side([0.5, 0.1, 0.5], conn), Some(Dir::Down));
        assert_eq!(hit_to_pipe_side([0.5, 0.9, 0.5], conn), Some(Dir::Up));
        assert_eq!(hit_to_pipe_side([0.5, 0.5, 0.1], conn), Some(Dir::North));
        assert_eq!(hit_to_pipe_side([0.5, 0.5, 0.9], conn), Some(Dir::South));
    }
}
