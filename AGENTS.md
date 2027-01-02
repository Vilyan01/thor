# Repository Guidelines

## Project Overview

Thor is a single-user fitness app, planned around two cooperating AI agents: a personal trainer and a nutritionist. They share memory in Postgres, and the app is used mostly from an iPad. Read `PRODUCT.md` before designing a feature.

**Current state:** the [Loco](https://loco.rs) 1.4 SaaS starter (users, JWT auth, auth emails) plus a cookie-session login page, the agent foundation (an AI gateway with tool calling, both agents, their shared memory, and the `agent:ask` task), today's workout on the signed-in home page (the trainer builds it, the operator reports it, and the trainer reviews it), and a weekly check-in (`/check-ins/new`) that the home page asks for once the last one is 7 days old. Foods, dinner recipes and their embeddings can be imported, but no agent uses them yet. There is no nutrition plan or vacation code. Read `design-system/thor/MASTER.md` before building a page. `README.md` is starter boilerplate.

## Architecture & Data Flow

Loco is "Rails for Rust". When unsure how something should work, do it the Rails way.

```
request → middleware (config/*.yaml) → controller → model method → SeaORM → Postgres
                                          ├→ mailer / worker → Postgres-backed queue
                                          └→ response struct (src/views, src/dtos) or Tera view
```

- `src/bin/main.rs` runs the CLI with `App` and `Migrator`. `src/app.rs` implements `Hooks`, which wires routes, workers, tasks, initializers, truncate, and seed.
- `src/controllers/auth.rs` serves JSON under `/api/auth`. `src/controllers/sessions.rs` signs browsers in and out with a cookie session (`/login`, `/logout`). `src/controllers/page.rs` renders `/` for the signed-in user. `src/controllers/workouts.rs` handles the workout panel on that page.
- `src/models/users.rs` holds the domain logic on top of the generated entity in `src/models/_entities/users.rs`.
- `src/ai/` is the AI gateway. `settings.ai.provider.kind` in config selects the provider: `stub` in development and tests, `openrouter` in production. `llama_cpp` is opt-in through `config/development.local.yaml`; see `docs/llama-cpp.md`. `src/ai/agents.rs` defines the trainer (Thor) and the nutritionist (Loki), whose notes are shared through `agent_memories`.
- `src/ai/prompt.rs` orders the prompt from most to least stable so providers can cache the prefix. Keep dates and other per-request values in the last part, and never update or delete `agent_memories` rows.
- `src/models/check_ins.rs` holds the weekly check-in and every number derived from it (`Model::metrics`): BMI, BMR, TDEE, the calorie target and the macros. They are computed in Rust and rendered into both agents' prompts by `prompt::render_check_ins`; a model never calculates them. **Nutrition plan, when it is built:** take the calorie and macro targets from `check_ins::Model::metrics` of the latest check-in, validate what Loki saves against them in the tool (as `Plan::parse` does for workouts), and use the `hunger` rating and notes as Loki's input. Do not let Loki derive or store its own targets.
- `foods` (USDA, amounts per 100 g) and `recipes` (amounts per serving) are filled by the tasks `foods:import` and `recipes:import` from the sources in `settings.nutrition`. Imports never delete rows, and skip recipes above `recipes::MAX_KCAL` per serving.
- `embeddings:backfill` stores a pgvector embedding for every food and recipe, and `src/models/embeddings.rs` searches them. `food_embeddings` and `recipe_embeddings` are not entities: `Cargo.toml` excludes them from `db entities`, because the generator cannot map `vector` columns. Keep a new vector table in that list too.
- Agents call tools through the `Toolbox` trait in `src/ai/tools.rs`. A tool validates its arguments and answers with the list of errors, so the model can correct them.
- `src/workers/workout_coach.rs` runs the trainer for one row of `workouts` and pushes the new panel to open pages over SSE (`GET /workouts/stream`). Broadcasts stay inside one process, so the page only updates by itself with `cargo loco start --server-and-worker`; with a separate worker it needs a reload.
- `settings.time_zone` in config decides which date is today. Use `Settings::today()` (`src/data/settings.rs`), never the server's local date.
- `src/initializers/view_engine.rs` sets up Tera and the Fluent `t()` function. Keep `assets/shared.ftl` outside `assets/i18n/`, or bundle building fails.

## Key Directories

| Path | Notes |
|---|---|
| `src/models/_entities/` | Generated from the DB schema. Never hand-edit |
| `src/views/` | Rust response structs. Tera templates live in `assets/views/` |
| `src/dtos/` | `ts-rs` typed API contract (`Page<T>`, `ApiError`); not used by any handler yet |
| `src/mailers/<name>/<mail>/` | `subject.t`, `html.t`, `text.t`, embedded at compile time |
| `src/fixtures/` | Seed YAML, also used by tests |
| `migration/src/` | SeaORM migrations |
| `charts/` | Helm charts: `thor` (app) and `thor-db` (Postgres). See `docs/deployment.md` |
| `.claude/skills/loco/` | Loco skill, also copied to `.agents/skills/loco/` |

Read these parts of the skill before writing Loco code:

- `SKILL.md`: starting point and task router
- `doctrine.md`: what good Loco code looks like
- `workflow.md`: generators and the column DSL
- `api-index.md`: public `loco_rs` symbols; check here before guessing an API name
- `recipes/`: how-tos for models, endpoints, workers, auth, tests, and more

## Development Commands

```sh
docker compose up -d --wait           # Postgres and Mailpit
cargo loco start                      # server only, http://localhost:5150
cargo loco start --server-and-worker  # also processes queued jobs
cargo loco routes                     # confirm an endpoint is wired
cargo loco doctor                     # check config and DB connectivity
cargo loco task user:create email:a@example.com name:"A B" password:"secret"
cargo loco task agent:ask agent:trainer prompt:"How should I start?"
cargo loco task foods:import          # then recipes:import, then embeddings:backfill
cargo loco generate <model|scaffold|controller|worker|mailer|task|migration> <name> ...
cargo loco db migrate && cargo loco db entities   # after every schema change, in this order
```

Before calling work done:

```sh
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```

CI lints more strictly than the local command. Reproduce it with:

```sh
cargo clippy --all-features -- -D warnings -W clippy::pedantic -W clippy::nursery -W rust-2018-idioms
```

## Code Conventions & Common Patterns

- **Generate, then edit.** Generators write the file, its `mod` line, its registration, and often a test. Hand-wiring is how a handler exists but returns 404. Keep the marker comments `tasks-inject` (`src/app.rs`) and `inject-above` (`migration/src/lib.rs`).
- **Fat model, slim controller.** Finders and creation go on `impl Model`. State transitions go on `impl ActiveModel`, consume `self`, and return the saved `Model`. Do not add `services/` or `repositories/`.

  ```rust
  let user = users::Model::find_by_email(&ctx.db, &params.email).await?;
  let user = user.into_active_model().set_forgot_password_sent(&ctx.db).await?;
  ```

- **Validation** lives in `Validatable` and runs from `before_save`, which also sets `pid` and `api_key` on insert.
- **Errors:** handlers return `Result<Response>` and use `?`; models return `ModelResult<T>`. Use typed helpers such as `unauthorized(..)` and `bad_request(..)`, because `Error::string` returns a 500. No `unwrap` or `expect` in handlers or workers.
- **Dependencies and state:** take `State(ctx): State<AppContext>` in handlers. Workers store a cloned `AppContext`. Read settings from `ctx.config`, never `std::env::var`.
- **Auth:** add an `auth: auth::JWT` parameter to protect a handler. The claim holds the user's `pid`.
- **Responses:** never serialize an entity, since `users::Model` contains the password hash and API key. Return a struct from `src/views/` or `src/dtos/`.
- **Async work:** use a `BackgroundWorker`, never `tokio::spawn`. Recurring work is a `Task` plus a `scheduler:` entry in config.
- **Transactions:** wrap multi-step invariants in `db.begin()` / `commit()`, as `create_with_password` does.
- **Batteries first:** check Loco's ORM, queue, scheduler, mailer, storage, and cache before adding a crate.
- **Charts:** any change under `charts/<name>/` must raise `version` in that chart's `Chart.yaml` (`MAJOR.MINOR.PATCH`): patch for fixes, minor for new values or resources, major when existing values change meaning. Run `scripts/check-chart-versions.sh origin/main` before committing. CI runs the same check and publishes each new version to `oci://ghcr.io/vilyan01/charts`.
- **Commits:** use `type(scope): message`, such as `feat(api): add workout endpoint`, with one logical change per commit. See `DEVELOPMENT.md`.
- **Naming:** plural tables and models (`users`), `noun:verb` tasks (`user:create`), kebab-case routes, and a `routes()` function per controller.

Existing behavior to know before changing auth:

- The app is single-tenant. There is no registration endpoint; `user:create` creates the account, and a second one is refused. Deployments use `user:bootstrap`, which does nothing once an account exists.
- `forgot` and `reset` return 200 even on unknown or invalid input, to avoid exposing which emails exist.
- Login does not require a verified email; the response reports `is_verified`.
- Magic links only work for `@example.com` and `@gmail.com` addresses (`src/controllers/auth.rs`).
- The password reset email links to `/reset#<token>`, a page that does not exist yet.

## Important Files

- `src/app.rs`: all application wiring
- `src/models/users.rs`: reference for model code
- `src/controllers/auth.rs`: reference for JSON endpoints
- `config/{development,test,production}.yaml`: all settings, including middleware
- `.cargo/config.toml`: defines the `cargo loco` and `cargo playground` aliases
- `.github/workflows/ci.yaml`: format, lint, and test jobs

## Runtime/Tooling Preferences

- Stable Rust and Cargo; no toolchain is pinned. There is no Node project, so do not add npm or Bun tooling unless a frontend is requested.
- Rustfmt uses `max_width = 100`.
- `Cargo.lock` is committed. Include its changes when dependencies change.
- **Postgres is required** for both data and the queue. The default is `loco:loco@localhost:5432`, with databases `thor_development` and `thor_test`. `compose.yaml` provides both; `docker compose down -v` deletes their data. The server needs the `vector` extension (pgvector).
- **Development mail** goes to SMTP on `localhost:1025`. `compose.yaml` runs Mailpit there, with an inbox at <http://localhost:8025>. To go without it, set `stub: true` under `mailer`.
- **Queued jobs, including mail, need a worker.** Development and production use `BackgroundQueue`, so plain `cargo loco start` enqueues jobs without running them.
- **The cache is a no-op** until a `cache:` block is added to config. Writes succeed but nothing is stored.
- Production requires `DATABASE_URL`, `QUEUE_URL`, `JWT_SECRET`, `SESSION_SECRET`, `HOST`, `OPENROUTER_API_KEY`, and `OPENROUTER_MODEL`. Mail is off unless `MAILER_ENABLED=true`, which also needs `MAILER_HOST`, `MAILER_USER`, and `MAILER_PASSWORD`. Redis is not used, despite mentions in CI and a config comment.
- Put local overrides in `config/*.local.yaml`, which is gitignored.

## Testing & QA

> **Warning:** `config/test.yaml` truncates and recreates its database, and `DATABASE_URL` overrides the default in every environment. Unset it, or point it at a throwaway database, before running `cargo test`.

Tests use Loco's harness, `serial_test`, and `insta`, against a real Postgres.

```sh
cargo test                                         # everything
cargo test --test mod requests::auth::can_register # one test
cargo test --test mod views::                      # view rendering, no database needed
```

- Tests form one target, `tests/mod.rs`, whose modules mirror `src/`. Declare new files in the matching `mod.rs`.
- Put `#[serial]` on every test that touches the database.
- Use `request::<App, _, _>(|request, ctx| async move { .. })` for HTTP tests, and `boot_test::<App>()` for models and tasks. Load fixtures with `seed::<App>(&boot.app_context)`.
- Mail is stubbed and workers run inline. Assert on `ctx.mailer.unwrap().deliveries()`.
- Snapshot only the fields under test, never a whole `Model`. Redact changing values with `cleanup_user_model()`. Review `.snap` diffs, and do not commit `.snap.new` files.
- `init_user_login` in `tests/requests/prepare_data.rs` returns a logged-in, verified user and its token; pass the token to `auth_header`.
- There is no coverage tooling or threshold. Add request tests for new endpoints and model tests for new domain methods.
