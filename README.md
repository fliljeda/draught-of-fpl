## Concept
Draught of FPL is an intermediator for a [Fantasy Premier League Draft](https://draft.premierleague.com) league

While the official site has almost all the good information that you could want, it falls short in
some aspects, most notably an updated overview of the entire league. The main feature of this
application is to provide a view of the league table that is updated during the games.
This is done using the API used and provided by the official web page.

All APIs from the leagues are publicly available and the only necessity for logging in with
credentials is to find your league ID

## How it works

1. Reads the configuration, most importantly the ID of the league.
2. A fetch task gets new data from the FPL API every 60 seconds.
3. A compute task builds the league table every 30 seconds, including projected bonus points and
   projected auto-subs.
4. An [Axum](https://github.com/tokio-rs/axum) web server serves the table as JSON on `/table` and
   the frontend in `www/vue`, which shows the table and updates it every 30 seconds.

The fields of the table are explained by the comments in `src/storage/table.rs`.

## Getting started

Copy the example configuration and set your league ID in it:

```
cp Config.toml.example Config.toml
cargo run -- -f Config.toml
```

Then open http://localhost:8000. Run it from the repository root, since the frontend is served
from `./www/vue` by default.

Without `-f`, the configuration is read from environment variables instead. Only the league ID is
required:

| Config.toml   | Environment variable | Default        |
|---------------|----------------------|----------------|
| `league_id`   | `DOF_LEAGUE_ID`      | required       |
| `local_fetch` | `DOF_LOCAL_FETCH`    | `false`        |
| `local_url`   | `DOF_LOCAL_URL`      | `/fpl/api`     |
| `server_port` | `DOF_SERVER_PORT`    | `8000`         |
| `asset_path`  | `DOF_ASSET_PATH`     | `./www/vue`    |

Set `RUST_LOG=draught_of_fpl=debug` for more logging. The default level is INFO.

### Getting league code from FPL

Go to [FPL Draft website](https://draft.premierleague.com) and login with your credentials.

Open https://draft.premierleague.com/api/bootstrap-dynamic in the browser and find the
set called "leagues" and select the ID of the league you want to set up the server.
```
"leagues": [
       {
         "id": 1337,
         "name": "Example League",
         "scoring": "c"
       },
```

### Local database

If you don't want to stress the official FPL servers, the data can be read from files instead.
Set `local_fetch = true`, and `local_url` to a folder laid out like the API's URL paths. For
example, `/bootstrap-static` is then read from `<local_url>/bootstrap-static`.

`db/create-db.py` builds such a folder in `db/api`. It needs Python with `requests`, and the league
ID as its argument. `--all-gws` fetches every gameweek so far instead of only the current one.

```
cd db
python create-db.py 1337
```

The data is frozen in time, and the script does not overwrite existing files, so remove `db/api`
before running it again.

## Tests

```
cargo test
```

The tests run offline on saved FPL responses in `tests/snapshots/`. `db/snapshot.py` saves new
ones, with the league members' names replaced.

## Docker and deployment

`docker/build_app_container.sh` builds the image as `dof:latest`, and
`docker/run_app_container.sh` runs it on port 8000.

The deployment in `stack/` runs the image behind Traefik, which also handles HTTPS with Let's
Encrypt. See `stack/DEPLOYREADME.md`.

## Contributing

`AGENTS.md` describes the code layout, the conventions for commits and tests, and the quirks of
the FPL API.
