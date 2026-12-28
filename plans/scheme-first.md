# Scheme and TypeScript in OpenCode

Design draft 03 · [Research and experiments](scheme-research.md)

## Goal

A contributor can implement a built-in feature in Scheme or TypeScript. Switching the implementation at registration must leave consumers, permissions, observable behavior and acceptance tests unchanged. A user can also inspect and redefine a running feature and save the change.

This is an authoring goal across OpenCode. It includes core services, agents, tools, session hooks, configuration, server operations, TUI contributions and desktop views. TypeScript remains supported. Existing features can migrate independently. A mixed feature should call the other language through the same documented contracts.

Today the core and server use TypeScript and Effect. The TUI uses Solid and OpenTUI. Desktop uses Rust and Rune with PsychoScript plugins. Each host keeps its own lifecycle, renderer and permission checks. Equal authoring access does not require a single VM or a rewrite of these hosts.

## Definition of parity

| Area            | What a Scheme author must be able to do                                                                             | Evidence required                                                                                                      |
| --------------- | ------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| Registration    | Select Scheme or TypeScript for the same feature ID at the composition root.                                        | One active implementation, no language checks in consumers, reversible selection.                                      |
| Core and server | Read scoped services, implement hooks and typed operations, call existing features and contribute agents and tools. | Identical effects, results, event order, typed failures and cancellation under the same fixtures.                      |
| Configuration   | Produce the same validated values and preserve precedence, defaults and missing fields.                             | Both paths accept and reject the same inputs. Loading ordinary data never runs code.                                   |
| TUI and desktop | Define the view, actions, visibility, key bindings and state transitions.                                           | Equivalent focus, input, accessibility, theme, layout and cleanup in each renderer.                                    |
| Authoring       | Package, test, debug, inspect and reload a feature in either language.                                              | A clean checkout builds it. Errors identify source and location. Replacement preserves IDs and disposes old resources. |

A handwritten TypeScript wrapper per feature would leave a permanent dependency on TypeScript authors. Shared host adapters may translate data and manage effects. Scheme must own the behavior of a Scheme feature. Neither language gets automatic access to every internal object.

## Trust and runtime selection

Apply the same rules to equivalent code in either language. Built-ins use the services granted by their host. Users explicitly enroll personal sources. Installed plugins need separate approval for changes to code or grants. Existing TypeScript privileges need an audit before claiming enforcement across both languages.

The application owns authorization. Check sensitive effects such as server writes at execution time. Do not infer trust from an extension, a manifest claim or an interpreter. Avoid assigning personal scripts the desktop development tier, which grants all capabilities.

Choose the execution boundary by trust and host. Evaluate in-process integration for trusted built-ins. Keep the [supervised worker experiments](scheme-research.md#5-default-deny-worker-prototype) for fault containment and less trusted code. WebAssembly is optional. Keep restricted sources disabled wherever the host cannot enforce their policy.

The runtime remains open. Compare BiwaScheme in Bun with Steel through Node-API using the same feature. Require one portable Scheme source for shared logic. Record any dialect extensions behind a documented library. Lua can reuse the contracts later. It is outside the first parity milestone.

## Built-in parity and implementation order

1. **One built-in passes in both languages.** [`opencode.prompt.verbosity`](../packages/core/src/plugin/verbosity.ts) keeps its export and [single registry entry](../packages/core/src/plugin/internal.ts#L243). TypeScript remains the default. Set `OPENCODE_FLAGS=scheme_verbosity` or `experimental.scheme_verbosity: true` to select [Scheme](../packages/core/src/plugin/verbosity.scm) at plugin setup. The [host adapter](../packages/core/src/plugin/scheme-host.ts) supports string defaults for four session hooks. Both paths passed all 28 assertions in the [unchanged test](../packages/core/test/plugin/verbosity.test.ts). [Coverage](scheme-research.md#f-incremental-adoption) confirmed the selection.
2. **A second built-in uses the same adapter.** Enable [Scheme identity](../packages/core/src/plugin/identity.scm) independently with `OPENCODE_FLAGS=scheme_identity` or `experimental.scheme_identity: true`. Scheme selects three hooks and formats the model block. All four combinations passed the [unchanged identity](../packages/core/test/plugin/identity.test.ts) and verbosity suites.
3. **Both languages call Effect services.** The [identity plugin](../packages/core/src/plugin/identity.ts) uses one renderer for its hooks and for `render` and `renderMany` on `experimental.opencode.prompt.identity`. Set `OPENCODE_FLAGS=scheme_identity_rpc` or `experimental.scheme_identity_rpc: true` before plugin activation to register the methods. The separate `scheme_identity` flag selects the renderer. Scheme requests the model name and resumes on the caller's fiber.
4. **Both languages stream through the same RPC contract.** `renderMany` accepts an array of model references and renders each model in order as the consumer pulls. The generated endpoint `POST /api/experimental/rpc/:rpcID/:method` sends an SSE frame for each item, then one end or error frame. The typed Effect client decodes outputs and declared errors and treats an early EOF as a failure. Registration disposal and Location shutdown release paused streams before the next pull. [Core tests](../packages/core/test/plugin/identity-rpc.test.ts) cover both renderers and Location lifetime. [Server tests](../packages/server/test/rpc-stream.test.ts) verify framing and cancellation over loopback.
5. **Generate bindings.** The bundled identity plugin uses a [generated unary binding](#identity-bindings). Both languages share encoded RPC fixtures. Extend coverage to tools, agents, session operations and configuration.
6. **Port a Core service.** The [skill instructions service](#skill-instructions-service) uses Scheme to select and render guidance when enabled.
7. **Prove UI ownership.** The `scheme-todo` Storybook preview uses Scheme to choose the todo sidebar view and handle disclosure. The [desktop Goal preview](#desktop-goal-preview) uses Scheme for the pill and menu on macOS arm64.
8. **Port a tool.** The [todo tool](#todo-tool) can use Scheme behind its existing tool interface.
9. **Prove deployment and rollback.** The [native CLI smoke test](scheme-research.md#native-cli-smoke-test) passed with both flags enabled and again with both disabled. Both runs sent one identity block and requested low verbosity. Test installation, reload, approval, change detection and revocation before promotion.

Compare both embeddings with the same Scheme policy and callbacks. Measure release cold start, warm calls, allocation, cancellation latency, error locations and cleanup after reload. Test Bun and the Node build on each supported OS. Set performance budgets from the existing TypeScript feature before choosing a runtime. Defer a universal binding generator until at least two features share the same requirements.

## Identity bindings

From `packages/core`, run `bun script/generate-scheme-bindings.ts` to regenerate the bindings. Add `--check` to check the generated file against the live schema. The generator reads the encoded Effect schema for unary `render`. It sorts field names before it emits the [Scheme accessors and constructor](../packages/core/src/plugin/identity-render.generated.scm).

The generator accepts closed records with plain string fields and local schema references. The encoded Effect schema and its JSON Schema projection must agree on field names, string types, and presence. For example, a native `Date` field is unsupported even if its JSON projection uses a string. Input fields may be optional. An absent field returns `#f` and a present empty string returns `""`. Output fields must be required. The host RPC codecs validate requests and results and encode `model_not_found` data. The [binding tests](../packages/core/test/plugin/scheme-bindings.test.ts) check these rules and compare encoded results for both renderers.

The identity plugin uses this handwritten descriptor for `session.context`.

| Part         | Contract                                                                                         |
| ------------ | ------------------------------------------------------------------------------------------------ |
| Registration | The Scheme setup requests `context`. The host registers it in the plugin scope.                  |
| Input        | The host projects `event.model` to the encoded `Model.Ref` and passes it to the Scheme renderer. |
| Host lookup  | The host resolves the model name with the session lookup on the caller's Effect fiber.           |
| Output       | Scheme constructs the identity text record. The host inserts a system part at index `1`.         |

## Skill instructions service

The [skill instructions service](../packages/core/src/skill/instructions.ts) uses TypeScript by default. Set `OPENCODE_FLAGS=scheme_skill_instructions` or `experimental.scheme_skill_instructions: true` to select Scheme for a Location. The service checks the flag on each load, so a config update can switch implementations within a session.

The bundled [Scheme procedure](../packages/core/src/skill/instructions.scm) selects and orders eligible summaries. It renders the full list, individual entries and the removal notice. The host checks permissions before it sends skill metadata to Scheme. Both implementations use the same snapshot key, codec and list update rule. [Parity tests](../packages/core/test/skill/instructions.test.ts) check the saved values, prompt text and interpreter calls.

## Todo sidebar preview

Run `OPENCODE_STORY=scheme-todo bun run dev:live` to open the preview. The bundled [Scheme procedure](../packages/tui/src/feature-plugins/system/storybook/todo.scm) supplies the heading, visible rows, disclosure state and remaining count. It also handles the toggle action. OpenTUI renders the same sidebar view that the regular TUI uses. The preview keeps todo edits and disclosure state in the story.

## Todo tool

Set `OPENCODE_FLAGS=todo,scheme_todowrite` to select the Scheme implementation of `todowrite`. Both flags accept explicit settings under `experimental`. The `todo` flag controls tool registration. TypeScript remains the default implementation when the tool is enabled.

The host checks permission and validates the existing tool input and output. The bundled [Scheme procedure](../packages/core/src/tool/plugin/todo.scm) builds the structured result and metadata and summarizes todos by status. It uses the host's JSON string encoder for active task descriptions. Both implementations preserve the existing tool name and result format.

## Desktop Goal preview

On macOS arm64, run `OPENCODE_RUNE_SCHEME_GOAL=1 cargo run --profile dev-fast -p opencode-desktop --no-default-features --features scheme-goal` from `packages/desktop`. Open a session with a goal to see the composer pill and its menu.

Steel evaluates the bundled [Goal presentation](../packages/desktop/plugins/goal/presentation.scm) once at startup. Scheme selects the pill label, icon, tone, and menu actions for active, paused, and complete goals. The app gives the result only to the bundled Goal plugin. Each window retains its existing session routing and command dispatch. The existing renderer handles localization, accessibility, and events. If Scheme cannot load the presentation, the plugin uses its JavaScript default.

This preview uses bundled Scheme source. Local source enrollment and reload remain later milestones.

## Desktop live-editing example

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

Use the desktop [commands-only search entry](../packages/desktop/apps/desktop/src/shell/commands/mod.rs#L81-L82) (`commands`). Add a configurable secondary shortcut via the [desktop keymap](../packages/desktop/apps/desktop/src/shell/input/keymap.rs). This can ship independently of the Scheme runtime.

- Map Meta to Alt on Linux and Windows. Offer Option-X on macOS as an opt-in because it can enter a character. Keep existing shortcuts and respect user overrides. Check for conflicts before enabling a default. Let the embedded terminal keep its own Meta bindings when focused.
- Match command names and aliases alongside display titles. Rank an exact name first. If two plugins register the same short name, show qualified IDs and require an explicit choice. Preserve existing visibility, availability and permission checks. Only explicitly registered commands are interactive.
- With the palette open, C-n and C-p move through results. Enter runs the selected action once. C-g or Escape cancels and restores focus and any draft text. Keep these keys local to the palette.

| Proposed M-x name  | Behavior                                                                                                                         | When                    |
| ------------------ | -------------------------------------------------------------------------------------------------------------------------------- | ----------------------- |
| `switch-to-buffer` | Pick an open session in this window and focus it, preserving the current draft.                                                  | First palette milestone |
| `describe-key`     | Capture the next shortcut without executing it and show its effective binding in the original focus context. Allow cancellation. | First palette milestone |
| `describe-command` | Pick a command to see its ID, description, owner and active shortcut without running it.                                         | First palette milestone |
| `cycle-theme`      | Invoke the Scheme example above by its registered name.                                                                          | Scheme integration      |
| `reload-plugin`    | Choose a local plugin to reload. Keep its previous working version on failure.                                                   | Hot reload              |
| `eval-expression`  | Open a separate Scheme prompt for an explicitly selected live plugin and show the result under that plugin's permissions.        | REPL                    |

Acceptance checks include opening the same palette with either shortcut, canceling from the composer without changing its selection, preserving terminal input, respecting remaps, and finding exactly one updated Scheme command after repeated reloads. Test duplicate aliases and disabled commands. Typing a Scheme expression in ordinary command search must never evaluate it.

## Host boundary

Keep the desktop plugin identity, manifest, permission checks and registry. Adapt the existing Rust services for Scheme alongside PsychoScript. Compare both implementations with the same inputs.

| Scheme proposal                 | Existing desktop surface         | Contract                                                                                                                                            |
| ------------------------------- | -------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| register-command!               | ctx.AddCommand                   | Local ID, title and zero-argument procedure. Reject duplicate IDs within a generation.                                                              |
| run-command!                    | Commands.Run                     | Accept a fully qualified ID without input. Preserve host errors. A true result indicates queue admission. A disabled command can still return true. |
| theme-scheme, set-theme-scheme! | Theme.Scheme, Theme.SetScheme    | Map the three allowed symbols to host strings. Reject invalid values before writing.                                                                |
| on-route-changed!, route-kind   | App.RouteChanged, RouteInfo.kind | Deliver an immutable snapshot after navigation. Return an unsubscribe procedure from registration.                                                  |
| log!                            | Plugin diagnostics               | Attribute output and errors to plugin, window and source location where available.                                                                  |

Keep Scheme procedures in the interpreter. Rust holds an opaque callback ID scoped to plugin, window and load generation. Queue callbacks after the current host operation returns to avoid reentering a borrowed VM. Run scripts away from the render thread and marshal host operations onto the application thread. Never block the UI waiting for a script. Test dispatch cycles and bound the event queue.

For reload, evaluate a candidate with staged registrations. Allow reads during setup and reject application writes until activation. On success, replace the old registrations together, discard stale events and release the old interpreter. On failure, retain the last working version and report the source error. Window close cancels outstanding work. A later REPL should target the same live environment and permissions as the selected plugin.

## Desktop integration references

Use the [local desktop sources](../packages/desktop/apps/desktop/src/plugin_host/). Paths below are relative to packages/desktop/apps/desktop/src/plugin_host.

| File                         | Finding and next change to investigate                                                                                                                           |
| ---------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| runtime/lifecycle/start.rs   | start and start_loaded_host orchestrate loading. Trace manifest validation and compiler selection before adding .scm discovery.                                  |
| bridge/commands.rs           | all builds palette entries from contributions. spawn and flag depend on JsFn. Start with static titles and availability, then route execution by callback owner. |
| runtime/lifecycle/signals.rs | fire_named_impl and dispatch_vm_work handle VM delivery. Identify the route producer and copy the route kind before JS conversion.                               |
| runtime/lifecycle/reap.rs    | reap_plugin_surfaces and reap_vm_resources are cleanup points. Verify unload, window close and failed reload separately.                                         |

The [desktop API](../packages/desktop/crates/opencode-plugin-spec/docs/api.md) defines the public behavior. Trace the actual authorization path before connecting command dispatch. Directly calling an internal Rust command runner could skip caller checks.

## Desktop acceptance checks

Test three rapid and three spaced theme changes, an invalid symbol and one route callback. Compare authorization errors, queue admission and actual dispatch separately. Exercise compaction against a mock server with and without a grant.

After ten reloads, verify one active command and no stale callbacks. Reject a broken candidate while preserving the current one. Verify that closing one window leaves the other functional. Keep ordinary palette input separate from explicit Scheme evaluation.
