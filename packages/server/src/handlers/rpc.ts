import { Rpc } from "@opencode/core/rpc"
import { RpcError, RpcInternalError } from "@opencode/protocol/errors"
import { Effect, Stream } from "effect"
import { HttpApiBuilder } from "effect/http-api"
import { Api } from "../api"

export const RpcHandler = HttpApiBuilder.group(Api, "server.rpc", (handlers) =>
  handlers
    .handle("rpc.call", ({ params, payload }) =>
      Effect.gen(function* () {
        const rpc = yield* Rpc.Service
        const output = yield* rpc.call(params.rpcID, params.method, payload.input)
        return output === undefined ? {} : { output }
      }).pipe(
        Effect.mapError((error) =>
          error.type === "rpc.invalid_output" || error.type === "rpc.internal"
            ? new RpcInternalError({ type: error.type, message: error.message })
            : new RpcError({
                type: error.type,
                message: error.message,
                ...(error.data === undefined ? {} : { data: error.data }),
              }),
        ),
        // Defects outside handler execution are still logged, never echoed to the client.
        Effect.catchDefect((defect) =>
          Effect.logError("rpc call failed", { rpc: params.rpcID, method: params.method, defect }).pipe(
            Effect.andThen(Effect.fail(new RpcInternalError({ type: "rpc.internal", message: "RPC call failed" }))),
          ),
        ),
      ),
    )
    .handle("rpc.stream", ({ params, payload }) =>
      Effect.gen(function* () {
        const rpc = yield* Rpc.Service
        return rpc.stream(params.rpcID, params.method, payload.input).pipe(
          Stream.map((output) =>
            output === undefined ? { type: "item" as const } : { type: "item" as const, output },
          ),
          Stream.concat(Stream.make({ type: "end" as const })),
          Stream.catchDefect((defect) =>
            Stream.fromEffect(
              Effect.logError("rpc stream failed", { rpc: params.rpcID, method: params.method, defect }).pipe(
                Effect.andThen(Effect.fail({ type: "rpc.internal", message: "RPC stream failed" })),
              ),
            ),
          ),
          Stream.catch((error) => Stream.make({ type: "error" as const, error })),
        )
      }),
    ),
)
