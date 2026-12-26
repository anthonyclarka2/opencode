# Scheme research for native desktop

This note extends [draft 02](scheme-first.md) on `feature/scheme` at `cbe8d87d`. It takes precedence for trust and command results.

## Decision

Support personal scripts and third-party plugins as separate trust levels from the first milestone. Keep the same Scheme bindings for both. The following enforcement rules are proposals.

- **Personal scripts.** The user explicitly selects a personal source outside the project. Permit live edits to that source. Require separate approval for new capabilities.
- **Third-party plugins.** Bind approval to the exact source snapshot and grants. Require fresh approval for changed code before evaluating it, including macros. Keep the previous approved version active if the user declines an update. Stop it if the user revokes its approval.
- **Both.** The host selects the trust level. A manifest, plugin ID, or local path alone cannot grant personal status. Require an explicit grant for `server-write`. Keep grants separate across sources, even for identical IDs.

The [runtime privilege check](../packages/desktop/crates/opencode-plugin-runtime/src/capabilities.rs#L104) gives bundled, development, and override plugins all capabilities. Installed user and package plugins lack that privilege. Do not use `Tier::Dev` to represent personal scripts. It would invalidate the compaction denial test.

## Recommendation after the experiments

[Section 6](#6-cross-platform-isolation-strategy) compares supported platform controls and records the first portable Steel experiment.

Use a supervised worker for both trust levels. Keep separate approval rules. Steel 0.8.3 can run the example, but its sandbox alone cannot enforce either policy. Keep third-party execution disabled until the worker isolates imports, processes, memory, and other resources on each supported OS.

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

**Recommendation.** Prototype one bundled Steel interpreter compiled to `wasm32-wasip1` inside a supervised worker. Use Wasmtime as the first reference runtime. Keep the native worker as a comparison. Neither the current macOS profile nor a successful Wasm build establishes release readiness.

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

**Next experiment.** Deliver the approved snapshot over the existing worker protocol to a Wasmtime guest. Measure a release build and repeat the two-plugin recovery test before desktop integration.
