/// <reference path="./scheme.d.ts" />

import type { Context } from "@opencode/plugin/effect/plugin"
import type { SessionRequest } from "@opencode/plugin/effect/session"
import { Data, Effect } from "effect"
import { Model } from "../model.js"
import { Provider } from "../provider.js"

// Trusted bundled code only. BiwaScheme shares top-level bindings, so each
// source evaluates to a closure with lexical definitions.
const procedure = Effect.fn("Scheme.procedure")(function* (source: string) {
  const BiwaScheme = yield* Effect.promise(async () => {
    const module = await import("biwascheme")
    return module.default
  })
  return yield* checked(() => {
    const vm = new BiwaScheme.Interpreter((error) => {
      throw error
    })
    const setup = vm.evaluate(source)
    if (!BiwaScheme.isClosure(setup)) throw new Error("Expected a Scheme setup procedure")
    return { vm, setup, BiwaScheme }
  })
})

export class SchemeError extends Data.TaggedError("SchemeError")<{ cause: unknown }> {}

function checked<A>(run: () => A) {
  return Effect.try({ try: run, catch: (cause) => new SchemeError({ cause }) })
}

// Scheme returns an opaque request. Only the caller's fiber runs the lookup
// and resumes the continuation, so interruption cannot leave a pending callback.
export const lookupService = Effect.fn("Scheme.lookupService")(function* <Input, Output>(
  source: string,
  options: {
    readonly args: (input: Input) => readonly unknown[]
    readonly result: (value: unknown) => Output
    readonly register?: (kind: unknown) => void
  },
) {
  // A new interpreter alone still shares mutable variables captured by a closure.
  const instantiate = (registration: typeof options.register) =>
    Effect.gen(function* () {
      const program = yield* procedure(source)
      const operation = yield* checked(() => {
        const result = program.vm.invoke_closure(program.setup, [registration ?? false])
        if (!program.BiwaScheme.isClosure(result)) throw new Error("Expected a Scheme operation")
        return result
      })
      return { ...program, operation }
    })
  yield* instantiate(options.register)
  const call = <E, R>(input: Input, lookup: Effect.Effect<string, E, R>) =>
    Effect.gen(function* () {
      const program = yield* instantiate(undefined)
      const resume = yield* checked(() => {
        const token = {}
        let continuation: unknown
        function request(...values: unknown[]) {
          if (continuation || values.length !== 1 || !program.BiwaScheme.isClosure(values[0]))
            throw new Error("Expected one Scheme continuation")
          continuation = values[0]
          return token
        }
        if (program.vm.invoke_closure(program.operation, [request, ...options.args(input)]) !== token)
          throw new Error("Expected a lookup request")
        return continuation
      })
      const value = yield* lookup
      return yield* checked(() => {
        if (typeof value !== "string") throw new Error("Expected a string lookup result")
        return options.result(program.vm.invoke_closure(resume, [value]))
      })
    })
  return { call }
})

export function stringService(source: string, register?: (kind: unknown) => void) {
  return lookupService(source, {
    args: (input: readonly string[]) => {
      if (!input.every((arg) => typeof arg === "string")) throw new Error("Expected string arguments")
      return input
    },
    result: (value) => {
      if (typeof value !== "string") throw new Error("Expected a Scheme string result")
      return value
    },
    register,
  })
}

export const sessionDefaults = Effect.fn("Scheme.sessionDefaults")(function* (ctx: Context, source: string) {
  const { vm, setup, BiwaScheme } = yield* procedure(source).pipe(Effect.orDie)
  const models = yield* Model.Service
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

// For bundled operations that return immediately without a host Effect.
export const syncProcedure = Effect.fn("Scheme.syncProcedure")(function* (source: string) {
  const program = yield* procedure(source)
  return (...args: unknown[]) => program.vm.invoke_closure(program.setup, args)
})
