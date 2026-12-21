# CockroachDB

Pantheon supports CockroachDB through its SQLAlchemy dialect. Install the
optional dependencies before configuring a CRDB connection:

```bash
pip install 'pantheon[cockroachdb]'
```

Use either URI form. Pantheon normalizes the short form to psycopg 3:

```text
cockroachdb://user:password@host:26257/database
cockroachdb+psycopg://user:password@host:26257/database
```

## Compatibility

Pantheon requires CockroachDB v23.2.28 or newer. We recommend CockroachDB
v25.2.10. CI tests v23.2.28 and v25.2.10. The full matrix (v23.2.28, v24.3.20,
v25.2.10, and v25.4.5) runs via the local compatibility suite
(`just crdb-test`, see [Persistent local matrix](#persistent-local-matrix)).

CockroachDB releases before v25.2 are deprecated. Support will be removed in
Pantheon v0.24.0. Until then, v23.2.28 and newer remain supported, and startup
logs a deprecation warning for releases before v25.2. Upgrade to v25.2 or newer
(v25.2.10 recommended) before upgrading to Pantheon v0.24.0.

CockroachDB v23.2 provides `READ COMMITTED` as an opt-in preview. Enable it
before starting Pantheon:

```sql
SET CLUSTER SETTING sql.txn.read_committed_isolation.enabled = true;
```

Pantheon checks the effective isolation level at startup and fails with an
actionable error instead of silently running v23.2 transactions as
`SERIALIZABLE`.

The engine uses `READ COMMITTED`. Pantheon preserves explicit row locks and
can replay database-only transaction callbacks after SQLSTATE `40001` errors.
It never retries constraint failures or external side effects. Operations
that span the conversation database and the Pantheon metadata database run as
two independent transactions (as on every backend), so each database stays
internally consistent but a retry exhaustion between the two phases can leave
the first commit in place without the second.

An empty CRDB database is required for the first startup. Pantheon creates the
current schema directly and stamps the current Alembic revision. It does not
run the historical PostgreSQL migration chain. A database left at a partial
revision by an earlier migration attempt is unsupported and must be replaced
with a new empty database. A first bootstrap interrupted mid-run is repaired
automatically when the same Pantheon version restarts; if Pantheon is upgraded
before that repair completes, startup fails and the database must be replaced
with a new empty one.

Existing CRDB databases created by a supported Pantheon release use normal
Alembic upgrades for subsequent migrations.

## Connection pool

Server databases default to 200 pooled connections, 20 overflow connections,
and a 10-second pool wait, matching the server's worker concurrency. These
global settings override the defaults for PostgreSQL, MySQL, and CRDB:

- `PANTHEON_DB_POOL_SIZE`
- `PANTHEON_DB_MAX_OVERFLOW`
- `PANTHEON_DB_POOL_TIMEOUT`

Blank values use the defaults. `PANTHEON_DB_POOL_SIZE=0` removes the base-pool
limit, `PANTHEON_DB_MAX_OVERFLOW=-1` permits unlimited overflow, and the pool
timeout accepts non-negative fractional seconds.

## Persistent local matrix

OrbStack supports the Docker Compose commands used by these recipes:

```bash
just crdb-up
just crdb-test
just crdb-stop
```

The four services use named volumes, so `crdb-stop` and later `crdb-up` retain
all data. SQL ports are 26323, 26324, 26325, and 26326 in version order.

To delete every local CRDB volume and start clean, run this explicitly
destructive command:

```bash
just crdb-reset
```
