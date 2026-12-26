import { expect } from "bun:test"
import { Config } from "@opencode/core/config"
import { AppNodeBuilder } from "@opencode/core/effect/app-node-builder"
import { Watcher } from "@opencode/core/filesystem/watcher"
import { Flag } from "@opencode/core/flag"
import { Location } from "@opencode/core/location"
import { LocationLifecycle } from "@opencode/core/location-lifecycle"
import { LocationServiceMap } from "@opencode/core/location-service-map"
import { Model } from "@opencode/core/model"
import { Plugin } from "@opencode/core/plugin"
import { IdentityPlugin } from "@opencode/core/plugin/identity"
import { Provider } from "@opencode/core/provider"
import { Rpc } from "@opencode/core/rpc"
import { AbsolutePath } from "@opencode/core/schema"
import { Document, Info } from "@opencode/schema/config"
import { ConfigExperimental } from "@opencode/schema/config/experimental"
import type { LayerNode } from "@opencode/util/effect/layer-node"
import { Global } from "@opencode/util/global"
import { Cause, Context, Deferred, Effect, Exit, Fiber, Layer } from "effect"
import { tempGlobalLayer } from "../fixture/global"
import { offlineModels } from "../fixture/models"
import { tmpdirScoped } from "../fixture/tmpdir"
import { it } from "../lib/effect"

const model = { providerID: Provider.ID.make("fixture"), id: Model.ID.make("gpt-5-nano") }
const rendered = {
  text: "# Your Model\n- Name: Identity Fixture\n- Provider ID: fixture\n- Model ID: gpt-5-nano",
}

const boot = Effect.fnUntraced(function* (
  experimental: ConfigExperimental.Info,
  replacements: LayerNode.Replacements = [],
) {
  const dir = yield* tmpdirScoped()
  const ref = Location.Ref.make({ directory: AbsolutePath.make(dir.path) })
  const config = new Document({
    type: "document",
    info: new Info({
      experimental,
      providers: {
        fixture: {
          package: "@opencode/ai/providers/openai/responses",
          models: { "gpt-5-nano": { name: "Identity Fixture" } },
        },
      },
    }),
  })
  const host = AppNodeBuilder.build(LocationServiceMap.node, [
    Global.node.replace(tempGlobalLayer),
    Config.node.replace(Config.testLayer([config])),
    Flag.node.replace(Flag.node.mapLayer(Layer.provide(Layer.succeed(Flag.Overrides, "")))),
    Watcher.node.replace(Watcher.configured({ enabled: false })),
    offlineModels,
    ...replacements,
  ])
  const locations = Context.get(yield* Layer.build(host), LocationServiceMap.Service)
  const context = yield* locations.contextEffect(ref)
  const plugins = Context.get(context, Plugin.Service)
  yield* plugins.awaitActivation
  const rpc = Context.get(context, Rpc.Service)
  return {
    rpc,
    client: rpc.client(IdentityPlugin.RenderRpc),
    plugins,
    lifecycle: Context.get(context, LocationLifecycle.Service),
    invalidate: locations.invalidate(ref),
  }
})

const pendingLookup = Effect.fnUntraced(function* () {
  const started = yield* Deferred.make<void>()
  const release = yield* Deferred.make<void>()
  const state = { finalized: 0, completed: 0 }
  const replace = Model.node.replace(
    Model.node.mapLayer(
      Layer.flatMap((context) => {
        const models = Context.get(context, Model.Service)
        return Layer.succeed(Model.Service, {
          ...models,
          get: (providerID, modelID) =>
            Deferred.succeed(started, undefined).pipe(
              Effect.andThen(Deferred.await(release)),
              Effect.andThen(models.get(providerID, modelID)),
              Effect.ensuring(Effect.sync(() => void state.finalized++)),
            ),
        })
      }),
    ),
  )
  return { started, release, state, replace }
})

it.live("leaves the identity RPC unavailable when only the Scheme renderer is enabled", () =>
  Effect.gen(function* () {
    const { client } = yield* boot(new ConfigExperimental.Info({ scheme_identity: true }))
    expect(yield* Effect.flip(client.render(model))).toMatchObject({ type: "rpc.unavailable" })
  }),
)

for (const scheme of [false, true]) {
  const language = scheme ? "Scheme" : "TypeScript"
  const flags = new ConfigExperimental.Info({ scheme_identity: scheme, scheme_identity_rpc: true })

  it.live(`decodes ${language} identity output and declared errors and rejects malformed input`, () =>
    Effect.gen(function* () {
      const { client, rpc } = yield* boot(flags)
      expect(yield* client.render(model)).toEqual(rendered)
      const missing = { ...model, id: Model.ID.make("missing") }
      expect(yield* Effect.flip(client.render(missing))).toEqual({
        type: "model_not_found",
        message: "Model not found",
        data: missing,
      })
      expect(yield* Effect.flip(rpc.call(IdentityPlugin.RenderRpc.id, "render", { ...model, id: 42 }))).toMatchObject({
        type: "rpc.invalid_input",
      })
    }),
  )

  it.live(`removes the ${language} identity RPC when its plugin scope closes`, () =>
    Effect.gen(function* () {
      const { client, lifecycle, plugins } = yield* boot(flags)
      expect(yield* client.render(model)).toEqual(rendered)
      yield* plugins.close(Exit.void)
      expect(lifecycle.isClosed()).toBe(false)
      expect(yield* Effect.flip(client.render(model))).toMatchObject({ type: "rpc.unavailable" })
    }),
  )

  it.live(`interrupts a pending ${language} identity lookup when the caller cancels`, () =>
    Effect.gen(function* () {
      const lookup = yield* pendingLookup()
      const { client } = yield* boot(flags, [lookup.replace])
      const caller = yield* client.render(model).pipe(
        Effect.tap(() => Effect.sync(() => void lookup.state.completed++)),
        Effect.forkChild,
      )
      yield* Deferred.await(lookup.started)
      yield* Fiber.interrupt(caller)
      const exit = yield* Fiber.await(caller)
      expect(Exit.isFailure(exit) && Cause.hasInterruptsOnly(exit.cause)).toBe(true)
      yield* Deferred.succeed(lookup.release, undefined)
      yield* Effect.yieldNow
      expect(lookup.state).toEqual({ finalized: 1, completed: 0 })
    }),
  )

  it.live(`releases a pending ${language} identity lookup on Location invalidation`, () =>
    Effect.gen(function* () {
      const lookup = yield* pendingLookup()
      const { client, invalidate, lifecycle } = yield* boot(flags, [lookup.replace])
      const caller = yield* client.render(model).pipe(
        Effect.tap(() => Effect.sync(() => void lookup.state.completed++)),
        Effect.flip,
        Effect.forkChild,
      )
      yield* Deferred.await(lookup.started)
      yield* invalidate
      expect(lifecycle.isClosed()).toBe(true)
      expect(yield* Fiber.join(caller)).toMatchObject({ type: "rpc.unavailable" })
      expect(yield* Effect.flip(client.render(model))).toMatchObject({ type: "rpc.unavailable" })
      yield* Deferred.succeed(lookup.release, undefined)
      yield* Effect.yieldNow
      expect(lookup.state).toEqual({ finalized: 1, completed: 0 })
    }),
  )
}
