# dwell-net

The network front-end: WebTransport (`wtransport`) and WebRTC data channels (`str0m`) behind one event queue, and the dedicated server's registration with the master server.

**Not its job:** No game logic and no message meanings: it moves framed bytes (`dwell-protocol` encodes them).

## Rules that always hold

- All networking runs on the crate's own tokio threads; nothing calls back into the host.
- The host drains events once per tick (`NetServer::poll`) and sends with `NetServer::send`.
- No WebSocket transport (ADR 0008).

## Threads and ticks

Its own tokio runtime; the host's tick thread polls it.

## Where to start

- `NetServer`, `Event` (`server.rs`)
- `rtc.rs`: WebRTC
- `master.rs`: master-server registration and heartbeats
- `framing.rs`: reliable-stream framing

## Connections

- Depends on: [`dwell-protocol`](../dwell-protocol/)
- Used by: [`dwell-server`](../dwell-server/)
- Docs: [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) §8 Networking, §10.1 Dedicated servers; [0008-dedicated-server-transports.md](../../docs/adr/0008-dedicated-server-transports.md) ADR 0008
- Check locally: `npm run check:protocol` (in `client/`)

<!-- Keep this short (docs/DOCS.md): responsibility, rules, threads, entry points. The "Connections" lists are checked by tools/docs/docs.test.mjs against Cargo.toml. -->
