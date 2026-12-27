import { expect } from "bun:test"
import { NodeHttpServer } from "@effect/platform-node"
import { OpenCode } from "@opencode/client/effect"
import { SdkPlugins } from "@opencode/core/plugin/sdk"
import { define } from "@opencode/plugin/effect/plugin"
import { Rpc } from "@opencode/schema/rpc"
import { Cause, Context, Deferred, Effect, Exit, Fiber, Layer, Schema, Stream } from "effect"
import { FetchHttpClient, HttpRouter, HttpServer } from "effect/http"
import { createServer } from "node:http"
import { make } from "../../client/src/promise/client"
import { tmpdirScoped } from "../../core/test/fixture/tmpdir"
import { it } from "../../core/test/lib/effect"
import { createRoutes } from "../src/routes"
import { pluginsLoaded } from "./fixture/routes"

const headers = { authorization: `Basic ${btoa("opencode:secret")}` }
const TestRpc = Rpc.define({
  id: "test-stream",
  methods: {
    values: {
      stream: true,
      input: Schema.Literals(["success", "error", "pending"]),
      output: Schema.NumberFromString,
      errors: { expected: Schema.NumberFromString },
    },
  },
  events: {},
})

const serve = Effect.fnUntraced(function* () {
  const directory = (yield* tmpdirScoped("rpc-stream-")).path
  const context = yield* Layer.build(
    createRoutes({
      password: "secret",
      database: { path: ":memory:" },
      models: { fetch: false },
      config: { directory, project: false, content: "{}" },
      fs: { filewatcher: false },
    }).pipe(Layer.provideMerge(NodeHttpServer.layerHttpServices)),
  )
  const server = createServer()
  const http = yield* NodeHttpServer.make(() => server, { port: 0, host: "127.0.0.1" })
  yield* Effect.addFinalizer(() => Effect.sync(() => server.closeAllConnections()))
  yield* http
    .serve(Context.get(context, HttpRouter.HttpRouter).asHttpEffect())
    .pipe(Effect.provide(NodeHttpServer.layerHttpServices))
  return { base: HttpServer.formatAddress(http.address), context, directory }
})

const serveRpc = Effect.fnUntraced(function* () {
  const server = yield* serve()
  const started = yield* Deferred.make<void>()
  const finalized = yield* Deferred.make<void>()
  const state = { releases: 0 }
  const sdk = Context.get(server.context, SdkPlugins.Service)
  yield* sdk.register(
    define({
      id: TestRpc.id,
      effect: (ctx) =>
        ctx.rpc
          .register(TestRpc, {
            values: (input, context) =>
              Stream.make(1).pipe(
                Stream.concat(
                  input === "success"
                    ? Stream.make(2)
                    : input === "error"
                      ? Stream.fail(context.error("expected", "Expected failure", 2))
                      : Stream.fromEffect(
                          Deferred.succeed(started, undefined).pipe(
                            Effect.andThen(Effect.never),
                            Effect.ensuring(
                              Effect.sync(() => void state.releases++).pipe(
                                Effect.andThen(Deferred.succeed(finalized, undefined)),
                              ),
                            ),
                          ),
                        ),
                ),
              ),
          })
          .pipe(Effect.asVoid, Effect.orDie),
    }),
  )
  yield* pluginsLoaded(server.context, server.directory)
  return { ...server, started, finalized, state }
})

it.live("sends one terminal error frame for an unavailable streaming RPC", () =>
  Effect.gen(function* () {
    const { base } = yield* serve()
    const response = yield* Effect.promise(() =>
      fetch(new URL("/api/experimental/rpc/missing/renderMany", base), {
        method: "POST",
        headers: { ...headers, "content-type": "application/json" },
        body: JSON.stringify({ input: [] }),
      }),
    )
    expect(response.status).toBe(200)
    const body = yield* Effect.promise(() => response.text())
    expect(body.trim()).toEqual(
      'data: {"type":"error","error":{"type":"rpc.unavailable","message":"RPC is unavailable: missing"}}',
    )
  }),
)

it.live("the generated Promise client receives encoded items and one terminal frame", () =>
  Effect.gen(function* () {
    const { base, directory } = yield* serveRpc()
    const sdk = make({ baseUrl: base, headers })
    const stream = (input: string) =>
      sdk.experimental.rpc.stream({ rpcID: TestRpc.id, method: "values", location: { directory }, input })
    expect(yield* Effect.promise(() => Array.fromAsync(stream("success")))).toEqual([
      { type: "item", output: "1" },
      { type: "item", output: "2" },
      { type: "end" },
    ])
    expect(yield* Effect.promise(() => Array.fromAsync(stream("error")))).toEqual([
      { type: "item", output: "1" },
      { type: "error", error: { type: "expected", message: "Expected failure", data: "2" } },
    ])
  }),
)

it.live("the typed Effect client decodes stream items and declared error data", () =>
  Effect.gen(function* () {
    const { base, directory } = yield* serveRpc()
    const sdk = yield* OpenCode.make({ baseUrl: base }).pipe(Effect.provide(FetchHttpClient.layer))
    const client = sdk.rpc(TestRpc)
    const options = { location: { directory }, headers }
    expect(yield* client.values("success", options).pipe(Stream.runCollect)).toEqual([1, 2])
    const received: number[] = []
    const failure = yield* client.values("error", options).pipe(
      Stream.runForEach((item) => Effect.sync(() => void received.push(item))),
      Effect.flip,
    )
    expect(received).toEqual([1])
    expect(failure).toEqual({ type: "expected", message: "Expected failure", data: 2 })
  }),
)

it.live("returning from the generated Promise iterator cancels the pending server producer", () =>
  Effect.gen(function* () {
    const { base, directory, started, finalized, state } = yield* serveRpc()
    const sdk = make({ baseUrl: base, headers })
    const iterator = sdk.experimental.rpc
      .stream({ rpcID: TestRpc.id, method: "values", location: { directory }, input: "pending" })
      [Symbol.asyncIterator]()
    yield* Effect.addFinalizer(() => Effect.promise(async () => void (await iterator.return?.())))
    expect(yield* Effect.promise(() => iterator.next())).toEqual({
      done: false,
      value: { type: "item", output: "1" },
    })
    yield* Deferred.await(started)
    yield* Effect.promise(async () => void (await iterator.return?.()))
    yield* Deferred.await(finalized)
    expect(state.releases).toBe(1)
  }),
)

it.live("aborting the typed Effect stream cancels the pending server producer", () =>
  Effect.gen(function* () {
    const { base, directory, started, finalized, state } = yield* serveRpc()
    const sdk = yield* OpenCode.make({ baseUrl: base }).pipe(Effect.provide(FetchHttpClient.layer))
    const controller = new AbortController()
    const consumer = yield* sdk
      .rpc(TestRpc)
      .values("pending", {
        location: { directory },
        headers,
        signal: controller.signal,
      })
      .pipe(Stream.runDrain, Effect.forkChild)
    yield* Deferred.await(started)
    controller.abort()
    const exit = yield* Fiber.await(consumer)
    expect(Exit.isFailure(exit) && Cause.hasInterruptsOnly(exit.cause)).toBe(true)
    yield* Deferred.await(finalized)
    expect(state.releases).toBe(1)
  }),
)
