# Optimistic concurrency tickets

A tiny educational example of **optimistic concurrency** in Rust, built around a ticket store.

A server thread owns the data; clients talk to it over a channel. Each ticket carries a `version`. To update, the client sends the version it read — if it doesn't match the server's current version, the update is rejected with `VersionMismatchError` and the client must re-read and retry.

That's the whole idea: assume conflicts are rare, detect them at write time, retry when they happen. No locks held across reads.

## Run it

```bash
cargo run
```

`main.rs` simulates two clients reading the same ticket, Client A writing first, Client B's stale write failing, and Client B retrying successfully.
