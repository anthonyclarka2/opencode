export * as RpcClientRuntime from "./rpc.js"

import type { Rpc } from "@opencode/schema/rpc"
import type { RpcError, RpcInternalError } from "@opencode/protocol/errors"
import type { OpenCodeEvent } from "@opencode/protocol/groups/event"
import { Effect, Schema, Stream } from "effect"
import type { RpcArguments, RpcCallOptions } from "../promise/rpc.js"
import { RpcRuntime } from "../rpc-runtime.js"
import type { ExperimentalRpcStreamInput, ExperimentalRpcStreamOutput, RpcCallInput, RpcCallOutput } from "./api/api.js"
import { ClientError } from "./generated/client-error.js"

type RpcEvent = Extract<OpenCodeEvent, { type: `rpc.${string}` }>
type DecodeError<S> = S extends Schema.Top ? Schema.SchemaError : never
type Result<M extends Rpc.Method, E> = M extends { readonly stream: true }
  ? Stream.Stream<Rpc.Output<M["output"]>, Rpc.MethodError<M> | DecodeError<M["output"]> | E>
  : Effect.Effect<Rpc.Output<M["output"]>, Rpc.MethodError<M> | DecodeError<M["output"]> | E>

export type RpcClient<D extends Rpc.Definition, E = never, Options = RpcCallOptions, EventError = E> = {
  readonly [Name in keyof D["methods"]]: (
    ...args: RpcArguments<Rpc.Input<D["methods"][Name]["input"]>, Options>
  ) => Result<D["methods"][Name], E>
} & {
  readonly events: {
    readonly subscribe: <Name extends keyof D["events"] & string>(
      name: Name,
    ) => Stream.Stream<Rpc.EventPayload<D, Name>, DecodeError<D["events"][Name]["schema"]> | EventError>
  }
}

export interface RpcApi<E = never, Options = RpcCallOptions, EventError = E> {
  <D extends Rpc.Definition>(definition: D): RpcClient<D, E, Options, EventError>
}

export function make<CallError, StreamError, EventError>(
  call: (input: RpcCallInput, options?: RpcCallOptions) => Effect.Effect<RpcCallOutput, CallError>,
  stream: (
    input: ExperimentalRpcStreamInput,
    options?: RpcCallOptions,
  ) => Stream.Stream<ExperimentalRpcStreamOutput, StreamError>,
  subscribe: (input: { readonly types: ReadonlyArray<RpcEvent["type"]> }) => Stream.Stream<OpenCodeEvent, EventError>,
): RpcApi<
  Exclude<CallError, RpcError | RpcInternalError> | Rpc.SystemError | StreamError | ClientError,
  RpcCallOptions,
  EventError
> {
  return <D extends Rpc.Definition>(definition: D) => {
    const methods = Object.fromEntries(
      Object.entries(definition.methods).map(([name, method]) => [
        name,
        (input?: unknown, options?: RpcCallOptions) => {
          const request = { rpcID: definition.id, method: name, input, location: options?.location }
          const signal = options?.signal
          if (method.stream) {
            const result = stream(request, options).pipe(
              Stream.concat(
                Stream.fail(new ClientError({ cause: new Error("RPC stream ended without a terminal frame") })),
              ),
              Stream.takeUntil((frame) => frame.type !== "item"),
              Stream.flatMap((frame) => {
                if (frame.type === "end") return Stream.empty
                if (frame.type === "error") return Stream.fromEffect(RpcRuntime.readFailure(method, frame.error))
                return Stream.fromEffect(RpcRuntime.read(method.output, frame.output))
              }),
            )
            if (!signal) return result
            return Stream.suspend(() =>
              signal.aborted
                ? Stream.fromEffect(Effect.interrupt)
                : result.pipe(Stream.interruptWhen(aborted(signal).pipe(Effect.andThen(Effect.interrupt)))),
            )
          }
          const result = Effect.gen(function* () {
            const response = yield* call(request, options)
            return yield* RpcRuntime.read(method.output, response.output)
          }).pipe(Effect.catch((error) => RpcRuntime.readError(method, error)))
          if (!signal) return result
          return Effect.suspend(() =>
            signal.aborted
              ? Effect.interrupt
              : Effect.raceFirst(result, Effect.andThen(aborted(signal), Effect.interrupt)),
          )
        },
      ]),
    )
    // SAFETY: Every runtime key comes from this definition, and each value is decoded through its corresponding schema.
    // oxlint-disable-next-line typescript-eslint/no-unsafe-type-assertion
    return Object.assign(methods, {
      events: {
        subscribe: (name: keyof D["events"] & string) => {
          const type = RpcRuntime.eventType(definition, name)
          if (!Object.hasOwn(definition.events, name)) return Stream.fail(new Error(`Unknown RPC event: ${type}`))
          const schema = definition.events[name]
          // Select the RPC type upstream so unrelated events never fill this subscriber's queue.
          return subscribe({ types: [type] }).pipe(
            Stream.filter((event): event is RpcEvent => event.type === type),
            Stream.mapEffect((event) => RpcRuntime.event(definition, name, schema, event)),
          )
        },
      },
    }) as RpcClient<
      D,
      Exclude<CallError, RpcError | RpcInternalError> | Rpc.SystemError | StreamError | ClientError,
      RpcCallOptions,
      EventError
    >
  }
}

export function aborted(signal: AbortSignal) {
  return Effect.callback<void>((resume) => {
    if (signal.aborted) return resume(Effect.void)
    const abort = () => resume(Effect.void)
    signal.addEventListener("abort", abort, { once: true })
    return Effect.sync(() => signal.removeEventListener("abort", abort))
  })
}
