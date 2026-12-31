# Development

## Local setup

Requires stable Rust and Docker.

```sh
docker compose up -d --wait           # Postgres and Mailpit
cargo loco start --server-and-worker  # http://localhost:5150
```

Mail sent in development appears at <http://localhost:8025>.

The agents return a fixed stub reply by default. To get real replies, run a model on another computer: see [docs/llama-cpp.md](docs/llama-cpp.md).

Architecture, code conventions, and testing are covered in [AGENTS.md](AGENTS.md).

## Before committing

These match the CI jobs:

```sh
cargo fmt --all -- --check
cargo clippy --all-features -- -D warnings -W clippy::pedantic -W clippy::nursery -W rust-2018-idioms
cargo test --all-features --all
```

`cargo test` erases the database it connects to. Make sure `DATABASE_URL` is unset or points at a throwaway database.

## Commit messages

Use [Conventional Commits](https://www.conventionalcommits.org):

```
type(scope): message
```

```
feat(api): add workout session endpoint
fix(auth): reject expired reset tokens
chore(ci): remove unused Redis service
docs: describe the commit style
```

### Type

| Type | Use for |
|---|---|
| `feat` | New behavior for users or API clients |
| `fix` | A bug fix |
| `refactor` | Code changes that keep behavior the same |
| `perf` | Performance improvements |
| `test` | Changes to tests only |
| `docs` | Changes to documentation only |
| `chore` | Tooling, CI, dependencies, and other maintenance |

### Scope

The area of the project that changed, in lowercase. Common scopes are `api`, `auth`, `models`, `db`, `mailers`, `workers`, `tasks`, `config`, `ci`, `dev` (local tooling), and `deps`. Add new ones as the app grows, and leave the scope out when a change has no single area.

### Message

- Use the imperative mood: "add", not "added" or "adds".
- Start in lowercase and leave off the final period.
- Keep the whole first line under about 72 characters.
- If the reason isn't obvious, explain it in the body after a blank line.
- Mark a breaking change with `!`, as in `feat(api)!: rename the login response fields`, and explain it in the body.

### One logical change per commit

- Each commit should build and pass tests on its own.
- Keep a change together with its tests, migration, regenerated entities, and docs.
- Put unrelated fixes, refactors, and dependency updates in separate commits.
