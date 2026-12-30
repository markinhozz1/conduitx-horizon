# ConduitX

Sleek brushed-steel conduits with luminous rings for high-speed **item**, **fluid**, **energy**, and **gas** logistics in **Horizon** (Minecraft `26.3`, `api = "0.2"`, Rust/WASM).

## Features

- **5 Original 3D Conduit Blocks** (chamfered brushed-steel hubs, raised titanium clamping collars, luminous rings, and bolted extraction flanges):
  - `conduitx:item_pipe` — **Item Conduit** (Amber `#F59E0B`)
  - `conduitx:fluid_pipe` — **Fluid Conduit** (Cyan `#06B6D4`)
  - `conduitx:energy_pipe` — **Energy Conduit** (Violet `#8B5CF6`)
  - `conduitx:universal_pipe` — **Universal Conduit** (Prism — Item + Fluid + Energy in one block)
  - `conduitx:gas_pipe` — **Gas Conduit** (Emerald `#10B981`, registered with model/recipe; transport is a no-op until a gas capability exists)
- **5 Upgrade Modules** (`basic`, `improved`, `advanced`, `ultimate`, `infinity`) matching full tier transfer speeds:
  - Items: `4 / 8 / 16 / 32 / 64 / ∞` items every `20 / 15 / 10 / 5 / 1 / 1` ticks
  - Fluids: `50 / 100 / 500 / 2,000 / 10,000 / ∞` mB/tick
  - Energy: `256 / 1,024 / 8,192 / 32,768 / 131,072 / ∞` FE/tick
  - Gas: `200 / 400 / 2,000 / 8,000 / 40,000 / ∞` mB/tick
- **Tools**: **ConduitX Configurator** (`conduitx:wrench`) & **Route Marker** (`conduitx:filter_destination_tool`).
- **Real Horizon Capability Integration**: uses native `ITEMS`, `FLUIDS`, and `ENERGY` capabilities inside atomic `host.transaction` blocks.
- **Custom Extract GUI**: module swap, Redstone Mode (`Ignored`, `Off When Powered`, `On When Powered`, `Always Off`), Distribution (`Nearest`, `Furthest`, `Round Robin`, `Random`), Filter Mode (`Whitelist`/`Blacklist`), filter add/invert/remove, and multi-channel tabs for `Universal Conduit`.
- **Per-world Persistence**: stored in `<save>/horizon-mod-data/conduitx/pipes.json` with clean lifecycle flushing/resetting.
- **Localization**: `en_us` and `pt_br`.

## Commands

- `/conduitx` — mod summary and tracked conduit count
- `/conduitx list` — list extracting conduits
- `/conduitx info <pos>` — inspect a conduit at a block position
- `/conduitx_client` — client UI status

## Build & Verify

```bash
cargo test --workspace
cd mod && cargo-horizon-mod build --wasm
cargo-horizon-mod check target/horizon-mod/conduitx.hmod --json
```

## License

MIT — see [LICENSE](./LICENSE). Inspired by the Pipez mod concept; built from scratch with original Rust code, 3D models, textures, and brand identity for Horizon.
