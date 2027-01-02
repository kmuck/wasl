# auth

An authentication service in WaSL, with a real database and a real cache:

- `POST /login` with `{"email": "…", "password": "…"}` checks the password in
  **Postgres**, through `wasi:sql`, and opens a session in **Redis**, through
  `wasi:keyvalue`. It answers `{"token": "…"}`, or 401.
- `GET /me` with `Authorization: Bearer <token>` reads the session from Redis alone,
  without a query to Postgres, and answers `{"id": 1, "name": "Ada Lovelace"}`, or 401.
- `POST /logout` closes the session: 204.

The passwords are bcrypt hashes that Postgres compares itself (`crypt` of `pgcrypto`),
so the hash never leaves the database. A session is the value of its token in the
bucket `sessions`, with its expiry: `wasi:keyvalue` has no expiry of its own, so an
expired session is deleted when it is read.

`wasi:sql` and `wasi:keyvalue` are WASI proposals that are not stable yet: `weasel`
implements them itself, from the copies of their WIT in
[`weasel/wit`](../../weasel/wit/README.md). The component never sees the URL or the
password of the database: it opens the database `users`, and `weasel` decides what
`users` is.

## Run it

```sh
createdb auth
psql -d auth -f db/schema.sql     # the users ada@example.com and alan@example.com
redis-server --daemonize yes

weasel serve auth --sql users=postgres://localhost/auth --kv redis://localhost
```

Without `--kv`, the sessions are kept in the memory of `weasel`, until it stops.

```sh
curl -d '{"email": "ada@example.com", "password": "analytical-engine"}' http://127.0.0.1:8080/login
# {"token":"3f9c…"}
curl -H "Authorization: Bearer 3f9c…" http://127.0.0.1:8080/me
# {"id":1,"name":"Ada Lovelace"}
curl -X POST -H "Authorization: Bearer 3f9c…" http://127.0.0.1:8080/logout
```

`weasel test` runs the tests of the sessions on the memory store.

## Files

| File | Role |
|---|---|
| [`src/auth.wasl`](src/auth.wasl) | the world, its routes and their answers |
| [`src/accounts.wasl`](src/accounts.wasl) | the users, in Postgres through `wasi:sql` |
| [`src/sessions.wasl`](src/sessions.wasl) | the sessions, in Redis through `wasi:keyvalue` |
| [`db/schema.sql`](db/schema.sql) | the table `users` and two users |
| [`tests/sessions_test.wasl`](tests/sessions_test.wasl) | the tests of the sessions |
