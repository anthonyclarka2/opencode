import { expect } from "bun:test"
import { SystemPart } from "@opencode/ai/effect"
import { Agent } from "@opencode/core/agent"
import { Flag } from "@opencode/core/flag"
import { Plugin } from "@opencode/core/plugin"
import { PluginHooks } from "@opencode/core/plugin/hooks"
import { PluginHost } from "@opencode/core/plugin/host"
import { IdentityPlugin } from "@opencode/core/plugin/identity"
import { SchemeError, stringService } from "@opencode/core/plugin/scheme-host"
import { Provider } from "@opencode/core/provider"
import { Session } from "@opencode/core/session"
import { Model } from "@opencode/schema/model"
import { Deferred, Effect, Exit, Fiber, Layer } from "effect"
import { it, testEffect } from "../lib/effect"
import { PluginTestLayer } from "./fixture"

const plugin = testEffect(PluginTestLayer.pipe(Layer.provide(Layer.succeed(Flag.Overrides, "scheme_identity"))))

plugin.effect("Scheme identity adds a single block to compaction and generate and skips title", () =>
  Effect.gen(function* () {
    const hooks = yield* PluginHooks.Service
    const plugins = yield* Plugin.Service
    const host = yield* PluginHost.make(plugins, "test")
    expect(yield* Flag.enabled("scheme_identity")).toBe(true)
    yield* IdentityPlugin.Plugin.effect(host)
    for (const kind of ["compaction", "generate", "title"] as const) {
      const event = {
        sessionID: Session.ID.make("ses_scheme_identity"),
        agent: Agent.ID.make("build"),
        model: Model.Ref.make({ providerID: Provider.ID.make("test"), id: Model.ID.make("unknown") }),
        system: [SystemPart.make("prompt")],
        messages: [],
        tools: {},
        options: {},
      }
      yield* hooks.trigger("session", kind, event)
      expect(event.system.map((part) => part.text)).toEqual(
        kind === "title"
          ? ["prompt"]
          : ["prompt", "# Your Model\n- Name: unknown\n- Provider ID: test\n- Model ID: unknown"],
      )
    }
  }),
)

const echo = `(lambda (register)
  (define saved "")
  (lambda (lookup prefix)
    (set! saved prefix)
    (js-call lookup (lambda (value) (string-append saved value)))))`

it.effect("overlapping calls resume with their own input and scoped lookup", () =>
  Effect.gen(function* () {
    const service = yield* stringService(echo)
    const ready = yield* Deferred.make<void>()
    const result = yield* Deferred.make<string>()
    const released: string[] = []
    const lookup = Effect.gen(function* () {
      yield* Effect.addFinalizer(() => Effect.sync(() => released.push("first")))
      yield* Deferred.succeed(ready, undefined)
      return yield* Deferred.await(result)
    })
    const first = yield* service.call(["a"], lookup).pipe(Effect.scoped, Effect.forkChild)
    yield* Deferred.await(ready)
    expect(yield* service.call(["b"], Effect.succeed("2"))).toBe("b2")
    expect(released).toEqual([])
    yield* Deferred.succeed(result, "1")
    expect(yield* Fiber.join(first)).toBe("a1")
    expect(released).toEqual(["first"])
  }),
)

it.effect("interruption closes the lookup scope and prevents late results", () =>
  Effect.gen(function* () {
    const service = yield* stringService(echo)
    const ready = yield* Deferred.make<void>()
    const result = yield* Deferred.make<string>()
    const log: string[] = []
    const lookup = Effect.gen(function* () {
      yield* Effect.addFinalizer(() => Effect.sync(() => log.push("closed")))
      yield* Deferred.succeed(ready, undefined)
      return yield* Deferred.await(result)
    })
    const fiber = yield* service.call(["a"], lookup).pipe(
      Effect.tap((text) => Effect.sync(() => log.push(text))),
      Effect.scoped,
      Effect.forkChild,
    )
    yield* Deferred.await(ready)
    yield* Fiber.interrupt(fiber)
    expect(Exit.hasInterrupts(yield* Fiber.await(fiber))).toBe(true)
    yield* Deferred.succeed(result, "late")
    yield* Effect.yieldNow
    expect(log).toEqual(["closed"])
  }),
)

it.effect("preserves typed failures and rejects invalid Scheme procedures and results", () =>
  Effect.gen(function* () {
    const service = yield* stringService(echo)
    const failure = { _tag: "Unavailable" }
    expect(yield* Effect.flip(service.call(["a"], Effect.fail(failure)))).toBe(failure)
    for (const source of ["42", "(lambda (register) #f)"]) {
      expect(yield* Effect.flip(stringService(source))).toBeInstanceOf(SchemeError)
    }
    for (const body of ["42", "(js-call lookup #f)", "(js-call lookup (lambda (x) #f))", '(error "broken")']) {
      const broken = yield* stringService(`(lambda (register) (lambda (lookup) ${body}))`)
      expect(yield* Effect.flip(broken.call([], Effect.succeed("x")))).toBeInstanceOf(SchemeError)
    }
  }),
)
