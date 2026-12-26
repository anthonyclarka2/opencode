# Scheme and TypeScript parity research

[Design draft 03](scheme-first.md) sets the product goal. This investigation used `feature/scheme` at `b7c315c1`, Bun 1.5.0, Effect 4.1.0 and Apple silicon. The six sections below supersede the desktop-only implementation order. Earlier worker measurements remain relevant to isolation.

## Decision

**Keep Scheme opt-in for verbosity and identity.** Compare BiwaScheme on the JavaScript host with Steel through Node-API. Retain the Rust and Wasm experiments for hosts that need them. No runtime has yet demonstrated full parity.

The [verbosity](../packages/core/src/plugin/verbosity.scm) and [identity](../packages/core/src/plugin/identity.scm) implementations share a host adapter. [Section F](#f-incremental-adoption) records the four combinations and the limits of the Effect bridge.

The earlier runtime comparisons used disposable local probes. The [existing harness](../research/steel/) covers the desktop and isolation experiments only.

## A. Embedding and runtime selection

[Bun recommends Node-API for native code](https://bun.com/docs/runtime/ffi) and labels its FFI experimental. OpenCode already isolates Bun-specific code in files such as [host.bun.ts](../packages/core/src/config/host.bun.ts). For a native candidate, keep the interpreter behind one addon boundary shared by Bun and Node. Test the actual [Node-API subset in Bun](https://bun.com/docs/runtime/node-api) before relying on a particular callback or cleanup API.

### Local comparison

I implemented [`todoMarker`](../packages/tui/src/util/todo.ts#L25) once in Scheme and compared it with the imported TypeScript function. Four statuses and two display modes produced eight cases.

```scheme
(define (marker status ascii)
  (cond ((string=? status "completed") (if ascii "[x]" "[✓]"))
        ((string=? status "in_progress") (if ascii "[>]" "[•]"))
        ((string=? status "cancelled") "[-]")
        (else "[ ]")))
```

| Route                     | Observed result                                                                                                              | What the probe did not show                                            |
| ------------------------- | ---------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------- |
| BiwaScheme 0.8.3 in Bun   | All eight strings matched through `invoke_closure`.                                                                          | UI rendering, isolated globals or safe execution of arbitrary scripts. |
| Steel 0.8.3 via `bun:ffi` | Eight matches and eight synchronous JS callbacks after Scheme returned.                                                      | Asynchronous callbacks, reentrancy or production stability.            |
| Steel via Node-API        | A small C addon called the same Rust library. Eight matches in Bun. Node also returned the expected eight marker characters. | Native packaging, cleanup during shutdown or cross-thread callbacks.   |

The native probes encoded status and display mode as an integer. Rust verified the brackets and returned the middle Unicode scalar. The caller reconstructed the marker. This tests the decision and a narrow ABI. It does not measure general string transfer or compare speed.

### Reconsidering Steel

| Candidate                                                                | Reason to keep it                                                                                | Decision or unanswered question                                                                                                                                                    |
| ------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [Steel](https://github.com/mattwparas/steel)                             | Rust embedding, first-hand worker results and a working native addon probe.                      | Retain for Rune and the native comparison. Test the complete hook with scoped calls, source spans and interruption before selecting it for Bun.                                    |
| [BiwaScheme](https://www.biwascheme.org/doc/reference.html)              | JavaScript interop and direct access to host callbacks made the first built-in experiment small. | Lead the trusted Bun prototype. Two interpreter instances from the same module shared a top-level definition. Test separate realms and cleanup before running independent sources. |
| [Gambit](https://gambitscheme.org/latest/manual/)                        | Its C and JavaScript compilation targets offer a build-time route for shared source.             | Evaluate if runtime startup or distribution blocks the interpreters. Measure generated size, source locations and live replacement. No local build yet.                            |
| [GNU Guile](https://www.gnu.org/software/guile/manual/guile.pdf#page=85) | Its C embedding interface offers another native route.                                           | Defer until a concrete library or language requirement justifies another native dependency. No Bun or desktop integration tested.                                                  |

Use a portable Scheme subset for feature code. Hide regex, host objects and asynchronous calls behind small documented libraries. The marker ran unchanged. The verbosity prototype used BiwaScheme-specific `regexp-exec` and `js-call`. It is not evidence of source compatibility with Steel.

Compare release startup, repeated calls, native packaging, Scheme diagnostics, allocation and teardown on identical workloads. Disqualify any integration that needs application code to branch on the implementation language. Avoid maintaining two dialect-specific versions of a feature.

## B. Bidirectional calls and data

A Bun probe passed a JavaScript object to a Scheme closure. Scheme used `js-ref`, `js-obj` and `js-call` to return a host Promise. Unicode, false and a nested array containing null, zero and an empty string survived the round trip. The nested array retained JavaScript identity. A second interpreter could read a top-level sentinel defined by the first.

These observations rule out using a new interpreter object as the sole boundary between authors. An unrestricted JavaScript reference also carries the authority of that object. For independent environments, send validated values and scoped handles. Test mutation and cross-source leakage separately.

| Value or operation      | Proposed mapping                                                                                                   | Required negative case                                              |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------- |
| Objects and arrays      | Use schema-named record fields and ordered vectors. Validate at the receiving boundary.                            | Reject an invalid record before executing a hook.                   |
| Missing, null and false | Preserve absence separately from explicit null and Scheme `#f`.                                                    | A variant with explicit null must suppress the verbosity default.   |
| IDs, numbers and bytes  | Preserve opaque IDs. Use the schema encoding for exact integers and byte buffers.                                  | Reject precision loss, invalid encoding and stale IDs.              |
| Closures and callbacks  | Retain procedures in their VM. Scope handles by owner, generation and registration.                                | Drop late callbacks after disposal. Never reenter a borrowed VM.    |
| Failures and streams    | Map declared errors by tag. Carry source spans in local diagnostics. Bound stream demand and support cancellation. | A defect cannot leak a stack trace or keep a closed location alive. |

For native calls, confine each VM to its owner. Queue asynchronous replies to the JS thread using a verified [Node-API thread-safe function](https://nodejs.org/api/n-api.html#asynchronous-thread-safe-function-calls) or a message channel. Keep native values alive only as long as the registration. Validate shutdown with pending requests before adopting this route.

## C. Effect integration

Keep services, scheduling, interruption and finalizers in the host. Follow the [Promise adapter](../packages/plugin/src/promise/adapter.ts#L134), [scoped RPC registration](../packages/plugin/src/effect/rpc.ts#L25) and [core lifecycle](../packages/core/src/rpc.ts#L74).

1. Acquire a registration in the current Effect scope. Give Scheme only the capabilities the feature needs.
2. Resolve the service in the calling location. Pass a bounded request and an invocation ID. Keep synchronous UI predicates on cached host state.
3. For a Promise, forward the `AbortSignal` from `Effect.tryPromise`. For a callback, connect interruption to cancellation and unsubscribe exactly once.
4. Apply a validated result only while its owner and generation remain active. Preserve hook order and distinguish declared failure, interruption and defect.
5. On scope closure, cancel pending calls, release registrations and drop interpreter references. Terminate a supervised worker if it ignores cancellation.

The BiwaScheme probe used `Effect.scoped`, `acquireRelease` and `tryPromise`. One success, one rejected Promise and one interrupted request ran three finalizers. The host saw one abort. Resolving the pending Promise afterward did not change the interrupted exit. This does not prove preemption of CPU-bound Scheme or prevention of late application writes.

## D. Shared contracts and generation

Keep each domain's current source of truth. No single schema describes all of OpenCode.

| Existing owner                                                                                                          | Scheme integration                                                                                                               | Parity check                                                                                                                       |
| ----------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| [RPC definitions](../packages/schema/src/rpc.ts#L13) and [server dispatcher](../packages/server/src/handlers/rpc.ts#L7) | Start with portable methods using JSON Schema. Reuse the [core validator](../packages/core/src/rpc.ts#L112) for both directions. | Call both implementations with the same valid and invalid inputs. Compare encoded output, missing output, error tags and disposal. |
| [Client generator](../packages/client/script/generate.ts#L61)                                                           | Add an emitter for a small set of compiled public operations. Keep wire names stable and generate Scheme names and docs.         | Regenerate deterministically. Run the same API fixtures against Promise, Effect and Scheme.                                        |
| [Session hooks](../packages/plugin/src/effect/session.ts#L24)                                                           | Describe hook inputs, mutation, order and scope explicitly. TypeScript interfaces alone do not provide runtime encoders.         | Return an optional patch. Apply it before the next hook observes the request. Preserve unknown provider options.                   |
| [Desktop specification](../packages/desktop/crates/opencode-plugin-spec/src/lib.rs#L1)                                  | Generate Scheme descriptors from `contract.json` alongside existing outputs. Use the same service names and capability rules.    | Check coverage, callback lifetime and generated documentation. Do not edit generated declarations.                                 |

Use one small operation before generalizing. Fail generation on name collisions or unsupported encodings. Keep Core services inside Core. The public client should not import server internals. Preserve the [plugin package API rules](../packages/plugin/AGENTS.md).

## E. UI interoperability

**TUI.** [Slot claims](../packages/plugin/src/tui/context.ts#L196) render synchronously. Start with [the todo sidebar](../packages/tui/src/feature-plugins/sidebar/todo.tsx#L6) at its [existing registration](../packages/tui/src/plugin/builtins.ts#L8). Scheme can first produce a view model. Then let Scheme define a keyed tree and event handlers. A Solid adapter owns signals, JSX, focus and disposal. Never wait for an interpreter during render.

Compare empty and collapsed states, remaining count, theme, ASCII fallback, session revert boundaries and persistence after remount. Check keyboard and pointer interaction, narrow layouts, focus restoration and listener counts. A matching helper function proves only the marker behavior.

**Desktop.** Use the [goal contribution](../packages/desktop/plugins/goal/init.js#L85) to compare event refresh, pill visibility, menu actions and clear-command gating. Rune owns nodes and the UI thread. The [command bridge](../packages/desktop/apps/desktop/src/plugin_host/bridge/commands.rs#L36) currently depends on `JsFn`. Separate callback ownership from synchronous availability checks. Compare the same fixture against PsychoScript and Scheme. Neither UI port ran in this investigation.

## F. Incremental adoption

The [verbosity plugin](../packages/core/src/plugin/verbosity.ts) selects one implementation during setup. It keeps the ID `opencode.prompt.verbosity`, the export and the [single registry entry](../packages/core/src/plugin/internal.ts#L243). TypeScript remains the default even with `OPENCODE_FLAGS=all`. Enable Scheme explicitly with `OPENCODE_FLAGS=scheme_verbosity` or `experimental.scheme_verbosity: true`. Remove the opt-in or set `OPENCODE_FLAGS=-scheme_verbosity` to restore TypeScript at the next setup.

The [Scheme source](../packages/core/src/plugin/verbosity.scm) returns a setup procedure that takes `register` and the provider alias helper. It registers `textVerbosity` for `context`, `compaction`, `generate` and `title`. Scheme normalizes provider IDs, checks model support and returns `"low"` or `#f` to leave the request unchanged.

The [adapter](../packages/core/src/plugin/scheme-host.ts) accepts a hook name, an option key and a Scheme procedure. It validates the registration and uses the scoped `Model.Service`. A caller, model or variant value, including `null`, blocks the default. Otherwise the procedure receives the package and model ID. The adapter accepts only a string or `#f`.

The [identity plugin](../packages/core/src/plugin/identity.ts) keeps its ID, registry entry and TypeScript helper. Enable `scheme_identity` in `OPENCODE_FLAGS` or set `experimental.scheme_identity: true`. Without a flag service or explicit opt-in, it uses TypeScript. Scheme selects `context`, `compaction` and `generate` and formats the block. The hook inserts it after the agent prompt.

TypeScript calls `IdentityPlugin.Service.render` with the model reference and a deferred lookup. Scheme calls the supplied function with a continuation and returns an opaque request. The adapter validates the request before it runs [model resolution](../packages/core/src/plugin/optimize.ts#L107) on the caller's fiber. Only success resumes Scheme with the model name. The bridge preserves host errors and reports invalid Scheme replies as `SchemeError`. The hook skips insertion on typed failures.

The [service tests](../packages/core/test/plugin/scheme-services.test.ts) exposed a shared closure. Two overlapping calls produced `b1` instead of `a1` when they reused a procedure across interpreters. Each call now evaluates the source in a fresh interpreter with registration disabled. This isolates lexical variables and adds unmeasured evaluation cost. Interruption during lookup runs the scope finalizer and prevents late output. The bridge supports one string lookup per call. It cannot interrupt synchronous Scheme code.

Run the unchanged [verbosity](../packages/core/test/plugin/verbosity.test.ts) and [identity](../packages/core/test/plugin/identity.test.ts) suites in separate processes per flag combination from `packages/core`.

```sh
coverage=$(mktemp -d)
for flags in -scheme_verbosity,-scheme_identity scheme_verbosity,scheme_identity -scheme_verbosity,scheme_identity scheme_verbosity,-scheme_identity; do
  OPENCODE_FLAGS="$flags" bun test test/plugin/identity.test.ts test/plugin/verbosity.test.ts \
    --coverage --coverage-reporter=lcov --coverage-dir="$coverage/$flags"
done
bun test test/flag.test.ts test/rpc-handler-errors.test.ts test/plugin/scheme-services.test.ts --only-failures
```

Bun 1.5.0 passed 30 assertions in each combination and 31 additional tests. The suites match `40a4a75a`. LCOV recorded these counts for the two runs with matching flags.

| Implementation | TypeScript verbosity calls | Scheme verbosity calls | TypeScript identity calls | Scheme identity calls | Scheme identity registrations |
| -------------- | -------------------------- | ---------------------- | ------------------------- | --------------------- | ----------------------------- |
| TypeScript     | 28                         | 0                      | 2                         | 0                     | 0                             |
| Scheme         | 0                          | 24                     | 0                         | 2                     | 3                             |

The adapter checks overrides before it calls Scheme. Only the Scheme path loads BiwaScheme 0.8.3. The [Node CLI build](../packages/cli/vite.node.config.ts) embeds the source as text. BiwaScheme shares top-level bindings, so this policy keeps definitions inside the setup procedure. Only trusted bundled code may use this adapter. Lexical scope provides no sandbox.

### Native CLI smoke test

On macOS arm64, Bun 1.5.0 built the native CLI and ran both standalone sessions. Each process exited with status 0 and printed `scheme-smoke`. Each provider capture contained one identity block and `text.verbosity` set to `low`. Both runs exported ordinary spans. Only the opt-in run exported `Scheme.stringService` and `Scheme.sessionDefaults`.

1. Run `bun install --frozen-lockfile` from the worktree root. For an isolated install, set `HUSKY=0` and `BUN_INSTALL_CACHE_DIR` to a writable temporary directory.
2. Set `out=$(mktemp -d)`. From `packages/cli`, build the native artifact.

   ```sh
   env -u BUN_COMPILE_RELEASE bun run build --single --skip-install --skip-web-ui --skip-ripgrep --outdir="$out"
   ```

3. Bind an HTTP fixture to `127.0.0.1` on a free port. For `POST /v1/responses`, capture the JSON body and return `text/event-stream`. Use the [Responses fixture events](../packages/ai/test/compaction-http.test.ts#L48-L55) with `scheme-smoke` as the text. End the stream with `data: [DONE]` and a blank line. Capture JSON from `POST /v1/traces` and return `{}` for both `/v1/traces` and `/v1/logs`.
4. For each run, use a fresh project directory. Set `HOME`, `TMPDIR`, `XDG_{CONFIG,DATA,STATE,CACHE}_HOME` and `XDG_RUNTIME_DIR` to fresh directories. Set `OPENCODE_DISABLE_MODELS_FETCH=1`, `OPENCODE_DISABLE_AUTOUPDATE=1` and `OPENCODE_DISABLE_FFF=1`. Set `OTEL_EXPORTER_OTLP_ENDPOINT` to the fixture origin. Set `OPENCODE_CONFIG_CONTENT` to this JSON with the fixture port.

   ```json
   {
     "providers": {
       "smoke": {
         "package": "@opencode/ai/providers/openai/responses",
         "settings": { "baseURL": "http://127.0.0.1:PORT/v1", "apiKey": "fixture" },
         "models": { "gpt-5-nano": { "name": "Scheme Fixture", "limit": { "context": 32768, "output": 1024 } } }
       }
     }
   }
   ```

5. Run the command once with `OPENCODE_FLAGS=scheme_identity,scheme_verbosity` and again with `OPENCODE_FLAGS=-scheme_identity,-scheme_verbosity`.

   ```sh
   "$out/cli-darwin-arm64/bin/opencode" run --standalone --format json \
     --title 'Scheme smoke' --model smoke/gpt-5-nano 'Reply with scheme-smoke'
   ```

6. Check the JSON output for `scheme-smoke` and the exit status for 0. Check for exactly one Responses request per run. Its model must be `gpt-5-nano`, its text verbosity must be `low`, and its prompt must contain one `# Your Model` block with `Scheme Fixture`, `smoke` and `gpt-5-nano`. Check `resourceSpans[].scopeSpans[].spans[].name` in the trace capture for the expected spans.

### Scoped identity RPC

The [identity plugin](../packages/core/src/plugin/identity.ts) registers `experimental.opencode.prompt.identity` with the existing Location RPC service. Opt in before plugin activation with `OPENCODE_FLAGS=scheme_identity_rpc` or `experimental.scheme_identity_rpc: true`. The separate `scheme_identity` flag selects Scheme.

The shared Effect contract for `render` accepts `Model.Ref`, returns `{ text }` and reports `model_not_found` with the requested reference as error data. The handler resolves the named model from the Location catalog. The [tests](../packages/core/test/plugin/identity-rpc.test.ts) boot real Locations and call both renderers through the typed client. They check decoded output and errors, malformed input, caller interruption, plugin scope disposal and Location invalidation while a lookup is pending.

The two UI contributions, streaming, installation, concurrent packaged locations and reload remain open.

---

## Earlier desktop and isolation research

These experiments cover local scripts and installed plugins. Their findings do not require every first-party feature to use a worker.

### Trust proposals

- **Personal scripts.** The user explicitly selects a personal source outside the project. Permit live edits to that source. Require separate approval for new capabilities.
- **Third-party plugins.** Bind approval to the exact source snapshot and grants. Require fresh approval for changed code before evaluating it, including macros. Keep the previous approved version active if the user declines an update. Stop it if the user revokes its approval.
- **Both.** The host selects the trust level. A manifest, plugin ID, or local path alone cannot grant personal status. Require an explicit grant for `server-write`. Keep grants separate across sources, even for identical IDs.

The [runtime privilege check](../packages/desktop/crates/opencode-plugin-runtime/src/capabilities.rs#L104) gives bundled, development, and override plugins all capabilities. Installed user and package plugins lack that privilege. Do not use `Tier::Dev` to represent personal scripts. It would invalidate the compaction denial test.

### Scope of the earlier recommendation

[Section 6](#6-cross-platform-isolation-strategy) compares supported platform controls and records the first portable Steel experiment.

The earlier design used a supervised worker for both external trust levels. Steel 0.8.3 ran the example, but its sandbox alone could not enforce either policy. Keep third-party execution disabled until the selected boundary enforces the policy on each supported OS.

I ran the [standalone harness](../research/steel/Cargo.toml) on macOS with the desktop toolchain (Rust 1.99.1), default Steel features (`std`, `modules`), and a debug build. Five host tests and five macOS worker tests passed. The desktop reader and capability checks use the actual workspace libraries. The window, command queue, and write counter are test fixtures. No live server or user settings were involved.

## 1. Discovery and approval

[The desktop reader](../research/steel/desktop.rs) accepted the [manifest](../research/steel/fixture/plugin.toml) at both tiers. It collected only `plugin.toml`. Changing only `theme.scm` preserved the hash prefix `6a3a7482bc52`. The JS control included `init.js` and `plugin.toml` and retained `4df9866f1c32` after the same edit.

[The file filter](../packages/desktop/crates/opencode-plugin-runtime/src/sources.rs#L662) excludes Scheme before the [directory hash](../packages/desktop/crates/opencode-plugin-runtime/src/sources.rs#L417). The [reload reader](../packages/desktop/crates/opencode-plugin-runtime/src/hot.rs#L238) needs the same fix. Select Scheme files only for a Scheme entry. Use the same immutable bytes for approval, imports, compilation, and reload.

The [fixture digest](../research/steel/tests/host.rs) covers the manifest, entry and one module. Editing the module changed the Scheme digest and preserved the JS control. Steel preferred a registered in-memory module over the disk copy. Unknown imports still reached disk.

| [Host policy experiment](../research/steel/tests/host/lifecycle.rs) | Personal                       | Third-party                                |
| ------------------------------------------------------------------- | ------------------------------ | ------------------------------------------ |
| Initial load without approval                                       | Rejected                       | Rejected                                   |
| Change only the imported function                                   | Ran new code and returned dark | Refused update and old code returned light |
| Grant server-write and approve changed code                         | One write                      | One write                                  |
| Revoke and try to reload                                            | Rejected                       | Rejected                                   |

Two windows shared a plugin ID. The installed copy rejected the personal approval. Revoking the personal copy dropped its queued write and left the other window functional. The fixture models one source per level. Production still needs a stable source identity within each level.

## 2. Steel execution and isolation

[Each probe](../research/steel/src/main.rs) used a fresh `Engine::new_sandboxed()` in a disposable process. Times exclude VM startup and describe one run.

| Probe                      | Observation                                                                                                                          |
| -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| Infinite loop              | The 100 ms interrupt fired after 105 ms.                                                                                             |
| Compile 50,000 expressions | Compilation finished after 2.53 s despite the same 100 ms timer.                                                                     |
| Recursive syntax rule      | Steel hit its expansion depth limit in 0.66 ms. This leaves other macro workloads unverified.                                        |
| Syntax error               | Unexpected EOF with byte span `8..14`.                                                                                               |
| Memory                     | A 32 MiB string succeeded in 210 ms. A separate run peaked at 80,199,680 bytes RSS.                                                  |
| Capped worker              | With 8 MiB of extra Rust heap available, the same request aborted the child (134). The next child imported the fixture successfully. |
| Files                      | Direct file open failed. Both a sibling import and `../outside.scm` succeeded.                                                       |
| Process                    | Steel successfully spawned the fixed `/usr/bin/true` command.                                                                        |
| Network and native modules | `steel/tcp` was unavailable and `feature-dylib-build?` returned false. Neither result proves complete isolation.                     |

The initial [macOS experiment](../research/steel/worker.sb) blocked the specific outside file and child creation while the sibling import succeeded. An earlier deny-by-default profile aborted at startup. The working profile allows other reads. It is suitable only for the supplied probes. The heap cap covers Rust allocations only. A production supervisor must enforce deadlines and memory limits outside the VM and release the worker on window close.

## 3. Command dispatch

The real capability check denied `server-write` for `User` without a grant and allowed it with one. `Dev` allowed both. The [Scheme fixture](../research/steel/fixture/init.scm) used a fake write counter. Both policies denied unknown commands and ungranted compaction. Disabled compaction queued but produced zero writes. Enabled compaction produced one.

The following JS findings come from source inspection. The fixture uses diagnostic symbols for denial and admission. The public API should preserve the JS errors and booleans.

- [CommandsHost::run](../packages/desktop/apps/desktop/src/plugin_host/services/ui_bindings.rs#L511) can reject an unknown ID before lookup. A plugin cannot claim an existing host ID to skip authorization.
- [Origin checks](../packages/desktop/apps/desktop/src/plugin_host/services/mod.rs#L713) accept local callers without checking connectivity. A remote caller must match the active server. Queue admission says nothing about offline completion.
- [Execution](../packages/desktop/apps/desktop/src/shell/commands/mod.rs#L152) checks availability later. A disabled built-in can fall through to a [same-ID plugin](../packages/desktop/apps/desktop/src/plugin_host/bridge/commands.rs#L153). [Compaction](../packages/desktop/apps/desktop/src/shell/commands/mod.rs#L330) requires a root session.

Before integration, compare JS and Scheme against the real dispatcher with a mock server. Include offline and shadowed commands. The harness did not run either desktop adapter.

## 4. Reload and event delivery

The [theme setter](../packages/desktop/apps/desktop/src/plugin_host/services/session_peer.rs#L571) defers writes. Three rapid calls in the initial model read `system` three times and ended on `light`. Reading the latest pending preference fixed this. Rapid and spaced calls both restored `system`. An invalid symbol left it unchanged.

Ten replacements per trust level released each old queue and discarded pending route, theme and command events. A setup write and a syntax error each failed to replace the working VM. The surviving generation delivered one route kind and one write. Closing the window discarded pending work.

Weak references measured queue lifetime only. The fixture calls Scheme procedures directly. Full VM reclamation, palette registration, cross-window preference propagation and UI responsiveness still need desktop measurements. Copy only the kind from the [route producer](../packages/desktop/apps/desktop/src/plugin_host/services/watch.rs#L284).

## 5. Default-deny worker prototype

**Result on Apple silicon, Darwin 25.6.0.** Both trust levels ran in the same restricted process model. The parent retained approval, the write grant, and the last working source. Recovery starts a fresh VM. It does not restore mutable Scheme state or persist across parent restarts.

The earlier profile stopped the dynamic loader before main. The [worker](../research/steel/src/worker.rs) now applies the policy after executable startup and before Steel initialization. It inherits an empty environment and starts in `/`. Denying everything prevented Steel from resolving the working directory. Allowing only metadata for `/` fixed startup.

The worker refuses to announce readiness if sandbox setup fails. It also checks that reading `/etc/hosts`, spawning `/usr/bin/true`, and binding a loopback listener all fail. An enclosing sandbox prevented policy installation during the first run. The worker failed closed.

### Delivery and approval

The [supervisor](../research/steel/tests/support/supervisor.rs) sends a single JSON frame over a private Unix socket after readiness. It contains the entry text and one module body. The worker registers `theme.scm` in Steel before compiling the entry. The changed in-memory module returned dark while the disk fixture still specified light. An absolute import of an existing file outside the fixture failed.

An explicitly enabled personal source accepted edits. An installed source rejected the changed module with the previous digest. Fresh approval activated the same edit. Each replacement uses a separate process. Both required commands must resolve to functions before promotion. The parent keeps the prior process on rejection.

### Parent limits and recovery

The [monitor](../research/steel/tests/support/worker.rs) checks elapsed time and resident memory while waiting for replies. These are research settings.

| Limit or fault                    | Observed behavior for both policies                                                                                                         |
| --------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| 12 s startup, 256 KiB input frame | The ordinary fixture started and loaded. These two limits were not stress-tested.                                                           |
| 500 ms candidate load             | Compiling 27,000 expressions exceeded the deadline. The parent discarded the candidate and retained the active PID.                         |
| 1 s per command                   | An infinite loop timed out. The parent reaped the worker and restored the last working snapshot in a new process.                           |
| 128 MiB resident memory           | A 128 MiB string request triggered termination. The monitor observed 135,823,360 and 135,462,912 bytes in the two runs. Recovery succeeded. |
| Forced process death              | The failed command returned a disconnect. The parent started one replacement without replay. The next theme call used the approved module.  |
| Permission checks                 | An ungranted compaction stayed denied across restart. With a grant, a fresh explicit call produced one simulated write.                     |
| Revocation                        | The parent dropped the worker, grant, and recovery copy. The revoked supervisor refused reload.                                             |

The [recovery tests](../research/steel/tests/recovery.rs) also caught two defects. Revoked personal scripts could reload. A candidate with missing commands could become the recovery copy. Both regression tests now pass.

### Limits of this evidence

- This macOS experiment uses the deprecated `sandbox_init` API. Linux and Windows have no worker implementation. Keep third-party distribution disabled.
- The 10 ms socket read timeout controls sampling during requests. RSS can overshoot. The monitor does not enforce a hard kernel quota or supervise idle activity.
- The fixture has one fixed import and two commands. It uses an in-memory digest and simulated writes. It does not handle general dependency discovery, durable grants, or desktop IPC.
- The parent attempts one restart after a failed call. If that launch fails, the source stays offline until another explicit load.

## 6. Cross-platform isolation strategy

**Option for restricted plugins.** Run a bundled Steel interpreter compiled to `wasm32-wasip1` inside a supervised worker. Use Wasmtime as the first reference runtime. Keep the native worker as a comparison. Neither the current macOS profile nor a successful Wasm build establishes release readiness.

[Wasmtime supports macOS, Linux and Windows](https://docs.wasmtime.dev/stability-platform-support.html). Its [WASI filesystem model](https://docs.wasmtime.dev/security.html) lets the host withhold directory access. This matters because native Steel previously resolved an unapproved disk import. The same guest policy can also limit process and network access where native sandbox defaults differ.

### Portable experiment on macOS

The relocated harness built for `wasm32-unknown-unknown` with Rust 1.99.1 and `wasm32-wasip1` with Rust 1.100.1. The first artifact imported JavaScript bindings. The second imported 28 WASI functions. These builds exercise the CLI. The native worker and its recovery tests use macOS-specific code.

I ran a separate temporary debug guest with Steel 0.8.3 and Wasmtime 51.0.0 through its Python bindings. The guest used the [theme fixture](../research/steel/fixture/theme.scm). The host supplied no directory handles, environment variables, arguments, or network endpoints. Only the diagnostic streams went to the terminal.

| Probe                                                            | Result                                                                            |
| ---------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| Register `theme.scm` from memory, then evaluate `(next 'system)` | Returned `light`.                                                                 |
| Require `../outside.scm` from disk                               | Steel rejected the import on its Wasm target. This happened above the OS sandbox. |
| Spawn `/usr/bin/true` through `steel/process`                    | Steel returned an unsupported-operation error inside the Scheme result.           |
| Limit guest linear memory to 1 MiB                               | Wasmtime refused instantiation. The module required 32 pages (2 MiB).             |
| Allow 8 MiB and 10 billion fuel units                            | The guest trapped at `unreachable`. The trap alone does not identify the cause.   |
| Allow 128 MiB and 10 billion fuel units                          | The guest exhausted fuel before the first result.                                 |
| Allow 128 MiB and 100 billion units                              | The full run consumed 26,075,800,975 units.                                       |

These measurements include interpreter startup. They do not predict release latency or a per-command budget. An initial Node WASI run produced the same functional results. [Node explicitly excludes untrusted code from its WASI security guarantees](https://nodejs.org/api/wasi.html#security).

To repeat the experiment, build a temporary binary with the harness manifest and lockfile. Initialize `Engine::new_sandboxed()`. Register the fixture with `register_steel_module` and run these three inputs separately in the same engine.

```scheme
(require "theme.scm") (next 'system)
(require "../outside.scm") marker
(require-builtin steel/process) (spawn-process (command "/usr/bin/true" '()))
```

Use `cargo +stable build --locked --target wasm32-wasip1`. Create a fresh Wasmtime store for each budget. Enable fuel and set the limits before instantiation. Invoke `_start` once per store. The temporary guest used a compiled-in module. Live delivery from the parent into a Wasm guest remains untested.

### Common policy for both trust levels

Ship the interpreter as an application asset. Accept only Scheme source and approved module bytes from plugins. Create a fresh store per source, window and generation. Start the fuel budget before module initialization and macro expansion. Limit memory, tables, input frames, output bytes and outstanding callbacks.

Leave guest directories, credentials, sockets and inherited handles empty. Expose only bounded messages to the parent. The parent checks the active generation, origin and current grants when applying an effect. Reject writes from staged or retired generations. Cancel pending work on revocation. Never replay a command after a timeout or crash.

| Policy                | Personal scripts                                                                                      | Installed third-party plugins                                                                                                |
| --------------------- | ----------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| Authorization         | Explicitly enroll a user-controlled source outside projects. Reload edits within its existing grants. | Approve an immutable snapshot including imports, macros and grants. A changed snapshot needs new approval before evaluation. |
| Host actions          | Require a separate grant for each privileged action class, including `server-write`.                  | Apply the same checks. Never inherit personal grants through a shared command or plugin ID.                                  |
| Isolation unavailable | Keep the source disabled. Explain the missing control.                                                | Reject activation before reading plugin instructions. Never fall back to personal or development privileges.                 |
| Bad update            | Keep the previous working generation while its approval remains valid.                                | Same rule. Revocation discards the active generation and its recovery copy.                                                  |

[Fuel](https://docs.wasmtime.dev/api/wasmtime/struct.Config.html#method.consume_fuel) meters guest execution. The [resource limiter](https://docs.wasmtime.dev/api/wasmtime/trait.ResourceLimiter.html) covers guest resources and excludes some host allocations. Keep the external deadline, cap host work, and monitor the whole worker. A blocking host call can outlast the guest budget.

### OS controls around the worker

**macOS.** Package a signed [XPC service](https://developer.apple.com/documentation/xpc) with [App Sandbox configured on its own target](https://developer.apple.com/library/archive/documentation/Miscellaneous/Reference/EntitlementKeyReference/Chapters/EnablingAppSandbox.html). Omit network, personal file, and app-group entitlements. Keep credentials out of the [writable service container](https://developer.apple.com/documentation/security/accessing-files-from-the-macos-app-sandbox). Use the guest boundary to deny direct file access.

Apple describes one XPC service process per client. Two plugins in one desktop process cannot assume independent service PIDs. Verify that killing one generation leaves another running. If the service is shared, treat its failure as a shared restart and require explicit review before shipping. Test hardened-runtime signing and [JIT requirements](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.cs.allow-jit) on the packaged helper. Keep the desktop's entitlements unchanged.

**Linux.** Start a dedicated worker with only its IPC descriptors. Set [no_new_privs](https://docs.kernel.org/userspace-api/no_new_privs.html). Query the [Landlock ABI](https://docs.kernel.org/userspace-api/landlock.html) and require the rights the policy uses. Deny filesystem access after loading the runtime. Apply an architecture-specific [seccomp allowlist](https://docs.kernel.org/userspace-api/seccomp_filter.html) before accepting input. Exclude new sockets, process execution and unneeded process creation. Check coverage on all runtime threads.

Where a delegated [cgroup v2](https://docs.kernel.org/admin-guide/cgroup-v2.html) subtree is available, apply `memory.max`, `pids.max` and `cpu.max` before activation. Account for runtime threads. CPU bandwidth does not enforce the command deadline. Test systems without controller delegation and older Landlock ABIs. Report missing mandatory controls without requesting root.

**Windows.** Use a [Less Privileged AppContainer](https://learn.microsoft.com/en-us/windows/win32/secauthz/implementing-an-appcontainer) with no network capabilities and narrowly scoped access to the packaged runtime. Test the loader with the minimum ACLs. Use separate identities for unrelated sources to avoid shared writable profile state.

At creation, restrict inherited handles and assign the worker to a private job with [process attributes](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute). Set a [one-process limit](https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_basic_limit_information), prohibit breakaway and use [kill on last job handle close](https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects). Keep the job handle in the parent. The [job memory limit](https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_extended_limit_information) measures committed virtual memory. Calibrate it separately from macOS RSS and guest linear memory.

### Release gates

No packaged XPC service, Linux sandbox or Windows AppContainer ran in this investigation. The existing native tests cover macOS only. Keep both policies experimental until the target passes these checks.

1. Run the signed or installed build as a standard user. Verify the active policy before sending any plugin bytes.
2. Exercise both policies with the same plugin ID. Try ambient reads, disk imports during compilation, writes, network access, child creation and inherited handles.
3. Interrupt compilation, execution and blocking host calls. Exhaust guest and worker memory separately. Verify teardown after parent death.
4. Keep a second plugin active during reload and failure. Check its responsiveness, approval and state. Confirm zero duplicate writes after restart.
5. Measure release startup, steady-state invocation, reload time and peak memory with two generations alive. Compare against the native harness before setting budgets.

## Reproduce the native experiments

Run from the repository root with Cargo and GNU `timeout`. Run the worker tests on macOS outside an enclosing sandbox. Use only the checked-in fixture. The probes include a harmless process launch and an intentional child abort.

```sh
cd packages/desktop
lab=../../research/steel
export STEEL_HOME="$PWD/$lab/target"
cargo build --locked --manifest-path "$lab/Cargo.toml"
cargo test --locked --manifest-path "$lab/Cargo.toml" --all-targets
# To repeat only the macOS worker experiments
cargo test --locked --manifest-path "$lab/Cargo.toml" --test recovery -- --nocapture
bash "$lab/discover.sh"
cd "$lab"
bash probe.sh
# macOS only, where sandbox-exec is available
bash restricted.sh
```

The scripts print observations. Inspect the individual results, including errors inside Scheme return values. A successful script exit alone does not establish isolation.

**Deferred isolation experiment.** Deliver an approved snapshot to a Wasmtime guest and repeat the two-plugin recovery test. The immediate parity milestone is the [built-in substitution](#f-incremental-adoption).
