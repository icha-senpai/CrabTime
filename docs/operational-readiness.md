# Operational readiness: scale, permissions and recovery

This is an experimental loopback qualification, **not** clearance for
public use. No tenancy or deployment changes. The client and server keep
their existing schema and reducer signatures.

## What changed

- A saved bearer identifies a session, not an editor. The [SDK](../crates/stdb-client/src/lib.rs)
  waits for the live `blog_access` grant before subscribing to the draft
  catalog, cursor, name and patch-capability feeds. On a confirmed loss
  of access it drops the active draft watch, withholds cached drafts and
  presence, and disables collaboration capabilities. Temporary disconnects
  keep the watch for SDK replay. The database still authorizes every view
  and reducer. Existing permission-filtered subscriptions can survive a
  role change; this is not remote erasure of data previously received.
- The Sandbox keeps the top 25 note IDs, not a sorted copy of every note
  on every counter, post or draft update. Rebuild on invalidation or replay.
  This bounds normal UI projection work, **not** the underlying subscription,
  database retention or SDK memory. A unit test inserts 10,000 IDs in both
  directions and verifies the bound, order and duplicate handling.
- [Studio reducers](../server/src/blog.rs) reject stale snapshots and
  impossible patch bases before parsing document JSON, after authorization.
  A patch inside the valid revision window still needs all touched blocks
  to be unchanged. The 2 MiB picker limit is now also checked by the server
  on submitted images. This is a decoded byte limit, not a pre-parse body
  limit, pixel-count check or image decoder sandbox.

## Reproduce

Use PowerShell 7, Node 24, SpaceTimeDB 2.19.0 and a warm Cargo cache on
Windows. Run from the root with ports 49523 and 49524 free. The probe owns
a fresh in-memory instance, synthetic documents and disposable identities.
No live database, browser, credentials or consent to publish a release
are required. Do not run the probes concurrently on the same ports.

```powershell
$ErrorActionPreference = 'Stop'
Remove-Item Env:CRABTIME_PROBE_EAGER -ErrorAction SilentlyContinue
cargo build --locked --offline --release -p crabtime-server --target wasm32-unknown-unknown
if ($LASTEXITCODE) { throw 'Server build failed' }
$wasm = 'target/wasm32-unknown-unknown/release/crabtime_server.wasm'
foreach ($mode in 'hive','storm','storm','storm') {
    $out = "target/$mode-$([guid]::NewGuid().ToString('N'))"
    node scripts/probe-workbench.mjs - $wasm $out $mode
    if ($LASTEXITCODE) { throw "Failed $mode; inspect $out" }
}
```

The [runner](../scripts/probe-workbench.mjs) records byte counts, not frame
contents or authentication headers. The first 100 sockets are attributed
by ordered startup. Replay order is nondeterministic, so the next 100 are
reported together, **not** matched to the original slot by arrival order.
One final verifier is excluded from cohort traffic. `results.json` contains
the server process CPU delta across the case and lifetime peak working set,
including startup in the peak. Failed tests can leave partial results;
require exit code zero and a complete summary.

## Workload and failure rules

The [100-user workload](../crates/stdb-client/tests/hive/mod.rs) uses four
groups of 25: Studio, public readers, Sandbox and inventory. See the
[original workload](validation.md#100-user-hive) for counts. The test
asserts 100 identities, 100 articles, 125 co-edits, five republications,
100 stock issues, 100 notes and 100 increments.

`storm` additionally drops all 100 open sockets together after the last
republication. All clients are polled concurrently under one 10-second
deadline. Each must observe loss, replay with its original identity,
return live and observe role-specific data. Editors check all 25 paragraphs
of the open r27 draft, readers check publication count, Sandbox checks
the counter, total and ordered note window, and operators check the module
revision and row count. Recovery timing starts at the cut request and ends
after the last such check. It includes client polling and automatic retry
delay, not screen painting. This is socket loss, **not** a server restart.

After recovery, the test also requires:

1. A reader cannot publish even with a valid saved session.
2. Invalid revisions are rejected before parsing a malformed payload.
3. An overlapping stale patch that also changes a title and a separate
   paragraph fails atomically. A malformed current-base patch also fails.
   An observer sees the winner and original unrelated fields; a valid
   next edit succeeds at the expected revision.
4. An editor is removed from the disposable allowlist with a draft open.
   Its SDK no longer presents private rows or capabilities. A direct publish
   fails. A remaining editor can still save. The revoked client must see
   no private rows or peer data while processing through an acknowledged
   public counter update to 101. That extra increment is intentional.

## Paired observations

Current working tree before this pass versus the same `hive` workload
afterward. TCP payload bytes including upgrade and framing; no web assets,
IP headers or setup requests. These are individual runs, not throughput
or capacity guarantees.

| Group | Before Tx / Rx | After Tx / Rx |
| --- | ---: | ---: |
| Studio | 673,992 / 3,258,662 | 673,992 / 3,259,505 |
| Readers | 25,675 / 961,063 | 20,150 / 954,436 |
| Sandbox | 33,885 / 487,900 | 28,360 / 485,525 |
| Inventory | 48,139 / 1,714,987 | 42,614 / 1,712,581 |
| Total | 781,691 / 6,422,612 | 765,116 / 6,412,047 |

Each noneditor group sent 5,525 fewer bytes, or 221 per client. Total
receive savings were only 0.16%. The run took 2,814 ms before and 2,081 ms
after, excluding connection setup. Do not attribute the timing difference
to a single change. Public article bodies and watch-specific content still
dominate the workload.

### Concurrent outage results

Three independent disposable `storm` runs with the final SDK and server:

| Run | Restored | Last ready | Reconnected sockets Tx / Rx | Server CPU ms | Peak working set bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 | 100/100 | 1,502 ms | 107,601 / 1,030,219 | 3,093.75 | 200,577,024 |
| 2 | 100/100 | 1,496 ms | 107,601 / 1,030,725 | 2,671.875 | 203,042,816 |
| 3 | 100/100 | 1,466 ms | 107,601 / 1,027,775 | 2,500 | 199,516,160 |

All post-recovery assertions passed. Traffic covers the **entire lifetime
of the replacement sockets**, including fault checks after replay. The
median of the three last-ready measurements is 1,496 ms; this is not a
per-user p95. CPU includes the initial workload and revocation, not only
recovery. An early test polled one session at a time and serialized retry
delays; it is excluded. An early fence also timed out when the writer was
not being driven. The final test waits for the public subscription, then
drives both the acknowledgement and the observed counter change.

## What still needs testing

- Long-running mixed workloads, repeated churn on **one** server, growing
  archives, slow consumers and memory after clients depart. The present
  runs use fresh processes and small synthetic articles.
- Reduce the public feed to metadata and selected article bodies, with a
  separate search design. Measure the effect on archive and offline reading.
  Scope cursor delivery to the watched article. Bound note delivery on the
  server without changing the total count shown to users.
- Test abrupt persistent-server failure and restore against disposable
  files. Do not treat a successful transport replay as proof of durability.
- Exercise malformed media and resource exhaustion under isolated limits.
  Public notes and counters remain intentionally writable. This pass adds
  neither request throttling nor a total document budget. Review those
  policies before exposing the experiment to untrusted traffic.
- Keep raw credentials, identity lists, private drafts and packet contents
  out of reports. Investigate unexpected grants, access after revocation,
  partial mutations, duplicate writes or identity changes as release blockers.
  For unknown writes, reconcile the current revision and actual values
  before retrying; never automatically resubmit the operation.
