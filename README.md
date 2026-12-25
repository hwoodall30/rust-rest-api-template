# Rust server template

Axum 0.8, Tokio, sqlx and Postgres. Two layers per feature: **handlers** for route logic,
**db** for data access. A third, **ops**, is added only to features whose rules other
features or background jobs must share.

## Run locally

```sh
docker compose up -d
cp .env.example .env   # then set DEV_BEARER_TOKEN, e.g. openssl rand -hex 32
cargo run
```

Migrations in `migrations/` run on startup. The dev token grants admin access, so use it only
on a trusted network.

```sh
token=...   # the DEV_BEARER_TOKEN from .env
curl -X POST localhost:3000/widgets -H "Authorization: Bearer $token" \
  -H 'Content-Type: application/json' -d '{"name":"Sample"}'
curl localhost:3000/widgets -H "Authorization: Bearer $token"
```

## Layout

```
src/
  main.rs           composition root: env, pool, migrations, serve
  lib.rs
  app.rs            route table and the auth line
  config.rs         every env var, read once at startup
  state.rs          AppState: shared infrastructure only (pool, verifier, clients)
  test_support.rs   the app over a real database, and one way to call it
  shared/           code every module uses; no routes, no feature logic
    auth.rs           TokenVerifier, Caller, the dev/test StaticTokenVerifier
    database.rs       Db, Tx, Conn, DbResult, Executor: the only Postgres names outside db.rs
    error.rs          AppError, error codes, and the one place an error becomes a response
    extract.rs        Path / ValidQuery / ValidJson: uniform 400/413/415, #[validate] rules
    pagination.rs     PageQuery / Page<T>: the shared list contract
    path_segment.rs   SafePathSegment: a path param safe to put inside a storage key
  middleware/       all middleware logic, one file per concern
    mod.rs            apply(): the global stack and its order, in one place
    guards.rs         require_auth (the auth line) and the Caller / Admin extractors
    request_id.rs     x-request-id: kept or generated, returned on every response
    trace.rs          one span per request, carrying the request id
    panic.rs          a panic becomes a logged JSON 500
    cors.rs           allowed browser origins
    timeout.rs        per-request ceiling, a JSON 503
    tests.rs          the stack, tested without a database
  modules/          one folder per feature
    widgets/
      mod.rs          router() with every path the feature serves
      types.rs        the row, request bodies, queries, responses
      handlers.rs     route logic
      db.rs           queries (private to the feature)
      ops.rs          what other features may call: stock changes and their rules
      tests.rs        route tests against a real database
    orders/         second example: rules in ops.rs, transactions and joins across modules
migrations/         sqlx migrations, one file per change
```

## Conventions

These rules keep the codebase consistent as it grows. Follow them in every feature.

**Handlers own route logic.** A handler extracts validated input, calls `db` (or `ops`), and
decides the response: which status code and error code, who may call it, and which steps go
in one transaction. Handlers are the only code that picks an HTTP status.

**`db` owns data access.** Write one function per query. It takes `db: impl Executor<'_>` as
its first argument, takes inputs from `types`, and returns `DbResult<_>`. It reports facts
(`Option`, `bool`, rows affected) and never builds an `AppError` or touches axum. A function
that must run several statements takes `conn: &mut Conn` instead, because an `impl Executor`
is used up by its first query; it passes `&mut *conn` to each query. Declare it `mod db;`:
no other feature can call it.

**Add `ops.rs` when a feature's rules must be shared.** That means another feature needs to
change this one's data, or something other than a route (a background job, a queue
consumer, a CLI) needs the same operation. Plain CRUD stays two layers, as most of `widgets`
does. An op:

- takes `&mut Conn` when it writes and never opens a transaction. The caller opens one, passes
  `&mut tx`, and commits, so ops from several features can share one transaction;
- takes `&Caller` from `shared::auth` when access depends on who is calling;
- validates its own input, because callers that are not HTTP skip `ValidJson`;
- returns the feature's error enum (`OrderError`, `StockError`), never an `AppError`.

The feature's handlers then shrink to: extract, begin, call one op, commit, respond.
`src/modules/orders/` is the worked example, and `ops_run_without_http` in its tests shows a
job calling an op.

**Errors have a stable `code`.** Every error response is
`{ "error": { "code": "…", "message": "…" } }`. A validation failure adds
`"fields": { "<field>": ["<rule>", …] }`. Clients and tests match on `code`; `message` is
for people and may change. A handler raises one with `AppError::not_found(code, message)`,
`conflict`, `unprocessable` or `bad_request`. A feature with ops maps its error enum in one
`impl From<FeatureError> for AppError` in its `handlers.rs`. That is the only place the
feature's errors get a status and a code. Codes are snake_case and name the problem
(`insufficient_stock`, `order_already_cancelled`), not the status.

**Outside `db.rs` files, name the database only through `shared::database`.** Handlers take
`State<Db>`, not `State<PgPool>`. To change databases, rewrite `shared/database.rs`, each module's
`db.rs`, `main.rs`, `migrations/` and the test setup; handlers stay the same.

**`types` holds every type the feature owns.** That covers the `FromRow` row, request bodies
(`Deserialize + Validate`), queries and any response shapes. Pass request types straight to `db`
rather than copying them into parameter structs. Types used by several features go in
`shared/`, as `shared/pagination.rs` does.

**`shared/` is for code with no feature in it.** Errors, extractors, pagination, the database
aliases, the auth seam. If code names a feature (`widgets`, `orders`), it belongs in that
module, not in `shared/`. `shared/` never imports from `modules/`.

**Features talk through `types` and `ops`.** Another feature's `db` and handlers are
private, so the compiler stops a feature from writing another's tables directly. Each
feature's `mod.rs` lists the features it depends on, and dependencies point one way (today:
orders → widgets). A feature never imports one that depends on it. When two features need
each other, the shared part belongs in a third. Once there are enough features for this to
matter, split them into workspace crates, and Cargo will refuse dependency cycles.

**Use a transaction when a handler makes several writes, including across modules.** Every
`db` function accepts an executor, so the same functions work inside a transaction. The module
that owns the use case opens it (`src/modules/orders/` is the worked example):

```rust
// orders/handlers.rs: the caller owns the transaction.
let mut tx = db.begin().await?;
let order = ops::place(&mut tx, &caller, &input).await?; // any error: drop → rollback
tx.commit().await?;

// orders/ops.rs: the op runs its writes, and other features' ops, on that transaction.
widgets::ops::take_stock(&mut *conn, input.widget_id, input.quantity).await?;
Ok(db::create(&mut *conn, &caller.subject, input).await?)
```

**Writes to a table go only through its owning feature, via its `ops`.** This applies even
inside another feature's transaction. Reads may join across features' tables. Put the join in
the `db` of the feature that owns the response, as `orders::db::get_detail` does.

**When a handler grows, pull out a function first.** If a handler gets long, or two handlers
share the same rule, move it into a plain function in the feature. Add `ops.rs` only when
something outside the feature's routes needs it too.

**Add traits only for external I/O you must fake in tests.** `TokenVerifier` is one, as are
email, payments and third-party APIs. Never put a trait in front of your own database; test
against Postgres instead.

**`AppState` holds infrastructure, not features.** Adding a feature never touches `state.rs`.

## Middleware

The global stack, outermost first: sensitive-header redaction, request ID, tracing, panic
catching, CORS, gzip compression, request timeout, body size limit. It is configured with
`REQUEST_TIMEOUT_SECS` (default 30), `BODY_LIMIT_BYTES` (default 1 MiB) and
`CORS_ALLOWED_ORIGINS` (comma-separated exact origins; empty means same-origin only).

**All middleware logic lives in `src/middleware/`, one file per concern.** Rate limiting goes
in `middleware/rate_limit.rs`, audit logging in `middleware/audit.rs`, and so on. Nowhere else
defines middleware.

**`middleware::apply` is the only place global middleware is attached, and it fixes the
order.** Order changes behavior: request ID before tracing so spans carry it, sensitive headers
before tracing so tokens never reach logs, CORS outside the auth line so preflights need no
token. Each layer in `apply` has a comment explaining its position. Keep that up when adding
one. `app.rs` calls `apply` once, after every route and the fallback.

**Middleware for a route group is defined in `middleware/` and attached where the group is
built.** Use `route_layer`, not `layer`, so unknown paths stay 404s. The auth line in `app.rs`
is the example. Middleware for a single module is attached inside that module's `router()`.

**Middleware that refuses a request returns `AppError`.** Every refusal (401, 413, 503, a
panic's 500) then has the same `{ "error": { "code", "message" } }` shape as handler errors.

**Use `tower-http` when it covers the need. Write a `from_fn` middleware when the response must
be an `AppError` or the logic is your own.** `timeout.rs` is the example.

**All guards live in `middleware/guards.rs`.** That includes the auth-line middleware
(`require_auth`) and the extractors a handler opts into (`Caller`, `Admin`). A new guard, such
as a role or tenant check, goes there too. Put the guard first in a handler's arguments, so an
unauthorized caller gets a 401 or 403 before any validation error. The token logic they rely
on stays in `shared/auth.rs`.

**Every middleware gets a test in `middleware/tests.rs`.** Those tests build a small router,
wrap it in `apply`, and need no database.

## Add a feature

1. Copy `src/modules/widgets/` to `src/modules/<feature>/` and add `pub mod <feature>;` to
   `src/modules/mod.rs`.
2. Add a migration: `migrations/<timestamp>_<description>.sql`.
3. Write `types.rs`, then `db.rs`, then `handlers.rs`, and list the routes in `mod.rs`. Keep
   `mod db;` private. Add `ops.rs` once another feature or a job needs the feature's rules,
   and list the features it depends on in `mod.rs`.
4. Merge `<feature>::router()` into `guarded` in `src/app.rs`, or into `open` if it is public.
5. Add `tests.rs` with `#[sqlx::test]`.

## Verify

Tests need a running Postgres. `#[sqlx::test]` creates and drops a database for each test.

```sh
docker compose up -d
export DATABASE_URL=postgres://postgres:postgres@localhost:5432/app
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

To check SQL against the schema at compile time, switch `sqlx::query_as(...)` to
`sqlx::query_as!(...)` and commit `.sqlx/` from `cargo sqlx prepare`.
