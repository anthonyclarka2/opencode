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
import { Cause, Context, Deferred, Effect, Exit, Fiber, Layer, Schedule, Schema, Stream } from "effect"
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

const pendingLookup = Effect.fnUntraced(function* (blocked = model.id) {
  const started = yield* Deferred.make<void>()
  const release = yield* Deferred.make<void>()
  const state = { finalized: 0, completed: 0 }
  const replace = Model.node.replace(
    Model.node.mapLayer(
      Layer.flatMap((context) => {
        const models = Context.get(context, Model.Service)
        return Layer.succeed(Model.Service, {
          ...models,
          get: (providerID, modelID) => {
            if (modelID !== blocked) return models.get(providerID, modelID)
            return Deferred.succeed(started, undefined).pipe(
              Effect.andThen(Deferred.await(release)),
              Effect.andThen(models.get(providerID, modelID)),
              Effect.ensuring(Effect.sync(() => void state.finalized++)),
            )
          },
        })
      }),
    ),
  )
  return { started, release, state, replace }
})

const Paused = Rpc.define({
  id: "paused",
  methods: { read: { input: Schema.Undefined, output: Schema.String, stream: true } },
  events: {},
})

for (const reason of ["disposal", "invalidate"] as const) {
  it.live(`releases a paused RPC stream on ${reason} before the next pull`, () =>
    Effect.gen(function* () {
      const { rpc, lifecycle, invalidate } = yield* boot(new ConfigExperimental.Info({}))
      const state = { finalized: 0, second: 0 }
      const entry = yield* rpc.register(Paused, {
        read: () =>
          Stream.unwrap(
            Effect.gen(function* () {
              yield* Effect.addFinalizer(() => Effect.sync(() => void state.finalized++))
              return Stream.concat(
                Stream.succeed("first"),
                Stream.fromEffect(
                  Effect.sync(() => {
                    state.second++
                    return "second"
                  }),
                ),
              )
            }),
          ),
      })
      const iterator = Stream.toAsyncIterable(rpc.client(Paused).read())[Symbol.asyncIterator]()
      yield* Effect.addFinalizer(() => Effect.promise(async () => void (await iterator.return?.())))
      expect(yield* Effect.promise(() => iterator.next())).toEqual({ done: false, value: "first" })
      expect(lifecycle.isRetained()).toBe(true)
      expect(state).toEqual({ finalized: 0, second: 0 })
      yield* reason === "disposal" ? entry.dispose : invalidate
      yield* Effect.sync(() => !lifecycle.isRetained() && state.finalized === 1).pipe(
        Effect.repeat({ schedule: Schedule.spaced("10 millis"), while: (released) => !released }),
        Effect.timeout("1 second"),
      )
      expect(state).toEqual({ finalized: 1, second: 0 })
      const result = yield* Effect.promise(() =>
        iterator.next().then(Exit.succeed, (error: unknown) => Exit.fail(error)),
      )
      expect(Exit.isFailure(result) && Cause.squash(result.cause)).toMatchObject({ type: "rpc.unavailable" })
      expect(state).toEqual({ finalized: 1, second: 0 })
    }),
  )
}

it.live("leaves the identity RPC unavailable when only the Scheme renderer is enabled", () =>
  Effect.gen(function* () {
    const { client } = yield* boot(new ConfigExperimental.Info({ scheme_identity: true }))
    expect(yield* Effect.flip(client.render(model))).toMatchObject({ type: "rpc.unavailable" })
    expect(yield* client.renderMany([model]).pipe(Stream.runCollect, Effect.flip)).toMatchObject({
      type: "rpc.unavailable",
    })
  }),
)

for (const scheme of [false, true]) {
  const language = scheme ? "Scheme" : "TypeScript"
  const flags = new ConfigExperimental.Info({ scheme_identity: scheme, scheme_identity_rpc: true })

  it.live(`streams the first ${language} identity before a blocked lookup and reports its declared failure`, () =>
    Effect.gen(function* () {
      const missing = { ...model, id: Model.ID.make("missing") }
      const lookup = yield* pendingLookup(missing.id)
      const { client } = yield* boot(flags, [lookup.replace])
      const produced = yield* Deferred.make<typeof rendered>()
      const consumer = yield* client.renderMany([model, missing]).pipe(
        Stream.tap((item) => Deferred.succeed(produced, item)),
        Stream.runDrain,
        Effect.flip,
        Effect.forkChild,
      )
      yield* Deferred.await(lookup.started)
      expect(yield* Deferred.isDone(produced)).toBe(true)
      expect(yield* Deferred.await(produced)).toEqual(rendered)
      yield* Deferred.succeed(lookup.release, undefined)
      expect(yield* Fiber.join(consumer)).toEqual({
        type: "model_not_found",
        message: "Model not found",
        data: missing,
      })
      expect(lookup.state.finalized).toBe(1)
    }),
  )

  it.live(`pulls ${language} identities on demand and releases the Location after early return`, () =>
    Effect.gen(function* () {
      const missing = { ...model, id: Model.ID.make("missing") }
      const lookup = yield* pendingLookup(missing.id)
      const { client, lifecycle } = yield* boot(flags, [lookup.replace])
      const iterator = Stream.toAsyncIterable(client.renderMany([model, missing]))[Symbol.asyncIterator]()
      yield* Effect.addFinalizer(() => Effect.promise(async () => void (await iterator.return?.())))
      expect(yield* Effect.promise(() => iterator.next())).toEqual({ done: false, value: rendered })
      expect(lifecycle.isRetained()).toBe(true)
      expect(yield* Deferred.isDone(lookup.started)).toBe(false)
      yield* Effect.promise(async () => void (await iterator.return?.()))
      expect(lifecycle.isRetained()).toBe(false)
      expect(lookup.state.finalized).toBe(0)
    }),
  )

  for (const reason of ["return", "disposal", "invalidate"] as const) {
    it.live(`releases a pending ${language} stream on ${reason}`, () =>
      Effect.gen(function* () {
        const lookup = yield* pendingLookup()
        const { client, lifecycle, plugins, invalidate } = yield* boot(flags, [lookup.replace])
        const iterator = Stream.toAsyncIterable(client.renderMany([model]))[Symbol.asyncIterator]()
        yield* Effect.addFinalizer(() => Effect.promise(async () => void (await iterator.return?.())))
        const result = iterator.next().then(Exit.succeed, (error: unknown) => Exit.fail(error))
        yield* Deferred.await(lookup.started)
        expect(lifecycle.isRetained()).toBe(true)
        if (reason === "return") yield* Effect.promise(async () => void (await iterator.return?.()))
        if (reason === "disposal") yield* plugins.close(Exit.void)
        if (reason === "invalidate") yield* invalidate
        const exit = yield* Effect.promise(() => result)
        if (reason === "return") {
          expect(exit).toEqual(Exit.succeed({ done: true, value: undefined }))
        } else {
          expect(Exit.isFailure(exit) && Cause.squash(exit.cause)).toMatchObject({ type: "rpc.unavailable" })
        }
        expect(lifecycle.isRetained()).toBe(false)
        expect(lookup.state).toEqual({ finalized: 1, completed: 0 })
      }),
    )
  }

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
      expect(yield* client.renderMany([model, model]).pipe(Stream.runCollect)).toEqual([rendered, rendered])
      expect(yield* client.renderMany([]).pipe(Stream.runCollect)).toEqual([])
      expect(
        yield* rpc
          .stream(IdentityPlugin.RenderRpc.id, "renderMany", [model, { ...model, id: 42 }])
          .pipe(Stream.runCollect, Effect.flip),
      ).toMatchObject({ type: "rpc.invalid_input" })
      expect(yield* Effect.flip(rpc.call(IdentityPlugin.RenderRpc.id, "renderMany", [model]))).toMatchObject({
        type: "rpc.method_not_found",
      })
      expect(
        yield* rpc.stream(IdentityPlugin.RenderRpc.id, "render", model).pipe(Stream.runCollect, Effect.flip),
      ).toMatchObject({
        type: "rpc.method_not_found",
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
