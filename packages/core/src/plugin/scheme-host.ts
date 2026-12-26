/// <reference path="./scheme.d.ts" />

import type { Context } from "@opencode/plugin/effect/plugin"
import type { SessionRequest } from "@opencode/plugin/effect/session"
import { Effect } from "effect"
import { Model } from "../model.js"
import { Provider } from "../provider.js"

// Trusted bundled code only. BiwaScheme shares top-level bindings, so each
// source evaluates to a closure with lexical definitions.
export const sessionDefaults = Effect.fn("Scheme.sessionDefaults")(function* (ctx: Context, source: string) {
  const BiwaScheme = yield* Effect.promise(async () => {
    const module = await import("biwascheme")
    return module.default
  })
  const vm = new BiwaScheme.Interpreter((error) => {
    throw error
  })
  const models = yield* Model.Service
  const setup = vm.evaluate(source)
  if (!BiwaScheme.isClosure(setup)) throw new Error("Expected a Scheme setup procedure")
  const hooks: ReturnType<typeof ctx.session.hook>[] = []
  function register(kind: unknown, key: unknown, choose: unknown) {
    if (kind !== "context" && kind !== "compaction" && kind !== "generate" && kind !== "title")
      throw new Error("Unknown Scheme request hook")
    if (typeof key !== "string" || !BiwaScheme.isClosure(choose)) throw new Error("Invalid Scheme default")
    const hook = (event: SessionRequest) =>
      Effect.gen(function* () {
        if (event.options[key] !== undefined) return
        const model = yield* models.get(event.model.providerID, event.model.id)
        if (!model || model.settings?.[key] !== undefined) return
        const variant = model.variants.find((item) => item.id === event.model.variant)
        if (variant?.settings?.[key] !== undefined) return
        const value = vm.invoke_closure(choose, [model.package ?? "", model.modelID])
        if (value === false) return
        if (typeof value !== "string") throw new Error("Expected a Scheme string default or #f")
        event.options[key] = value
      })
    hooks.push(ctx.session.hook(kind, hook))
  }
  vm.invoke_closure(setup, [register, Provider.aisdk])
  for (const hook of hooks) yield* hook
})
