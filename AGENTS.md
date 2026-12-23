# AGENTS.md

Intermediate server for a single **Fantasy Premier League Draft** league. Rust
(Axum) backend polls the FPL Draft API, computes a live league table, serves
JSON + a small Vue frontend. Classic scoring leagues are the focus; H2H exists
but is not a priority.

## Architecture

```
Config → initializer → Client (web or local files)
                              │
              fetcher (60s)  │  computer (after fetch)
   FPL API → FplEndpoints → merge → clone → LeagueTable
                              │              │
                              └→ Axum: GET /table, /statistics, / (Vue)
```

- `src/main.rs` – CLI, wiring, routes
- `src/initializer.rs` – `AppConfig` (TOML/env), `AppContext`
- `src/fetcher.rs` – periodic fetch; failed endpoints keep previous value
- `src/computer.rs` – builds `LeagueTable` (totals, projections, auto-subs)
- `src/history_loader.rs` – loads finished gameweeks into `History`
- `src/statistics.rs` – builds `Statistics` from history + current gameweek
- `src/storage/table.rs` – **`LeagueTable` JSON contract with frontend**
- `src/storage/statistics.rs` – **`Statistics` JSON contract**
- `www/vue/` – frontend: `index.html`, `js/app.js`, `js/functions.js`

## Commands

```bash
cargo build
cargo run -- -f Config.toml          # or DOF_* env vars
cargo test
cargo clippy --all-targets
cargo fmt
cargo test full_flow                  # regression tests
```

Server: `server_port` (default 8000), serves frontend from `asset_path`.

## Code Style

- Owner must be able to read every change. Simple and clear beats clever.
- Ask when in doubt. Don't build for possible future use — mention it instead.
- **Function prefixes:** `get_` = reads FPL value (lookup/reformat ok),
  `compute_` = our own logic, `build_` = assembles JSON for frontend.
- Tests: one explicit expect line per value, no loops. Repetition is fine.
  Test names describe the specific behaviour.
- Before commit: `cargo test`, `cargo clippy --all-targets` (warning-free),
  `cargo fmt` must all pass. Use `#[expect(clippy::lint, reason = "...")]`
  not `#[allow]`.

## FPL API Quirks

Base: `https://draft.premierleague.com/api`

- **Two ids per team:** `league_entries[].entry_id` for `/entry/...` URLs and
  `team_code`; `league_entries[].id` for standings/H2H. Convert with
  `propcomp::get_league_entry_id` / `get_entry_id`.
- `live.elements[id].explain` is `Vec<[points_vec, fixture_id]>` — index 0 is
  point sources, index 1 is fixture id.
- Picks: `position` 1–11 = starting XI, 12–15 = bench. `subs` = auto-subs done.
- Bonus points appear in live data during matches. `compute_bonus_points`
  projects from BPS only when no bonus in `explain`.
- `finished_provisional` = "fixture is over".
- Don't shorten fetch intervals or add per-player requests without asking.

## Frontend

- Plain JS, no build step. Vue 3 global build from CDN. No npm/bundler.
- Components registered in `js/app.js` with template strings.
- Mobile first (~375px), no hover-only interactions, touch targets ≥ reasonable.
- If you change `LeagueTable` or `Statistics` shape, update the frontend
  in the same branch, and vice versa.

## Testing

- No network or gitignored `db/api` in tests. Committed snapshots in
  `tests/snapshots/` are fine.
- **Full-flow regression tests** in `src/full_flow_tests/` — one per snapshot.
  Run with `cargo test full_flow`.
- Small hand-written tests with `serde_json::json!` for edge cases.
- Priority: `compute_play_status`, projected totals, `compute_bonus_points`.
- Tests hitting real FPL API must be `#[ignore]`.

## Git Workflow

- One branch per feature/fix, from `master`. Name: `issue-<num>-<desc>` or
  short kebab-case.
- Agents may create branches and commit. Owner reviews.
- Small commits — one logical change each. No mixing formatting with behaviour.
- AI commits start with `Vibe: `. No `Co-Authored-By` or attribution lines.
- **Never push, force-push, merge to `master`, or open PRs without asking.**
- No devops changes (git hooks, CI/CD, Docker, `stack/`) without asking.
- Never commit secrets. `Config.toml` and `stack/.env` are gitignored.
