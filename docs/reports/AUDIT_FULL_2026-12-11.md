# Full project audit — 2026-12-11

## Critical (fixed this pass)

| ID | Issue | Fix |
|----|--------|-----|
| A1 | Bootstrap called `gateway_ws_close_id` (no such command) | → `gateway_ws_close` |
| A2 | Bootstrap/tests used `gateway_ws_send_to` | → `gateway_ws_send` (already in runtime; tests updated) |
| A3 | Ticket in query not always promoted to subprotocol | `normalize_dial` + JS promote (prior commit) |
| A4 | `getConnection.wsUrl` was null | mint + `allow_port` (prior commit) |
| A5 | Node bridge tests red after A1/A2 | mock updated |

## High (runtime, Hermes)

| ID | Issue | Status |
|----|--------|--------|
| H1 | Setup hangs: `Hermes gateway is not connected` | Mitigated by dial normalize + wsUrl; needs host verify |
| H2 | REST needed `native-http` + `X-Hermes-Gateway-Ticket` | Done |
| H3 | One-use tickets minted on every `get_connection` | Acceptable; dial uses fresh URL preferred via `getGatewayWsUrl` |
| H4 | WebKitWebProcess crashes on Linux | Env vars in `dev-hermes-ui.sh` |

## Medium

| ID | Issue | Status |
|----|--------|--------|
| M1 | Dead-code warnings (fields/methods) | `#[allow(dead_code)]` |
| M2 | Stubs return null for many Electron APIs | By design until implemented |
| M3 | worktrees non-array | Normalized in `api()` |

## Verification

```bash
node --test scripts/test-bootstrap.mjs   # 11/11 PASS after this audit
cd src-tauri && cargo test
npm run dev:hermes-ui
# Console: [Poseidon] dial …  and no gateway_ws_* unknown command
```

## Node bridge tests
**11/11 PASS** after aligning mocks (`gateway_ws_send` / `gateway_ws_close`) and profile stub expectations.

