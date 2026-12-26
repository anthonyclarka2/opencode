# Scheme research for native desktop

This note extends [draft 02](scheme-first.md) on `feature/scheme` at `cbe8d87d`. It takes precedence for trust and command results.

## Decision

Support personal scripts and third-party plugins as separate trust levels from the first milestone. Keep the same Scheme bindings for both. The following enforcement rules are proposals.

- **Personal scripts.** The user explicitly selects a personal source outside the project. Permit live edits to that source. Require separate approval for new capabilities.
- **Third-party plugins.** Bind approval to the exact source snapshot and grants. Require fresh approval for changed code before evaluating it, including macros. Keep the previous approved version active if the user declines an update. Stop it if the user revokes its approval.
- **Both.** The host selects the trust level. A manifest, plugin ID, or local path alone cannot grant personal status. Require an explicit grant for `server-write`. Keep grants separate across sources, even for identical IDs.

The [runtime privilege check](../packages/desktop/crates/opencode-plugin-runtime/src/capabilities.rs#L104) gives bundled, development, and override plugins all capabilities. Installed user and package plugins lack that privilege. Do not use `Tier::Dev` to represent personal scripts. It would invalidate the compaction denial test.

## Recommendation after the experiments

Use a supervised worker for both trust levels. Keep separate approval rules. Steel 0.8.3 can run the example, but its sandbox alone cannot enforce either policy. Keep third-party execution disabled until the worker isolates imports, processes, memory, and other resources on each supported OS.

I ran the [standalone harness](steel/Cargo.toml) on macOS with Rust 1.100.1, default Steel features (`std`, `modules`), and a debug build. Five host tests and five macOS worker tests passed. The desktop reader and capability checks use the actual workspace libraries. The window, command queue, and write counter are test fixtures. No live server or user settings were involved.

## 1. Discovery and approval

[The desktop reader](steel/desktop.rs) accepted the [manifest](steel/fixture/plugin.toml) at both tiers. It collected only `plugin.toml`. Changing only `theme.scm` preserved the hash prefix `6a3a7482bc52`. The JS control included `init.js` and `plugin.toml` and retained `4df9866f1c32` after the same edit.

[The file filter](../packages/desktop/crates/opencode-plugin-runtime/src/sources.rs#L662) excludes Scheme before the [directory hash](../packages/desktop/crates/opencode-plugin-runtime/src/sources.rs#L417). The [reload reader](../packages/desktop/crates/opencode-plugin-runtime/src/hot.rs#L238) needs the same fix. Select Scheme files only for a Scheme entry. Use the same immutable bytes for approval, imports, compilation, and reload.

The [fixture digest](steel/tests/host.rs) covers the manifest, entry and one module. Editing the module changed the Scheme digest and preserved the JS control. Steel preferred a registered in-memory module over the disk copy. Unknown imports still reached disk.

| [Host policy experiment](steel/tests/host/lifecycle.rs) | Personal                       | Third-party                                |
| ------------------------------------------------------- | ------------------------------ | ------------------------------------------ |
| Initial load without approval                           | Rejected                       | Rejected                                   |
| Change only the imported function                       | Ran new code and returned dark | Refused update and old code returned light |
| Grant server-write and approve changed code             | One write                      | One write                                  |
| Revoke and try to reload                                | Rejected                       | Rejected                                   |

Two windows shared a plugin ID. The installed copy rejected the personal approval. Revoking the personal copy dropped its queued write and left the other window functional. The fixture models one source per level. Production still needs a stable source identity within each level.

## 2. Steel execution and isolation

[Each probe](steel/src/main.rs) used a fresh `Engine::new_sandboxed()` in a disposable process. Times exclude VM startup and describe one run.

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

The initial [macOS experiment](steel/worker.sb) blocked the specific outside file and child creation while the sibling import succeeded. An earlier deny-by-default profile aborted at startup. The working profile allows other reads. It is suitable only for the supplied probes. The heap cap covers Rust allocations only. A production supervisor must enforce deadlines and memory limits outside the VM and release the worker on window close.

## 3. Command dispatch

The real capability check denied `server-write` for `User` without a grant and allowed it with one. `Dev` allowed both. The [Scheme fixture](steel/fixture/init.scm) used a fake write counter. Both policies denied unknown commands and ungranted compaction. Disabled compaction queued but produced zero writes. Enabled compaction produced one.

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

The earlier profile stopped the dynamic loader before main. The [worker](steel/src/worker.rs) now applies the policy after executable startup and before Steel initialization. It inherits an empty environment and starts in `/`. Denying everything prevented Steel from resolving the working directory. Allowing only metadata for `/` fixed startup.

The worker refuses to announce readiness if sandbox setup fails. It also checks that reading `/etc/hosts`, spawning `/usr/bin/true`, and binding a loopback listener all fail. An enclosing sandbox prevented policy installation during the first run. The worker failed closed.

### Delivery and approval

The [supervisor](steel/tests/support/supervisor.rs) sends a single JSON frame over a private Unix socket after readiness. It contains the entry text and one module body. The worker registers `theme.scm` in Steel before compiling the entry. The changed in-memory module returned dark while the disk fixture still specified light. An absolute import of an existing file outside the fixture failed.

An explicitly enabled personal source accepted edits. An installed source rejected the changed module with the previous digest. Fresh approval activated the same edit. Each replacement uses a separate process. Both required commands must resolve to functions before promotion. The parent keeps the prior process on rejection.

### Parent limits and recovery

The [monitor](steel/tests/support/worker.rs) checks elapsed time and resident memory while waiting for replies. These are research settings.

| Limit or fault                    | Observed behavior for both policies                                                                                                         |
| --------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| 12 s startup, 256 KiB input frame | The ordinary fixture started and loaded. These two limits were not stress-tested.                                                           |
| 500 ms candidate load             | Compiling 27,000 expressions exceeded the deadline. The parent discarded the candidate and retained the active PID.                         |
| 1 s per command                   | An infinite loop timed out. The parent reaped the worker and restored the last working snapshot in a new process.                           |
| 128 MiB resident memory           | A 128 MiB string request triggered termination. The monitor observed 135,823,360 and 135,462,912 bytes in the two runs. Recovery succeeded. |
| Forced process death              | The failed command returned a disconnect. The parent started one replacement without replay. The next theme call used the approved module.  |
| Permission checks                 | An ungranted compaction stayed denied across restart. With a grant, a fresh explicit call produced one simulated write.                     |
| Revocation                        | The parent dropped the worker, grant, and recovery copy. The revoked supervisor refused reload.                                             |

The [recovery tests](steel/tests/recovery.rs) also caught two defects. Revoked personal scripts could reload. A candidate with missing commands could become the recovery copy. Both regression tests now pass.

### Limits of this evidence

- This macOS experiment uses the deprecated `sandbox_init` API. Linux and Windows have no worker implementation. Keep third-party distribution disabled.
- The 10 ms socket read timeout controls sampling during requests. RSS can overshoot. The monitor does not enforce a hard kernel quota or supervise idle activity.
- The fixture has one fixed import and two commands. It uses an in-memory digest and simulated writes. It does not handle general dependency discovery, durable grants, or desktop IPC.
- The parent attempts one restart after a failed call. If that launch fails, the source stays offline until another explicit load.

## Reproduce

Run from the repository root with Cargo and GNU `timeout`. Run the worker tests on macOS outside an enclosing sandbox. Use only the checked-in fixture. The probes include a harmless process launch and an intentional child abort.

```sh
cd packages/desktop
lab=../../plans/steel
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

**Next experiment.** Test a supported packaging and isolation strategy on each target OS. Keep the same worker protocol and rerun the failure cases before connecting desktop commands.
