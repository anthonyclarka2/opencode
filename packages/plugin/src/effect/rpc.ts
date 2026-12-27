import type { RpcApi } from "@opencode/client/effect/api"
export type { RpcClient } from "@opencode/client/effect/api"
import type { Rpc } from "@opencode/schema/rpc"
import type { Effect, Scope, Stream } from "effect"
import type { Registration } from "./registration.js"

export interface RpcCallContext<M extends Rpc.Method> {
  readonly error: Rpc.ErrorFactory<M>
}

export type RpcHandlers<D extends Rpc.Definition> = {
  readonly [Name in keyof D["methods"]]: (
    input: Rpc.Output<D["methods"][Name]["input"]>,
    context: RpcCallContext<D["methods"][Name]>,
  ) => RpcResult<D["methods"][Name]>
}

type RpcResult<M extends Rpc.Method> = M extends { readonly stream: true }
  ? Stream.Stream<Rpc.HandlerOutput<M["output"]>, Rpc.HandlerError<M>>
  : Effect.Effect<Rpc.HandlerOutput<M["output"]>, Rpc.HandlerError<M>>

export interface RpcRegistration<D extends Rpc.Definition> extends Registration {
  readonly events: {
    readonly emit: (...args: Rpc.EventInput<D>) => Effect.Effect<void, unknown>
  }
}

export interface RpcDomain extends RpcApi<Rpc.SystemError, never, unknown> {
  readonly register: <const D extends Rpc.Definition>(
    definition: D,
    handlers: RpcHandlers<NoInfer<D>>,
  ) => Effect.Effect<RpcRegistration<D>, unknown, Scope.Scope>
}
