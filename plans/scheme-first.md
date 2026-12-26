# Scheme for OpenCode Desktop

Design draft 02 · Native Rune desktop · Scheme first, Lua second

The long-term goal is to change a running editor from inside it. A user should be able to inspect a command, redefine its behavior, invoke it from the palette, and save the change to their configuration. Start with a small plugin that exercises this loop through file reload. Add an interactive evaluator once the host can safely replace live code.

## First user experience

A user explicitly enables a local plugin with a proposed `init.scm` entry in its `plugin.toml`. OpenCode loads it once per window. The following is a proposed binding design, not executable in current OpenCode.

```scheme
(define (cycle-scheme!)
  (set-theme-scheme!
    (case (theme-scheme)
      ((system) 'light)
      ((light)  'dark)
      (else     'system))))

(register-command! "cycle-theme" "Cycle color scheme" cycle-scheme!)

(on-route-changed!
  (lambda (route)
    (log! (route-kind route))))

(register-command! "compact" "Compact current session"
  (lambda () (run-command! "session.compact")))
```

Theme changes persist across windows. Read the configured preference, including system, on every invocation. Test with an isolated profile and restore its initial preference. The route observer sees only the current window and logs only its route kind. Compaction is a separate explicit action requiring server-write. Exercise it with a mock server.

## M-x and interactive commands

Press M-x, type `cycle-theme`, then press Enter. The existing command palette runs the Scheme procedure in the originating window. Editing the procedure and reloading should change the result without changing how the user invokes it.

Use the desktop [commands-only search entry](https://github.com/anomalyco/opencode/blob/2ace7df30a5d8a8beb263cc38007e994a3bb604c/packages/desktop/apps/desktop/src/shell/commands/mod.rs#L81-L82) (`commands`). Add a configurable secondary shortcut via the [desktop keymap](https://github.com/anomalyco/opencode/blob/2ace7df30a5d8a8beb263cc38007e994a3bb604c/packages/desktop/apps/desktop/src/shell/input/keymap.rs). This can ship independently of Steel.

- Map Meta to Alt on Linux and Windows. Offer Option-X on macOS as an opt-in because it can enter a character. Keep existing shortcuts and respect user overrides. Check for conflicts before enabling a default. Let the embedded terminal keep its own Meta bindings when focused.
- Match command names and aliases alongside display titles. Rank an exact name first. If two plugins register the same short name, show qualified IDs and require an explicit choice. Preserve existing visibility, availability and permission checks. Only explicitly registered commands are interactive.
- With the palette open, C-n and C-p move through results. Enter runs the selected action once. C-g or Escape cancels and restores focus and any draft text. Keep these keys local to the palette.

| Proposed M-x name | Behavior | When |
|---|---|---|
| `switch-to-buffer` | Pick an open session in this window and focus it, preserving the current draft. | First palette milestone |
| `describe-key` | Capture the next shortcut without executing it and show its effective binding in the original focus context. Allow cancellation. | First palette milestone |
| `describe-command` | Pick a command to see its ID, description, owner and active shortcut without running it. | First palette milestone |
| `cycle-theme` | Invoke the Scheme example above by its registered name. | Scheme integration |
| `reload-plugin` | Choose a local plugin to reload. Keep its previous working version on failure. | Hot reload |
| `eval-expression` | Open a separate Scheme prompt for an explicitly selected live plugin and show the result under that plugin's permissions. | REPL |

Acceptance checks include opening the same palette with either shortcut, canceling from the composer without changing its selection, preserving terminal input, respecting remaps, and finding exactly one updated Scheme command after repeated reloads. Test duplicate aliases and disabled commands. Typing a Scheme expression in ordinary command search must never evaluate it.

## Host boundary

Use the existing plugin identity, manifest, permission checks and command registry. Start with a Rust interface for the operations below and one Scheme adapter. Leave existing JS execution intact. Implement Lua against the same behavioral tests before generalizing more of the host.

| Scheme proposal | Existing desktop surface | Contract |
|---|---|---|
| register-command! | ctx.AddCommand | Local ID, title and zero-argument procedure. Reject duplicate IDs within a generation. |
| run-command! | Commands.Run | Accept a fully qualified ID without input. Return a boolean for dispatch, independent of eventual completion. Preserve host permission checks. |
| theme-scheme, set-theme-scheme! | Theme.Scheme, Theme.SetScheme | Map the three allowed symbols to host strings. Reject invalid values before writing. |
| on-route-changed!, route-kind | App.RouteChanged, RouteInfo.kind | Deliver an immutable snapshot after navigation. Return an unsubscribe procedure from registration. |
| log! | Plugin diagnostics | Attribute output and errors to plugin, window and source location where available. |

Keep Scheme procedures in the interpreter. Rust holds an opaque callback ID scoped to plugin, window and load generation. Queue callbacks after the current host operation returns to avoid reentering a borrowed VM. Run scripts away from the render thread and marshal host operations onto the application thread. Never block the UI waiting for a script. Test dispatch cycles and bound the event queue.

For reload, evaluate a candidate with staged registrations. Allow reads during setup and reject application writes until activation. On success, replace the old registrations together, discard stale events and release the old interpreter. On failure, retain the last working version and report the source error. Window close cancels outstanding work. A later REPL should target the same live environment and permissions as the selected plugin.

## Source investigation

Based on [upstream snapshot 2ace7df](https://github.com/anomalyco/opencode/tree/2ace7df30a5d8a8beb263cc38007e994a3bb604c/packages/desktop). Paths below are relative to packages/desktop/apps/desktop/src/plugin_host.

| File | Finding and next change to investigate |
|---|---|
| runtime/lifecycle/start.rs | start and start_loaded_host orchestrate loading. Trace manifest validation and compiler selection before adding .scm discovery. |
| bridge/commands.rs | all builds palette entries from contributions. spawn and flag depend on JsFn. Start with static titles and availability, then route execution by callback owner. |
| runtime/lifecycle/signals.rs | fire_named_impl and dispatch_vm_work handle VM delivery. Identify the route producer and copy the route kind before JS conversion. |
| runtime/lifecycle/reap.rs | reap_plugin_surfaces and reap_vm_resources are cleanup points. Verify unload, window close and failed reload separately. |

The [desktop API](https://github.com/anomalyco/opencode/blob/2ace7df30a5d8a8beb263cc38007e994a3bb604c/packages/desktop/crates/opencode-plugin-spec/docs/api.md) defines the public behavior. Trace the actual authorization path before connecting command dispatch. Directly calling an internal Rust command runner could skip caller checks.

## Implementation order and acceptance tests

1. **Evaluate Steel in a standalone Rust harness.** Load the example against a fake host. Verify closure retention, error locations, interrupting an infinite loop, memory limits, VM disposal and disabling ambient filesystem, process, network and native-module access. Check compile-time imports and macros too. If in-process execution cannot enforce limits, test a supervised worker process before enabling third-party code.
2. **Integrate one native window.** Enable Scheme explicitly. Confirm one palette entry per command, three theme cycles restore the starting value, invalid writes leave state unchanged, and a route change produces one callback. Verify unknown and disabled command IDs return false. Test compaction denied without server-write and dispatched exactly once with it.
3. **Prove live editing.** Change a command body and reload ten times. Expect one active handler, no stale callbacks and no growth in retained interpreter count. Introduce a syntax error and confirm the previous command still works. Close one of two windows and verify the other remains functional. Run existing JS plugin tests.
4. **Add Lua.** Run the same host tests through mlua. Keep language-specific syntax, errors and module loading in each adapter.
5. **Add interactive programming.** Provide evaluation, command discovery, documentation and source lookup. Use stable command IDs so a redefinition preserves bindings. Add explicit, cancellable before-hooks only after defining ordering, timeouts and failure behavior.
6. **Expose Rune views.** Start with one reactive panel, host-owned UI nodes and callback IDs. Extend to composer and session workflows, then package and document the APIs.

The first decision after the harness is whether Steel meets the execution and isolation requirements. Browser and terminal support remain separate investigations.
