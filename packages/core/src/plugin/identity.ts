/// <reference path="./scheme.d.ts" />

export * as IdentityPlugin from "./identity.js"

import { SystemPart } from "@opencode/ai/effect"
import { define } from "@opencode/plugin/effect/plugin"
import type { SessionHooks } from "@opencode/plugin/effect/session"
import { Model } from "@opencode/schema/model"
import { Context, Effect, Option } from "effect"
import { Flag } from "../flag.js"
import source from "./identity.scm" with { type: "text" }
import { OptimizePlugin } from "./optimize.js"
import { type SchemeError, stringService } from "./scheme-host.js"

export function identity(model: { readonly name: string; readonly ref: Model.Ref }) {
  return [
    "# Your Model",
    `- Name: ${model.name}`,
    `- Provider ID: ${model.ref.providerID}`,
    `- Model ID: ${model.ref.id}`,
  ].join("\n")
}

type Kind = "context" | "compaction" | "generate"

export class Service extends Context.Service<
  Service,
  {
    readonly kinds: readonly Kind[]
    readonly render: <E, R>(
      ref: Model.Ref,
      lookup: Effect.Effect<string, E, R>,
    ) => Effect.Effect<string, E | SchemeError, R>
  }
>()("@opencode/IdentityPlugin") {}

const make = Effect.gen(function* () {
  const flags = yield* Effect.serviceOption(Flag.Service)
  if (Option.isNone(flags) || !(yield* flags.value.enabled("scheme_identity")))
    return Service.of({
      kinds: ["context", "compaction", "generate"],
      render: (ref, lookup) => Effect.map(lookup, (name) => identity({ name, ref })),
    })
  const kinds: Kind[] = []
  const service = yield* stringService(source, (kind) => {
    if (kind !== "context" && kind !== "compaction" && kind !== "generate") throw new Error("Invalid identity hook")
    if (kinds.includes(kind)) throw new Error("Duplicate identity hook")
    kinds.push(kind)
  }).pipe(Effect.orDie)
  return Service.of({
    kinds,
    render: (ref, lookup) => service.call([ref.providerID, ref.id], lookup),
  })
})

export const Plugin = define({
  id: "opencode.prompt.identity",
  effect: Effect.fn("IdentityPlugin")(
    function* (ctx) {
      const renderer = yield* Service
      const hook = (event: SessionHooks["context"]) =>
        Effect.gen(function* () {
          const lookup = OptimizePlugin.resolveModel(ctx, event).pipe(Effect.map((model) => model.name))
          const text = yield* renderer.render(event.model, lookup)
          event.system.splice(1, 0, SystemPart.make(text))
        }).pipe(Effect.catch(() => Effect.void))
      for (const kind of renderer.kinds) yield* ctx.session.hook(kind, hook)
    },
    Effect.provideServiceEffect(Service, make),
  ),
})
