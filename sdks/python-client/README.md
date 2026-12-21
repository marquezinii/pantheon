# pantheon-client

Python client SDK for the [pantheon](https://github.com/marquezinii/pantheon)
server API.

`pantheon-client` is a typed client for driving pantheon sessions over the
server's HTTP + SSE API — creating sessions, sending turns, and streaming
responses. It shares the `StreamEvent` / `SessionStreamEventType` types that the
server emits, so streamed envelopes are validated against a single source of
truth.

It is released in lockstep with the core `pantheon` package at a matching
version:

```bash
pip install pantheon-client
```

See the [pantheon repository](https://github.com/marquezinii/pantheon) for full
documentation.
